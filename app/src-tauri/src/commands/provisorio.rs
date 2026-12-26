//! Onde uma cópia entre nuvens guarda o que ainda não chegou inteiro: pastas do
//! app em `.brisasync-lixeira/entre-nuvens/<dia>/<lote>` da conta de destino.
//!
//! Um registro neste computador diz de qual versão da origem (tamanho e data) é
//! cada nome de cada lote. Um nome nunca troca de versão dentro do lote: se o
//! arquivo mudou, vai para outro lote. Assim repetir a cópia aproveita o que já
//! subiu sem confundir versões, mesmo numa nuvem que não guarda datas nem hash.
//! O registro é gravado antes do envio; sem ele, começa-se um lote novo.
//!
//! Dois nomes que uma nuvem pode tomar por um só (muda a caixa, ou o acento vem
//! junto da letra ou separado) nunca dividem um lote: um cairia por cima do outro.
//!
//! O registro vale só na máquina que o gravou: com os dados do app copiados para
//! outra, as duas gravariam no mesmo lote.
//!
//! Nada aqui apaga na nuvem: a sobra sai pela limpeza de 30 dias ou pelo Esvaziar.

use super::sincronia::dia_da_lixeira;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Result,
    path::{Path, PathBuf},
};

/// Subpasta de `.brisasync-lixeira`.
pub(crate) const PASTA: &str = "entre-nuvens";
/// Pasta dos registros, nos dados do app.
const REGISTROS: &str = "copias-entre-nuvens";
/// Menos que os 30 dias da limpeza: um lote reaproveitado não some no meio.
const DIAS_DE_USO: u64 = 25;
const DIA_MS: u64 = 86_400_000;

/// Um arquivo da origem. `tamanho` negativo = a nuvem não informa.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Item {
    pub caminho: String,
    pub tamanho: i64,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Versao {
    tamanho: i64,
    data: String,
    /// O conteúdo guardado não serve: este nome não volta a usar o lote.
    #[serde(default)]
    ruim: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Lote {
    dia: String,
    id: String,
    itens: BTreeMap<String, Versao>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Registro {
    #[serde(default)]
    maquina: String,
    origem: String,
    conta: String,
    destino: String,
    lotes: Vec<Lote>,
}

/// Pode ser a forma separada de um caractere que também existe junto?
fn separado(c: char) -> bool {
    matches!(c as u32,
        0x300..=0x36f | 0x590..=0xdff | 0x1000..=0x11ff | 0x1ab0..=0x1aff | 0x1b00..=0x1b7f
        | 0x1dc0..=0x1dff | 0x20d0..=0x20ff | 0x2126..=0x212b | 0x302a..=0x302f
        | 0x3099..=0x309a | 0xf900..=0xfaff | 0x11000..=0x11fff | 0x2f800..=0x2fa1f)
}

/// O mesmo para nomes que só mudam na caixa ou em como o acento está escrito. Pode
/// ser o mesmo também para nomes diferentes: só separa os que talvez se confundam.
fn esqueleto(nome: &str) -> String {
    let mut saida = String::new();
    let mut letras = nome.chars().flat_map(char::to_lowercase).peekable();
    while let Some(letra) = letras.next() {
        let acentuada = letra != '/' && letras.peek().is_some_and(|c| separado(*c));
        if letra.is_ascii() && !acentuada {
            saida.push(letra);
        } else if !saida.ends_with('\u{0}') {
            saida.push('\u{0}');
        }
    }
    saida
}

/// Os nomes de um lote, para achar os que se confundiriam nele.
#[derive(Default)]
struct Ocupacao(HashMap<String, (bool, HashSet<String>)>);

impl Ocupacao {
    fn de(lote: &Lote) -> Self {
        let mut ocupacao = Self::default();
        for nome in lote.itens.keys() {
            ocupacao.anotar(nome);
        }
        ocupacao
    }

    fn anotar(&mut self, nome: &str) {
        let (separados, nomes) = self.0.entry(esqueleto(nome)).or_default();
        *separados |= nome.chars().any(separado);
        nomes.insert(nome.to_lowercase());
    }

    fn cabe(&self, nome: &str) -> bool {
        self.0
            .get(&esqueleto(nome))
            .is_none_or(|(separados, nomes)| {
                !separados && !nome.chars().any(separado) && !nomes.contains(&nome.to_lowercase())
            })
    }
}

/// Uma marca deste computador, embaralhada. Onde o sistema não dá nenhuma, é a mesma
/// para todos e nada muda.
fn esta_maquina() -> String {
    let lida = ["/etc/machine-id", "/proc/sys/kernel/hostname"]
        .iter()
        .find_map(|arquivo| std::fs::read_to_string(arquivo).ok())
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .unwrap_or_default();
    let marca = format!(
        "{:x}",
        Sha256::digest(format!("brisasync\0{}", lida.trim()))
    );
    marca[..16].to_string()
}

fn pasta(dados: &Path) -> PathBuf {
    dados.join(REGISTROS)
}

/// Um arquivo de trabalho do app, ao lado dos registros.
pub(super) fn arquivo_da_lista(dados: &Path) -> PathBuf {
    pasta(dados).join(format!("lista-{}.txt", super::new_id()))
}

impl Registro {
    fn arquivo(&self, dados: &Path) -> PathBuf {
        let par = format!("{}\0{}\0{}", self.origem, self.conta, self.destino);
        let nome = format!("{:x}", Sha256::digest(par.as_bytes()));
        pasta(dados).join(format!("{nome}.json"))
    }

    /// O registro do par, só com os lotes ainda aproveitáveis. Ilegível ou de
    /// outro par, começa vazio.
    pub fn abrir(dados: &Path, origem: &str, conta: &str, destino: &str, agora: u64) -> Self {
        let novo = Self {
            maquina: esta_maquina(),
            origem: origem.to_string(),
            conta: conta.to_string(),
            destino: destino.to_string(),
            lotes: Vec::new(),
        };
        let limite = dia_da_lixeira(agora.saturating_sub(DIAS_DE_USO * DIA_MS));
        limpar_antigos(dados, &limite);
        let Some(mut guardado) = ler(&novo.arquivo(dados)) else {
            return novo;
        };
        let par = |r: &Self| {
            let Self {
                maquina,
                origem,
                conta,
                destino,
                ..
            } = r;
            [maquina, origem, conta, destino].map(String::clone)
        };
        if par(&guardado) != par(&novo) {
            return novo;
        }
        guardado.lotes.retain(|lote| lote.dia >= limite);
        guardado
    }

    pub fn gravar(&self, dados: &Path) -> Result<()> {
        std::fs::create_dir_all(pasta(dados))?;
        crate::state::write_json(&self.arquivo(dados), self)
    }

    /// Tudo chegou ao lugar: o par não tem mais o que aproveitar.
    pub fn esquecer(&self, dados: &Path) {
        let _ = std::fs::remove_file(self.arquivo(dados));
    }

    /// Dá um lote a cada item: o que já tem essa versão, ou o primeiro que nunca
    /// viu esse nome nem um que se confunda com ele, ou um novo.
    pub fn distribuir(&mut self, itens: &[Item], agora: u64) -> BTreeMap<usize, Vec<Item>> {
        let mut saida: BTreeMap<usize, Vec<Item>> = BTreeMap::new();
        let mut ocupacoes: Vec<Ocupacao> = self.lotes.iter().map(Ocupacao::de).collect();
        for item in itens {
            let versao = Versao {
                tamanho: item.tamanho,
                data: item.data.clone(),
                ruim: false,
            };
            let serve = |lote: &Lote| match lote.itens.get(&item.caminho) {
                Some(vista) => *vista == versao && !versao.data.is_empty(),
                None => false,
            };
            let numero = self
                .lotes
                .iter()
                .position(serve)
                .or_else(|| ocupacoes.iter().position(|o| o.cabe(&item.caminho)))
                .unwrap_or_else(|| {
                    self.lotes.push(Lote {
                        dia: dia_da_lixeira(agora),
                        id: super::new_id(),
                        itens: BTreeMap::new(),
                    });
                    ocupacoes.push(Ocupacao::default());
                    self.lotes.len() - 1
                });
            ocupacoes[numero].anotar(&item.caminho);
            self.lotes[numero]
                .itens
                .insert(item.caminho.clone(), versao);
            saida.entry(numero).or_default().push(item.clone());
        }
        saida
    }

    /// O conteúdo guardado desse nome não confere com a origem.
    pub fn descartar(&mut self, lote: usize, caminho: &str) {
        if let Some(versao) = self.lotes[lote].itens.get_mut(caminho) {
            versao.ruim = true;
        }
    }

    /// O caminho do lote na conta de destino.
    pub fn remoto(&self, lote: usize) -> String {
        let Lote { dia, id, .. } = &self.lotes[lote];
        format!(".brisasync-lixeira/{PASTA}/{dia}/{id}")
    }
}

fn ler(arquivo: &Path) -> Option<Registro> {
    serde_json::from_slice(&std::fs::read(arquivo).ok()?).ok()
}

fn cada_arquivo(dados: &Path) -> Vec<PathBuf> {
    let Ok(itens) = std::fs::read_dir(pasta(dados)) else {
        return Vec::new();
    };
    itens.flatten().map(|item| item.path()).collect()
}

/// Tira deste computador os registros que não servem mais e as listas que uma
/// queda do app deixou. Só com a vez da cópia: ninguém os usa.
fn limpar_antigos(dados: &Path, limite: &str) {
    for arquivo in cada_arquivo(dados) {
        let serve = ler(&arquivo).is_some_and(|r| r.lotes.iter().any(|l| l.dia.as_str() >= limite));
        if !serve {
            let _ = std::fs::remove_file(arquivo);
        }
    }
}

/// O Esvaziar levou os provisórios da conta: a próxima cópia usa lotes novos.
pub(super) fn esquecer_conta(dados: &Path, conta: &str) {
    for arquivo in cada_arquivo(dados) {
        if ler(&arquivo).is_some_and(|registro| registro.conta == conta) {
            let _ = std::fs::remove_file(arquivo);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGORA: u64 = 1_798_243_200_000;

    fn item(caminho: &str, tamanho: i64, data: &str) -> Item {
        Item {
            caminho: caminho.into(),
            tamanho,
            data: data.into(),
        }
    }

    fn dados(nome: &str) -> PathBuf {
        std::env::temp_dir().join(format!("brisasync-prov-{nome}-{}", super::super::new_id()))
    }

    #[test]
    fn mesma_versao_volta_ao_lote_e_versao_nova_vai_a_outro() {
        let dados = dados("versao");
        let abrir = |agora| Registro::abrir(&dados, "A:x", "B", "y", agora);
        let mut registro = abrir(AGORA);
        let (a, b) = (item("a", 5, "d1"), item("b", 5, "d1"));
        assert_eq!(
            registro.distribuir(&[a.clone(), b.clone()], AGORA),
            [(0, vec![a.clone(), b.clone()])].into()
        );
        let pasta = registro.remoto(0);
        assert!(pasta.starts_with(".brisasync-lixeira/entre-nuvens/2026-12-26/"));
        registro.gravar(&dados).unwrap();

        let mut registro = abrir(AGORA + DIA_MS);
        let a2 = item("a", 5, "d2");
        assert_eq!(
            registro.distribuir(&[a2.clone(), b.clone()], AGORA + DIA_MS),
            [(0, vec![b.clone()]), (1, vec![a2.clone()])].into()
        );
        assert_eq!(registro.remoto(0), pasta);
        // Voltou à versão de antes: o lote dela ainda a tem.
        assert_eq!(
            registro.distribuir(std::slice::from_ref(&a), AGORA),
            [(0, vec![a])].into()
        );
        // O que não conferiu não é aproveitado.
        registro.descartar(1, "a");
        assert_eq!(
            registro.distribuir(std::slice::from_ref(&a2), AGORA),
            [(2, vec![a2])].into()
        );
        // Vencido, não serve mais.
        registro.gravar(&dados).unwrap();
        assert!(abrir(AGORA + 40 * DIA_MS).lotes.is_empty());
        let _ = std::fs::remove_dir_all(&dados);
    }

    #[test]
    fn nomes_que_se_confundem_nao_dividem_o_lote() {
        let lotes = |nomes: &[&str]| {
            let itens: Vec<Item> = nomes.iter().map(|n| item(n, 1, "d")).collect();
            let mut registro = Registro::default();
            registro.distribuir(&itens, AGORA).len()
        };
        assert_eq!(lotes(&["\u{e9}.txt", "e\u{301}.txt"]), 2);
        assert_eq!(lotes(&["\u{e9}/a", "e\u{301}/a"]), 2);
        assert_eq!(lotes(&["\u{304c}", "\u{304b}\u{3099}"]), 2);
        assert_eq!(lotes(&["\u{ac00}", "\u{1100}\u{1161}"]), 2);
        assert_eq!(lotes(&["Caixa", "caixa"]), 2);
        assert_eq!(lotes(&["a", "b", "\u{e9}1", "e\u{301}2", "é/a", "é/b"]), 1);
        // Nomes só com letras de fora do ASCII não viram um lote cada um.
        assert_eq!(lotes(&["文件一.txt", "文件二.txt", "Ж", "Ю"]), 1);
    }

    /// Dados do app copiados para outro computador: os dois gravariam no mesmo lote.
    #[test]
    fn registro_de_outra_maquina_nao_vale() {
        let dados = dados("maquina");
        let mut registro = Registro::abrir(&dados, "A:x", "B", "y", AGORA);
        registro.distribuir(&[item("a", 1, "d")], AGORA);
        registro.gravar(&dados).unwrap();
        assert_eq!(
            Registro::abrir(&dados, "A:x", "B", "y", AGORA).lotes.len(),
            1
        );
        let arquivo = registro.arquivo(&dados);
        let mut lido: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&arquivo).unwrap()).unwrap();
        lido["maquina"] = "outra".into();
        std::fs::write(&arquivo, lido.to_string()).unwrap();
        assert!(Registro::abrir(&dados, "A:x", "B", "y", AGORA)
            .lotes
            .is_empty());
        let _ = std::fs::remove_dir_all(&dados);
    }

    #[test]
    fn sem_data_nada_e_aproveitado_e_esvaziar_esquece_so_a_conta() {
        let dados = dados("esquecer");
        let mut b = Registro::abrir(&dados, "A:x", "B", "y", AGORA);
        let sem = item("a", 5, "");
        assert_eq!(
            b.distribuir(std::slice::from_ref(&sem), AGORA)
                .into_keys()
                .next(),
            Some(0)
        );
        assert_eq!(b.distribuir(&[sem], AGORA).into_keys().next(), Some(1));
        b.gravar(&dados).unwrap();
        let mut c = Registro::abrir(&dados, "A:x", "C", "y", AGORA);
        c.distribuir(&[item("a", 1, "d")], AGORA);
        c.gravar(&dados).unwrap();
        esquecer_conta(&dados, "B");
        let abrir = |conta| Registro::abrir(&dados, "A:x", conta, "y", AGORA);
        assert!(abrir("B").lotes.is_empty());
        assert_eq!(abrir("C").lotes.len(), 1);
        let _ = std::fs::remove_dir_all(&dados);
    }
}

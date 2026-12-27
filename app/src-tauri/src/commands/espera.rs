//! Arquivos que a cópia de um backup não consegue levar.
//!
//! O rclone tira a versão antiga do destino antes de saber se a nova vai chegar.
//! Um arquivo aberto em outro programa ou sem permissão de leitura mandaria a
//! versão boa para a lixeira a cada rodada, para a devolução trazê-la de volta:
//! uma cópia a mais por rodada, durante 30 dias. Por isso quem falha fica fora
//! das rodadas automáticas, com espera crescente, e a versão antiga permanece no
//! destino. A pasta continua mostrando o aviso; o pedido da pessoa não espera.
//!
//! Quando o culpado não é um arquivo (sem espaço, sem rede) ou não se sabe qual
//! é, espera a pasta inteira, e só se algo chegou a ir para a lixeira.

use super::backup::Copia;
use super::{
    links,
    memoria::{self, Memoria},
    origem,
};
use crate::{error::AppError, models::now_ms, monitor::texto};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io::Read, path::Path};

/// Código do aviso de arquivo que não foi copiado. O texto traz o nome dele.
pub(crate) const ARQUIVO_FALHOU: &str = "arquivo_falhou";
/// Código da rodada automática que não começa porque a pasta está em espera. Não
/// é falha: a pasta já mostra o motivo.
pub(crate) const EM_ESPERA: &str = "em_espera";

const PRIMEIRA_ESPERA_MIN: u64 = 30;
const MAIOR_ESPERA_MIN: u64 = 24 * 60;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Falha {
    /// Identifica o motivo; o texto só muda com ela.
    causa: String,
    motivo: String,
    pub minutos: u64,
    /// Até quando espera (epoch ms).
    pub ate: u64,
}

impl Falha {
    /// Mais uma falha. O pedido da pessoa recomeça a espera, sem aumentá-la.
    fn de_novo(antes: Option<&Falha>, erro: &str, manual: bool, agora: u64) -> Self {
        let (causa, motivo) = motivo(erro);
        let minutos = match antes {
            None => PRIMEIRA_ESPERA_MIN,
            Some(antes) if manual => antes.minutos,
            Some(antes) => (antes.minutos * 2).min(MAIOR_ESPERA_MIN),
        };
        Self {
            causa: causa.to_string(),
            motivo: match antes {
                Some(antes) if antes.causa == causa => antes.motivo.clone(),
                _ => motivo,
            },
            minutos,
            ate: agora.saturating_add(minutos * 60_000),
        }
    }

    /// Nunca espera mais que o próprio intervalo: o relógio podia estar adiantado
    /// na hora da falha.
    fn encurtar(&mut self, agora: u64) {
        self.ate = self.ate.min(agora.saturating_add(self.minutos * 60_000));
    }
}

/// O erro sem o caminho do arquivo: `IMG 503.jpg` não é o servidor fora do ar.
/// `nome` = o arquivo, se se sabe qual; `raiz` = a pasta do computador.
pub(crate) fn sem_caminhos(erro: &str, nome: Option<&str>, raiz: &str) -> String {
    // A troca não muda o tamanho: as posições valem para o texto original.
    let texto = erro.replace('\\', "/");
    let raiz = raiz.replace('\\', "/");
    let na_raiz = texto.find(&raiz).filter(|_| !raiz.is_empty());
    let inteiro = |parte: &str| {
        let inicio = |(i, _): &(usize, &str)| *i == 0 || texto[..*i].ends_with(['/', '"']);
        texto.rmatch_indices(parte).find(inicio).map(|(i, _)| i)
    };
    let do_nome = nome.filter(|nome| !nome.is_empty()).and_then(|nome| {
        let ultimo = nome.rsplit('/').next().unwrap_or(nome);
        inteiro(ultimo).map(|i| {
            let comeco = inteiro(nome).map_or(i, |inicio| inicio.min(i));
            (comeco, i + ultimo.len())
        })
    });
    let (comeco, resto) = match (do_nome, na_raiz) {
        (Some((comeco, fim)), _) => {
            let causa = erro[fim..].split_once(": ").map(|(_, causa)| causa);
            (na_raiz.map_or(comeco, |i| i.min(comeco)), causa)
        }
        (None, Some(i)) => (i, erro[i..].rsplit_once(": ").map(|(_, causa)| causa)),
        (None, None) => return erro.to_string(),
    };
    let antes = erro[..comeco].rsplit_once(": ").map(|(antes, _)| antes);
    let partes: Vec<&str> = antes.into_iter().chain(resto).collect();
    partes.join(": ")
}

/// O que deu errado com um arquivo e o que fazer, sem o texto do rclone quando a
/// causa é conhecida.
fn motivo(erro: &str) -> (&'static str, String) {
    let baixo = erro.to_lowercase();
    let tem = |agulhas: &[&str]| agulhas.iter().any(|agulha| baixo.contains(agulha));
    let (causa, texto) = if tem(&[
        "used by another process",
        "sharing violation",
        "locked a portion",
    ]) {
        (
            "aberto",
            crate::idioma::texto(
                "está aberto em outro programa. Feche-o e tente de novo",
                "it is open in another program. Close it and try again",
            ),
        )
    } else if tem(&["being updated", "corrupted on transfer"]) {
        (
            "mudando",
            crate::idioma::texto(
                "mudou durante a cópia. Feche o programa que usa o arquivo e tente de novo",
                "it changed during the copy. Close the program that uses the file and try again",
            ),
        )
    } else if tem(&[
        "permission denied",
        "access is denied",
        "operation not permitted",
    ]) {
        (
            "permissao",
            crate::idioma::texto(
                "o BrisaSync não tem permissão para ler o arquivo ou gravar no backup. Confira a permissão dele",
                "BrisaSync has no permission to read the file or write to the backup. Check its permission",
            ),
        )
    } else if tem(&[
        "not a directory",
        "incompatible remotes",
        "is a directory",
        "file exists",
    ]) {
        (
            "tipo",
            crate::idioma::texto(
                "no backup há uma pasta com o nome de um arquivo da origem, ou o contrário. Renomeie o que está no backup ou tire-o de lá",
                "the backup has a folder with the name of a source file, or the other way around. Rename what is in the backup or move it out",
            ),
        )
    } else if tem(&["name too long"]) {
        (
            "nome",
            crate::idioma::texto(
                "o nome é longo demais para o destino. Renomeie o arquivo",
                "the name is too long for the destination. Rename the file",
            ),
        )
    } else {
        return ("outra", texto::clean_error(erro));
    };
    (causa, texto.to_string())
}

/// O erro não é do arquivo: qualquer outro daria no mesmo.
fn e_geral(erro: &str) -> bool {
    matches!(
        texto::codigo_do_erro(erro),
        Some("espaco" | "rede" | "limite" | "autorizacao")
    ) || crate::retry::is_transient(erro)
}

/// O que ficou de fora e por quê, para a pasta. `None` = nada em espera.
fn aviso(memoria: &Memoria) -> Option<AppError> {
    let nomes: Vec<String> = memoria.falhas.keys().cloned().collect();
    let motivo = &memoria.falhas.values().next()?.motivo;
    let mais = match nomes.len() - 1 {
        0 => String::new(),
        mais => crate::idioma::escolhe(
            format!(" (e mais {mais} arquivo(s))"),
            format!(" (and {mais} more file(s))"),
        ),
    };
    let nome = &nomes[0];
    Some(AppError::com_codigo(
        ARQUIVO_FALHOU,
        crate::idioma::escolhe(
            format!("“{nome}” não foi copiado{mais}: {motivo}. O resto do backup continua."),
            format!("“{nome}” was not copied{mais}: {motivo}. The rest of the backup goes on."),
        ),
    ))
}

/// Os que o motor pulou por haver outro com o mesmo nome (ver
/// `Rclone::repetidos_desde`).
fn aviso_dos_repetidos(nomes: &[String]) -> Option<String> {
    let lista = super::backup::alguns_nomes(nomes);
    (!nomes.is_empty()).then(|| {
        crate::idioma::escolhe(
            format!("Há dois itens com o mesmo nome na mesma pasta, e só um deles entra no backup: {lista}. Às vezes os nomes parecem iguais e só muda como o acento foi gravado. Renomeie um dos dois. O resto do backup continua."),
            format!("There are two items with the same name in the same folder, and only one of them goes into the backup: {lista}. Sometimes the names look the same and only the way the accent was stored differs. Rename one of them. The rest of the backup goes on."),
        )
    })
}

/// A pasta inteira espera? Só vale para as rodadas automáticas.
pub(super) fn pasta_em_espera(dados: &Path, id: &str) -> bool {
    let agora = now_ms();
    memoria::mudar(dados, id, |memoria| {
        memoria.pasta.as_mut().is_some_and(|falha| {
            falha.encurtar(agora);
            falha.ate > agora
        })
    })
}

pub(super) fn erro_em_espera() -> AppError {
    AppError::com_codigo(
        EM_ESPERA,
        crate::idioma::texto(
            "o último backup desta pasta falhou; o próximo automático espera um pouco",
            "this folder's last backup failed; the next automatic one waits a while",
        ),
    )
}

/// Abre e lê um pedaço: um programa pode deixar abrir e travar a leitura. `None` =
/// o arquivo não existe mais.
fn abre(caminho: &Path) -> Option<std::io::Result<()>> {
    match std::fs::metadata(caminho) {
        // Com um destes no nome, o disco pode chamá-lo de outro jeito (ver
        // `links::formas`).
        Err(erro)
            if erro.kind() == std::io::ErrorKind::NotFound
                && caminho
                    .to_string_lossy()
                    .contains(|c| matches!(c, '\u{201b}' | '\u{2400}'..='\u{2421}')) =>
        {
            return Some(Ok(()));
        }
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => return None,
        Err(erro) => return Some(Err(erro)),
        // Uma pasta no lugar dele: a rodada diz o que houve.
        Ok(meta) if !meta.is_file() => return Some(Ok(())),
        Ok(_) => {}
    }
    let ler = || std::fs::File::open(caminho)?.read(&mut [0]).map(|_| ());
    Some(ler())
}

/// Os arquivos que ficam fora desta rodada. `origem` = a pasta do computador, se
/// é dela que se copia: um arquivo que nem abre não entra, também a pedido.
/// Consulta o disco: fora do executor.
pub(super) fn de_fora(dados: &Path, id: &str, origem: Option<&Path>, manual: bool) -> Vec<String> {
    let agora = now_ms();
    let espera = |falha: &mut Falha| {
        falha.encurtar(agora);
        !manual && falha.ate > agora
    };
    // Antes da trava da memória: o disco da origem pode não responder.
    let mut abertos: HashMap<String, Option<std::io::Result<()>>> = HashMap::new();
    if let Some(origem) = origem {
        for (nome, mut falha) in memoria::ler(dados, id).falhas {
            if !espera(&mut falha) {
                let aberto = abre(&origem.join(&nome));
                abertos.insert(nome, aberto);
            }
        }
    }
    memoria::mudar(dados, id, |memoria| {
        memoria.falhas.retain(|nome, falha| {
            let espera = espera(falha);
            match abertos.remove(nome).filter(|_| !espera) {
                Some(None) => return false,
                Some(Some(Err(erro))) => {
                    *falha = Falha::de_novo(Some(falha), &erro.to_string(), manual, agora);
                    falha.ate = falha.ate.max(agora + 1);
                }
                // Tenta de novo.
                Some(Some(Ok(()))) => falha.ate = 0,
                None if !espera => falha.ate = 0,
                None => {}
            }
            true
        });
        let de_fora = memoria.falhas.iter().filter(|(_, falha)| falha.ate != 0);
        memoria.fora = de_fora.map(|(nome, _)| nome.clone()).collect();
        memoria.fora.clone()
    })
}

/// Como a rodada terminou.
pub(super) enum Fim<'a> {
    Limpo,
    /// Com sucesso, mas sem ler a origem toda. Traz o último erro contado.
    Parcial(&'a str),
    Erro(&'a str),
}

/// O que a rodada terminada (e não parada pelo app) diz das esperas. Uma vez por
/// rodada, que é reconhecida pela `lixeira` dela.
pub(super) fn anotar(
    dados: &Path,
    id: &str,
    lixeira: &str,
    copia: &Copia,
    fim: Fim,
    manual: bool,
    raiz: &str,
) {
    let agora = now_ms();
    memoria::mudar(dados, id, |memoria| {
        if memoria.rodada == lixeira {
            return;
        }
        memoria.rodada = lixeira.to_string();
        let fora = std::mem::take(&mut memoria.fora);
        memoria.parcial = matches!(fim, Fim::Parcial(_));
        let erro = match fim {
            Fim::Limpo => {
                memoria.falhas.retain(|nome, _| fora.contains(nome));
                memoria.pasta = None;
                memoria.aviso = aviso(memoria)
                    .map(|aviso| aviso.message)
                    .or_else(|| aviso_dos_repetidos(&copia.repetidos))
                    .map(|mensagem| (mensagem, ARQUIVO_FALHOU.into()));
                return;
            }
            Fim::Parcial(erro) if copia.falhas.is_empty() => {
                // Um arquivo pode não ter sido copiado por estar no que não foi
                // lido: só sai da espera o que se viu copiar.
                memoria
                    .falhas
                    .retain(|nome, _| fora.contains(nome) || !copia.nomes().contains(nome));
                memoria.pasta = None;
                let mut fechadas = memoria.fechadas.clone();
                if let Some(pasta) = origem::pasta_do_erro(erro) {
                    if !fechadas.contains(&pasta) {
                        fechadas.push(pasta);
                    }
                }
                let parte = origem::aviso(&fechadas);
                let texto = match aviso(memoria) {
                    Some(arquivos) => crate::idioma::escolhe(
                        format!("{} Além disso, {parte}.", arquivos.message),
                        format!("{} Also, {parte}.", arquivos.message),
                    ),
                    None => {
                        let mut letras = parte.chars();
                        let primeira = letras.next().into_iter().flat_map(char::to_uppercase);
                        format!("{}{}.", primeira.collect::<String>(), letras.as_str())
                    }
                };
                memoria.aviso = Some((texto, origem::ORIGEM_PARCIAL.into()));
                return;
            }
            Fim::Parcial(erro) | Fim::Erro(erro) => erro,
        };
        // O da tarefa costuma repetir o de um arquivo, que já diz qual é.
        let repetido = copia.falhas.values().any(|falha| erro.contains(falha));
        let da_tarefa = sem_caminhos(erro, None, raiz);
        let falhas: Vec<(&String, String)> = copia
            .falhas
            .iter()
            .map(|(nome, erro)| (nome, sem_caminhos(erro, Some(nome), raiz)))
            .collect();
        let geral = falhas.iter().find(|(_, erro)| e_geral(erro));
        let geral = geral
            .map(|(nome, erro)| (Some(*nome), erro.as_str()))
            .or_else(|| (!repetido && e_geral(&da_tarefa)).then_some((None, da_tarefa.as_str())));
        let mut dos_arquivos = 0;
        // Sem uma regra que case só ele, quem espera é a pasta.
        let sem_regra = copia.falhas.keys().find(|nome| links::ilegivel(nome));
        for (nome, erro) in falhas.iter().filter(|(_, erro)| !e_geral(erro)) {
            if links::ilegivel(nome) {
                continue;
            }
            let falha = Falha::de_novo(memoria.falhas.get(*nome), erro, manual, agora);
            memoria.falhas.insert(nome.to_string(), falha);
            dos_arquivos += 1;
        }
        let sem_nome = sem_regra.is_some()
            || copia.erros > copia.falhas.len() as u64
            || copia.falhas.is_empty();
        if geral.is_none() && !sem_nome {
            // Quem entrou na rodada e não falhou está copiado.
            memoria
                .falhas
                .retain(|nome, _| fora.contains(nome) || copia.falhas.contains_key(nome));
        }
        // Só o que foi para a lixeira custa espaço a cada tentativa.
        memoria.pasta = (copia.guardou && (geral.is_some() || sem_nome))
            .then(|| Falha::de_novo(memoria.pasta.as_ref(), &da_tarefa, manual, agora));
        memoria.aviso = match geral {
            Some((nome, erro)) => Some(aviso_geral(nome, erro)),
            None if sem_regra.is_some() => sem_regra.map(|nome| {
                let motivo = crate::idioma::texto(
                    "o nome tem caracteres inválidos. Renomeie o arquivo",
                    "the name has invalid characters. Rename the file",
                );
                (nao_copiado(nome, motivo), ARQUIVO_FALHOU.into())
            }),
            None if dos_arquivos > 0 => {
                aviso(memoria).map(|aviso| (aviso.message, ARQUIVO_FALHOU.into()))
            }
            None => None,
        };
    });
}

fn nao_copiado(nome: &str, motivo: &str) -> String {
    crate::idioma::escolhe(
        format!("“{nome}” não foi copiado: {motivo}"),
        format!("“{nome}” was not copied: {motivo}"),
    )
}

fn aviso_geral(nome: Option<&String>, erro: &str) -> (String, String) {
    let amigavel = texto::friendly_error(erro);
    let codigo = texto::codigo_do_erro(erro).unwrap_or_default().to_string();
    let mensagem = match nome {
        Some(nome) => nao_copiado(nome, &amigavel),
        None => amigavel,
    };
    (mensagem, codigo)
}

/// O aviso que a rodada da `lixeira` deixou para a pasta: `(texto, código)`.
pub(super) fn aviso_da_rodada(dados: &Path, id: &str, lixeira: &str) -> Option<(String, String)> {
    let memoria = memoria::ler(dados, id);
    memoria.aviso.filter(|_| memoria.rodada == lixeira)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn espera_dobra_ate_um_dia_e_o_pedido_da_pessoa_nao_aumenta() {
        let mut falha = Falha::de_novo(None, "permission denied", false, 0);
        assert_eq!((falha.minutos, falha.ate), (30, 30 * 60_000));
        falha = Falha::de_novo(Some(&falha), "permission denied", true, 0);
        assert_eq!(falha.minutos, 30);
        let mut vistas = vec![];
        for _ in 0..7 {
            falha = Falha::de_novo(Some(&falha), "permission denied", false, 0);
            vistas.push(falha.minutos);
        }
        assert_eq!(vistas, [60, 120, 240, 480, 960, 1440, 1440]);
    }

    /// Números e identificadores que mudam no texto do rclone não viram aviso novo.
    #[test]
    fn motivo_so_muda_com_a_causa() {
        let um = Falha::de_novo(None, "status 500 (pedido 1)", false, 0);
        let dois = Falha::de_novo(Some(&um), "status 500 (pedido 2)", false, 0);
        assert_eq!(um.motivo, dois.motivo);
        let aberto =
            "The process cannot access the file because it is being used by another process.";
        let tres = Falha::de_novo(Some(&dois), aberto, false, 0);
        assert!(tres.motivo.contains("outro programa"), "{}", tres.motivo);
    }

    fn pasta_de_dados(nome: &str) -> std::path::PathBuf {
        let dados = std::env::temp_dir().join(format!("brisasync-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dados);
        std::fs::create_dir_all(&dados).unwrap();
        dados
    }

    /// O nome do arquivo não diz a causa: `IMG 503.jpg` não é o servidor fora do ar.
    #[test]
    fn a_causa_nao_vem_do_nome_do_arquivo() {
        let raiz = "/home/ana/rate limit 429";
        let nomes = [
            "Fotos/IMG 503.jpg",
            "Obra 502/planta.pdf",
            "Contas/i-o timeout e rate limit.txt",
            "connection refused/a",
            "no space left on device: 1.txt",
            "a: timeout: b.txt",
            "a",
        ];
        for (i, nome) in nomes.into_iter().enumerate() {
            let dados = pasta_de_dados("causa");
            let no_windows = nome.replace('/', "\\");
            for (j, erro) in [
                format!("failed to open source object: open {raiz}/{nome}: permission denied"),
                format!("open \\\\?\\C:\\x 503\\{no_windows}: Access is denied."),
                format!("rename {raiz}/{nome}.1a2b3c4d.partial {raiz}/{nome}: permission denied"),
            ]
            .into_iter()
            .enumerate()
            {
                let copia = Copia::com_falha(nome, &erro, true);
                let rodada = format!("{i}-{j}");
                anotar(&dados, "p", &rodada, &copia, Fim::Erro(&erro), false, raiz);
                let memoria = memoria::ler(&dados, "p");
                assert_eq!(memoria.falhas[nome].causa, "permissao", "{erro}");
                assert_eq!(memoria.pasta, None, "{erro}");
                assert_eq!(memoria.aviso.unwrap().1, ARQUIVO_FALHOU, "{erro}");
            }
            // A causa de verdade continua valendo.
            let erro = format!("write {raiz}/{nome}.1a2b.partial: no space left on device");
            let copia = Copia::com_falha(nome, &erro, false);
            anotar(&dados, "p", "fim", &copia, Fim::Erro(&erro), false, raiz);
            assert_eq!(
                memoria::ler(&dados, "p").aviso.unwrap().1,
                "espaco",
                "{erro}"
            );
            let _ = std::fs::remove_dir_all(&dados);
        }
    }

    #[test]
    fn sem_o_nome_do_arquivo_vale_o_que_vem_depois_da_pasta() {
        let limpo = |erro| sem_caminhos(erro, None, "/r");
        let erro = "failed to open: open /r/timeout 503/x: permission denied";
        assert_eq!(limpo(erro), "failed to open: permission denied");
        for igual in ["Get \"https://x/y\": i/o timeout", "", "status 503"] {
            assert_eq!(limpo(igual), igual);
        }
    }

    /// O relógio estava adiantado na hora da falha: a espera não vai até lá.
    #[test]
    fn espera_no_futuro_distante_e_encurtada() {
        let dados = pasta_de_dados("relogio");
        let longe = now_ms() + 5 * 365 * 86_400_000;
        memoria::mudar(&dados, "p", |memoria| {
            let mut falha = Falha::de_novo(None, "permission denied", false, 0);
            falha.ate = longe;
            memoria.pasta = Some(falha.clone());
            memoria.falhas.insert("a".into(), falha);
        });
        assert!(pasta_em_espera(&dados, "p"));
        assert_eq!(de_fora(&dados, "p", None, false), ["a"]);
        let memoria = memoria::ler(&dados, "p");
        let limite = now_ms() + 30 * 60_000;
        assert!(memoria.pasta.unwrap().ate <= limite);
        assert!(memoria.falhas["a"].ate <= limite);
        let _ = std::fs::remove_dir_all(&dados);
    }
}

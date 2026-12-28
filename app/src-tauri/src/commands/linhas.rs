//! As listas e o log de uma rodada do bisync, linha a linha. Só texto; quem lê e
//! grava é `listas.rs`. Daqui uma lista só sai com menos linhas: não há como pôr
//! ou trocar uma.
//!
//! Conferido no rclone 1.75.2: `Moved into backup dir` só sai no log com o arquivo
//! já fora do lugar.

use std::collections::{BTreeMap, HashSet};

/// Uma lista do bisync: `-  7 - - 2026-12-23T19:44:13.06+0000 "sub/a.txt"`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Lista {
    cabecalho: String,
    /// Pelo nome como está na lista, com as aspas.
    linhas: BTreeMap<String, String>,
}

impl Lista {
    /// `None` = não é uma lista que dê para entender por inteiro.
    pub fn ler(bytes: &[u8]) -> Option<Self> {
        let texto = std::str::from_utf8(bytes).ok()?;
        let mut lista = Self {
            cabecalho: String::new(),
            linhas: BTreeMap::new(),
        };
        for linha in texto.lines().filter(|linha| !linha.is_empty()) {
            if linha.starts_with('#') {
                lista.cabecalho.push_str(linha);
                lista.cabecalho.push('\n');
                continue;
            }
            let nome = &linha[linha.find('"')?..];
            if nome.len() < 3 || !nome.ends_with('"') {
                return None;
            }
            let repetido = lista.linhas.insert(nome.to_string(), linha.to_string());
            if repetido.is_some() {
                return None;
            }
        }
        lista
            .cabecalho
            .starts_with("# bisync listing v1")
            .then_some(lista)
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut texto = self.cabecalho.clone();
        for linha in self.linhas.values() {
            texto.push_str(linha);
            texto.push('\n');
        }
        texto.into_bytes()
    }

    pub fn vazia(&self) -> bool {
        self.linhas.is_empty()
    }

    /// As linhas de `anteriores` cujos arquivos também estão nas `atuais` do mesmo
    /// lado, e só as que ficam nos dois lados. Uma linha a menos nunca apaga nada:
    /// o arquivo passa a ser novo para a próxima rodada.
    pub fn em_comum(mut anteriores: [Self; 2], atuais: &[Self; 2]) -> [Self; 2] {
        let nomes: HashSet<String> = anteriores[0]
            .linhas
            .keys()
            .filter(|nome| {
                anteriores[1].linhas.contains_key(*nome)
                    && atuais.iter().all(|lado| lado.linhas.contains_key(*nome))
            })
            .cloned()
            .collect();
        for lado in &mut anteriores {
            lado.linhas.retain(|nome, _| nomes.contains(nome));
        }
        anteriores
    }

    /// Tira das listas dos dois lados os arquivos que `sai` aponta. Sempre seguro:
    /// sem a linha, o arquivo passa a ser novo para a próxima rodada, e nada é
    /// apagado. `false` = nenhum estava nelas.
    pub fn tirar(listas: &mut [Self; 2], sai: &dyn Fn(&str) -> bool) -> bool {
        let mut tirou = false;
        for lado in listas {
            let antes = lado.linhas.len();
            lado.linhas
                .retain(|chave, _| !sem_aspas(chave).is_some_and(|nome| sai(&nome)));
            tirou |= lado.linhas.len() < antes;
        }
        tirou
    }
}

/// Alguma linha da lista em `bytes` é de um arquivo que `sai` aponta? Sem montar a
/// lista, que numa pasta enorme demora.
pub(super) fn tem_algum(bytes: &[u8], sai: &dyn Fn(&str) -> bool) -> bool {
    String::from_utf8_lossy(bytes).lines().any(|linha| {
        let nome = linha.find('"').and_then(|i| sem_aspas(&linha[i..]));
        nome.is_some_and(|nome| sai(&nome))
    })
}

/// O pedaço que o rclone deixa ao ser morto no meio de uma cópia: `nome.` + oito
/// dígitos hexadecimais + `.partial`, também quando corta um nome comprido (medido com
/// 1211 arquivos no 1.75.2).
pub(super) fn e_sobra_de_copia(nome: &str) -> bool {
    let nome = nome.rsplit('/').next().unwrap_or_default();
    let codigo = nome
        .strip_suffix(".partial")
        .and_then(|n| n.rsplit_once('.'));
    codigo.is_some_and(|(nome, codigo)| {
        let hexa = |b| matches!(b, b'0'..=b'9' | b'a'..=b'f');
        !nome.is_empty() && codigo.len() == 8 && codigo.bytes().all(hexa)
    })
}

/// O app sempre manda guardar o que é apagado: outra exclusão não é da rodada.
const APAGADO: &str = ": Moved into backup dir";

/// Os arquivos, por nome relativo à pasta, que o log da tarefa confirma que ela
/// apagou: estavam na fila de exclusão e já saíram do lugar.
///
/// As cópias que o log mostra não servem de prova. O log é um só por processo e
/// traz também as da aba Arquivos, que podem ter o mesmo nome relativo, e a
/// contagem do rclone não as separa (cada conflito também conta).
pub(super) fn apagados_no_log(log: &str) -> HashSet<String> {
    let (mut apagados, mut na_fila) = (HashSet::new(), HashSet::new());
    for crua in log.lines() {
        let linha = sem_cores(crua);
        let Some(mensagem) = mensagem(&linha) else {
            continue;
        };
        if let Some(caminho) = exclusao_na_fila(mensagem) {
            na_fila.extend(finais_do_caminho(caminho).map(str::to_string));
        } else if let Some(nome) = mensagem.strip_suffix(APAGADO) {
            apagados.insert(nome.to_string());
        }
    }
    apagados.retain(|nome| na_fila.contains(nome));
    apagados
}

/// Como o rclone pode ter escrito na lista um arquivo que no disco se chama
/// `nome`: igual, ou com os caracteres de controle trocados por símbolos (tabulação
/// por `␉`) e um `‛` antes dos símbolos que já eram do nome. Os dois valem, porque
/// tirar uma linha a mais não apaga nada. Conferido no rclone 1.75.2 com todos os
/// de `\x01` a `\x1f` e o `\x7f`.
pub(super) fn nomes_na_lista(nome: &str) -> HashSet<String> {
    let mut trocado = String::with_capacity(nome.len());
    for letra in nome.chars() {
        match letra {
            '\0'..='\u{1f}' => trocado.extend(char::from_u32(0x2400 + u32::from(letra))),
            '\u{7f}' => trocado.push('\u{2421}'),
            '\u{2400}'..='\u{241f}' | '\u{2421}' => trocado.extend(['\u{201b}', letra]),
            _ => trocado.push(letra),
        }
    }
    [nome.to_string(), trocado].into()
}

/// O nome de verdade, desfazendo o `strconv.Quote` do Go. `None` = não deu.
fn sem_aspas(nome: &str) -> Option<String> {
    let dentro = nome.strip_prefix('"')?.strip_suffix('"')?;
    if !dentro.contains('\\') {
        return Some(dentro.to_string());
    }
    let mut bytes = Vec::with_capacity(dentro.len());
    let mut letras = dentro.chars();
    while let Some(letra) = letras.next() {
        if letra != '\\' {
            bytes.extend_from_slice(letra.encode_utf8(&mut [0; 4]).as_bytes());
            continue;
        }
        let codigo = letras.next()?;
        let digitos = match codigo {
            'x' => 2,
            'u' => 4,
            'U' => 8,
            _ => 0,
        };
        if digitos > 0 {
            let hexa: String = letras.by_ref().take(digitos).collect();
            let valor = u32::from_str_radix(&hexa, 16).ok()?;
            if codigo == 'x' {
                bytes.push(valor as u8);
            } else {
                let letra = char::from_u32(valor)?;
                bytes.extend_from_slice(letra.encode_utf8(&mut [0; 4]).as_bytes());
            }
            continue;
        }
        bytes.push(match codigo {
            'a' => 7,
            'b' => 8,
            't' => b'\t',
            'n' => b'\n',
            'v' => 11,
            'f' => 12,
            'r' => b'\r',
            '\\' | '"' => codigo as u8,
            _ => return None,
        });
    }
    String::from_utf8(bytes).ok()
}

/// Tira as cores e nada mais: espaço no fim faz parte do nome.
fn sem_cores(linha: &str) -> String {
    let mut limpa = String::with_capacity(linha.len());
    let mut letras = linha.chars();
    while let Some(letra) = letras.next() {
        if letra == '\u{1b}' {
            letras.by_ref().find(char::is_ascii_alphabetic);
        } else {
            limpa.push(letra);
        }
    }
    limpa
}

/// `2026/12/23 16:44:13 INFO  : mensagem` → `mensagem`, só com a data no lugar.
fn mensagem(linha: &str) -> Option<&str> {
    let (data, resto) = linha.split_at_checked(19)?;
    let e_data = data
        .bytes()
        .zip(b"0000/00/00 00:00:00")
        .all(|(letra, molde)| match molde {
            b'0' => letra.is_ascii_digit(),
            _ => letra == *molde,
        });
    resto.strip_prefix(" INFO  : ").filter(|_| e_data)
}

/// `- Path2    Queue delete              - /pasta/a.txt` → `/pasta/a.txt`.
fn exclusao_na_fila(mensagem: &str) -> Option<&str> {
    mensagem
        .strip_prefix("- Path1 ")
        .or_else(|| mensagem.strip_prefix("- Path2 "))?
        .trim_start()
        .strip_prefix("Queue delete ")?
        .trim_start()
        .strip_prefix("- ")
}

/// `/casa/sub/a.txt` → `casa/sub/a.txt`, `sub/a.txt`, `a.txt`. A linha de fila
/// traz o caminho inteiro; a da exclusão feita, só o relativo.
fn finais_do_caminho(caminho: &str) -> impl Iterator<Item = &str> {
    caminho
        .char_indices()
        .filter(|(_, letra)| matches!(letra, '/' | '\\' | ':'))
        .map(|(i, _)| &caminho[i + 1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lista(linhas: &[(&str, &str)]) -> Lista {
        let mut texto = String::from("# bisync listing v1 from 2026-12-23T19:44:13+0000\n");
        for (nome, tamanho) in linhas {
            texto.push_str(&format!(
                "-        {tamanho} - - 2026-12-23T19:44:13.061908535+0000 \"{nome}\"\n"
            ));
        }
        Lista::ler(texto.as_bytes()).unwrap()
    }

    fn duas(linhas: &[(&str, &str)]) -> [Lista; 2] {
        [lista(linhas), lista(linhas)]
    }

    fn log(mensagens: &[&str]) -> String {
        mensagens
            .iter()
            .map(|m| format!("2026/12/23 16:44:13 INFO  : {m}\n"))
            .collect()
    }

    const FILA_APAGA: &str = "- Path2    Queue delete              - ";

    #[test]
    fn lista_vai_e_volta_e_a_quebrada_e_recusada() {
        let l = lista(&[("sub/a.txt", "3"), ("fim ", "1")]);
        assert_eq!(Lista::ler(&l.bytes()), Some(l));
        let com = |fim: &str| Lista::ler(format!("# bisync listing v1 x\n{fim}").as_bytes());
        assert!(com("").unwrap().vazia());
        for ruim in ["- 1 - - x \"a", "- 1 - - x", "\"\"", "- 1 \"a\"\n- 2 \"a\""] {
            assert!(com(ruim).is_none(), "{ruim}");
        }
        assert!(Lista::ler(b"- 1 - - x \"a\"\n").is_none(), "sem cabecalho");
        assert!(Lista::ler(&[0; 9]).is_none());
    }

    #[test]
    fn em_comum_fica_com_a_linha_anterior_do_que_esta_em_todas() {
        let mut anteriores = duas(&[("fica", "1"), ("restaurado", "1"), ("um-lado", "1")]);
        anteriores[1].linhas.remove("\"um-lado\"");
        let mut atuais = duas(&[("fica", "9"), ("mentira", "1"), ("um-lado", "1")]);
        let esperado = duas(&[("fica", "1")]);
        assert_eq!(Lista::em_comum(anteriores.clone(), &atuais), esperado);
        atuais[1].linhas.clear();
        assert!(Lista::em_comum(anteriores, &atuais)[0].vazia());
    }

    fn conjunto(nomes: &[&str]) -> HashSet<String> {
        nomes.iter().map(|nome| nome.to_string()).collect()
    }

    #[test]
    fn tirar_acha_o_nome_como_a_lista_o_escreve() {
        for (na_lista, nome) in [
            ("sub/a.txt", "sub/a.txt"),
            (r#"asp\"as"#, "asp\"as"),
            (r"barra\\inv", r"barra\inv"),
            (r"nbsp\u00a0x", "nbsp\u{a0}x"),
            (r"a\nb\x07", "a\nb\u{7}"),
        ] {
            let mut l = duas(&[(na_lista, "1"), ("outro", "1")]);
            assert!(!Lista::tirar(&mut l, &|n| conjunto(&["a.txt", "asp"]).contains(n)));
            assert!(
                Lista::tirar(&mut l, &|n| conjunto(&[nome]).contains(n)),
                "{na_lista}"
            );
            assert!(!Lista::tirar(&mut l, &|n| conjunto(&[nome]).contains(n)));
            assert_eq!(l, duas(&[("outro", "1")]));
        }
    }

    #[test]
    fn nome_com_controle_tem_a_forma_do_rclone() {
        assert_eq!(nomes_na_lista("sub/a ç.txt"), conjunto(&["sub/a ç.txt"]));
        for (no_disco, na_lista) in [
            ("a\tb", "a␉b"),
            ("a\nb", "a␊b"),
            ("a\u{1}\u{1f}b", "a␁␟b"),
            ("a\u{7f}b", "a␡b"),
            ("a␊b", "a‛␊b"),
            ("a␡\tb", "a‛␡␉b"),
        ] {
            assert_eq!(nomes_na_lista(no_disco), conjunto(&[no_disco, na_lista]));
        }
    }

    #[test]
    fn tirar_vale_para_quem_esta_num_lado_so() {
        let mut l = [lista(&[("a", "1"), ("b", "1")]), lista(&[("b", "1")])];
        assert!(Lista::tirar(&mut l, &|n| conjunto(&["a"]).contains(n)));
        assert_eq!(l, duas(&[("b", "1")]));
    }

    #[test]
    fn apagado_so_com_a_fila_e_o_fim() {
        let texto = log(&[
            &format!("{FILA_APAGA}/casa/sub/foi"),
            &format!("{FILA_APAGA}/casa/faltou"),
            "- Path2    Queue copy to Path1       - conta:nuvem/novo",
            "sub/foi: Moved (server-side)",
            "sub/foi: Moved into backup dir",
            "faltou: Moved (server-side)",
            "editado: Moved into backup dir",
            "novo: Copied (new)",
        ]);
        assert_eq!(apagados_no_log(&texto), conjunto(&["sub/foi"]));
        // Sem a data no começo não é linha do rclone.
        let sem_data = format!("INFO  : {FILA_APAGA}/x\nINFO  : x: Moved into backup dir");
        assert!(apagados_no_log(&sem_data).is_empty());
    }
}

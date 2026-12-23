//! As listas e o log de uma rodada do bisync, linha a linha: o que uma rodada
//! parada provou que fez. Só texto; quem lê e grava é `listas.rs`.
//!
//! Conferido no rclone 1.75.2: `Copied` só sai com o arquivo inteiro no destino,
//! também numa transferência interrompida, e `Moved into backup dir`, só com ele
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

    /// Tira o arquivo da lista. `false` = não estava nela.
    pub fn tirar(&mut self, nome: &str) -> bool {
        let chave = self
            .linhas
            .keys()
            .find(|chave| sem_aspas(chave).as_deref() == Some(nome))
            .cloned();
        chave.is_some_and(|chave| self.linhas.remove(&chave).is_some())
    }

    fn tamanho(&self, nome: &str) -> Option<&str> {
        self.linhas.get(nome)?.split_whitespace().nth(1)
    }

    /// Um nome com quebra de linha poderia forjar uma linha inteira do log.
    fn tem_quebra_de_linha(&self) -> bool {
        self.linhas
            .keys()
            .any(|nome| nome.contains(r"\n") || nome.contains(r"\r"))
    }
}

/// O que o log da tarefa confirma, por nome relativo à pasta.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Provas {
    copiados: HashSet<String>,
    apagados: HashSet<String>,
}

/// Fins exatos da linha de uma cópia concluída.
const COPIADO: [&str; 5] = [
    ": Copied (new)",
    ": Copied (replaced existing)",
    ": Copied (server-side copy)",
    ": Multi-thread Copied (new)",
    ": Multi-thread Copied (replaced existing)",
];
/// O app sempre manda guardar o que é apagado: outra exclusão não é da rodada.
const APAGADO: &str = ": Moved into backup dir";

impl Provas {
    /// `transferidos`: quantas transferências o rclone contou para o grupo desta
    /// tarefa. O log é um só por processo e traz também as cópias da aba
    /// Arquivos, que podem ter o mesmo nome relativo: se as contas não fecham,
    /// nenhuma cópia é aceita.
    pub fn do_log(log: &str, transferidos: Option<u64>) -> Self {
        let mut linhas_de_copia = 0;
        let (mut copiados, mut repetidos) = (HashSet::new(), HashSet::new());
        let mut apagados = HashSet::new();
        let (mut a_copiar, mut a_apagar) = (HashSet::new(), HashSet::new());
        for crua in log.lines() {
            let linha = sem_cores(crua);
            let Some(mensagem) = mensagem(&linha) else {
                continue;
            };
            if let Some((copia, caminho)) = enfileirado(mensagem) {
                let fila = if copia { &mut a_copiar } else { &mut a_apagar };
                fila.extend(finais_do_caminho(caminho).map(str::to_string));
                continue;
            }
            linhas_de_copia += u64::from(mensagem.contains("Copied ("));
            if let Some(nome) = COPIADO.iter().find_map(|fim| mensagem.strip_suffix(fim)) {
                if !copiados.insert(nome.to_string()) {
                    repetidos.insert(nome.to_string());
                }
            } else if let Some(nome) = mensagem.strip_suffix(APAGADO) {
                apagados.insert(nome.to_string());
            }
        }
        if transferidos != Some(linhas_de_copia) {
            copiados.clear();
        }
        copiados.retain(|nome| a_copiar.contains(nome) && !repetidos.contains(nome));
        apagados.retain(|nome| a_apagar.contains(nome));
        // As duas coisas com o mesmo nome: não dá para saber qual ficou.
        let ambos: Vec<String> = copiados.intersection(&apagados).cloned().collect();
        for nome in ambos {
            copiados.remove(&nome);
            apagados.remove(&nome);
        }
        Self { copiados, apagados }
    }

    /// Leva as provas às listas de antes da rodada, sempre nos dois lados. Uma
    /// cópia só entra se também está em `novas`, as listas que o rclone gravou ao
    /// terminar (`None` = abortou sem gravá-las). Nome com caractere que a lista
    /// escreve de outro jeito não casa, e a linha antiga fica. `None` = nada muda.
    pub fn aplicar(&self, antes: &[Lista; 2], novas: Option<&[Lista; 2]>) -> Option<[Lista; 2]> {
        let suspeita = |listas: &[Lista; 2]| listas.iter().any(Lista::tem_quebra_de_linha);
        if suspeita(antes) || novas.is_some_and(suspeita) {
            return None;
        }
        let mut depois = antes.clone();
        for nome in self.apagados.iter().map(|nome| format!("\"{nome}\"")) {
            for lado in &mut depois {
                lado.linhas.remove(&nome);
            }
        }
        if let Some(novas) = novas {
            for nome in self.copiados.iter().map(|nome| format!("\"{nome}\"")) {
                let tamanhos = [novas[0].tamanho(&nome), novas[1].tamanho(&nome)];
                if tamanhos[0].is_none() || tamanhos[0] != tamanhos[1] {
                    continue;
                }
                for (lado, nova) in depois.iter_mut().zip(novas) {
                    lado.linhas.insert(nome.clone(), nova.linhas[&nome].clone());
                }
            }
        }
        (depois != *antes).then_some(depois)
    }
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

/// `- Path2    Queue copy to Path1       - /pasta/a.txt` → (é cópia, caminho).
fn enfileirado(mensagem: &str) -> Option<(bool, &str)> {
    let resto = mensagem
        .strip_prefix("- Path1 ")
        .or_else(|| mensagem.strip_prefix("- Path2 "))?
        .trim_start();
    let (copia, resto) = ["Queue copy to Path1 ", "Queue copy to Path2 "]
        .iter()
        .find_map(|acao| resto.strip_prefix(acao))
        .map(|resto| (true, resto))
        .or_else(|| Some((false, resto.strip_prefix("Queue delete ")?)))?;
    Some((copia, resto.trim_start().strip_prefix("- ")?))
}

/// `/casa/sub/a.txt` → `casa/sub/a.txt`, `sub/a.txt`, `a.txt`. A linha de fila
/// traz o caminho inteiro; a da cópia, só o relativo.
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

    const FILA: &str =
        "- \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35mQueue copy to\u{1b}[0m Path1       - ";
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

    #[test]
    fn tirar_acha_o_nome_como_a_lista_o_escreve() {
        for (na_lista, nome) in [
            ("sub/a.txt", "sub/a.txt"),
            (r#"asp\"as"#, "asp\"as"),
            (r"barra\\inv", r"barra\inv"),
            (r"nbsp\u00a0x", "nbsp\u{a0}x"),
            (r"a\nb\x07", "a\nb\u{7}"),
        ] {
            let mut l = lista(&[(na_lista, "1"), ("outro", "1")]);
            assert!(!l.tirar("a.txt"), "só o caminho inteiro");
            assert!(l.tirar(nome), "{na_lista}");
            assert!(!l.tirar(nome));
            assert_eq!(l, lista(&[("outro", "1")]));
        }
    }

    #[test]
    fn copia_precisa_do_log_e_das_duas_listas() {
        let texto = log(&[
            &format!("{FILA}/nuvem/novo"),
            &format!("{FILA}/nuvem/faltou"),
            &format!("{FILA}/nuvem/velho"),
            &format!("{FILA}/nuvem/um-lado"),
            &format!("{FILA}/nuvem/difere"),
            "novo: Copied (new)",
            "velho: Copied (replaced existing)",
            "um-lado: Copied (new)",
            "difere: Copied (new)",
        ]);
        let provas = Provas::do_log(&texto, Some(4));
        let antes = duas(&[("velho", "1"), ("quieto", "1")]);
        let mut novas = duas(&[
            ("novo", "3"),
            ("faltou", "3"),
            ("velho", "9"),
            ("um-lado", "3"),
            ("difere", "3"),
        ]);
        novas[1].linhas.remove("\"um-lado\"");
        novas[1] = {
            let mut l = novas[1].clone();
            l.linhas
                .insert("\"difere\"".into(), "- 4 - - x \"difere\"".into());
            l
        };
        let esperado = duas(&[("velho", "9"), ("quieto", "1"), ("novo", "3")]);
        let depois = provas.aplicar(&antes, Some(&novas)).unwrap();
        assert_eq!(depois[0].linhas, esperado[0].linhas);
        assert_eq!(depois[1].linhas, esperado[1].linhas);
        // Sem as listas novas, só o log: nada entra.
        assert_eq!(provas.aplicar(&antes, None), None);
    }

    #[test]
    fn copia_alheia_no_log_invalida_as_copias() {
        let texto = log(&[
            &format!("{FILA}/nuvem/foto.jpg"),
            "foto.jpg: Copied (new)", // de um envio para outra pasta
        ]);
        let antes = duas(&[("x", "1")]);
        let novas = duas(&[("x", "1"), ("foto.jpg", "3")]);
        for contadas in [Some(0), Some(2), None] {
            let provas = Provas::do_log(&texto, contadas);
            assert_eq!(provas.aplicar(&antes, Some(&novas)), None, "{contadas:?}");
        }
        // O mesmo nome duas vezes: um deles não é da rodada.
        let texto = texto + &log(&["foto.jpg: Copied (new)"]);
        assert_eq!(Provas::do_log(&texto, Some(2)).copiados.len(), 0);
    }

    #[test]
    fn apagado_sai_dos_dois_lados_so_com_a_fila_e_o_fim() {
        let texto = log(&[
            &format!("{FILA_APAGA}/casa/sub/foi"),
            &format!("{FILA_APAGA}/casa/faltou"),
            "sub/foi: Moved (server-side)",
            "sub/foi: Moved into backup dir",
            "faltou: Moved (server-side)",
            "editado: Moved into backup dir",
        ]);
        let antes = duas(&[("sub/foi", "1"), ("faltou", "1"), ("editado", "1")]);
        let depois = Provas::do_log(&texto, None).aplicar(&antes, None).unwrap();
        assert_eq!(depois, duas(&[("faltou", "1"), ("editado", "1")]));
    }

    #[test]
    fn nomes_que_imitam_o_log_ou_tem_escape_nao_provam() {
        // O arquivo se chama "a: Copied (new)", e só foi enfileirado.
        let texto = log(&[
            &format!("{FILA}/nuvem/a: Copied (new)"),
            &format!("{FILA}/nuvem/a"),
            "- Path2    File is new               - b: Copied (new)",
        ]);
        assert_eq!(Provas::do_log(&texto, Some(1)).copiados.len(), 0);
        // Copiado de verdade, com o nome inteiro.
        let texto = log(&[
            &format!("{FILA}/nuvem/a: Copied (new)"),
            "a: Copied (new): Copied (new)",
        ]);
        let provas = Provas::do_log(&texto, Some(1));
        assert!(provas.copiados.contains("a: Copied (new)"));

        // Aspas: na lista e na fila vêm escapadas, no log não.
        let texto = log(&[
            "- Path2    Queue copy to Path1       - \"/nuvem/asp\\\"as\"",
            "asp\"as: Copied (new)",
        ]);
        let novas = duas(&[("asp\\\"as", "1"), ("x", "1")]);
        let provas = Provas::do_log(&texto, Some(1));
        assert_eq!(provas.aplicar(&duas(&[("x", "1")]), Some(&novas)), None);

        // Quebra de linha num nome: o log inteiro deixa de valer.
        let texto = log(&[&format!("{FILA}/nuvem/a"), "a: Copied (new)"]);
        let provas = Provas::do_log(&texto, Some(1));
        let novas = duas(&[("a", "1"), ("b\\nc", "1")]);
        assert_eq!(provas.aplicar(&duas(&[("x", "1")]), Some(&novas)), None);
        // Sem a data no começo não é linha do rclone.
        assert_eq!(
            Provas::do_log("a: Copied (new)", Some(1)),
            Provas::default()
        );
    }
}

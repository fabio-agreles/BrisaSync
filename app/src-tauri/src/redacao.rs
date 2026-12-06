//! Tira de um texto o que não pode ir para um relatório colado em público:
//! segredos (tokens, senhas, `Bearer`, senha de proxy) e a pasta pessoal.

const CHAVES: [&str; 13] = [
    "access_token",
    "refresh_token",
    "id_token",
    "token",
    "client_secret",
    "secret",
    "password",
    "pass",
    "api_key",
    "key",
    // credenciais na query de URLs pré-assinadas (OneDrive, S3)
    "tempauth",
    "signature",
    "sig",
];

fn letra_de_palavra(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Remove segredos e troca a pasta pessoal (`home`) por `~`.
pub(crate) fn redigir(texto: &str, home: Option<&str>) -> String {
    let sem_senha_em_url = redige_senha_de_url(texto);
    let sem_segredos = redige_chaves(&sem_senha_em_url);
    troca_home(&sem_segredos, home)
}

/// `scheme://user:senha@host` vira `scheme://user:***@host`.
fn redige_senha_de_url(texto: &str) -> String {
    let mut saida = String::new();
    let mut resto = texto;
    while let Some(pos) = resto.find("://") {
        let inicio = pos + 3;
        saida.push_str(&resto[..inicio]);
        resto = &resto[inicio..];
        let fim = resto
            .find(|c: char| c == '/' || c.is_whitespace())
            .unwrap_or(resto.len());
        let autoridade = &resto[..fim];
        match (autoridade.rfind('@'), autoridade.find(':')) {
            (Some(arroba), Some(dois_pontos)) if dois_pontos < arroba => {
                saida.push_str(&autoridade[..=dois_pontos]);
                saida.push_str("***");
                saida.push_str(&autoridade[arroba..]);
            }
            _ => saida.push_str(autoridade),
        }
        resto = &resto[fim..];
    }
    saida.push_str(resto);
    saida
}

/// Troca o valor que vem depois de `chave:`/`chave=` e de `Bearer ` por `***`.
fn redige_chaves(texto: &str) -> String {
    let minusculo = texto.to_ascii_lowercase(); // mesmos índices de byte que `texto`
    let mut saida = String::new();
    let mut i = 0;
    let mut anterior: Option<char> = None;
    while i < texto.len() {
        let c = texto[i..].chars().next().unwrap_or(' ');
        if !anterior.is_some_and(letra_de_palavra) {
            if let Some((ini_valor, fim_valor)) = valor_apos_chave(&minusculo, texto, i) {
                saida.push_str(&texto[i..ini_valor]);
                saida.push_str("***");
                anterior = Some('*');
                i = fim_valor;
                continue;
            }
        }
        saida.push(c);
        anterior = Some(c);
        i += c.len_utf8();
    }
    saida
}

/// Se em `i` começa uma chave com valor, devolve (onde o valor começa, onde termina).
fn valor_apos_chave(minusculo: &str, texto: &str, i: usize) -> Option<(usize, usize)> {
    let resto = &minusculo[i..];
    let bytes = texto.as_bytes();
    let mut j;
    if resto.starts_with("bearer ") {
        j = i + 7;
    } else {
        let chave = CHAVES.iter().find(|k| resto.starts_with(**k))?;
        j = i + chave.len();
        if bytes.get(j) == Some(&b'"') {
            j += 1;
        }
        while bytes.get(j) == Some(&b' ') {
            j += 1;
        }
        if !matches!(bytes.get(j), Some(b':' | b'=')) {
            return None;
        }
        j += 1;
    }
    while bytes.get(j) == Some(&b' ') {
        j += 1;
    }
    if bytes.get(j) == Some(&b'"') {
        j += 1;
    }
    let fim = texto[j..]
        .find(|c: char| matches!(c, '"' | '&' | ',' | '}') || c.is_whitespace())
        .map_or(texto.len(), |p| j + p);
    (fim > j).then_some((j, fim))
}

/// `home` só vale com mais de um caractere (`/` trocaria todo caminho) e como
/// pasta inteira: `/home/ana` não casa com `/home/anabela`.
fn troca_home(texto: &str, home: Option<&str>) -> String {
    let Some(home) = home.filter(|h| h.chars().count() > 1) else {
        return texto.to_string();
    };
    let mut saida = String::new();
    let mut resto = texto;
    let mut anterior: Option<char> = None;
    while let Some(pos) = resto.find(home) {
        let antes = resto[..pos].chars().next_back().or(anterior);
        let depois = resto[pos + home.len()..].chars().next();
        let inicio_ok = !antes.is_some_and(|c| letra_de_palavra(c) || c == '/');
        let fim_ok = matches!(depois, None | Some('/' | '\\'));
        saida.push_str(&resto[..pos]);
        saida.push_str(if inicio_ok && fim_ok { "~" } else { home });
        anterior = home.chars().next_back();
        resto = &resto[pos + home.len()..];
    }
    saida.push_str(resto);
    saida
}

#[cfg(test)]
mod tests {
    use super::redigir;

    #[test]
    fn redige_formatos_de_segredo() {
        for (entrada, proibido) in [
            (r#"{"access_token":"abc123","x":1}"#, "abc123"),
            ("refresh_token=abc123&a=b", "abc123"),
            ("client_secret: abc123", "abc123"),
            ("Authorization: Bearer abc123", "abc123"),
            ("proxyconnect tcp: http://ana:abc123@proxy:8080", "abc123"),
            ("password=abc123", "abc123"),
            (
                "Get \"https://x/d.aspx?UniqueId=1&tempauth=abc123\": timeout",
                "abc123",
            ),
            ("https://b.s3/x?X-Amz-Signature=abc123&a=b", "abc123"),
            ("https://x/y?sig=abc123", "abc123"),
        ] {
            let saida = redigir(entrada, None);
            assert!(!saida.contains(proibido), "{entrada} -> {saida}");
            assert!(saida.contains("***"));
        }
        assert_eq!(
            redigir("rclone: couldn't connect", None),
            "rclone: couldn't connect"
        );
        assert_eq!(redigir("passou: sim", None), "passou: sim");
    }

    #[test]
    fn troca_home_por_til_so_com_home_real() {
        assert_eq!(
            redigir("/home/ana/Docs/a.txt", Some("/home/ana")),
            "~/Docs/a.txt"
        );
        assert_eq!(
            redigir("/home/anabela/x", Some("/home/ana")),
            "/home/anabela/x"
        );
        assert_eq!(redigir("/etc/x", Some("/")), "/etc/x");
        assert_eq!(redigir("/etc/x", Some("")), "/etc/x");
    }
}

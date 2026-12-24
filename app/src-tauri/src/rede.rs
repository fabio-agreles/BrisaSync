//! Clientes HTTP do app (tudo menos o daemon local do rclone) com o mesmo proxy
//! que o rclone usa.
//!
//! O rclone recebe o proxy de Ajustes por variável de ambiente e, sem ele,
//! herda o `HTTP_PROXY`/`HTTPS_PROXY` do sistema. Os pedidos que o próprio app
//! faz — mudanças na nuvem a cada 30 s, renovação de token, login, busca e
//! download de atualização — precisam seguir a mesma regra; senão, atrás de um
//! proxy, a sincronização anda e todo o resto falha em silêncio.

use std::sync::RwLock;

static PROXY: RwLock<String> = RwLock::new(String::new());

/// Guarda o proxy de Ajustes (vazio = o do ambiente). Chamado junto com
/// `Rclone::set_proxy`, para os dois nunca divergirem.
pub fn definir_proxy(proxy: &str) {
    if let Ok(mut atual) = PROXY.write() {
        *atual = proxy.trim().to_string();
    }
}

/// Construtor de cliente HTTP com o proxy em vigor.
pub fn construtor() -> reqwest::ClientBuilder {
    let proxy = PROXY.read().map(|atual| atual.clone()).unwrap_or_default();
    com_proxy(reqwest::Client::builder(), &proxy)
}

/// Cliente HTTP pronto, com o proxy em vigor.
pub fn cliente() -> reqwest::Client {
    construtor().build().unwrap_or_else(|erro| {
        eprintln!("rede: cliente HTTP com proxy falhou ({erro}); seguindo sem ele");
        reqwest::Client::new()
    })
}

fn com_proxy(construtor: reqwest::ClientBuilder, proxy: &str) -> reqwest::ClientBuilder {
    // Vazio: o reqwest lê HTTP_PROXY/HTTPS_PROXY/NO_PROXY do ambiente, como o rclone.
    let Some(endereco) = endereco_do_proxy(proxy) else {
        return construtor;
    };
    match reqwest::Proxy::all(&endereco) {
        Ok(proxy) => construtor.proxy(proxy),
        Err(erro) => {
            eprintln!("rede: proxy inválido em Ajustes ({erro}); usando o do sistema");
            construtor
        }
    }
}

/// Confere o proxy digitado em Ajustes antes de salvar. Vazio vale (= o do
/// sistema). Só `http`/`https`: os pedidos do próprio app não falam SOCKS.
pub fn validar_proxy(proxy: &str) -> Result<(), String> {
    let Some(endereco) = endereco_do_proxy(proxy) else {
        return Ok(());
    };
    let url = reqwest::Url::parse(&endereco).map_err(|erro| {
        crate::idioma::escolhe(
            format!("endereço de proxy inválido ({erro})"),
            format!("invalid proxy address ({erro})"),
        )
    })?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(crate::idioma::escolhe(
            format!(
                "proxy {}:// não é suportado; use http:// ou https://",
                url.scheme()
            ),
            format!(
                "{}:// proxies are not supported; use http:// or https://",
                url.scheme()
            ),
        ));
    }
    if url.host_str().unwrap_or_default().is_empty() {
        return Err(crate::idioma::texto(
            "o endereço do proxy precisa de um servidor",
            "the proxy address needs a host",
        )
        .to_string());
    }
    Ok(())
}

/// O proxy como pode aparecer num relatório ou na tela: sem a senha. `None` = não
/// dá para ter certeza do que é senha, e nada dele deve aparecer.
pub fn proxy_sem_senha(proxy: &str) -> Option<String> {
    let Some(endereco) = endereco_do_proxy(proxy) else {
        return Some(String::new());
    };
    let (mut url, com_usuario) = proxy_sem_duvida(&endereco)?;
    if !com_usuario {
        return Some(proxy.trim().to_string());
    }
    // Sozinho, o usuário pode ser uma chave de acesso.
    if url.password().is_some() {
        url.set_password(Some("***")).ok()?;
    } else {
        url.set_username("***").ok()?;
    }
    Some(url.to_string())
}

/// Só o esquema, o servidor e a porta do proxy, para sair deste computador (ver
/// `commands::portabilidade`). Vazio continua vazio (= o do sistema). `None` =
/// não deu para ter certeza do que é usuário e senha: melhor sem proxy.
pub fn proxy_sem_credenciais(proxy: &str) -> Option<String> {
    let Some(endereco) = endereco_do_proxy(proxy) else {
        return Some(String::new());
    };
    validar_proxy(proxy).ok()?;
    let (url, _) = proxy_sem_duvida(&endereco)?;
    let porta = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    Some(format!("{}://{}{porta}", url.scheme(), url.host_str()?))
}

/// O endereço lido e se ele tem usuário ou senha; `None` se algo sobra fora do
/// lugar. Uma senha com `/`, `?` ou `#` empurra o resto do endereço para o caminho
/// (`http://ana:80/x@host` tem servidor `ana`).
fn proxy_sem_duvida(endereco: &str) -> Option<(reqwest::Url, bool)> {
    let url = reqwest::Url::parse(endereco).ok()?;
    let com_usuario = !url.username().is_empty() || url.password().is_some();
    let sobra =
        !matches!(url.path(), "" | "/") || url.query().is_some() || url.fragment().is_some();
    (!sobra && endereco.contains('@') == com_usuario).then_some((url, com_usuario))
}

/// `host:porta` sem esquema vale como `http://host:porta`, que é como o rclone
/// (Go) lê a mesma variável.
fn endereco_do_proxy(proxy: &str) -> Option<String> {
    let proxy = proxy.trim();
    if proxy.is_empty() {
        None
    } else if proxy.contains("://") {
        Some(proxy.to_string())
    } else {
        Some(format!("http://{proxy}"))
    }
}

#[cfg(test)]
mod tests {
    use super::endereco_do_proxy;

    #[test]
    fn proxy_vazio_fica_com_o_do_sistema() {
        assert_eq!(endereco_do_proxy(""), None);
        assert_eq!(endereco_do_proxy("   "), None);
    }

    #[test]
    fn proxy_sem_esquema_vira_http() {
        assert_eq!(
            endereco_do_proxy("proxy.empresa:3128").as_deref(),
            Some("http://proxy.empresa:3128")
        );
        assert_eq!(
            endereco_do_proxy(" https://p.exemplo:8443 ").as_deref(),
            Some("https://p.exemplo:8443")
        );
    }

    #[test]
    fn valida_o_proxy_de_ajustes() {
        use super::validar_proxy;
        assert!(validar_proxy("").is_ok());
        assert!(validar_proxy("proxy.empresa:3128").is_ok());
        assert!(validar_proxy("https://usuario:senha@p.exemplo:8443").is_ok());
        assert!(validar_proxy("socks5://127.0.0.1:1080").is_err());
        assert!(validar_proxy("http://").is_err());
        assert!(validar_proxy("http://exemplo:porta").is_err());
    }

    #[test]
    fn relatorio_nao_mostra_a_senha_do_proxy() {
        let proxy_sem_senha =
            |proxy: &str| super::proxy_sem_senha(proxy).unwrap_or("(inválido)".into());
        assert_eq!(
            proxy_sem_senha("http://ana:segredo@proxy.empresa:3128"),
            "http://ana:***@proxy.empresa:3128/"
        );
        assert!(!proxy_sem_senha("ana:segredo@proxy:3128").contains("segredo"));
        assert_eq!(proxy_sem_senha("proxy.empresa:3128"), "proxy.empresa:3128");
        assert_eq!(proxy_sem_senha(""), "");
        assert_eq!(
            proxy_sem_senha("socks5://127.0.0.1:1080"),
            "socks5://127.0.0.1:1080"
        );
        // Só o usuário pode ser, na verdade, a senha ou uma chave de acesso.
        assert_eq!(
            proxy_sem_senha("http://SEGREDO@proxy:1"),
            "http://***@proxy:1/"
        );
        for proxy in [
            "http://ana:80/SEGREDO@proxy:3128",
            "http://ana:80?SEGREDO@proxy:3128",
            "http://ana:80#SEGREDO@proxy:3128",
            "http://ana\\SEGREDO@proxy:3128",
            "http://ana:SEGREDO/x@proxy:3128",
            "http://proxy:3128/?senha=SEGREDO",
            "http://ana:x@SEGREDO@proxy:3128",
            "socks5://ana:SEGREDO@proxy:1080",
            "socks5://ana:80/SEGREDO@proxy:1080",
            "ana:SEGREDO",
        ] {
            let visto = proxy_sem_senha(proxy);
            assert!(!visto.contains("SEGREDO"), "{proxy} -> {visto}");
        }
    }

    #[test]
    fn proxy_valido_monta_o_cliente() {
        let construtor = super::com_proxy(reqwest::Client::builder(), "proxy.empresa:3128");
        assert!(construtor.build().is_ok());
    }
}

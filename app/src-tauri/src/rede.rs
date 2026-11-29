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
    fn proxy_valido_monta_o_cliente() {
        let construtor = super::com_proxy(reqwest::Client::builder(), "proxy.empresa:3128");
        assert!(construtor.build().is_ok());
    }
}

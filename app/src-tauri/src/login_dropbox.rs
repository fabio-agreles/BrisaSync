//! Autorização do Dropbox feita pelo próprio BrisaSync.
//!
//! Quando `BRISASYNC_DROPBOX_CLIENT_ID` e `BRISASYNC_DROPBOX_CLIENT_SECRET`
//! estão definidos (no ambiente ou embutidos no build), o app abre o navegador,
//! escuta o retorno em `http://localhost:53682/`, mostra a página do BrisaSync
//! e entrega o token pronto ao rclone por `config/create` (`nonInteractive`).
//!
//! Sem essas credenciais, o `connect_account` cai no fluxo padrão do rclone.

use crate::error::AppResult;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::net::TcpListener;

use crate::login_comum::PRAZO_DO_NAVEGADOR;
use crate::login_comum::{
    agora_em_segundos, campo, campos_da_consulta, cancelada, classificar_retorno, codificar,
    consulta_do_pedido, desafio_pkce, falha, ler_pedido, limpar_cancelamento, motivo,
    pagina_de_erro, pagina_de_sucesso, responder, rfc3339, sorteio, Retorno,
};

const PORTA: u16 = 53682;
const RETORNO: &str = "http://localhost:53682/";

const URL_AUTORIZACAO: &str = "https://www.dropbox.com/oauth2/authorize";
const URL_TOKEN: &str = "https://api.dropboxapi.com/oauth2/token";

/// Troca o `refresh_token` do Dropbox por um `access_token` novo.
pub async fn renovar_token(
    token: &Value,
    client_id: Option<&str>,
    client_secret: Option<&str>,
) -> Option<String> {
    let refresh = token.get("refresh_token").and_then(Value::as_str)?;
    let (build_id, build_secret) = credenciais_do_build().unwrap_or_default();
    let id = client_id.filter(|s| !s.is_empty()).unwrap_or(&build_id);
    if id.is_empty() {
        return None;
    }
    let secret = client_secret
        .filter(|s| !s.is_empty())
        .unwrap_or(&build_secret);
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh),
        ("client_id", id),
    ];
    if !secret.is_empty() {
        form.push(("client_secret", secret));
    }
    let resposta = crate::rede::cliente()
        .post(URL_TOKEN)
        .form(&form)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .ok()?;
    let corpo: Value = resposta.json().await.ok()?;
    corpo
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Aceita o par do Dropbox só inteiro e sem espaços no meio (colagem com quebra
/// de linha ou com o rótulo junto) — par pela metade daria erro confuso no navegador.
pub fn par_valido(id: &str, secret: &str) -> Option<(String, String)> {
    let id = id.trim();
    let secret = secret.trim();
    let sem_espaco = |valor: &str| !valor.is_empty() && !valor.chars().any(char::is_whitespace);
    if sem_espaco(id) && sem_espaco(secret) {
        Some((id.to_string(), secret.to_string()))
    } else {
        None
    }
}

/// App do Dropbox que vale agora: o do usuário (Ajustes → Avançado) ganha do
/// embutido no build; sem nenhum dos dois, o rclone faz o login com o app dele.
pub fn efetivas(do_usuario: (&str, &str)) -> crate::oauth::Credenciais {
    resolver(do_usuario, credenciais_do_build())
}

/// Mesma regra, com o par do build já resolvido (testável).
fn resolver(
    do_usuario: (&str, &str),
    do_build: Option<(String, String)>,
) -> crate::oauth::Credenciais {
    use crate::oauth::{Credenciais, Fonte};
    let (par, fonte) = match par_valido(do_usuario.0, do_usuario.1) {
        Some(par) => (Some(par), Fonte::Usuario),
        None => match do_build {
            Some(par) => (Some(par), Fonte::BrisaSync),
            None => (None, Fonte::Rclone),
        },
    };
    let (client_id, client_secret) = match par {
        Some((id, secret)) => (Some(id), Some(secret)),
        None => (None, None),
    };
    Credenciais {
        client_id,
        client_secret,
        fonte,
    }
}

/// Credenciais do app Dropbox embutidas no build ou definidas no ambiente.
pub fn credenciais_do_build() -> Option<(String, String)> {
    let env_id = std::env::var("BRISASYNC_DROPBOX_CLIENT_ID").unwrap_or_default();
    let env_secret = std::env::var("BRISASYNC_DROPBOX_CLIENT_SECRET").unwrap_or_default();
    if !env_id.trim().is_empty() && !env_secret.trim().is_empty() {
        return Some((env_id.trim().to_string(), env_secret.trim().to_string()));
    }
    match (
        option_env!("BRISASYNC_DROPBOX_CLIENT_ID"),
        option_env!("BRISASYNC_DROPBOX_CLIENT_SECRET"),
    ) {
        (Some(id), Some(secret)) if !id.trim().is_empty() && !secret.trim().is_empty() => {
            Some((id.trim().to_string(), secret.trim().to_string()))
        }
        _ => None,
    }
}

/// Autoriza uma conta Dropbox e devolve o token no formato que o `rclone.conf` guarda.
pub async fn autorizar(client_id: &str, client_secret: &str) -> AppResult<Value> {
    limpar_cancelamento();
    let estado = sorteio(16)?;
    let verificador = sorteio(32)?;
    let desafio = desafio_pkce(&verificador);
    let ouvintes = abrir_porta().await?;
    let endereco = endereco_de_autorizacao(client_id, &estado, &desafio);

    crate::commands::abrir_endereco(&endereco).map_err(|erro| {
        falha(
            &format!("não foi possível abrir o navegador para autorizar a conta: {erro}"),
            &format!("could not open the browser to authorize the account: {erro}"),
        )
    })?;

    let codigo = esperar_codigo(ouvintes, &estado).await?;
    trocar_codigo_por_token(&codigo, client_id, client_secret, &verificador).await
}

/// Monta o endereço de consentimento do Dropbox (`token_access_type=offline` garante `refresh_token`,
/// e PKCE `S256` protege o código de autorização no retorno local).
pub fn endereco_de_autorizacao(client_id: &str, estado: &str, desafio: &str) -> String {
    format!(
        "{URL_AUTORIZACAO}?client_id={}&response_type=code&redirect_uri={}&token_access_type=offline&state={}&code_challenge={}&code_challenge_method=S256",
        codificar(client_id),
        codificar(RETORNO),
        codificar(estado),
        codificar(desafio),
    )
}

async fn abrir_porta() -> AppResult<Vec<TcpListener>> {
    let mut ouvintes = Vec::new();
    let v4 = TcpListener::bind(("127.0.0.1", PORTA)).await;
    match v4 {
        Ok(ouvinte) => ouvintes.push(ouvinte),
        Err(erro) => {
            let v6 = TcpListener::bind(("::1", PORTA)).await;
            return match v6 {
                Ok(ouvinte) => Ok(vec![ouvinte]),
                Err(_) => Err(falha(
                    &format!(
                        "a porta {PORTA} está ocupada — feche o outro aplicativo que a usa e tente de novo ({erro})."
                    ),
                    &format!(
                        "port {PORTA} is in use — close the other application using it and try again ({erro})."
                    ),
                )),
            };
        }
    }
    if let Ok(v6) = TcpListener::bind(("::1", PORTA)).await {
        ouvintes.push(v6);
    }
    Ok(ouvintes)
}

async fn esperar_codigo(ouvintes: Vec<TcpListener>, estado: &str) -> AppResult<String> {
    let espera = async {
        loop {
            let (mut fluxo, _) = receber(&ouvintes).await?;

            let pedido = ler_pedido(&mut fluxo).await;
            let Some(consulta) = pedido
                .as_deref()
                .and_then(consulta_do_pedido)
                .map(|consulta| consulta.to_string())
            else {
                responder(
                    &mut fluxo,
                    404,
                    &pagina_de_erro("Nada aqui.", "Nothing here."),
                )
                .await;
                continue;
            };

            let campos = campos_da_consulta(&consulta);

            // O `state` vem antes de tudo: pedido que não é desta tentativa (outra
            // aba, um script local, o `error=` forjado) não derruba a autorização.
            let codigo = match classificar_retorno(&campos, estado) {
                Retorno::Ignorar => {
                    responder(
                        &mut fluxo,
                        400,
                        &pagina_de_erro("Tentativa antiga", "Outdated attempt"),
                    )
                    .await;
                    continue;
                }
                Retorno::Codigo(codigo) => codigo,
                Retorno::Recusa(erro) if erro == "missing_code" => {
                    responder(
                        &mut fluxo,
                        400,
                        &pagina_de_erro("Faltou o código", "The code is missing"),
                    )
                    .await;
                    return Err(falha(
                        "o Dropbox respondeu sem o código de autorização — tente de novo.",
                        "Dropbox answered without the authorization code — try again.",
                    ));
                }
                Retorno::Recusa(erro) => {
                    let descricao = campo(&campos, "error_description").unwrap_or_default();
                    let recusou = erro == "access_denied";
                    responder(
                        &mut fluxo,
                        200,
                        &pagina_de_erro(
                            if recusou {
                                "Autorização cancelada"
                            } else {
                                "O Dropbox recusou a autorização"
                            },
                            if recusou {
                                "Authorization cancelled"
                            } else {
                                "Dropbox refused the authorization"
                            },
                        ),
                    )
                    .await;
                    return Err(if recusou {
                        falha(
                            "a autorização foi cancelada no navegador — nada foi alterado.",
                            "the authorization was cancelled in the browser — nothing was changed.",
                        )
                    } else {
                        falha(
                            &format!("o Dropbox recusou a autorização ({erro} {descricao})."),
                            &format!("Dropbox refused the authorization ({erro} {descricao})."),
                        )
                    });
                }
            };

            responder(&mut fluxo, 200, &pagina_de_sucesso()).await;
            return Ok(codigo);
        }
    };

    let mut espera = Box::pin(espera);
    let prazo = tokio::time::sleep(PRAZO_DO_NAVEGADOR);
    tokio::pin!(prazo);
    loop {
        tokio::select! {
            resultado = &mut espera => return resultado,
            _ = &mut prazo => {
                return Err(falha(
                    "a autorização não terminou a tempo. Comece de novo e conclua no navegador.",
                    "the authorization did not finish in time. Start again and complete it in the browser.",
                ))
            }
            _ = tokio::time::sleep(Duration::from_millis(300)) => {
                if cancelada() {
                    return Err(falha(
                        "a autorização foi cancelada — nada foi alterado.",
                        "the authorization was cancelled — nothing was changed.",
                    ));
                }
            }
        }
    }
}

async fn receber(
    ouvintes: &[TcpListener],
) -> AppResult<(tokio::net::TcpStream, std::net::SocketAddr)> {
    match ouvintes.len() {
        0 => Err(falha(
            "não há porta aberta para receber a autorização.",
            "there is no open port to receive the authorization.",
        )),
        1 => ouvintes[0].accept().await.map_err(|erro| {
            falha(
                &format!("falha ao esperar o retorno da autorização: {erro}"),
                &format!("failed while waiting for the authorization return: {erro}"),
            )
        }),
        _ => tokio::select! {
            aceito = ouvintes[0].accept() => aceito.map_err(|erro| {
                falha(
                    &format!("falha ao esperar o retorno da autorização: {erro}"),
                    &format!("failed while waiting for the authorization return: {erro}"),
                )
            }),
            aceito = ouvintes[1].accept() => aceito.map_err(|erro| {
                falha(
                    &format!("falha ao esperar o retorno da autorização: {erro}"),
                    &format!("failed while waiting for the authorization return: {erro}"),
                )
            }),
        },
    }
}

async fn trocar_codigo_por_token(
    codigo: &str,
    client_id: &str,
    client_secret: &str,
    verificador: &str,
) -> AppResult<Value> {
    trocar_codigo_em(URL_TOKEN, codigo, client_id, client_secret, verificador).await
}

async fn trocar_codigo_em(
    url_token: &str,
    codigo: &str,
    client_id: &str,
    client_secret: &str,
    verificador: &str,
) -> AppResult<Value> {
    let resposta = crate::rede::cliente()
        .post(url_token)
        .form(&[
            ("code", codigo),
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("redirect_uri", RETORNO),
            ("code_verifier", verificador),
        ])
        .timeout(Duration::from_secs(45))
        .send()
        .await
        .map_err(|erro| {
            falha(
                &format!(
                    "não foi possível falar com o Dropbox para concluir a autorização: {}",
                    motivo(&erro)
                ),
                &format!(
                    "could not reach Dropbox to finish the authorization: {}",
                    motivo(&erro)
                ),
            )
        })?;

    let situacao = resposta.status();
    let corpo: Value = resposta.json().await.map_err(|erro| {
        falha(
            &format!("o Dropbox respondeu algo inesperado: {}", motivo(&erro)),
            &format!("Dropbox answered something unexpected: {}", motivo(&erro)),
        )
    })?;

    if !situacao.is_success() {
        let erro = corpo
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("erro desconhecido");
        let descricao = corpo
            .get("error_description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        return Err(falha(
            &format!("o Dropbox recusou a autorização: {erro} ({descricao})"),
            &format!("Dropbox refused the authorization: {erro} ({descricao})"),
        ));
    }

    let acesso = corpo
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            falha(
                "o Dropbox respondeu sem o token de acesso — tente de novo.",
                "Dropbox answered without the access token — try again.",
            )
        })?;
    let refresh = corpo
        .get("refresh_token")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let segundos = corpo
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(14400);

    let mut token = json!({
        "access_token": acesso,
        "token_type": corpo
            .get("token_type")
            .and_then(Value::as_str)
            .unwrap_or("bearer"),
        "expiry": rfc3339(agora_em_segundos() + segundos),
    });
    if !refresh.is_empty() {
        token["refresh_token"] = Value::String(refresh.to_string());
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::Mutex;

    #[test]
    fn app_do_usuario_ganha_do_embutido_no_build() {
        let build = Some(("chave_build".to_string(), "segredo_build".to_string()));
        let usuario = super::resolver(("minha_chave", "meu_segredo"), build.clone());
        assert_eq!(usuario.client_id.as_deref(), Some("minha_chave"));
        assert_eq!(usuario.client_secret.as_deref(), Some("meu_segredo"));
        assert_eq!(usuario.fonte, crate::oauth::Fonte::Usuario);

        let vazio = super::resolver(("", ""), build);
        assert_eq!(vazio.client_id.as_deref(), Some("chave_build"));
        assert_eq!(vazio.fonte, crate::oauth::Fonte::BrisaSync);

        let nada = super::resolver(("", ""), None);
        assert_eq!(nada.client_id, None);
        assert_eq!(nada.fonte, crate::oauth::Fonte::Rclone);
    }

    #[test]
    fn par_do_dropbox_pela_metade_ou_com_espaco_nao_vale() {
        assert!(super::par_valido("chave", "").is_none());
        assert!(super::par_valido("", "segredo").is_none());
        assert!(super::par_valido("cha ve", "segredo").is_none());
        assert_eq!(
            super::par_valido("  chave \n", " segredo "),
            Some(("chave".to_string(), "segredo".to_string()))
        );
    }

    static TRAVA: Mutex<()> = Mutex::const_new(());

    async fn dropbox_de_mentira(codigo_http: u16, corpo: &'static str) -> String {
        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut fluxo, _) = ouvinte.accept().await.unwrap();
            let mut pedido = Vec::new();
            let mut pedaco = [0u8; 1024];
            let mut tamanho_corpo = None;
            let mut fim_cabecalho = None;
            loop {
                let lido = fluxo.read(&mut pedaco).await.unwrap();
                if lido == 0 {
                    break;
                }
                pedido.extend_from_slice(&pedaco[..lido]);
                if fim_cabecalho.is_none() {
                    if let Some(pos) = pedido.windows(4).position(|j| j == b"\r\n\r\n") {
                        fim_cabecalho = Some(pos + 4);
                        let cab = String::from_utf8_lossy(&pedido[..pos]);
                        for linha in cab.lines() {
                            if let Some((k, v)) = linha.split_once(':') {
                                if k.eq_ignore_ascii_case("content-length") {
                                    tamanho_corpo = v.trim().parse::<usize>().ok();
                                }
                            }
                        }
                    }
                }
                if let Some(inicio) = fim_cabecalho {
                    let esperado = tamanho_corpo.unwrap_or(0);
                    if pedido.len() >= inicio + esperado {
                        break;
                    }
                }
            }
            let pedido = String::from_utf8_lossy(&pedido).to_string();
            assert!(pedido.starts_with("POST /oauth2/token "), "{pedido}");
            assert!(pedido.contains("grant_type=authorization_code"), "{pedido}");
            assert!(pedido.contains("client_id=app_teste"), "{pedido}");
            assert!(pedido.contains("client_secret=segredo_teste"), "{pedido}");
            assert!(
                pedido.contains("redirect_uri=http%3A%2F%2Flocalhost%3A53682%2F"),
                "{pedido}"
            );
            assert!(
                pedido.contains("code_verifier=verificador_teste"),
                "{pedido}"
            );
            let resposta = format!(
                "HTTP/1.1 {codigo_http} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
                corpo.len()
            );
            fluxo.write_all(resposta.as_bytes()).await.unwrap();
            fluxo.flush().await.unwrap();
        });
        format!("http://127.0.0.1:{porta}/oauth2/token")
    }

    #[test]
    fn pkce_s256_bate_com_vetor_rfc7636() {
        // Vetor oficial do Apêndice B da RFC 7636.
        let verificador = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            desafio_pkce(verificador),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn endereco_inclui_redirect_uri_e_pkce() {
        let desafio = desafio_pkce("verificador_teste");
        let endereco = endereco_de_autorizacao("6vxxvzvuep5o8p4", "estado123", &desafio);
        assert!(endereco.starts_with(URL_AUTORIZACAO), "{endereco}");
        assert!(endereco.contains("client_id=6vxxvzvuep5o8p4"), "{endereco}");
        assert!(
            endereco.contains("redirect_uri=http%3A%2F%2Flocalhost%3A53682%2F"),
            "{endereco}"
        );
        assert!(endereco.contains("response_type=code"), "{endereco}");
        assert!(endereco.contains("token_access_type=offline"), "{endereco}");
        assert!(endereco.contains("state=estado123"), "{endereco}");
        assert!(
            endereco.contains("code_challenge_method=S256"),
            "{endereco}"
        );
        assert!(
            endereco.contains(&format!("code_challenge={}", codificar(&desafio))),
            "{endereco}"
        );
    }

    #[tokio::test]
    async fn troca_do_codigo_envia_redirect_uri_e_pkce_e_gera_token_rclone() {
        let _trava = TRAVA.lock().await;
        let endereco = dropbox_de_mentira(
            200,
            r#"{"access_token":"sl.teste","token_type":"bearer","expires_in":14400,"refresh_token":"rt.teste"}"#,
        )
        .await;

        let token = trocar_codigo_em(
            &endereco,
            "codigo_teste",
            "app_teste",
            "segredo_teste",
            "verificador_teste",
        )
        .await
        .unwrap();

        assert_eq!(token["access_token"], "sl.teste");
        assert_eq!(token["refresh_token"], "rt.teste");
        assert_eq!(token["token_type"], "bearer");
        let validade = token["expiry"].as_str().unwrap();
        assert_eq!(validade.len(), 20, "{validade}");
        assert!(validade.ends_with('Z'), "{validade}");
    }

    #[tokio::test]
    async fn troca_do_codigo_recusada_nao_vaza_segredo() {
        let _trava = TRAVA.lock().await;
        let endereco = dropbox_de_mentira(
            400,
            r#"{"error":"invalid_grant","error_description":"code has expired"}"#,
        )
        .await;

        let erro = trocar_codigo_em(
            &endereco,
            "codigo_teste",
            "app_teste",
            "segredo_teste",
            "verificador_teste",
        )
        .await
        .unwrap_err();

        let msg = erro.to_string();
        assert!(msg.contains("invalid_grant"), "{msg}");
        assert!(!msg.contains("segredo_teste"), "{msg}");
    }
}

//! Autorização do Google feita pelo próprio BrisaSync.
//!
//! Antes, quem abria o navegador e recebia o retorno era o `rclone authorize`:
//! o laço em `127.0.0.1:53682` é dele, e a última página dizia
//! “All done. Please go back to rclone.” — o nome de outro programa no meio da
//! autorização do BrisaSync.
//!
//! Aqui o laço é nosso: o app abre o navegador com `state` sorteado, escuta o
//! retorno em `127.0.0.1`, mostra uma página com a cara do BrisaSync e troca o
//! código pelo token. Com o token na mão, o remote é criado no rclone por
//! `config/create` (`nonInteractive`), sem passar pelo fluxo interativo dele.
//!
//! O laço em `127.0.0.1` é o recomendado pelo Google para aplicativo instalado
//! (a porta pode variar). O `client_secret` de app instalado não é segredo: o
//! próprio rclone publica o dele.

use crate::error::{AppError, AppResult};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::net::TcpListener;

use crate::login_comum::*;

/// Escopo pedido: o mesmo `drive` que o rclone usa por padrão.
const ESCOPO: &str = "https://www.googleapis.com/auth/drive";

/// Porta que o Google já conhece do rclone. Se estiver ocupada (outra
/// autorização em andamento), o laço cai numa porta livre qualquer — para
/// aplicativo instalado o Google aceita qualquer porta em `127.0.0.1`.
const PORTA_PREFERIDA: u16 = 53682;

const URL_AUTORIZACAO: &str = "https://accounts.google.com/o/oauth2/auth";
const URL_TOKEN: &str = "https://oauth2.googleapis.com/token";

/// O `about` do rclone devolve só total/usado/livre da cota. O e-mail da conta
/// está no mesmo endpoint da API do Drive, que já está coberto pelo escopo
/// `drive` que o app pede — daí dá para dizer *qual* conta está conectada.
const URL_CONTA: &str = "https://www.googleapis.com/drive/v3/about";

/// Autoriza uma conta Google e devolve o token no formato que o `rclone.conf`
/// guarda (o mesmo JSON que o `rclone authorize` produziria).
pub(crate) async fn autorizar(
    client_id: &str,
    client_secret: &str,
    avisar: &AvisoDoEndereco<'_>,
) -> AppResult<Value> {
    // O sinal NÃO é zerado aqui (só em `connect_account`): um Cancelar dado
    // antes desta chamada vale.
    desistir_se_cancelada()?;
    let estado = sorteio(16)?;
    let (verificador, desafio) = par_pkce()?;
    let (ouvinte, porta) = abrir_porta().await?;
    let retorno = format!("http://127.0.0.1:{porta}/");
    let endereco = endereco_de_autorizacao(client_id, &retorno, &estado, &desafio);

    // O navegador é aberto pelo app: é ele que recebe o retorno.
    let abertura = crate::commands::abrir_endereco_e_acompanhar(&endereco);
    let codigo = esperar_no_navegador(ouvinte, &estado, &endereco, abertura, avisar).await?;
    trocar_codigo_por_token(&codigo, client_id, client_secret, &retorno, &verificador).await
}

/// Entrega o endereço à tela e espera o retorno. Navegador que não abre não
/// derruba o login: a pessoa pode copiar o link e abrir por conta própria.
pub(crate) async fn esperar_no_navegador(
    ouvinte: TcpListener,
    estado: &str,
    endereco: &str,
    abertura: std::io::Result<crate::commands::Abertura>,
    avisar: &AvisoDoEndereco<'_>,
) -> AppResult<String> {
    // O erro do sistema é descartado: a tela só precisa saber que não abriu.
    let abertura = abertura.ok();
    avisar(endereco, abertura.is_some());

    let espera = esperar_codigo(ouvinte, estado);
    tokio::pin!(espera);
    // Sem abertura, o aviso de falha já saiu acima.
    let conferencia = async {
        match abertura {
            Some(abertura) => abertura.abriu().await,
            None => true,
        }
    };
    tokio::select! {
        codigo = &mut espera => codigo,
        abriu = conferencia => {
            if !abriu {
                avisar(endereco, false);
            }
            espera.await
        }
    }
}

/// Monta o endereço de consentimento do Google.
pub fn endereco_de_autorizacao(
    client_id: &str,
    retorno: &str,
    estado: &str,
    desafio: &str,
) -> String {
    format!(
        "{URL_AUTORIZACAO}?client_id={}&redirect_uri={}&response_type=code&scope={}\
         &access_type=offline&prompt=consent&include_granted_scopes=true&state={}\
         &code_challenge={}&code_challenge_method=S256",
        codificar(client_id),
        codificar(retorno),
        codificar(ESCOPO),
        codificar(estado),
        codificar(desafio),
    )
}

/// Escuta no laço local. A porta preferida é a do rclone; se estiver ocupada,
/// qualquer porta livre serve.
async fn abrir_porta() -> AppResult<(TcpListener, u16)> {
    match TcpListener::bind(("127.0.0.1", PORTA_PREFERIDA)).await {
        Ok(ouvinte) => Ok((ouvinte, PORTA_PREFERIDA)),
        Err(_) => {
            let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.map_err(|erro| {
                falha(
                    &format!(
                        "não foi possível abrir o retorno da autorização em 127.0.0.1: {erro}"
                    ),
                    &format!("could not open the authorization return server on 127.0.0.1: {erro}"),
                )
            })?;
            let porta = ouvinte
                .local_addr()
                .map(|endereco| endereco.port())
                .unwrap_or(0);
            Ok((ouvinte, porta))
        }
    }
}

/// Espera o navegador bater no laço com o código (ou com a recusa).
async fn esperar_codigo(ouvinte: TcpListener, estado: &str) -> AppResult<String> {
    let espera = async {
        let estado: std::sync::Arc<str> = estado.into();
        let (aviso, mut avisos) = tokio::sync::mpsc::channel(8);
        loop {
            tokio::select! {
                aceito = ouvinte.accept() => {
                    let (fluxo, _) = aceito.map_err(|erro| {
                        falha(
                            &format!("falha ao esperar o retorno da autorização: {erro}"),
                            &format!("failed while waiting for the authorization return: {erro}"),
                        )
                    })?;
                    tokio::spawn(atender_conexao(fluxo, estado.clone(), aviso.clone(), "Google"));
                }
                Some(retorno) = avisos.recv() => match retorno {
                    Retorno::Codigo(codigo) => return Ok(codigo),
                    Retorno::Ignorar => {}
                    Retorno::Recusa(erro, _) if erro == "missing_code" => {
                        return Err(falha(
                            "o Google respondeu sem o código de autorização — tente de novo.",
                            "Google answered without the authorization code — try again.",
                        ))
                    }
                    Retorno::Recusa(erro, _) if erro == "access_denied" => {
                        return Err(falha(
                            "a autorização foi cancelada no navegador — nada foi alterado.",
                            "the authorization was cancelled in the browser — nothing was changed.",
                        ))
                    }
                    Retorno::Recusa(erro, _) => {
                        return Err(falha(
                            &format!("o Google recusou a autorização ({erro})."),
                            &format!("Google refused the authorization ({erro})."),
                        ))
                    }
                }
            }
        }
    };

    // O prazo e o botão Cancelar param a espera pelo mesmo lugar: aqui. Sem
    // isso, quem fechava o navegador ficava com a janela presa até o fim dos
    // dez minutos.
    let mut espera = Box::pin(espera);
    let prazo = tokio::time::sleep(PRAZO_DO_NAVEGADOR);
    tokio::pin!(prazo);
    loop {
        tokio::select! {
            resultado = &mut espera => return resultado,
            _ = &mut prazo => {
                return Err(falha(
                    "a autorização não terminou a tempo. Comece de novo e conclua no navegador. Se a página do Google mostrou um erro, veja \"O que apareceu na página do Google?\" logo acima.",
                    "the authorization did not finish in time. Start again and complete it in the browser. If the Google page showed an error, see \"What showed up on the Google page?\" just above.",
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

/// Troca o código pelo token e devolve o JSON que o rclone guarda.
async fn trocar_codigo_por_token(
    codigo: &str,
    client_id: &str,
    client_secret: &str,
    retorno: &str,
    verificador: &str,
) -> AppResult<Value> {
    trocar_codigo_em(
        URL_TOKEN,
        codigo,
        client_id,
        client_secret,
        retorno,
        verificador,
    )
    .await
}

/// Mesma troca, com o endereço do serviço de token explícito (os testes usam um
/// Google de mentira em `127.0.0.1`).
async fn trocar_codigo_em(
    endereco: &str,
    codigo: &str,
    client_id: &str,
    client_secret: &str,
    retorno: &str,
    verificador: &str,
) -> AppResult<Value> {
    let resposta = crate::rede::cliente()
        .post(endereco)
        .form(&[
            ("code", codigo),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("redirect_uri", retorno),
            ("grant_type", "authorization_code"),
            ("code_verifier", verificador),
        ])
        .timeout(Duration::from_secs(45))
        .send()
        .await
        .map_err(|erro| {
            falha(
                &format!(
                    "não foi possível falar com o Google para concluir a autorização: {}",
                    motivo(&erro)
                ),
                &format!(
                    "could not reach Google to finish the authorization: {}",
                    motivo(&erro)
                ),
            )
        })?;

    let situacao = resposta.status();
    let corpo: Value = resposta.json().await.map_err(|erro| {
        falha(
            &format!("o Google respondeu algo inesperado: {}", motivo(&erro)),
            &format!("Google answered something unexpected: {}", motivo(&erro)),
        )
    })?;

    if !situacao.is_success() || corpo.get("access_token").is_none() {
        let erro = corpo
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or(crate::idioma::texto("erro desconhecido", "unknown error"));
        let detalhe = corpo
            .get("error_description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let (explicacao, explanation) = match erro {
            "client_user_mismatch" => (
                "esta conta Google não pode usar este projeto OAuth pessoal. \
                 O modo pessoal só autoriza a conta que criou o projeto. \
                 Para conectar outra conta, crie um projeto pessoal separado para ela \
                 ou use a configuração avançada com um projeto autorizado para múltiplas contas.",
                "this Google account cannot use this personal OAuth project. \
                 Personal mode only allows the account that created the project. \
                 To connect another account, create a separate personal project for it \
                 or use advanced setup with a project authorized for multiple accounts.",
            ),
            "invalid_client" | "unauthorized_client" => (
                "o Google não aceitou as credenciais do projeto OAuth — confira o client_id e o client_secret.",
                "Google did not accept the OAuth project credentials — check the client_id and client_secret.",
            ),
            "invalid_grant" => (
                "o Google não aceitou o código devolvido (ele vale uma vez só e por poucos minutos) — tente de novo.",
                "Google did not accept the returned code (it is single use and short lived) — try again.",
            ),
            "redirect_uri_mismatch" => (
                "o endereço de retorno não foi aceito pelo projeto OAuth — ele precisa ser do tipo “App para computador”.",
                "the return address was not accepted by the OAuth project — it must be a “Desktop app” client.",
            ),
            "access_denied" => (
                "a autorização foi recusada. Se escolheu a conta errada, tente de novo e selecione a conta correta.",
                "the authorization was denied. If you chose the wrong account, try again and select the correct account.",
            ),
            "accessNotConfigured" => (
                "a API do Google Drive não está habilitada neste projeto. \
                 Acesse console.cloud.google.com → APIs → Biblioteca → Google Drive API → Habilitar.",
                "the Google Drive API is not enabled in this project. \
                 Go to console.cloud.google.com → APIs → Library → Google Drive API → Enable.",
            ),
            _ => (
                "não foi possível concluir a autorização com o Google.",
                "could not finish the authorization with Google.",
            ),
        };
        let detalhe = if detalhe.is_empty() {
            erro.to_string()
        } else {
            format!("{erro}: {detalhe}")
        };
        return Err(falha(
            &format!("{explicacao} ({detalhe})"),
            &format!("{explanation} ({detalhe})"),
        ));
    }

    let access_token = corpo
        .get("access_token")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let token_type = corpo
        .get("token_type")
        .and_then(Value::as_str)
        .unwrap_or("Bearer")
        .to_string();
    let refresh_token = corpo.get("refresh_token").and_then(Value::as_str);
    let Some(refresh_token) = refresh_token else {
        // Sem refresh token a conta para de sincronizar em uma hora. Só acontece
        // se o Google já tinha dado o acesso a este app (ou se o pedido não pediu
        // acesso offline), e a saída é revogar o acesso e tentar de novo.
        return Err(falha(
            "o Google devolveu um acesso válido por uma hora só. Remova o acesso do BrisaSync em myaccount.google.com/permissions e conecte a conta de novo.",
            "Google returned an access valid for one hour only. Remove BrisaSync's access at myaccount.google.com/permissions and connect the account again.",
        ));
    };

    let expira_em = corpo
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(3600);
    let validade = agora_em_segundos().saturating_add(expira_em);

    Ok(json!({
        "access_token": access_token,
        "token_type": token_type,
        "refresh_token": refresh_token,
        "expiry": rfc3339(validade),
    }))
}

/// E-mail da conta dona de um token guardado pelo rclone.
///
/// `None` quando não dá para saber (conta sem `access_token`, sem rede, token
/// recusado): a janela simplesmente não mostra o e-mail, sem virar erro na cara
/// de quem só queria ver a cota.
pub async fn email_da_conta(token: &Value, client_id: &str, client_secret: &str) -> Option<String> {
    let acesso = token.get("access_token").and_then(Value::as_str)?;
    match email_em(URL_CONTA, acesso).await {
        Ok(Some(email)) => Some(email),
        // Respondeu, mas sem `user`: nada a mostrar e nada a renovar.
        Ok(None) => None,
        // O caso comum de falha aqui é token vencido (o rclone só renova quando
        // usa a conta). Uma renovação pelo `refresh_token` resolve.
        Err(_) => {
            let novo = renovar_token(token, client_id, client_secret).await?;
            email_em(URL_CONTA, &novo).await.ok().flatten()
        }
    }
}

/// Busca o e-mail com um `access_token` já pronto (os testes usam um Google de
/// mentira em `127.0.0.1`).
async fn email_em(endereco: &str, acesso: &str) -> AppResult<Option<String>> {
    let resposta = crate::rede::cliente()
        .get(endereco)
        .query(&[("fields", "user(emailAddress)")])
        .bearer_auth(acesso)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|erro| {
            falha(
                &format!(
                    "não foi possível perguntar ao Google qual é a conta: {}",
                    motivo(&erro)
                ),
                &format!(
                    "could not ask Google which account this is: {}",
                    motivo(&erro)
                ),
            )
        })?;

    let situacao = resposta.status();
    if !situacao.is_success() {
        return Err(AppError::new(crate::idioma::escolhe(
            format!(
                "o Google respondeu {} ao perguntar pela conta",
                situacao.as_u16()
            ),
            format!(
                "Google answered {} when asked about the account",
                situacao.as_u16()
            ),
        )));
    }

    let corpo: Value = resposta.json().await.map_err(|erro| {
        falha(
            &format!("o Google respondeu algo inesperado: {}", motivo(&erro)),
            &format!("Google answered something unexpected: {}", motivo(&erro)),
        )
    })?;
    Ok(email_da_resposta(&corpo))
}

/// Troca o `refresh_token` por um `access_token` novo.
pub async fn renovar_token(token: &Value, client_id: &str, client_secret: &str) -> Option<String> {
    let refresh = token.get("refresh_token").and_then(Value::as_str)?;
    let resposta = crate::rede::cliente()
        .post(URL_TOKEN)
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("refresh_token", refresh),
            ("grant_type", "refresh_token"),
        ])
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

/// `{"user":{"emailAddress":"ana@gmail.com"}}` → `Some("ana@gmail.com")`.
///
/// Sem `@` não é e-mail: melhor não mostrar nada do que mostrar lixo.
pub fn email_da_resposta(corpo: &Value) -> Option<String> {
    let email = corpo.get("user")?.get("emailAddress")?.as_str()?.trim();
    if email.contains('@') && !email.chars().any(char::is_whitespace) {
        Some(email.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod testes {
    // Os testes de rede seguram a trava do idioma (global no processo) através
    // de `await`. Em teste isso é seguro: a trava só serializa os testes e não
    // há outra tarefa disputando o idioma no meio.
    #![allow(clippy::await_holding_lock)]

    use super::*;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// O idioma é global no processo; estes testes mexem nele.
    static TRAVA: Mutex<()> = Mutex::new(());

    /// Cancelar enquanto o app ainda prepara a conexão (antes de o navegador
    /// abrir) não pode se perder: nenhuma das três autorizações zera o sinal,
    /// e todas desistem antes de abrir o navegador.
    #[tokio::test]
    async fn cancelar_antes_do_navegador_nao_se_perde() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("pt");
        crate::login_comum::limpar_cancelamento();
        crate::login_comum::cancelar();

        let google = autorizar("id.apps.googleusercontent.com", "segredo", &|_, _| {}).await;
        let microsoft = crate::login_microsoft::autorizar().await;
        let dropbox = crate::login_dropbox::autorizar("chave", "segredo").await;
        let ainda_cancelada = crate::login_comum::cancelada();
        crate::login_comum::limpar_cancelamento();

        for resultado in [google, microsoft, dropbox] {
            let erro = resultado.unwrap_err().to_string();
            assert!(erro.contains("cancel"), "{erro}");
        }
        assert!(ainda_cancelada);
    }

    /// Espera no navegador com a abertura dada; devolve o código entregue pelo
    /// retorno e os avisos que iriam para a tela. `aguardar` é quantos avisos
    /// têm de sair antes de o navegador "voltar".
    async fn esperar_com(
        abertura: std::io::Result<crate::commands::Abertura>,
        aguardar: usize,
    ) -> (String, Vec<(String, bool)>) {
        // O sinal de Cancelar é global: outro teste não pode ligá-lo no meio.
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let avisos = std::sync::Arc::new(Mutex::new(Vec::new()));
        let anotar = avisos.clone();
        let espera = tokio::spawn(async move {
            let avisar = move |url: &str, abriu: bool| {
                anotar.lock().unwrap().push((url.to_string(), abriu));
            };
            esperar_no_navegador(ouvinte, "estado-1", "https://endereco", abertura, &avisar).await
        });
        for _ in 0..500 {
            if avisos.lock().unwrap().len() >= aguardar {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(
            !espera.is_finished(),
            "o login tem de continuar esperando o navegador"
        );
        let mut navegador = tokio::net::TcpStream::connect(("127.0.0.1", porta))
            .await
            .unwrap();
        navegador
            .write_all(b"GET /?code=abc&state=estado-1 HTTP/1.1\r\n\r\n")
            .await
            .unwrap();
        let mut resposta = String::new();
        navegador.read_to_string(&mut resposta).await.unwrap();
        let codigo = espera.await.unwrap().unwrap();
        let avisos = avisos.lock().unwrap().clone();
        (codigo, avisos)
    }

    #[tokio::test]
    async fn navegador_que_nao_dispara_avisa_e_o_login_continua() {
        let erro = std::io::Error::from(std::io::ErrorKind::NotFound);
        let (codigo, avisos) = esperar_com(Err(erro), 1).await;
        assert_eq!(codigo, "abc");
        assert_eq!(avisos, vec![("https://endereco".to_string(), false)]);
    }

    /// O endereço sai antes da conferência; a falha chega depois, pelo mesmo aviso.
    #[tokio::test]
    async fn navegador_que_falha_depois_avisa_e_o_login_continua() {
        let abertura = crate::commands::Abertura::de_teste(false);
        let (codigo, avisos) = esperar_com(Ok(abertura), 2).await;
        assert_eq!(codigo, "abc");
        assert_eq!(
            avisos,
            vec![
                ("https://endereco".to_string(), true),
                ("https://endereco".to_string(), false),
            ]
        );
    }

    #[test]
    fn mensagens_do_login_nao_culpam_o_limite_de_usuarios() {
        let fonte = include_str!("login_google.rs");
        let producao = fonte.split("#[cfg(test)]").next().unwrap().to_lowercase();
        assert!(!producao.contains("limite de usu"));
        assert!(!producao.contains("user limit"));
    }

    #[test]
    fn endereco_pede_acesso_offline_com_retorno_local() {
        let endereco = endereco_de_autorizacao(
            "123-abc.apps.googleusercontent.com",
            "http://127.0.0.1:53682/",
            "abc123",
            "desafio-xyz",
        );
        assert!(endereco.starts_with("https://accounts.google.com/o/oauth2/auth?"));
        // PKCE: o desafio vai no endereço; o verificador, só na troca do código.
        assert!(endereco.contains("code_challenge=desafio-xyz"));
        assert!(endereco.contains("code_challenge_method=S256"));
        assert!(endereco.contains("client_id=123-abc.apps.googleusercontent.com"));
        assert!(endereco.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A53682%2F"));
        assert!(endereco.contains("scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive"));
        assert!(endereco.contains("response_type=code"));
        // Sem `access_type=offline` o Google não manda refresh token.
        assert!(endereco.contains("access_type=offline"));
        assert!(endereco.contains("state=abc123"));
    }

    #[test]
    fn consulta_do_pedido_ignora_o_resto_da_linha() {
        let pedido = "GET /?state=x&code=4/0Ab HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        assert_eq!(consulta_do_pedido(pedido), Some("state=x&code=4/0Ab"));
        assert_eq!(
            consulta_do_pedido("GET /favicon.ico HTTP/1.1\r\n\r\n"),
            None
        );
        assert_eq!(consulta_do_pedido("POST /?code=1 HTTP/1.1\r\n\r\n"), None);
        assert_eq!(consulta_do_pedido(""), None);
    }

    #[test]
    fn campos_sao_decodificados() {
        let campos = campos_da_consulta("code=4%2F0Ab%20x&state=abc&scope=drive+file&vazio=");
        assert_eq!(campo(&campos, "code").as_deref(), Some("4/0Ab x"));
        assert_eq!(campo(&campos, "state").as_deref(), Some("abc"));
        assert_eq!(campo(&campos, "scope").as_deref(), Some("drive file"));
        assert_eq!(campo(&campos, "vazio"), None);
        assert_eq!(campo(&campos, "naoexiste"), None);
    }

    #[test]
    fn codificar_e_decodificar_sao_inversos() {
        let original = "http://127.0.0.1:53682/ + /*ç*/ a&b=c";
        assert_eq!(decodificar(&codificar(original)), original);
        assert_eq!(codificar("a-b_c.d~e"), "a-b_c.d~e");
        assert_eq!(decodificar("%zz"), "%zz");
        assert_eq!(decodificar("%"), "%");
    }

    #[test]
    fn validade_vira_rfc3339() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_000_000_000), "2001-09-09T01:46:40Z");
        // 29 de fevereiro existe em 2024 (ano bissexto).
        assert_eq!(rfc3339(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_762_560_000), "2025-11-08T00:00:00Z");
    }

    #[test]
    fn pagina_fala_do_brisasync_nos_dois_idiomas() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());

        crate::idioma::definir("pt");
        let portugues = pagina_de_sucesso();
        assert!(portugues.contains("BrisaSync"));
        assert!(portugues.contains("Conta conectada"));
        assert!(portugues.contains("voltar ao BrisaSync"));

        crate::idioma::definir("en");
        let ingles = pagina_de_sucesso();
        assert!(ingles.contains("Account connected"));
        assert!(ingles.contains("go back to BrisaSync"));
        assert!(!ingles.contains("Conta conectada"));
        assert!(ingles.contains(r#"lang="en""#));

        crate::idioma::definir("pt");
    }

    /// O laço de verdade, com um navegador de mentira: o pedido do favicon não
    /// atrapalha, o retorno com `state` certo vira código e a página é a do
    /// BrisaSync.
    #[tokio::test]
    async fn laco_local_entrega_o_codigo_e_a_pagina_do_brisasync() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("pt");

        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let espera = tokio::spawn(async move { esperar_codigo(ouvinte, "estado-1").await });

        let mut favicon = tokio::net::TcpStream::connect(("127.0.0.1", porta))
            .await
            .unwrap();
        favicon
            .write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: local\r\n\r\n")
            .await
            .unwrap();
        let mut resposta_favicon = Vec::new();
        favicon.read_to_end(&mut resposta_favicon).await.unwrap();
        assert!(String::from_utf8_lossy(&resposta_favicon).contains("404"));

        let mut navegador = tokio::net::TcpStream::connect(("127.0.0.1", porta))
            .await
            .unwrap();
        navegador
            .write_all(b"GET /?state=estado-1&code=4%2F0Ab%20x HTTP/1.1\r\nHost: local\r\n\r\n")
            .await
            .unwrap();
        let mut resposta = Vec::new();
        navegador.read_to_end(&mut resposta).await.unwrap();
        let resposta = String::from_utf8_lossy(&resposta);
        assert!(resposta.contains("200 OK"));
        assert!(resposta.contains("Conta conectada"));
        assert!(resposta.contains("voltar ao BrisaSync"));

        assert_eq!(espera.await.unwrap().unwrap(), "4/0Ab x");
    }

    /// Pedido com `state` alheio é respondido com 400 e a espera continua: o
    /// retorno verdadeiro que vem depois ainda é aceito.
    #[tokio::test]
    async fn retorno_com_state_errado_e_ignorado() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("pt");
        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let espera = tokio::spawn(async move { esperar_codigo(ouvinte, "estado-1").await });

        for alvo in ["/?state=outro&code=abc", "/?error=access_denied"] {
            let mut intruso = tokio::net::TcpStream::connect(("127.0.0.1", porta))
                .await
                .unwrap();
            intruso
                .write_all(format!("GET {alvo} HTTP/1.1\r\nHost: local\r\n\r\n").as_bytes())
                .await
                .unwrap();
            let mut resposta = Vec::new();
            intruso.read_to_end(&mut resposta).await.unwrap();
            assert!(String::from_utf8_lossy(&resposta).contains("400"));
        }
        assert!(!espera.is_finished());

        let mut navegador = tokio::net::TcpStream::connect(("127.0.0.1", porta))
            .await
            .unwrap();
        navegador
            .write_all(b"GET /?state=estado-1&code=bom HTTP/1.1\r\nHost: local\r\n\r\n")
            .await
            .unwrap();
        let mut resposta = Vec::new();
        navegador.read_to_end(&mut resposta).await.unwrap();
        assert_eq!(espera.await.unwrap().unwrap(), "bom");
    }

    /// Uma conexão que não envia nada (pré-conexão do navegador) não pode
    /// bloquear o retorno de verdade.
    #[tokio::test]
    async fn conexao_ociosa_nao_bloqueia_o_retorno() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("pt");
        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let espera = tokio::spawn(async move { esperar_codigo(ouvinte, "estado-1").await });

        let _ociosa = tokio::net::TcpStream::connect(("127.0.0.1", porta))
            .await
            .unwrap();
        let mut navegador = tokio::net::TcpStream::connect(("127.0.0.1", porta))
            .await
            .unwrap();
        navegador
            .write_all(b"GET /?state=estado-1&code=x HTTP/1.1\r\nHost: local\r\n\r\n")
            .await
            .unwrap();

        let codigo = tokio::time::timeout(Duration::from_secs(7), espera)
            .await
            .expect("a conexão ociosa travou o laço")
            .unwrap()
            .unwrap();
        assert_eq!(codigo, "x");
    }

    /// A conexão calada não pode atrasar o retorno nem pelo prazo de 5 s do
    /// pedido: cada conexão é atendida em paralelo.
    #[tokio::test]
    async fn conexao_muda_nao_atrasa_o_retorno() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("pt");
        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let espera = tokio::spawn(async move { esperar_codigo(ouvinte, "estado-1").await });

        let _muda = tokio::net::TcpStream::connect(("127.0.0.1", porta))
            .await
            .unwrap();
        let mut navegador = tokio::net::TcpStream::connect(("127.0.0.1", porta))
            .await
            .unwrap();
        navegador
            .write_all(b"GET /?state=estado-1&code=abc HTTP/1.1\r\nHost: local\r\n\r\n")
            .await
            .unwrap();

        let codigo = tokio::time::timeout(Duration::from_secs(1), espera)
            .await
            .expect("a conexão muda atrasou o retorno")
            .unwrap()
            .unwrap();
        assert_eq!(codigo, "abc");
    }

    /// Servidor de mentira no lugar do Google: responde ao POST do token com o
    /// corpo combinado, para exercitar o fluxo inteiro sem tocar na internet.
    async fn google_de_mentira(codigo_http: u16, corpo: &'static str) -> String {
        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut fluxo, _) = ouvinte.accept().await.unwrap();
            let mut pedido = Vec::new();
            let mut pedaco = [0u8; 1024];
            loop {
                let lido = fluxo.read(&mut pedaco).await.unwrap();
                if lido == 0 {
                    break;
                }
                pedido.extend_from_slice(&pedaco[..lido]);
                if pedido.windows(4).any(|janela| janela == b"\r\n\r\n") {
                    break;
                }
            }
            let pedido = String::from_utf8_lossy(&pedido);
            assert!(pedido.starts_with("POST /token "));
            assert!(pedido.contains("grant_type=authorization_code"));
            assert!(pedido.contains("code=4%2F0Ab"));
            let resposta = format!(
                "HTTP/1.1 {codigo_http} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
                corpo.len()
            );
            fluxo.write_all(resposta.as_bytes()).await.unwrap();
            fluxo.flush().await.unwrap();
        });
        format!("http://127.0.0.1:{porta}/token")
    }

    /// Recusa sem o campo `error`: em inglês, nada de português no meio.
    #[tokio::test]
    async fn recusa_sem_codigo_em_ingles_nao_mistura_portugues() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        let _idioma = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("en");
        let endereco = google_de_mentira(400, "{}").await;
        let erro = trocar_codigo_em(
            &endereco,
            "4/0Ab",
            "id",
            "s",
            "http://127.0.0.1:53682/",
            "v",
        )
        .await
        .unwrap_err()
        .to_string();
        crate::idioma::definir("pt");
        assert!(!erro.contains("erro desconhecido"), "{erro}");
        assert!(erro.contains("unknown error"), "{erro}");
    }

    #[tokio::test]
    async fn troca_do_codigo_vira_token_no_formato_do_rclone() {
        let endereco = google_de_mentira(
            200,
            r#"{"access_token":"ya29.teste","expires_in":3599,"refresh_token":"1//refresh","scope":"https://www.googleapis.com/auth/drive","token_type":"Bearer"}"#,
        )
        .await;

        let token = trocar_codigo_em(
            &endereco,
            "4/0Ab",
            "123-abc.apps.googleusercontent.com",
            "GOCSPX-segredo",
            "http://127.0.0.1:53682/",
            "verificador-teste",
        )
        .await
        .unwrap();

        assert_eq!(token["access_token"], "ya29.teste");
        assert_eq!(token["refresh_token"], "1//refresh");
        assert_eq!(token["token_type"], "Bearer");
        // O rclone espera RFC 3339 em `expiry`.
        let validade = token["expiry"].as_str().unwrap();
        assert_eq!(validade.len(), 20, "{validade}");
        assert!(validade.ends_with('Z'));
        assert!(validade.starts_with("20"));
    }

    #[tokio::test]
    async fn token_sem_refresh_vira_erro_explicado() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("pt");
        let endereco = google_de_mentira(
            200,
            r#"{"access_token":"ya29.teste","expires_in":3599,"token_type":"Bearer"}"#,
        )
        .await;

        let erro = trocar_codigo_em(
            &endereco,
            "4/0Ab",
            "123-abc.apps.googleusercontent.com",
            "GOCSPX-segredo",
            "http://127.0.0.1:53682/",
            "verificador-teste",
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(erro.contains("uma hora só"), "{erro}");
        assert!(erro.contains("myaccount.google.com/permissions"), "{erro}");
    }

    #[tokio::test]
    async fn credenciais_recusadas_pelo_google_explicam_o_que_conferir() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("pt");
        let endereco = google_de_mentira(
            400,
            r#"{"error":"invalid_client","error_description":"Unauthorized"}"#,
        )
        .await;

        let erro = trocar_codigo_em(
            &endereco,
            "4/0Ab",
            "123-abc.apps.googleusercontent.com",
            "GOCSPX-errado",
            "http://127.0.0.1:53682/",
            "verificador-teste",
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(
            erro.contains("confira o client_id e o client_secret"),
            "{erro}"
        );
        assert!(erro.contains("invalid_client"), "{erro}");
    }

    /// A mensagem que aparece na janela segue o idioma do app — e leva a causa
    /// real junto (o `reqwest` sozinho só diz "error sending request").
    #[tokio::test]
    async fn erro_de_transporte_sai_no_idioma_do_app() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        // Porta fechada de propósito: a conexão é recusada na hora.
        let falhar = || {
            trocar_codigo_em(
                "http://127.0.0.1:9/token",
                "4/0Ab",
                "123-abc.apps.googleusercontent.com",
                "GOCSPX-segredo",
                "http://127.0.0.1:53682/",
                "verificador-teste",
            )
        };

        let _trava = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("pt");
        let portugues = falhar().await.unwrap_err().to_string();
        assert!(
            portugues.contains("não foi possível falar com o Google"),
            "{portugues}"
        );
        assert!(
            portugues.contains("onnection refused"),
            "a causa real precisa aparecer: {portugues}"
        );

        crate::idioma::definir("en");
        let ingles = falhar().await.unwrap_err().to_string();
        assert!(
            ingles.contains("could not reach Google to finish the authorization"),
            "{ingles}"
        );

        crate::idioma::definir("pt");
    }

    /// Prova de verdade que o HTTPS funciona (TLS ligado, raízes embutidas) e
    /// que o par do projeto é aceito pelo Google: um código falso tem de voltar
    /// como `invalid_grant`, e não como "error sending request" nem
    /// `invalid_client`. Fica `#[ignore]` porque depende da rede e do par do
    /// projeto no ambiente:
    ///
    /// ```text
    /// cargo test --lib -- --ignored fala_https_com_o_google
    /// ```
    #[tokio::test]
    #[ignore]
    async fn fala_https_com_o_google() {
        let Some((id, segredo)) = crate::oauth::do_build() else {
            eprintln!("sem par OAuth no ambiente: nada para conferir");
            return;
        };
        let erro = trocar_codigo_por_token(
            "codigo-falso",
            &id,
            &segredo,
            "http://127.0.0.1:53682/",
            "verificador-teste",
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(!erro.contains("error sending request"), "{erro}");
        assert!(!erro.contains("invalid_client"), "{erro}");
        assert!(erro.contains("invalid_grant"), "{erro}");
    }

    #[test]
    fn email_da_resposta_le_a_conta_do_about_do_drive() {
        let corpo = serde_json::json!({
            "user": { "emailAddress": "  ana@gmail.com " }
        });
        assert_eq!(email_da_resposta(&corpo), Some("ana@gmail.com".to_string()));
    }

    #[test]
    fn email_da_resposta_nao_inventa_quando_o_campo_falta() {
        // Conta de serviço, resposta sem `user`, campo vazio: nada a mostrar.
        assert_eq!(email_da_resposta(&serde_json::json!({})), None);
        assert_eq!(email_da_resposta(&serde_json::json!({ "user": {} })), None);
        assert_eq!(
            email_da_resposta(&serde_json::json!({ "user": { "emailAddress": "" } })),
            None
        );
        assert_eq!(
            email_da_resposta(&serde_json::json!({ "user": { "emailAddress": "sem arroba" } })),
            None
        );
    }

    /// Servidor de mentira no lugar do `about` do Drive.
    async fn drive_de_mentira(codigo_http: u16, corpo: &'static str) -> String {
        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut fluxo, _) = ouvinte.accept().await.unwrap();
            let mut pedido = Vec::new();
            let mut pedaco = [0u8; 1024];
            loop {
                let lido = fluxo.read(&mut pedaco).await.unwrap();
                if lido == 0 {
                    break;
                }
                pedido.extend_from_slice(&pedaco[..lido]);
                if pedido.windows(4).any(|janela| janela == b"\r\n\r\n") {
                    break;
                }
            }
            let pedido = String::from_utf8_lossy(&pedido).to_string();
            assert!(pedido.starts_with("GET /about?"), "{pedido}");
            // Só o e-mail: não pedimos a árvore inteira da conta.
            assert!(pedido.contains("fields=user"), "{pedido}");
            assert!(
                pedido
                    .to_lowercase()
                    .contains("authorization: bearer ya29.teste"),
                "{pedido}"
            );
            let resposta = format!(
                "HTTP/1.1 {codigo_http} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
                corpo.len()
            );
            fluxo.write_all(resposta.as_bytes()).await.unwrap();
            fluxo.flush().await.unwrap();
        });
        format!("http://127.0.0.1:{porta}/about")
    }

    #[tokio::test]
    async fn email_em_pergunta_ao_drive_qual_e_a_conta() {
        let endereco =
            drive_de_mentira(200, r#"{"user":{"emailAddress":"fabioagreles@gmail.com"}}"#).await;

        let email = email_em(&endereco, "ya29.teste").await.unwrap();
        assert_eq!(email, Some("fabioagreles@gmail.com".to_string()));
    }

    #[tokio::test]
    async fn email_em_trata_recusa_do_google_como_falha() {
        let endereco = drive_de_mentira(403, r#"{"error":{"code":403}}"#).await;
        assert!(email_em(&endereco, "ya29.teste").await.is_err());
    }

    /// Conta sem token (remote criado à mão, por exemplo) não vira erro nem
    /// tentativa de rede: apenas nada a mostrar.
    #[tokio::test]
    async fn email_da_conta_sem_token_devolve_nada() {
        let token = serde_json::json!({ "token_type": "Bearer" });
        assert_eq!(email_da_conta(&token, "id", "segredo").await, None);
    }

    /// Prova de ponta a ponta contra o Google de verdade: mesmo `about`, mesmo
    /// HTTPS. Precisa de um token no ambiente (`BRISASYNC_TOKEN_DE_TESTE` = o JSON
    /// guardado no `rclone.conf`), por isso fica `#[ignore]`:
    ///
    /// ```text
    /// BRISASYNC_TOKEN_DE_TESTE="$(...)"; cargo test --lib -- --ignored le_o_email_da_conta
    /// ```
    #[tokio::test]
    #[ignore]
    async fn le_o_email_da_conta() {
        let Ok(bruto) = std::env::var("BRISASYNC_TOKEN_DE_TESTE") else {
            eprintln!("sem BRISASYNC_TOKEN_DE_TESTE: nada para conferir");
            return;
        };
        let token: Value = serde_json::from_str(&bruto).expect("token em JSON");
        let (id, segredo) = crate::oauth::do_build().unwrap_or_default();
        let email = email_da_conta(&token, &id, &segredo)
            .await
            .expect("devia ler o e-mail da conta");
        eprintln!("conta conectada: {email}");
        assert!(email.contains('@'), "{email}");
    }
    #[test]
    fn pagina_de_erro_nao_mostra_marca_de_outro_programa() {
        let _trava = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("pt");
        let pagina = pagina_de_erro("Autorização cancelada", "Authorization cancelled");
        assert!(pagina.contains("Autorização cancelada"));
        assert!(!pagina.contains("rclone"));
    }
}

//! Peças comuns às autorizações feitas pelo próprio BrisaSync (Google,
//! Dropbox, Microsoft): sinal de cancelamento, laço HTTP em `127.0.0.1` que
//! recebe o retorno do navegador, páginas de resultado, sorteio de `state`/PKCE,
//! base64url e datas RFC 3339.

use crate::error::{AppError, AppResult};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Quanto tempo esperamos a pessoa terminar no navegador.
pub(crate) const PRAZO_DO_NAVEGADOR: Duration = Duration::from_secs(600);

/// Evento com o endereço de autorização, para a tela de espera oferecer
/// "Copiar link" quando o navegador não abre.
pub(crate) const EVENTO_DO_ENDERECO: &str = "oauth://endereco";

/// Conteúdo do [`EVENTO_DO_ENDERECO`]. O endereço leva o `state` e o desafio
/// PKCE: vai só para a janela principal, nunca para log, atividade ou
/// diagnóstico (por isso o tipo não tem `Debug`).
#[derive(Clone, serde::Serialize)]
pub(crate) struct EnderecoDoLogin {
    pub provedor: &'static str,
    pub url: String,
    pub abriu: bool,
}

/// Quem leva o endereço à tela: recebe `(url, abriu)`.
pub(crate) type AvisoDoEndereco<'a> = dyn Fn(&str, bool) + Send + Sync + 'a;

/// Pedido de cancelamento da janela “aguardando autorização”.
///
/// Só existe uma autorização por vez (a segunda conexão espera a trava
/// `AppState::conexao` em `connect_account`), então um sinal global basta: o laço local desiste na
/// hora em vez de deixar a pessoa esperando até o prazo acabar.
static CANCELAR: AtomicBool = AtomicBool::new(false);

pub fn cancelar() {
    CANCELAR.store(true, Ordering::SeqCst);
}

pub(crate) fn limpar_cancelamento() {
    CANCELAR.store(false, Ordering::SeqCst);
}

/// O laço da autorização da Microsoft usa o mesmo sinal de cancelamento.
pub(crate) fn cancelada() -> bool {
    CANCELAR.load(Ordering::SeqCst)
}

/// Desiste se a pessoa já cancelou. O sinal é zerado só no início de
/// `connect_account`: um Cancelar dado enquanto o app ainda prepara a conexão
/// (rclone, leitura da configuração) não se perde e o navegador nem abre.
pub(crate) fn desistir_se_cancelada() -> AppResult<()> {
    if cancelada() {
        return Err(falha(
            "a autorização foi cancelada — nada foi alterado.",
            "the authorization was cancelled — nothing was changed.",
        ));
    }
    Ok(())
}

/// Erro que segue o idioma do app: estas mensagens aparecem na janela de
/// conectar conta, então precisam falar a mesma língua da interface.
pub(crate) fn falha(portugues: &str, ingles: &str) -> AppError {
    AppError::new(crate::idioma::escolhe(
        portugues.to_string(),
        ingles.to_string(),
    ))
}

/// O `reqwest` esconde o motivo real (DNS, TLS, rede) na cadeia de `source`.
/// Sem ela, uma falha de transporte vira só "error sending request for url".
pub(crate) fn motivo(erro: &reqwest::Error) -> String {
    let mut texto = erro.to_string();
    let mut fonte = std::error::Error::source(erro);
    while let Some(causa) = fonte {
        let causa_texto = causa.to_string();
        if !texto.contains(&causa_texto) {
            texto.push_str(" · ");
            texto.push_str(&causa_texto);
        }
        fonte = causa.source();
    }
    texto
}

/// Quanto tempo uma única conexão pode ficar calada. O navegador abre conexões
/// "de reserva" que nunca enviam nada; sem este prazo, uma delas travaria o laço
/// e o retorno de verdade ficaria esperando atrás dela.
const PRAZO_DO_PEDIDO: Duration = Duration::from_secs(5);

/// Lê o pedido HTTP até a linha em branco (o bastante para a primeira linha).
/// Devolve `None` se a conexão falhar ou não terminar o pedido a tempo.
pub(crate) async fn ler_pedido(fluxo: &mut tokio::net::TcpStream) -> Option<String> {
    tokio::time::timeout(PRAZO_DO_PEDIDO, ler_pedido_sem_prazo(fluxo))
        .await
        .ok()?
}

async fn ler_pedido_sem_prazo(fluxo: &mut tokio::net::TcpStream) -> Option<String> {
    let mut buffer = Vec::with_capacity(1024);
    let mut pedaco = [0u8; 1024];
    loop {
        let lido = fluxo.read(&mut pedaco).await.ok()?;
        if lido == 0 {
            break;
        }
        buffer.extend_from_slice(&pedaco[..lido]);
        if buffer.windows(4).any(|janela| janela == b"\r\n\r\n") || buffer.len() > 8192 {
            break;
        }
    }
    Some(String::from_utf8_lossy(&buffer).to_string())
}

/// O que um pedido ao laço local significa para a tentativa em andamento.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Retorno {
    Codigo(String),
    /// O provedor (ou a pessoa) recusou: o `error` recebido e o
    /// `error_description` (vazio quando não veio).
    Recusa(String, String),
    /// Não é desta tentativa: responde 400 e continua esperando.
    Ignorar,
}

/// Qualquer programa local pode bater na porta; só quem traz o `state` sorteado
/// para esta tentativa tem voz. Por isso o `state` é conferido antes do `error`:
/// um `?error=x` forjado não pode cancelar a autorização.
pub(crate) fn classificar_retorno(campos: &[(String, String)], estado: &str) -> Retorno {
    if campo(campos, "state").as_deref() != Some(estado) {
        return Retorno::Ignorar;
    }
    if let Some(erro) = campo(campos, "error") {
        let descricao = campo(campos, "error_description").unwrap_or_default();
        return Retorno::Recusa(erro, descricao);
    }
    match campo(campos, "code") {
        Some(codigo) => Retorno::Codigo(codigo),
        None => Retorno::Recusa("missing_code".to_string(), String::new()),
    }
}

/// Atende uma conexão do laço local, sozinha, para que uma conexão muda do
/// navegador não segure as demais. Responde a página e, para `Codigo`/`Recusa`,
/// avisa o laço. O prazo da conexão é o `PRAZO_DO_PEDIDO` de `ler_pedido`.
pub(crate) async fn atender_conexao(
    mut fluxo: tokio::net::TcpStream,
    estado: std::sync::Arc<str>,
    aviso: tokio::sync::mpsc::Sender<Retorno>,
    provedor: &'static str,
) {
    let pedido = ler_pedido(&mut fluxo).await;
    let Some(consulta) = pedido.as_deref().and_then(consulta_do_pedido) else {
        // favicon.ico e outros pedidos do navegador não interessam.
        responder(
            &mut fluxo,
            404,
            &pagina_de_erro("Nada aqui.", "Nothing here."),
        )
        .await;
        return;
    };
    let campos = campos_da_consulta(consulta);

    // O `state` vem antes de tudo: pedido que não é desta tentativa (outra
    // aba, um script local, o `error=` forjado) não derruba a autorização.
    let retorno = classificar_retorno(&campos, &estado);
    match &retorno {
        Retorno::Ignorar => {
            responder(
                &mut fluxo,
                400,
                &pagina_de_erro("Tentativa antiga", "Outdated attempt"),
            )
            .await;
            return;
        }
        Retorno::Codigo(_) => responder(&mut fluxo, 200, &pagina_de_sucesso()).await,
        Retorno::Recusa(erro, _) if erro == "missing_code" => {
            responder(
                &mut fluxo,
                400,
                &pagina_de_erro("Faltou o código", "The code is missing"),
            )
            .await;
        }
        Retorno::Recusa(erro, _) => {
            let recusou = erro == "access_denied";
            let artigo = if provedor == "Microsoft" { "A" } else { "O" };
            responder(
                &mut fluxo,
                200,
                &pagina_de_erro(
                    &if recusou {
                        "Autorização cancelada".to_string()
                    } else {
                        format!("{artigo} {provedor} recusou a autorização")
                    },
                    &if recusou {
                        "Authorization cancelled".to_string()
                    } else {
                        format!("{provedor} refused the authorization")
                    },
                ),
            )
            .await;
        }
    }
    // Se o laço já terminou, o receptor não existe mais e não há a quem avisar.
    let _ = aviso.send(retorno).await;
}

/// Devolve a consulta (`?code=…&state=…`) da primeira linha do pedido.
pub(crate) fn consulta_do_pedido(pedido: &str) -> Option<&str> {
    let primeira = pedido.lines().next()?;
    let mut partes = primeira.split_whitespace();
    let metodo = partes.next()?;
    if metodo != "GET" {
        return None;
    }
    let alvo = partes.next()?;
    alvo.split_once('?').map(|(_, consulta)| consulta)
}

/// Separa `a=1&b=2` em pares já decodificados.
pub(crate) fn campos_da_consulta(consulta: &str) -> Vec<(String, String)> {
    consulta
        .split('&')
        .filter(|par| !par.is_empty())
        .map(|par| match par.split_once('=') {
            Some((nome, valor)) => (decodificar(nome), decodificar(valor)),
            None => (decodificar(par), String::new()),
        })
        .collect()
}

pub(crate) fn campo(campos: &[(String, String)], nome: &str) -> Option<String> {
    campos
        .iter()
        .find(|(chave, _)| chave == nome)
        .map(|(_, valor)| valor.clone())
        .filter(|valor| !valor.is_empty())
}

pub(crate) async fn responder(fluxo: &mut tokio::net::TcpStream, codigo: u16, corpo: &str) {
    let motivo = match codigo {
        200 => "OK",
        400 => "Bad Request",
        _ => "Not Found",
    };
    let resposta = format!(
        "HTTP/1.1 {codigo} {motivo}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{corpo}",
        corpo.len()
    );
    let _ = fluxo.write_all(resposta.as_bytes()).await;
    let _ = fluxo.flush().await;
}

/// Página final: é a última coisa que a pessoa vê da autorização, então fala do
/// BrisaSync — não do motor que faz a sincronização por baixo.
pub fn pagina_de_sucesso() -> String {
    let titulo = crate::idioma::texto("Conta conectada", "Account connected");
    let texto = crate::idioma::texto(
        "Pode fechar esta aba e voltar ao BrisaSync.",
        "You can close this tab and go back to BrisaSync.",
    );
    pagina(titulo, texto, "#1f9d55")
}

pub(crate) fn pagina_de_erro(titulo_pt: &str, titulo_en: &str) -> String {
    let titulo = crate::idioma::escolhe(titulo_pt.to_string(), titulo_en.to_string());
    let texto = crate::idioma::texto(
        "Volte ao BrisaSync e tente de novo.",
        "Go back to BrisaSync and try again.",
    );
    pagina(&titulo, texto, "#c2410c")
}

/// Página única, sem nada externo: funciona offline, no escuro e no claro.
pub(crate) fn pagina(titulo: &str, texto: &str, cor: &str) -> String {
    let marca = crate::idioma::texto("BrisaSync", "BrisaSync");
    format!(
        r#"<!doctype html>
<html lang="{idioma}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{titulo} · {marca}</title>
<style>
  :root {{ color-scheme: light dark; }}
  * {{ box-sizing: border-box; }}
  body {{
    margin: 0; min-height: 100vh; display: grid; place-items: center;
    background: #f4f5f7; color: #14181f; padding: 24px;
    font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
  }}
  .cartao {{
    width: 100%; max-width: 420px; background: #fff; border-radius: 18px;
    padding: 32px 28px; text-align: center;
    box-shadow: 0 18px 40px rgba(15, 23, 42, .12), 0 1px 2px rgba(15, 23, 42, .08);
  }}
  .marca {{ font-size: 12px; letter-spacing: .12em; text-transform: uppercase; color: #6b7280; }}
  .selo {{
    width: 56px; height: 56px; margin: 18px auto 14px; border-radius: 50%;
    display: grid; place-items: center; background: {cor}1a; color: {cor};
  }}
  h1 {{ font-size: 20px; margin: 0 0 8px; }}
  p {{ margin: 0; color: #4b5563; line-height: 1.55; }}
  @media (prefers-color-scheme: dark) {{
    body {{ background: #0f1218; color: #eef1f6; }}
    .cartao {{ background: #171c24; box-shadow: none; border: 1px solid #262d38; }}
    p {{ color: #a8b1bf; }}
    .marca {{ color: #8c96a6; }}
  }}
</style>
</head>
<body>
  <div class="cartao">
    <div class="marca">{marca}</div>
    <div class="selo">
      <svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor"
           stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
        <path d="M20 6 9 17l-5-5"/>
      </svg>
    </div>
    <h1>{titulo}</h1>
    <p>{texto}</p>
  </div>
</body>
</html>
"#,
        idioma = if crate::idioma::ingles() {
            "en"
        } else {
            "pt-BR"
        },
        titulo = escapar(titulo),
        marca = escapar(marca),
        texto = escapar(texto),
        cor = cor,
    )
}

/// Sorteio hexadecimal do `state` (evita CSRF na resposta do laço).
pub(crate) fn sorteio(bytes: usize) -> AppResult<String> {
    let mut valores = vec![0u8; bytes];
    getrandom::fill(&mut valores).map_err(|erro| {
        falha(
            &format!("não foi possível sortear o identificador da autorização: {erro}"),
            &format!("could not draw the authorization identifier: {erro}"),
        )
    })?;
    Ok(valores.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// `%XX` e `+` de volta ao texto original.
pub fn decodificar(texto: &str) -> String {
    let bytes = texto.as_bytes();
    let mut saida = Vec::with_capacity(bytes.len());
    let mut indice = 0;
    while indice < bytes.len() {
        match bytes[indice] {
            b'+' => {
                saida.push(b' ');
                indice += 1;
            }
            b'%' if indice + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[indice + 1..indice + 3]).ok();
                match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                    Some(byte) => {
                        saida.push(byte);
                        indice += 3;
                    }
                    None => {
                        saida.push(bytes[indice]);
                        indice += 1;
                    }
                }
            }
            byte => {
                saida.push(byte);
                indice += 1;
            }
        }
    }
    String::from_utf8_lossy(&saida).to_string()
}

/// Percent-encoding de tudo que não é seguro em consulta de URL.
pub fn codificar(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    for byte in texto.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                saida.push(byte as char)
            }
            outro => saida.push_str(&format!("%{outro:02X}")),
        }
    }
    saida
}

pub(crate) fn agora_em_segundos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duracao| duracao.as_secs())
        .unwrap_or(0)
}

pub(crate) fn escapar(texto: &str) -> String {
    texto
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `expiry` do rclone é RFC 3339 em UTC: `2026-11-08T20:00:00Z`.
pub fn rfc3339(segundos: u64) -> String {
    let dias = (segundos / 86_400) as i64;
    let resto = segundos % 86_400;
    let (ano, mes, dia) = data_civil(dias);
    format!(
        "{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z",
        resto / 3_600,
        (resto % 3_600) / 60,
        resto % 60
    )
}

/// Dias desde 1970 → (ano, mês, dia), no calendário gregoriano proléptico
/// (algoritmo `civil_from_days` de Howard Hinnant).
pub(crate) fn data_civil(dias: i64) -> (i64, u32, u32) {
    let z = dias + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let dia_da_era = (z - era * 146_097) as u64; // [0, 146096]
    let ano_da_era =
        (dia_da_era - dia_da_era / 1_460 + dia_da_era / 36_524 - dia_da_era / 146_096) / 365;
    let ano = ano_da_era as i64 + era * 400;
    let dia_do_ano = dia_da_era - (365 * ano_da_era + ano_da_era / 4 - ano_da_era / 100);
    let mes_ajustado = (5 * dia_do_ano + 2) / 153; // [0, 11], março = 0
    let dia = (dia_do_ano - (153 * mes_ajustado + 2) / 5 + 1) as u32;
    let mes = if mes_ajustado < 10 {
        mes_ajustado + 3
    } else {
        mes_ajustado - 9
    } as u32;
    (if mes <= 2 { ano + 1 } else { ano }, mes, dia)
}

/// Par PKCE (RFC 7636, método S256): o verificador fica só no app e vai na
/// troca do código; o desafio vai no endereço de consentimento. Com o
/// `client_secret` de app instalado sendo público, é o PKCE que impede outro
/// programa que intercepte o código de trocá-lo por um token.
pub(crate) fn par_pkce() -> AppResult<(String, String)> {
    // 32 bytes em hex = 64 caracteres, dentro dos 43–128 que a RFC pede.
    let verificador = sorteio(32)?;
    let desafio = desafio_pkce(&verificador);
    Ok((verificador, desafio))
}

/// `BASE64URL_NO_PAD(SHA256(verificador))`.
pub(crate) fn desafio_pkce(verificador: &str) -> String {
    use sha2::{Digest, Sha256};
    base64url_sem_padding(&Sha256::digest(verificador.as_bytes()))
}

fn base64url_sem_padding(bytes: &[u8]) -> String {
    const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut saida = String::with_capacity((bytes.len() * 4).div_ceil(3));
    for bloco in bytes.chunks(3) {
        let b0 = bloco[0] as u32;
        let b1 = if bloco.len() > 1 { bloco[1] as u32 } else { 0 };
        let b2 = if bloco.len() > 2 { bloco[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        saida.push(ALFABETO[((n >> 18) & 0x3f) as usize] as char);
        saida.push(ALFABETO[((n >> 12) & 0x3f) as usize] as char);
        if bloco.len() > 1 {
            saida.push(ALFABETO[((n >> 6) & 0x3f) as usize] as char);
        }
        if bloco.len() > 2 {
            saida.push(ALFABETO[(n & 0x3f) as usize] as char);
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    fn par(nome: &str, valor: &str) -> (String, String) {
        (nome.to_string(), valor.to_string())
    }

    #[test]
    fn classificar_retorno_confere_o_state_antes_do_erro() {
        assert_eq!(
            classificar_retorno(&[par("error", "x")], "ok"),
            Retorno::Ignorar
        );
        assert_eq!(
            classificar_retorno(&[par("state", "ok"), par("error", "access_denied")], "ok"),
            Retorno::Recusa("access_denied".into(), String::new())
        );
        assert_eq!(
            classificar_retorno(&[par("state", "errado"), par("code", "1")], "ok"),
            Retorno::Ignorar
        );
        assert_eq!(
            classificar_retorno(&[par("state", "ok"), par("code", "abc")], "ok"),
            Retorno::Codigo("abc".into())
        );
        assert_eq!(
            classificar_retorno(&[par("state", "ok")], "ok"),
            Retorno::Recusa("missing_code".into(), String::new())
        );
    }

    /// Vetor do apêndice B da RFC 7636.
    #[test]
    fn desafio_pkce_segue_a_rfc_7636() {
        assert_eq!(
            desafio_pkce("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn par_pkce_tem_tamanho_valido_e_muda_a_cada_vez() {
        let (verificador, desafio) = par_pkce().unwrap();
        assert!((43..=128).contains(&verificador.len()));
        assert_eq!(desafio, desafio_pkce(&verificador));
        assert_ne!(par_pkce().unwrap().0, verificador);
    }
}

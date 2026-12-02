//! Procura atualização sozinho: um minuto depois de abrir e, daí em diante, uma
//! vez por dia. Achando versão nova, guarda a informação para a interface
//! (selo em Ajustes e o botão em Ajustes → Sobre) e avisa o sistema uma única
//! vez por versão. Desliga pelo ajuste `check_updates`.

use crate::{models::UpdateInfo, state::AppState};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

/// Espera antes da primeira consulta: o app acabou de abrir (talvez junto com
/// o sistema, ainda sem rede) e a sincronização tem prioridade.
const PRIMEIRA_ESPERA: Duration = Duration::from_secs(60);
/// De quanto em quanto tempo o laço acorda para ver se já passou um dia.
/// Conferir o relógio de parede a cada hora (em vez de dormir 24 h seguidas)
/// faz a consulta sair mesmo quando o computador hibernou no meio do dia.
const TIQUE: Duration = Duration::from_secs(60 * 60);
const INTERVALO: Duration = Duration::from_secs(24 * 60 * 60);
/// Última versão já avisada por notificação, para não repetir o aviso a cada
/// abertura do app (o selo na interface continua até atualizar).
const ARQUIVO_AVISADA: &str = "atualizacao-avisada.txt";

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PRIMEIRA_ESPERA).await;
        let mut ultima: Option<SystemTime> = None;
        loop {
            let ligado = app.state::<AppState>().settings.lock().await.check_updates;
            if ligado && hora_de_verificar(ultima, SystemTime::now()) {
                ultima = Some(SystemTime::now());
                verificar(&app).await;
            }
            tokio::time::sleep(TIQUE).await;
        }
    });
}

/// Já passou um dia desde a última consulta? A primeira sempre vale; um
/// relógio que andou para trás também (melhor consultar de novo que nunca).
pub(crate) fn hora_de_verificar(ultima: Option<SystemTime>, agora: SystemTime) -> bool {
    match ultima {
        None => true,
        Some(antes) => agora
            .duration_since(antes)
            .map(|passado| passado >= INTERVALO)
            .unwrap_or(true),
    }
}

/// A notificação do sistema sai uma vez por versão, e só com as notificações
/// ligadas nos Ajustes.
pub(crate) fn deve_notificar(avisada: Option<&str>, nova: &str, notificacoes: bool) -> bool {
    notificacoes && avisada.map(str::trim) != Some(nova)
}

async fn verificar(app: &AppHandle) {
    // Sem rede, GitHub fora do ar ou limite da API: tenta de novo no outro dia,
    // sem barulho — quem quiser saber na hora usa o botão Verificar.
    let Ok(Some(info)) = crate::commands::check_update().await else {
        return;
    };
    let state = app.state::<AppState>();
    *state.atualizacao.lock().await = Some(info.clone());
    let _ = app.emit("update://available", info.clone());

    let notificacoes = state.settings.lock().await.notifications;
    let arquivo = state.dir.join(ARQUIVO_AVISADA);
    let avisada = std::fs::read_to_string(&arquivo).ok();
    if deve_notificar(avisada.as_deref(), &info.version, notificacoes) {
        notificar(app, &info);
        let _ = std::fs::write(&arquivo, &info.version);
    }
}

fn notificar(app: &AppHandle, info: &UpdateInfo) {
    use tauri_plugin_notification::NotificationExt;
    let corpo = crate::idioma::escolhe(
        format!(
            "A versão {} está disponível. Abra Ajustes → Sobre para atualizar.",
            info.version
        ),
        format!(
            "Version {} is available. Open Settings → About to update.",
            info.version
        ),
    );
    let _ = app
        .notification()
        .builder()
        .title(crate::idioma::texto(
            "BrisaSync — atualização disponível",
            "BrisaSync — update available",
        ))
        .body(corpo)
        .show();
}

#[cfg(test)]
mod tests {
    use super::{deve_notificar, hora_de_verificar, INTERVALO};
    use std::time::{Duration, SystemTime};

    #[test]
    fn consulta_na_abertura_e_depois_uma_vez_por_dia() {
        let agora = SystemTime::now();
        assert!(hora_de_verificar(None, agora));
        assert!(!hora_de_verificar(
            Some(agora),
            agora + Duration::from_secs(3600)
        ));
        assert!(hora_de_verificar(Some(agora), agora + INTERVALO));
        // Relógio que voltou no tempo não trava a consulta para sempre.
        assert!(hora_de_verificar(Some(agora + INTERVALO), agora));
    }

    #[test]
    fn notifica_uma_vez_por_versao_e_respeita_o_ajuste() {
        assert!(deve_notificar(None, "1.2.0-beta.6", true));
        assert!(!deve_notificar(Some("1.2.0-beta.6"), "1.2.0-beta.6", true));
        assert!(!deve_notificar(
            Some("1.2.0-beta.6\n"),
            "1.2.0-beta.6",
            true
        ));
        assert!(deve_notificar(Some("1.2.0-beta.5"), "1.2.0-beta.6", true));
        assert!(!deve_notificar(None, "1.2.0-beta.6", false));
    }
}

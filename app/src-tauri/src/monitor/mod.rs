use crate::{
    commands::snapshot,
    models::now_ms,
    state::AppState,
    tray::Estado,
};
use serde_json::{json, Value};
use std::{
    sync::atomic::Ordering,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};

pub(crate) mod texto;

use texto::*;

/// Observa os jobs do rclone e mantém perfis, atividade e a UI atualizados.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tick(&app).await;
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

async fn tick(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.paused.load(Ordering::SeqCst) {
        let until = state.pause_until.load(Ordering::SeqCst);
        if until > 0 && now_ms() >= until {
            state.paused.store(false, Ordering::SeqCst);
            state.pause_until.store(0, Ordering::SeqCst);
            state
                .push_activity(
                    "info",
                    crate::idioma::texto("Pausa temporizada encerrada", "Timed pause ended"),
                    crate::idioma::texto(
                        "A sincronização automática foi retomada.",
                        "Automatic sync has resumed.",
                    ),
                    None,
                )
                .await;
            let _ = app.emit("sync://snapshot", snapshot(&state).await);
            let _ = app.emit("sync://changed", ());
        } else {
            set_status(app, Estado::Pausado, crate::idioma::texto("pausado", "paused"));
            return;
        }
    }
    if !state.rclone.is_running().await {
        set_status(app, Estado::Offline, crate::idioma::texto("motor parado", "engine stopped"));
        return;
    }

    // Nada em andamento: nenhuma chamada ao rclone, nenhum trabalho.
    let pending = state.pending_jobs().await;
    if pending.is_empty() {
        let tem_erro = {
            let perfis = state.profiles.lock().await;
            perfis.iter().any(|perfil| perfil.last_error.is_some())
        };
        if tem_erro {
            set_status(app, Estado::Erro, crate::idioma::texto("uma pasta falhou", "a folder failed"));
        } else {
            set_status(app, Estado::EmDia, crate::idioma::texto("tudo em dia", "all synced"));
        }
        return;
    }

    let snap = snapshot(&state).await;
    let _ = app.emit("sync://snapshot", snap.clone());
    let status_str = formatar_status_sincronizando(&snap);
    set_status(app, Estado::Sincronizando, &status_str);
    let (notify_enabled, auto_retry) = {
        let settings = state.settings.lock().await;
        (settings.notifications, settings.auto_retry)
    };

    for (job_id, record) in pending {
        let fetched = state
            .rclone
            .call("job/status", json!({ "jobid": job_id }), Duration::from_secs(5))
            .await
            .ok();

        let mut log_text = String::new();
        let (finished, success, error, moved) = match fetched {
            Some(status) => {
                // O bisync devolve o log da execução em `output.output`; é por ele
                // que sabemos se a verificação automática moveu algum arquivo.
                let log = status
                    .get("output")
                    .and_then(|output| output.get("output"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                log_text = log.to_string();
                (
                    status
                        .get("finished")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                    status
                        .get("success")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    status
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    moved_anything(log),
                )
            }
            None => {
                // O rclone pode descartar tarefas antigas; depois de algumas
                // tentativas seguidas desistimos em vez de ficar preso.
                if state.record_job_miss(job_id).await < 5 {
                    continue;
                }
                (
                    true,
                    false,
                    "não foi possível consultar o estado da tarefa".to_string(),
                    true,
                )
            }
        };

        if !finished {
            continue;
        }

        state
            .concluir_job(job_id, escritas_locais(&log_text))
            .await;

        let raw_error = clean_error(&error);
        let error = friendly_error(&raw_error);

        let mut caminhos = (String::new(), String::new());
        let mut conta = String::new();
        {
            let mut profiles = state.profiles.lock().await;
            if let Some(profile) = profiles.iter_mut().find(|item| item.id == record.profile_id) {
                caminhos = (profile.remote(), profile.local_path.clone());
                conta = profile.account.clone();
                if success {
                    profile.last_sync = Some(now_ms());
                    profile.last_error = None;
                    profile.resync_needed = false;
                    profile.deletes_blocked = false;
                    profile.filters_applied = Some(record.filtros.clone());
                } else {
                    profile.last_error = Some(if error.is_empty() {
                        "a sincronização falhou".to_string()
                    } else {
                        error.clone()
                    });
                    // "too many deletes" não é caso de --resync: o resync junta os
                    // dois lados e traria de volta justamente os arquivos que o
                    // usuário apagou. A pasta espera a escolha dele.
                    if barrou_exclusoes(&raw_error) {
                        profile.deletes_blocked = true;
                    } else if record.resync || needs_resync(&raw_error) {
                        // Além do pedido explícito do usuário, o rclone avisa
                        // quando a lista anterior sumiu e a próxima execução
                        // precisa de um --resync; sem isso a pasta falharia para
                        // sempre.
                        profile.resync_needed = true;
                    }
                }
            }
            state.save_profiles(&profiles);
        }

        // Conta OneDrive conectada sem `drive_id`: completa a configuração e deixa
        // a próxima execução ressincronizar, em vez de falhar para sempre.
        if !success && !conta.is_empty() && precisa_reparar_onedrive(&raw_error) {
            match crate::commands::completar_onedrive(&state, &conta).await {
                Ok(()) => {
                    let mut profiles = state.profiles.lock().await;
                    if let Some(profile) =
                        profiles.iter_mut().find(|item| item.id == record.profile_id)
                    {
                        profile.resync_needed = true;
                    }
                    state.save_profiles(&profiles);
                    state
                        .push_activity(
                            "account",
                            crate::idioma::texto(
                                "Conta OneDrive reconfigurada",
                                "OneDrive account reconfigured",
                            ),
                            &crate::idioma::escolhe(
                                format!(
                                    "{conta}: o drive foi escolhido; a próxima execução ressincroniza"
                                ),
                                format!(
                                    "{conta}: the drive was picked; the next run resyncs"
                                ),
                            ),
                            Some(&record.profile_id),
                        )
                        .await;
                    let _ = app.emit("sync://changed", ());
                }
                Err(error) => eprintln!("onedrive: reparo falhou: {error}"),
            }
        }

        let (kind, title) = if success {
            (
                "sync",
                crate::idioma::texto("Sincronização concluída", "Sync finished"),
            )
        } else {
            (
                "error",
                crate::idioma::texto("Falha na sincronização", "Sync failed"),
            )
        };
        let elapsed = now_ms().saturating_sub(record.started_at) / 1000;
        let nome = &record.profile_name;
        let detail = if success && elapsed >= 2 {
            crate::idioma::escolhe(
                format!("{nome} está em dia · {elapsed} s"),
                format!("{nome} is up to date · {elapsed} s"),
            )
        } else if success {
            crate::idioma::escolhe(
                format!("{nome} está em dia"),
                format!("{nome} is up to date"),
            )
        } else if error.is_empty() {
            crate::idioma::escolhe(
                format!("{nome} não sincronizou"),
                format!("{nome} did not sync"),
            )
        } else {
            format!("{nome}: {error}")
        };

        // Verificação automática que não moveu nada não polui a atividade nem
        // dispara notificação — o cartão da pasta e “última verificação” já
        // mostram que o app está acordado.
        let silencioso = success && !record.manual && !moved;

        if !silencioso {
            // Só faz sentido listar arquivos de uma execução que terminou bem;
            // numa falha a lista mostraria intenção, não resultado.
            let files = if success {
                file_changes(&log_text, &caminhos.0, &caminhos.1)
            } else {
                Vec::new()
            };
            state
                .push_activity_with_files(kind, title, &detail, Some(&record.profile_id), files)
                .await;
        }

        if notify_enabled && !silencioso {
            use tauri_plugin_notification::NotificationExt;
            let heading = if success {
                crate::idioma::texto(
                    "BrisaSync — sincronização concluída",
                    "BrisaSync — sync finished",
                )
            } else {
                crate::idioma::texto(
                    "BrisaSync — falha na sincronização",
                    "BrisaSync — sync failed",
                )
            };
            let _ = app
                .notification()
                .builder()
                .title(heading)
                .body(&detail)
                .show();
        }

        let used = state.attempts_used(&record.profile_id).await;
        if success {
            state.reset_attempts(&record.profile_id).await;
        } else if let Some((attempt, wait)) =
            crate::retry::next_attempt(false, &error, auto_retry, used)
        {
            // Falha transitória: repete sozinho, com espera crescente, sem passar de
            // MAX_ATTEMPTS para não mascarar um problema real.
            state.bump_attempt(&record.profile_id).await;
            state
                .push_activity(
                    "sync",
                    crate::idioma::texto("Nova tentativa agendada", "Retry scheduled"),
                    &{
                        let (nome, segundos, maximo) = (
                            &record.profile_name,
                            wait.as_secs(),
                            crate::retry::MAX_ATTEMPTS,
                        );
                        crate::idioma::escolhe(
                            format!(
                                "{nome} tenta de novo em {segundos} s (tentativa {attempt} de {maximo})"
                            ),
                            format!(
                                "{nome} retries in {segundos} s (attempt {attempt} of {maximo})"
                            ),
                        )
                    },
                    Some(&record.profile_id),
                )
                .await;
            schedule_retry(app, record.profile_id.clone(), wait);
        }
    }

    state.prune_jobs(12).await;
    // O snapshot move o cabeçalho; `sync://changed` é o que faz a janela reler
    // perfis e atividade. Sem ele a lista continuava mostrando “Sincronização
    // iniciada” e a pasta seguia marcada com o erro anterior.
    let _ = app.emit("sync://changed", ());
    let _ = app.emit("sync://snapshot", snapshot(&state).await);
}

/// Agenda uma nova tentativa do perfil. Revalida na hora de executar: o usuário
/// pode ter pausado o app, desativado ou removido a pasta durante a espera.
fn schedule_retry(app: &AppHandle, profile_id: String, wait: Duration) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(wait).await;
        let state = app.state::<AppState>();
        if state.paused.load(Ordering::SeqCst) {
            return;
        }
        let enabled = state
            .profiles
            .lock()
            .await
            .iter()
            .any(|profile| profile.id == profile_id && profile.enabled);
        if !enabled {
            return;
        }

        if let Err(error) = crate::commands::start_profile(&state, &profile_id, false).await {
            state
                .push_activity(
                    "error",
                    crate::idioma::texto("Não foi possível repetir", "Could not retry"),
                    &error.to_string(),
                    Some(&profile_id),
                )
                .await;
            let _ = app.emit("sync://changed", ());
        }
    });
}

/// Mostra o estado na dica da bandeja e no próprio ícone: quem olha o painel de
/// relance vê se está sincronizando, em dia ou com erro, sem abrir a janela.
fn set_status(app: &AppHandle, estado: Estado, status: &str) {
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(format!("BrisaSync — {status}")));
    }
    crate::tray::apply_estado(app, estado);
}

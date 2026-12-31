use crate::{
    commands::snapshot,
    cota::{self, Nivel},
    error::AppError,
    models::now_ms,
    models::Profile,
    state::{AppState, Conclusao, JobRecord, RodadaPerdida},
    tray::Estado,
};
use serde_json::{json, Value};
use std::{collections::HashSet, sync::atomic::Ordering, time::Duration};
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

/// A subida do motor para uma devolução, pedida de novo a cada tique.
static SUBINDO_O_MOTOR: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Faz `trabalho` se nenhum outro está em curso; `false` = já havia um.
async fn um_por_vez(
    trava: &tokio::sync::Mutex<()>,
    trabalho: impl std::future::Future<Output = ()>,
) -> bool {
    let Ok(_vez) = trava.try_lock() else {
        return false;
    };
    trabalho.await;
    true
}

async fn tick(app: &AppHandle) {
    let state = app.state::<AppState>();
    manutencao_diaria(app, &state).await;
    conferir_cotas_periodicamente(app, &state).await;
    // Vale também com o app pausado: é justamente a pausa que costuma pedir
    // a parada, e uma tarefa que não parou não pode ficar esquecida.
    if state.rclone.is_running().await {
        insistir_nas_paradas(app, &state).await;
    }
    if !retomar_pausa_vencida(app, &state).await {
        set_status(
            app,
            Estado::Pausado,
            crate::idioma::texto("pausado", "paused"),
        );
        return;
    }
    // Um daemon novo já de pé, mas com tarefas de uma geração anterior: os ids
    // delas não existem mais (ou, pior, foram reaproveitados por outra tarefa).
    // Geração lida ANTES de ver o daemon parado: um daemon novo que suba
    // depois (com uma rodada já registrada nele) tem geração maior e não entra.
    let vista = state.rclone.geracao();
    if state.rclone.is_running().await {
        reconciliar_jobs_orfaos(app, &state, vista.saturating_sub(1)).await;
    }
    if !state.rclone.is_running().await {
        // O daemon caiu (OOM, encerrado por fora) com tarefas ainda pendentes:
        // sem isto elas nunca mais seriam lidas e o autosync manteria os perfis
        // como ocupados para sempre. Encerra os órfãos e libera os perfis.
        reconciliar_jobs_orfaos(app, &state, vista).await;
        // Barrada, nenhuma rodada automática sobe o motor. A devolução de um backup
        // interrompido precisa dele e não espera.
        if state.condicoes.motivo_geral().is_some() {
            if crate::commands::ha_devolucao_a_tentar(&state) {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app.state::<AppState>();
                    um_por_vez(&SUBINDO_O_MOTOR, async {
                        let _ = state.rclone.ensure().await;
                    })
                    .await;
                });
            }
            mostrar_status_ocioso(app, &state).await;
            return;
        }
        set_status(
            app,
            Estado::Offline,
            crate::idioma::texto("motor parado", "engine stopped"),
        );
        return;
    }

    // Nada em andamento: nenhuma chamada ao rclone, nenhum trabalho.
    let pending = state.pending_jobs().await;
    if pending.is_empty() {
        if crate::commands::ha_devolucao_a_tentar(&state) {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>();
                if crate::commands::devolver_em_segundo_plano(&state).await {
                    let _ = app.emit("sync://changed", ());
                }
            });
        }
        mostrar_status_ocioso(app, &state).await;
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

    let mut concluidas = 0usize;
    let mut guardaram = false;
    for (job_id, record) in pending {
        let Some(resultado) = ler_tarefa(&state, job_id, record.geracao).await else {
            continue;
        };
        if !resultado.finished {
            continue;
        }
        let lixeira = record.lixeira.as_deref().map(std::path::Path::new);
        guardaram |= lixeira.is_some_and(|lixeira| lixeira.is_dir());
        // Se a tarefa foi parada enquanto o monitor a lia (pausa, pasta
        // editada ou desativada, atualização), o resultado é da configuração
        // antiga: não se aplica à pasta, mas o que ela moveu é registrado.
        match state
            .concluir_job(
                job_id,
                record.geracao,
                escritas_locais(&resultado.log),
                resultado.informado,
            )
            .await
        {
            Conclusao::Aplicar => {}
            Conclusao::Descartada => {
                registrar_rodada_descartada(&state, &record, Some(&resultado.log)).await;
                continue;
            }
            Conclusao::Nada => continue,
        }
        concluir_rodada(app, &state, &record, resultado, notify_enabled, auto_retry).await;
        concluidas += 1;
    }

    if guardaram {
        // Com a janela fechada ninguém mais varre a lixeira.
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            crate::commands::limpar_lixeira_local(&app.state::<AppState>()).await;
        });
    }

    state.prune_jobs(12).await;
    for evento in eventos_do_ciclo(concluidas) {
        if *evento == "sync://changed" {
            // `concluidas` diz à janela se vale a releitura pesada (contas e
            // varredura de conflitos) ou só a leve (perfis e atividade).
            let _ = app.emit(evento, serde_json::json!({ "concluidas": concluidas }));
        } else {
            let _ = app.emit(evento, snapshot(&state).await);
        }
    }
}

/// Intervalo entre as faxinas (lixeira local e lixeira da nuvem, com os backups de envio).
const INTERVALO_DA_FAXINA_MS: u64 = 24 * 60 * 60 * 1000;

/// Última faxina (ms) de cada tipo. Só em memória: ao reabrir o app ela roda
/// de novo, o que é inofensivo (as duas são idempotentes).
static ULTIMA_FAXINA_LOCAL: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);
static ULTIMA_FAXINA_NUVEM: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);

/// Já passou o intervalo desde a última vez?
pub(crate) fn faxina_vencida(ultima_ms: Option<u64>, agora_ms: u64, intervalo_ms: u64) -> bool {
    ultima_ms.is_none_or(|ultima| agora_ms.saturating_sub(ultima) >= intervalo_ms)
}

/// Marca a faxina como feita agora, se estava vencida. `true` = quem chamou
/// deve fazê-la.
fn reservar_faxina(trava: &std::sync::Mutex<Option<u64>>, agora_ms: u64) -> bool {
    reservar_a_cada(trava, agora_ms, INTERVALO_DA_FAXINA_MS)
}

fn reservar_a_cada(
    trava: &std::sync::Mutex<Option<u64>>,
    agora_ms: u64,
    intervalo_ms: u64,
) -> bool {
    let Ok(mut ultima) = trava.lock() else {
        return false;
    };
    if !faxina_vencida(*ultima, agora_ms, intervalo_ms) {
        return false;
    }
    *ultima = Some(agora_ms);
    true
}

/// Uma vez por dia: expira a lixeira local (sem precisar abrir a tela) e poda
/// os backups de arquivos sobrescritos por envio na nuvem. Em tarefa própria
/// para não atrasar o monitor.
async fn manutencao_diaria(app: &AppHandle, state: &AppState) {
    let agora = now_ms();
    // A vaga do dia é reservada antes de rodar: melhor-esforço, e uma falha só
    // é repetida no dia seguinte (ou ao reabrir o app).
    if reservar_faxina(&ULTIMA_FAXINA_LOCAL, agora) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            crate::commands::limpar_lixeira_local(&state).await;
        });
    }
    // A poda da nuvem usa o daemon: não o liga só para isso.
    if state.rclone.is_running().await && reservar_faxina(&ULTIMA_FAXINA_NUVEM, agora) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            // Todas as contas conectadas, não só as com pasta: uma conta cuja
            // pasta foi removida ainda guarda a lixeira dela e backups de envio.
            let contas = match crate::commands::dump_da_configuracao(&state).await {
                Ok(dump) => crate::commands::contas_do_dump(dump),
                Err(erro) => {
                    eprintln!("backups de envio: não foi possível listar as contas: {erro}");
                    return;
                }
            };
            for conta in contas {
                crate::commands::podar_lixeiras_da_conta(&state, &conta.name, &conta.provider)
                    .await;
            }
        });
    }
}

/// Espera mínima para repetir uma conferência que não leu conta nenhuma.
const ESPERA_SEM_CONFERENCIA_MS: u64 = 15 * 60 * 1000;

/// A conferência não leu conta nenhuma: ela volta a vencer depois da espera
/// mínima, em vez de só no próximo intervalo de 6 h.
fn devolver_vaga(trava: &std::sync::Mutex<Option<u64>>, agora_ms: u64) {
    if let Ok(mut ultima) = trava.lock() {
        *ultima = Some(agora_ms.saturating_sub(cota::INTERVALO_MS - ESPERA_SEM_CONFERENCIA_MS));
    }
}

static ULTIMA_CONFERENCIA_DE_COTA: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);

/// A cada 6 h, avisa das contas com a nuvem quase cheia. Só com o motor já
/// ligado, e em tarefa própria para não atrasar o monitor.
async fn conferir_cotas_periodicamente(app: &AppHandle, state: &AppState) {
    if !state.rclone.is_running().await
        || !reservar_a_cada(&ULTIMA_CONFERENCIA_DE_COTA, now_ms(), cota::INTERVALO_MS)
    {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if !conferir_cotas(&app).await {
            devolver_vaga(&ULTIMA_CONFERENCIA_DE_COTA, now_ms());
        }
    });
}

/// `false` quando nenhuma conta foi lida (lista indisponível, manutenção, rede).
async fn conferir_cotas(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let contas = match crate::commands::list_accounts_inner(&state).await {
        Ok(contas) => contas,
        Err(erro) => {
            eprintln!("cota: não foi possível listar as contas: {erro}");
            return false;
        }
    };
    let nomes: Vec<&str> = contas.iter().map(|conta| conta.name.as_str()).collect();
    state.manter_niveis_de_cota(&nomes).await;
    let mut conferiu = false;
    for conta in &contas {
        // A consulta não pode religar um motor parado de propósito.
        if state.saindo.load(Ordering::SeqCst)
            || state.em_manutencao.load(Ordering::SeqCst)
            || !state.rclone.is_running().await
        {
            break;
        }
        let leitura = crate::commands::cota_para_aviso(&state, conta).await;
        conferiu |= leitura.error.is_none();
        let Some((nivel, pct)) = state.anotar_cota(&leitura).await else {
            continue;
        };
        let detalhe = detalhe_da_cota(&conta.name, nivel, pct);
        state
            .push_activity(
                "info",
                crate::idioma::texto("Nuvem quase cheia", "Cloud almost full"),
                &detalhe,
                None,
            )
            .await;
        if state.settings.lock().await.notifications {
            mostrar_notificacao(
                app,
                crate::idioma::texto(
                    "BrisaSync — nuvem quase cheia",
                    "BrisaSync — cloud almost full",
                ),
                &detalhe,
            );
        }
        let _ = app.emit("sync://changed", serde_json::json!({ "concluidas": 0 }));
    }
    conferiu
}

fn detalhe_da_cota(conta: &str, nivel: Nivel, pct: u64) -> String {
    if nivel == Nivel::Critica {
        crate::idioma::escolhe(
            format!("{conta}: {pct}% do espaço usado. Libere espaço para os envios não pararem."),
            format!("{conta}: {pct}% of the space used. Free up space so uploads do not stop."),
        )
    } else {
        crate::idioma::escolhe(
            format!("{conta}: {pct}% do espaço usado."),
            format!("{conta}: {pct}% of the space used."),
        )
    }
}

/// Eventos que um ciclo com tarefa em andamento deve emitir. O snapshot move o
/// cabeçalho sempre; `sync://changed` faz a janela reler perfis, atividade,
/// contas (`rclone config dump`) e varrer conflitos, então só vale quando algo
/// terminou. Sem esta trava, uma rodada longa disparava tudo isso a cada 2 s.
/// Só conta a tarefa que o próprio monitor concluiu: a já parada por fora foi
/// tratada (e anunciada) por quem a parou.
pub(crate) fn eventos_do_ciclo(concluidas: usize) -> &'static [&'static str] {
    if concluidas == 0 {
        &["sync://snapshot"]
    } else {
        &["sync://changed", "sync://snapshot"]
    }
}

/// A pausa temporizada venceu e pode acabar? Nunca durante a atualização:
/// a pausa é dela até ela terminar ou devolver o estado anterior.
fn pausa_deve_acabar(pausado: bool, ate: u64, agora: u64, em_manutencao: bool) -> bool {
    pausado && !em_manutencao && ate != 0 && agora >= ate
}

/// Encerra uma pausa temporizada que venceu. Devolve `false` se o app segue
/// pausado (ou em manutenção).
async fn retomar_pausa_vencida(app: &AppHandle, state: &AppState) -> bool {
    let decidir = || {
        let pausado = state.paused.load(Ordering::SeqCst);
        let em_manutencao = state.em_manutencao.load(Ordering::SeqCst);
        let acabar = pausa_deve_acabar(
            pausado,
            state.pause_until.load(Ordering::SeqCst),
            now_ms(),
            em_manutencao,
        );
        (pausado || em_manutencao, acabar)
    };
    let (suspenso, acabar) = decidir();
    if !suspenso {
        return true;
    }
    if !acabar {
        return false;
    }
    // Só quando vai retomar toma a admissão e decide de novo, como `set_paused`:
    // não intercala com o início da manutenção, e o tique comum não espera trava.
    let admissao = state.admissao.lock().await;
    if !decidir().1 {
        return false;
    }
    state.paused.store(false, Ordering::SeqCst);
    state.pause_until.store(0, Ordering::SeqCst);
    drop(admissao);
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
    let _ = app.emit("sync://snapshot", snapshot(state).await);
    let _ = app.emit("sync://changed", ());
    // Sem isto a pausa acabava, mas as pastas só voltavam no próximo agendamento.
    crate::commands::disparar_retomada(app, state);
    true
}

/// A bandeja só mostra erro de pasta ativa: uma desativada não sincroniza e o
/// aviso dela não se resolveria sozinho.
pub(crate) fn ha_erro_visivel(perfis: &[Profile]) -> bool {
    perfis
        .iter()
        .any(|perfil| perfil.enabled && perfil.last_error.is_some())
}

/// Sem tarefa rodando: a bandeja diz se alguma pasta ficou com erro.
async fn mostrar_status_ocioso(app: &AppHandle, state: &AppState) {
    let tem_erro = ha_erro_visivel(&state.profiles.lock().await);
    if tem_erro {
        set_status(
            app,
            Estado::Erro,
            crate::idioma::texto("uma pasta falhou", "a folder failed"),
        );
    } else if let Some(motivo) = state.condicoes.motivo_geral() {
        set_status(app, Estado::Parado, motivo.texto());
    } else {
        set_status(
            app,
            Estado::EmDia,
            crate::idioma::texto("tudo em dia", "all synced"),
        );
    }
}

/// O daemon do rclone caiu com tarefas ainda pendentes. Elas pertenciam a essa
/// "geração" do daemon e nunca mais seriam lidas; o autosync manteria os perfis
/// como ocupados para sempre. Marca cada órfão como concluído (interrompido),
/// registra o erro e libera o perfil. A recuperação é do autosync: o próximo
/// `start` religa o daemon (`ensure`) e limpa a trava `.lck` que ficou.
///
/// Só reconcilia as tarefas de geração `<= ate`, cujo daemon já se sabe morto:
/// a do daemon vivo e a de um daemon que subiu depois da checagem ficam.
async fn reconciliar_jobs_orfaos(app: &AppHandle, state: &AppState, ate: u64) {
    let pendentes: Vec<_> = state
        .pending_jobs()
        .await
        .into_iter()
        .filter(|(_, record)| record.geracao <= ate)
        .collect();
    if pendentes.is_empty() {
        return;
    }
    for (job_id, record) in pendentes {
        // Só quem conclui dá o desfecho: se um daemon novo reaproveitou a id
        // entre a coleta e aqui, `registrar_job` já o deu (via
        // `depois_do_registro`) e o registro desta cópia não existe mais.
        if state.concluir_se_pendente(job_id, record.geracao).await {
            desfecho_de_orfao(state, &record).await;
        }
    }
    let _ = app.emit("sync://changed", ());
    let _ = app.emit("sync://snapshot", snapshot(state).await);
}

/// Rodada que o app parou (pausa, pasta editada, atualização) ou perdeu (motor
/// caído), sem aplicar o resultado à pasta. O que ela já copiou ou apagou
/// aconteceu: sem guardar os arquivos da fila dela, a rodada seguinte
/// encontra os dois lados iguais ("No changes found") e o movimento some da
/// atividade. Guarda a fila (ou nada, sem log) para a próxima rodada da pasta
/// registrar, que confere o que de fato ficou feito.
pub(crate) async fn registrar_rodada_descartada(
    state: &AppState,
    record: &JobRecord,
    log: Option<&str>,
) {
    state.cota_mudou(&record.alvo.0);
    if let Some(copiados) = crate::commands::tirar_copia(state, record) {
        // Aqui não é intenção: o rclone disse que copiou, ou que não copiou nada.
        if let Some(copiados) = copiados {
            state.guardar_rodada_perdida(&record.profile_id, copiados);
        }
        return;
    }
    let fila = log
        .filter(|log| !log.trim().is_empty())
        .map(|log| file_changes(log, &record.alvo.0, &record.alvo.1));
    match fila {
        // Leu o log e a fila estava vazia: a rodada parou antes de mover algo.
        Some(fila) if fila.files.is_empty() => {}
        Some(fila) => state.guardar_rodada_perdida(
            &record.profile_id,
            RodadaPerdida {
                files: fila.files,
                omitidos: fila.omitidos,
            },
        ),
        // Sem log: não dá para saber o que ela moveu; a próxima rodada conta.
        None => state.guardar_rodada_perdida(&record.profile_id, RodadaPerdida::default()),
    }
}

/// O que acontece com a pasta de uma tarefa órfã (daemon trocado ou caído):
/// grava o erro nela e registra na atividade. Quem chama já a deu como
/// concluída (ou a tirou do mapa).
pub(crate) async fn desfecho_de_orfao(state: &AppState, record: &JobRecord) {
    // O que ela moveu antes de o motor cair só aparece na próxima rodada.
    registrar_rodada_descartada(state, record, None).await;
    // O app já tinha pedido a parada: o daemon ter caído só a confirma.
    if record.parada_pedida {
        return;
    }
    {
        let mut profiles = state.profiles.lock().await;
        if let Some(profile) = profiles.iter_mut().find(|p| p.id == record.profile_id) {
            profile.last_error = Some(
                crate::idioma::texto(
                    "o motor de sincronização parou no meio da sincronização",
                    "the sync engine stopped mid-sync",
                )
                .to_string(),
            );
            profile.last_error_code = Some("motor_parou".to_string());
        }
        if let Err(erro) = state.save_profiles(&profiles) {
            eprintln!("monitor: não foi possível salvar as pastas: {erro}");
        }
    }
    state
        .push_activity(
            "error",
            crate::idioma::texto("Sincronização interrompida", "Sync interrupted"),
            crate::idioma::texto(
                "o motor parou antes de terminar; será tentada de novo",
                "the engine stopped before finishing; it will be retried",
            ),
            Some(&record.profile_id),
        )
        .await;
}

/// Tarefas cuja parada o rclone ainda não confirmou: repete o pedido. Quando
/// ele confirma (ou a tarefa já terminou), ela sai da lista de ativas sem que
/// o resultado seja aplicado.
async fn insistir_nas_paradas(app: &AppHandle, state: &AppState) {
    let ids = state.paradas_pendentes().await;
    if ids.is_empty() {
        return;
    }
    let total = ids.len();
    let falhas = crate::commands::parar_tarefas_em(state, ids, Duration::ZERO).await;
    let soltou = falhas > 0 && crate::commands::soltar_motor_preso(state).await;
    if falhas < total || soltou {
        let _ = app.emit("sync://changed", ());
        let _ = app.emit("sync://snapshot", snapshot(state).await);
    }
}

/// O que `job/status` disse de uma tarefa.
pub(crate) struct Resultado {
    pub(crate) finished: bool,
    pub(crate) success: bool,
    pub(crate) error: String,
    pub(crate) moved: bool,
    pub(crate) log: String,
    /// Arquivos na lista da pasta ao fim de uma rodada boa (`None` = não deu
    /// para ler).
    pub(crate) itens: Option<u64>,
    /// O próprio rclone disse que a tarefa terminou. `false` = o app deduziu.
    pub(crate) informado: bool,
}

/// O log do motor é um só, e na ressincronização é a linha de cada cópia que conta o
/// que a pasta recebeu. Se houve cópia da aba Arquivos ou entre nuvens no meio, só
/// valem as dos arquivos que estão mesmo na pasta: o que a ressincronização copiou
/// está. Fica a coincidência de um arquivo alheio com o mesmo caminho relativo, que
/// a lista mostra como se fosse dela; nas outras rodadas isso não acontece, porque a
/// linha de fila traz o caminho inteiro.
async fn tirar_copias_alheias(state: &AppState, tarefa: (u64, u64), status: &mut Value) {
    if status["finished"].as_bool() != Some(true) {
        return;
    }
    let Some(record) = state.registro_do_job(tarefa.0, tarefa.1).await else {
        return;
    };
    if !record.resync || !state.transferiu_desde(record.started_at) {
        return;
    }
    let Some(log) = status.pointer("/output/output").and_then(Value::as_str) else {
        return;
    };
    let (log, raiz) = (log.to_string(), std::path::PathBuf::from(&record.alvo.1));
    let limpo = tokio::task::spawn_blocking(move || {
        texto::sem_copias_alheias(&log, |nome| {
            // Com um símbolo destes, o nome no disco pode ser outro (`links::jeitos`).
            nome.contains(|c| matches!(c, '\u{201b}' | '\u{2400}'..='\u{2421}'))
                || std::fs::symlink_metadata(raiz.join(nome)).is_ok()
        })
    });
    let prazo = Duration::from_secs(20);
    if let Ok(Ok(limpo)) = tokio::time::timeout(prazo, limpo).await {
        status["output"]["output"] = Value::String(limpo);
    }
}

/// Lê o estado de uma tarefa no rclone. `None` = não deu para ler agora; tenta
/// de novo no próximo tique (até desistir, ver abaixo).
pub(crate) async fn ler_tarefa(state: &AppState, job_id: u64, geracao: u64) -> Option<Resultado> {
    // Do daemon da tarefa: num daemon novo a mesma id seria de outra rodada.
    // Daemon trocado = erro aqui; a reconciliação de órfãos cuida dela.
    let fetched = state
        .rclone
        .call_na_geracao(
            geracao,
            "job/status",
            json!({ "jobid": job_id }),
            Duration::from_secs(5),
        )
        .await;

    match fetched {
        Ok(mut status) => {
            tirar_copias_alheias(state, (job_id, geracao), &mut status).await;
            // Leitura boa: zera o contador de falhas seguidas; senão timeouts
            // espaçados (intercalados com leituras normais) somariam até o
            // limite e encerrariam uma tarefa que ainda está rodando.
            state.reset_job_miss(job_id, geracao).await;
            // O bisync devolve o log da execução em `output.output`; é por ele
            // que sabemos se a verificação automática moveu algum arquivo.
            let log = status
                .get("output")
                .and_then(|output| output.get("output"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let finished = status
                .get("finished")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            // Tarefa terminada: o grupo de estatísticas dela sairia somado no
            // `core/stats` de `snapshot` (o rclone não o apaga), e a próxima
            // rodada já começaria com a barra adiantada. O `job/status` não
            // depende dele.
            let backup_copiou =
                crate::commands::anotar_tarefa(state, (job_id, geracao), &status).await;
            if finished {
                if backup_copiou.is_none() {
                    crate::commands::completar_guarda(state, (job_id, geracao), &status).await;
                    crate::volume::contar_rodada(state, (job_id, geracao), &status).await;
                }
                if let Some(grupo) = status.get("group").and_then(Value::as_str) {
                    state
                        .rclone
                        .descartar_estatisticas(Some(geracao), grupo)
                        .await;
                }
            }
            let success = status
                .get("success")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let lista = status
                .pointer("/output/listing1")
                .and_then(Value::as_str)
                .filter(|_| finished && success)
                .map(std::path::PathBuf::from);
            let itens = match lista {
                // Ler o arquivo é E/S que bloqueia.
                Some(lista) => tokio::task::spawn_blocking(move || {
                    crate::exclusoes::contar_itens_da_lista(&lista)
                })
                .await
                .ok()
                .flatten(),
                None => None,
            };
            Some(Resultado {
                finished,
                success,
                error: status
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                moved: backup_copiou.unwrap_or_else(|| moved_anything(log)),
                log: log.to_string(),
                itens,
                informado: true,
            })
        }
        Err(erro) => {
            // A tarefa deixou de existir no rclone (daemon reiniciou, ou o rclone
            // descartou a tarefa antiga): só aí a rodada de fato acabou.
            if job_inexistente(&erro) {
                return Some(Resultado {
                    finished: true,
                    success: false,
                    error: "a tarefa não está mais no motor de sincronização".to_string(),
                    moved: true,
                    log: String::new(),
                    itens: None,
                    // O rclone só esquece tarefa terminada, e sem parada pedida o
                    // que ela gravou vale.
                    informado: true,
                });
            }
            // Falha de transporte (timeout, daemon ocupado): estado desconhecido.
            // Tenta de novo nos próximos tiques; só desiste após várias seguidas,
            // em vez de confundir uma consulta que falhou com o fim da tarefa.
            if state.record_job_miss(job_id, geracao).await < MAX_LEITURAS_FALHAS {
                return None;
            }
            // Daemon vivo mas lento (disco ocupado, rodada enorme): a tarefa
            // provavelmente segue rodando. Dar a rodada por perdida faria o
            // próximo disparo bater na trava do bisync. Só desiste de vez se
            // o processo morreu.
            if state.rclone.is_running().await {
                state.reset_job_miss(job_id, geracao).await;
                avisar_daemon_lento(state, job_id, geracao).await;
                return None;
            }
            Some(Resultado {
                finished: true,
                success: false,
                error: crate::idioma::texto(
                    "não foi possível consultar o estado da tarefa",
                    "could not check the job status",
                )
                .to_string(),
                moved: true,
                log: String::new(),
                itens: None,
                informado: false,
            })
        }
    }
}

/// Leituras seguidas de `job/status` que podem falhar antes de olhar se o
/// daemon ainda está vivo.
const MAX_LEITURAS_FALHAS: u32 = 5;

/// Tarefas `(geracao, id)` cujo atraso do daemon já foi avisado na atividade.
static AVISOS_DE_DAEMON_LENTO: std::sync::Mutex<Option<HashSet<(u64, u64)>>> =
    std::sync::Mutex::new(None);

const AVISOS_LEMBRADOS: usize = 64;

/// `true` só na primeira vez que a tarefa `(geracao, id)` é vista.
fn primeiro_aviso_de_daemon_lento(geracao: u64, job_id: u64) -> bool {
    AVISOS_DE_DAEMON_LENTO
        .lock()
        .map(|mut avisados| {
            let avisados = avisados.get_or_insert_with(HashSet::new);
            // No pior caso, um aviso se repete.
            if avisados.len() >= AVISOS_LEMBRADOS {
                avisados.clear();
            }
            avisados.insert((geracao, job_id))
        })
        .unwrap_or(false)
}

/// Registra uma vez por tarefa que o daemon está vivo mas não responde.
/// `geracao` é a do daemon em que a tarefa foi lida (a de `ler_tarefa`), não a
/// atual: se o daemon foi reiniciado no meio, a chave seria de outra tarefa.
async fn avisar_daemon_lento(state: &AppState, job_id: u64, geracao: u64) {
    if !primeiro_aviso_de_daemon_lento(geracao, job_id) {
        return;
    }
    let perfil = state
        .jobs
        .lock()
        .await
        .get(&job_id)
        .map(|record| record.profile_id.clone());
    state
        .push_activity(
            "info",
            crate::idioma::texto("Motor lento para responder", "Engine slow to respond"),
            crate::idioma::texto(
                "o motor de sincronização não respondeu ao consultar a tarefa, mas segue ativo; o app continua esperando",
                "the sync engine did not answer a status check but is still running; the app keeps waiting",
            ),
            perfil.as_deref(),
        )
        .await;
}

/// `true` quando o erro do `job/status` indica que a tarefa não existe mais no
/// rclone — diferente de uma falha de transporte, que é temporária. O rclone
/// responde com `job not found`; `mensagem_de_erro_rc` preserva esse texto.
fn job_inexistente(erro: &AppError) -> bool {
    erro.message.to_ascii_lowercase().contains("not found")
}

/// Uma tarefa terminou: atualiza a pasta, conserta o OneDrive se for o caso,
/// registra na atividade, notifica e agenda nova tentativa se couber.
async fn concluir_rodada(
    app: &AppHandle,
    state: &AppState,
    record: &JobRecord,
    resultado: Resultado,
    notify_enabled: bool,
    auto_retry: bool,
) {
    let Resultado {
        success,
        error,
        moved,
        log,
        itens,
        ..
    } = resultado;
    // "bisync aborted" sozinho não diz a causa: junta o motivo do log.
    let (raw_error, error) = erros_da_rodada(record, &error, &log);

    // Rodada de configuração antiga: nada dela (atividade, aviso, nova
    // tentativa) pode recair sobre a pasta editada.
    let Some(Gravado {
        caminhos,
        conta,
        novidade,
        aviso,
    }) = atualizar_perfil(state, record, success, &raw_error, &error, itens).await
    else {
        return;
    };

    // Conta OneDrive conectada sem `drive_id`: completa a configuração e deixa
    // a próxima execução ressincronizar, em vez de falhar para sempre.
    if !success && !conta.is_empty() && precisa_reparar_onedrive(&raw_error) {
        reparar_onedrive(app, state, record, &conta).await;
    }

    // Token recusado: pode ser uma conta OneDrive antiga ainda sem o
    // `client_id` do app. O reparo só mexe nas contas OneDrive que precisam
    // dele e roda em tarefa própria, no máximo a cada 10 minutos.
    if !success && falha_de_token(&raw_error) {
        reparar_contas_em_segundo_plano(app);
    }

    // Rodada boa: hora de podar a lixeira da nuvem desta pasta (no máximo uma
    // vez por dia). Em tarefa própria para não atrasar o monitor.
    if success && !conta.is_empty() {
        let app = app.clone();
        let profile_id = record.profile_id.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            crate::commands::podar_lixeira_da_nuvem(&state, &conta, &profile_id).await;
        });
    }

    let detail = detalhe_da_rodada(record, success, (aviso.as_deref(), novidade), &error);

    // Um backup que falha de novo pelo mesmo motivo já está avisado na pasta.
    let moved = Movimento {
        moveu: moved,
        incompleta: success && aviso.is_some(),
        novidade,
    };
    let silencioso =
        !registrar_na_atividade(state, record, success, moved, &log, &detail, &caminhos).await;

    if notify_enabled && !silencioso {
        let titulo = if success && aviso.is_some() {
            crate::idioma::texto(
                "BrisaSync — backup incompleto",
                "BrisaSync — backup incomplete",
            )
        } else {
            titulo_da_notificacao(record.modo.e_backup(), success)
        };
        mostrar_notificacao(app, titulo, &detail);
    }

    // O texto de um backup pode trazer um nome de arquivo que imite um erro.
    let causa = if record.modo.e_backup() {
        &raw_error
    } else {
        &error
    };
    agendar_repeticao(app, state, record, success, causa, auto_retry).await;
}

/// O erro que diz a causa e o que se mostra. O de um backup é classificado sem o
/// caminho do arquivo, mas, desconhecido, aparece inteiro.
fn erros_da_rodada(record: &JobRecord, erro: &str, log: &str) -> (String, String) {
    let bruto = erro_da_rodada(erro, log);
    if !record.modo.e_backup() {
        let amigavel = friendly_error(&bruto);
        return (bruto, amigavel);
    }
    let causa = crate::commands::sem_caminhos(&bruto, None, &record.alvo.1);
    let amigavel = match friendly_error(&causa) {
        igual if igual == causa => bruto,
        conhecido => conhecido,
    };
    (causa, amigavel)
}

/// O que torna a rodada digna de uma linha na atividade.
struct Movimento {
    moveu: bool,
    /// Terminou bem, mas deixou algo de fora.
    incompleta: bool,
    /// O erro que ela deixou na pasta não estava lá antes.
    novidade: bool,
}

/// Põe a rodada na atividade. `false` = não havia o que contar.
async fn registrar_na_atividade(
    state: &AppState,
    record: &JobRecord,
    success: bool,
    Movimento {
        moveu,
        incompleta,
        novidade,
    }: Movimento,
    log: &str,
    detail: &str,
    caminhos: &(String, String),
) -> bool {
    // A que falhou pode ter movido parte.
    if moveu || !success {
        state.cota_mudou(&record.alvo.0);
    }
    // A rodada anterior desta pasta terminou sem registro (parada no meio,
    // motor caído): o que ela copiou entra agora, somado ao desta.
    let perdida = state.tirar_rodada_perdida(&record.profile_id);
    let de_backup = crate::commands::tirar_copia(state, record);

    // Verificação automática que não moveu nada não polui a atividade nem
    // dispara notificação — o cartão da pasta e “última verificação” já
    // mostram que o app está acordado. Depois de uma rodada perdida, registra
    // sempre: ela pode ter feito o trabalho que esta encontrou pronto.
    let nada_novo = if success {
        !moveu && perdida.is_none() && !(novidade && incompleta)
    } else {
        de_backup.is_some() && !novidade
    };
    let silencioso = nada_novo && !record.manual;
    if silencioso && !success {
        // O que ela copiou aparece na próxima que tiver o que contar.
        for perdida in perdida.into_iter().chain(de_backup.flatten()) {
            state.guardar_rodada_perdida(&record.profile_id, perdida);
        }
        return false;
    }

    if !silencioso {
        let (kind, title) = match (success, de_backup.is_some()) {
            (true, false) => (
                "sync",
                crate::idioma::texto("Sincronização concluída", "Sync finished"),
            ),
            (true, true) if incompleta && novidade => (
                "error",
                crate::idioma::texto("Backup incompleto", "Backup incomplete"),
            ),
            (true, true) => (
                "sync",
                crate::idioma::texto("Backup concluído", "Backup finished"),
            ),
            (false, false) => (
                "error",
                crate::idioma::texto("Falha na sincronização", "Sync failed"),
            ),
            (false, true) => (
                "error",
                crate::idioma::texto("Falha no backup", "Backup failed"),
            ),
        };
        // Só faz sentido listar arquivos de uma execução que terminou bem;
        // numa falha a lista mostraria intenção, não resultado.
        let rodada = if success {
            let mut total = perdida.unwrap_or_default();
            total.somar(de_backup.map(Option::unwrap_or_default).unwrap_or_else(|| {
                let desta = file_changes(log, &caminhos.0, &caminhos.1);
                RodadaPerdida {
                    files: desta.files,
                    omitidos: desta.omitidos,
                }
            }));
            total.limitar(LIMITE_DE_NOMES);
            total
        } else {
            // Numa falha a lista mostraria intenção, não resultado; a rodada
            // perdida espera a próxima que terminar bem, e o que um backup que
            // falhou chegou a copiar também.
            for perdida in perdida.into_iter().chain(de_backup.flatten()) {
                state.guardar_rodada_perdida(&record.profile_id, perdida);
            }
            RodadaPerdida::default()
        };
        state
            .push_activity_completa(
                kind,
                title,
                detail,
                Some(&record.profile_id),
                rodada.files,
                rodada.omitidos,
            )
            .await;
    }
    !silencioso
}

/// Prazos de `aplicar_se_terminou`: quem pausa ou sai do app espera por eles.
const PRAZO_DA_CONSULTA_DO_FIM: Duration = Duration::from_secs(1);
const PRAZO_DA_LEITURA_DO_FIM: Duration = Duration::from_secs(2);

/// Antes de pedir a parada de uma tarefa: se ela já tinha terminado, ninguém a
/// interrompeu, e o resultado dela (bom ou ruim) vale como o que o tique do
/// monitor leria. `false` = está rodando, já foi parada ou não deu para saber no
/// prazo: siga com a parada.
///
/// Sem notificação, nova tentativa nem faxina: quem para a tarefa está pausando,
/// saindo ou mexendo na pasta.
pub(crate) async fn aplicar_se_terminou(state: &AppState, job_id: u64, geracao: u64) -> bool {
    let Some(record) = state.registro_do_job(job_id, geracao).await else {
        return false;
    };
    if record.done || record.parada_pedida {
        return false;
    }
    // Pasta mexida durante a rodada: o resultado é da configuração antiga, e
    // aplicá-lo apagaria a ressincronização que a edição pediu.
    let mexida = state.profiles.lock().await.iter().any(|profile| {
        profile.id == record.profile_id
            && ((profile.resync_needed && !record.resync && !record.modo.e_backup())
                || (profile.remote(), profile.local_path.clone()) != record.alvo)
    });
    if mexida {
        return false;
    }
    let consulta = state.rclone.call_na_geracao(
        geracao,
        "job/status",
        json!({ "jobid": job_id }),
        PRAZO_DA_CONSULTA_DO_FIM,
    );
    if !consulta
        .await
        .is_ok_and(|status| status["finished"].as_bool() == Some(true))
    {
        return false;
    }
    let leitura = ler_tarefa(state, job_id, geracao);
    let resultado = match tokio::time::timeout(PRAZO_DA_LEITURA_DO_FIM, leitura).await {
        Ok(Some(resultado)) if resultado.finished && resultado.informado => resultado,
        _ => return false,
    };
    let Resultado {
        success,
        error,
        moved,
        log,
        itens,
        ..
    } = resultado;
    match state
        .concluir_job(job_id, geracao, escritas_locais(&log), true)
        .await
    {
        Conclusao::Aplicar => {}
        // Outro pedido de parada chegou antes: na dúvida, foi parada.
        Conclusao::Descartada => {
            registrar_rodada_descartada(state, &record, Some(&log)).await;
            return true;
        }
        Conclusao::Nada => return true,
    }
    let (bruto, error) = erros_da_rodada(&record, &error, &log);
    if let Some(Gravado {
        caminhos,
        novidade,
        aviso,
        ..
    }) = atualizar_perfil(state, &record, success, &bruto, &error, itens).await
    {
        if success {
            state.reset_attempts(&record.profile_id).await;
        }
        let detail = detalhe_da_rodada(&record, success, (aviso.as_deref(), novidade), &error);
        let moved = Movimento {
            moveu: moved,
            incompleta: success && aviso.is_some(),
            novidade,
        };
        registrar_na_atividade(state, &record, success, moved, &log, &detail, &caminhos).await;
    }
    true
}

/// O que ficou gravado na pasta depois de uma rodada.
struct Gravado {
    /// (nuvem, local), para a atividade.
    caminhos: (String, String),
    /// Para o reparo do OneDrive.
    conta: String,
    /// O erro dela mudou.
    novidade: bool,
    /// O que um backup não conseguiu copiar, também quando terminou bem.
    aviso: Option<String>,
}

/// Grava o resultado na pasta.
async fn atualizar_perfil(
    state: &AppState,
    record: &JobRecord,
    success: bool,
    raw_error: &str,
    error: &str,
    itens: Option<u64>,
) -> Option<Gravado> {
    let mut profiles = state.profiles.lock().await;
    // Pasta removida durante a rodada: não há onde gravar, e atividade, aviso
    // ou nova tentativa seriam de uma pasta que não existe mais.
    let profile = profiles
        .iter_mut()
        .find(|item| item.id == record.profile_id)?;
    let caminhos = (profile.remote(), profile.local_path.clone());
    let conta = profile.account.clone();
    let antes = profile.last_error.clone();
    if !aplicar_resultado(profile, record, success, raw_error, error, itens) {
        return None;
    }
    let aviso = crate::commands::aviso_da_rodada(state, record).map(|(texto, codigo)| {
        profile.last_error = Some(texto.clone());
        profile.last_error_code = Some(codigo).filter(|codigo| !codigo.is_empty());
        texto
    });
    let novidade = profile.last_error != antes;
    if let Err(erro) = state.save_profiles(&profiles) {
        eprintln!("monitor: não foi possível salvar as pastas: {erro}");
    }
    Some(Gravado {
        caminhos,
        conta,
        novidade,
        aviso,
    })
}

/// Aplica o resultado de uma rodada à pasta. Se o usuário trocou conta ou
/// caminhos enquanto a rodada corria, o resultado pertence à configuração
/// antiga: gravá-lo apagaria o `resync_needed` (e fixaria `filters_applied`)
/// de uma configuração que nunca sincronizou.
pub(crate) fn aplicar_resultado(
    profile: &mut Profile,
    record: &JobRecord,
    success: bool,
    raw_error: &str,
    error: &str,
    itens: Option<u64>,
) -> bool {
    if (profile.remote(), profile.local_path.clone()) != record.alvo {
        return false;
    }
    {
        if success {
            profile.last_sync = Some(now_ms());
            profile.last_error = None;
            profile.last_error_code = None;
            profile.resync_needed = false;
            profile.deletes_blocked = false;
            // Com outras regras, a contagem anterior já não descreve a pasta.
            // Sem leitura nova, fica a anterior.
            if profile.filters_applied.as_ref() != Some(&record.filtros) {
                profile.itens_na_ultima_rodada = None;
            }
            profile.itens_na_ultima_rodada = itens.or(profile.itens_na_ultima_rodada);
            profile.filters_applied = Some(record.filtros.clone());
        } else {
            profile.last_error = Some(if error.is_empty() {
                "a sincronização falhou".to_string()
            } else {
                error.to_string()
            });
            profile.last_error_code = codigo_do_erro(raw_error).map(str::to_string);
            if record.modo.e_backup() {
                // O texto pode trazer um nome de arquivo que imite um erro do
                // bisync. Nenhum estado dele vale aqui.
                profile.last_error_code = profile.last_error_code.take().filter(|codigo| {
                    !matches!(
                        codigo.as_str(),
                        "exclusoes"
                            | "todos_mudaram"
                            | "trava"
                            | crate::models::CODIGO_RESSINCRONIZAR
                    )
                });
                return true;
            }
            // "too many deletes" não é caso de --resync: o resync junta os
            // dois lados e traria de volta justamente os arquivos que o
            // usuário apagou. A pasta espera a escolha dele. O mesmo vale
            // para "all files were changed", que também só cede com `force`.
            if barrou_por_seguranca(raw_error) {
                profile.deletes_blocked = true;
            } else if record.resync {
                // O resync pedido (pelo usuário ou por uma edição da pasta)
                // falhou: a próxima rodada tenta o resync de novo.
                profile.resync_needed = true;
            } else if needs_resync(raw_error) {
                // O rclone exigiu --resync (a lista anterior sumiu ou a rodada
                // terminou num estado que ele não sabe retomar). Sem o resync a
                // pasta falharia para sempre, mas ele traria de volta o que foi
                // apagado: a pasta espera a confirmação (`espera_ressincronizar`).
                // O código vence o que `codigo_do_erro` escolheu pelo texto.
                profile.resync_needed = true;
                profile.last_error_code = Some(crate::models::CODIGO_RESSINCRONIZAR.to_string());
            }
        }
    }
    true
}

/// Última vez (ms) que o reparo das contas OneDrive rodou por causa de uma
/// falha de token.
static ULTIMO_REPARO_DAS_CONTAS: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);

/// Sem trava de tempo, cada rodada com token recusado (várias pastas, novas
/// tentativas) renovaria o token de todas as contas de novo.
pub(crate) fn deve_reparar_contas_de_novo(ultimo_ms: Option<u64>, agora_ms: u64) -> bool {
    ultimo_ms.is_none_or(|ultimo| agora_ms.saturating_sub(ultimo) >= 10 * 60 * 1000)
}

/// Roda `reparar_contas_onedrive` em tarefa própria, respeitando o intervalo
/// mínimo. Falha só vira log.
pub(crate) fn reparar_contas_em_segundo_plano(app: &AppHandle) {
    let agora = now_ms();
    {
        let Ok(mut ultimo) = ULTIMO_REPARO_DAS_CONTAS.lock() else {
            return;
        };
        if !deve_reparar_contas_de_novo(*ultimo, agora) {
            return;
        }
        *ultimo = Some(agora);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let reparadas = crate::commands::reparar_contas_onedrive(&app.state::<AppState>()).await;
        if reparadas > 0 {
            eprintln!("onedrive: {reparadas} conta(s) reparada(s)");
        }
    });
}

async fn reparar_onedrive(app: &AppHandle, state: &AppState, record: &JobRecord, conta: &str) {
    match crate::commands::completar_onedrive(state, conta).await {
        Ok(()) => {
            {
                let mut profiles = state.profiles.lock().await;
                if let Some(profile) = profiles
                    .iter_mut()
                    .find(|item| item.id == record.profile_id)
                {
                    profile.resync_needed = !profile.modo.e_backup();
                }
                if let Err(erro) = state.save_profiles(&profiles) {
                    eprintln!("monitor: não foi possível salvar as pastas: {erro}");
                }
            }
            state
                .push_activity(
                    "account",
                    crate::idioma::texto(
                        "Conta OneDrive reconfigurada",
                        "OneDrive account reconfigured",
                    ),
                    &crate::idioma::escolhe(
                        format!("{conta}: o drive foi escolhido; a próxima execução ressincroniza"),
                        format!("{conta}: the drive was picked; the next run resyncs"),
                    ),
                    Some(&record.profile_id),
                )
                .await;
            let _ = app.emit("sync://changed", ());
        }
        Err(error) => eprintln!("onedrive: reparo falhou: {error}"),
    }
}

/// A linha da atividade e da notificação: "Documentos está em dia · 12 s".
/// `aviso` = o que um backup não conseguiu copiar, e se é novidade: repetido a
/// cada rodada, só a pasta o mostra inteiro.
fn detalhe_da_rodada(
    record: &JobRecord,
    success: bool,
    (aviso, novidade): (Option<&str>, bool),
    error: &str,
) -> String {
    let elapsed = now_ms().saturating_sub(record.started_at) / 1000;
    let nome = &record.profile_name;
    if success && aviso.is_some() && !novidade {
        crate::idioma::escolhe(
            format!("{nome}: o que dava para copiar foi copiado. O que ficou de fora está em Pastas"),
            format!("{nome}: everything that could be copied was copied. What was left out is in Folders"),
        )
    } else if let Some(aviso) = aviso {
        format!("{nome}: {aviso}")
    } else if success && elapsed >= 2 {
        crate::idioma::escolhe(
            format!("{nome} está em dia · {elapsed} s"),
            format!("{nome} is up to date · {elapsed} s"),
        )
    } else if success {
        crate::idioma::escolhe(
            format!("{nome} está em dia"),
            format!("{nome} is up to date"),
        )
    } else if error.is_empty() && record.modo.e_backup() {
        crate::idioma::escolhe(
            format!("o backup de {nome} não terminou"),
            format!("the backup of {nome} did not finish"),
        )
    } else if error.is_empty() {
        crate::idioma::escolhe(
            format!("{nome} não sincronizou"),
            format!("{nome} did not sync"),
        )
    } else {
        format!("{nome}: {error}")
    }
}

fn titulo_da_notificacao(e_backup: bool, success: bool) -> &'static str {
    match (e_backup, success) {
        (false, true) => crate::idioma::texto(
            "BrisaSync — sincronização concluída",
            "BrisaSync — sync finished",
        ),
        (false, false) => crate::idioma::texto(
            "BrisaSync — falha na sincronização",
            "BrisaSync — sync failed",
        ),
        (true, true) => crate::idioma::texto(
            "BrisaSync — backup concluído",
            "BrisaSync — backup finished",
        ),
        (true, false) => {
            crate::idioma::texto("BrisaSync — falha no backup", "BrisaSync — backup failed")
        }
    }
}

fn mostrar_notificacao(app: &AppHandle, titulo: &str, corpo: &str) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app
        .notification()
        .builder()
        .title(titulo)
        .body(corpo)
        .show();
}

/// Zera as tentativas depois de um sucesso; depois de uma falha transitória,
/// agenda outra com espera crescente.
async fn agendar_repeticao(
    app: &AppHandle,
    state: &AppState,
    record: &JobRecord,
    success: bool,
    error: &str,
    auto_retry: bool,
) {
    let used = state.attempts_used(&record.profile_id).await;
    if success {
        state.reset_attempts(&record.profile_id).await;
    } else if crate::commands::em_espera(state, record) {
        // A próxima automática é depois da espera.
    } else if let Some((attempt, wait)) = crate::retry::next_attempt(false, error, auto_retry, used)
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
                        format!("{nome} retries in {segundos} s (attempt {attempt} of {maximo})"),
                    )
                },
                Some(&record.profile_id),
            )
            .await;
        schedule_retry(app, record.profile_id.clone(), wait);
    }
}

/// Agenda uma nova tentativa do perfil. Revalida na hora de executar: o usuário
/// pode ter pausado o app, desativado ou removido a pasta durante a espera.
///
/// É uma tentativa automática (`start_profile_auto`): se ela mesma falhar
/// antes de a rodada começar, o erro vai para a pasta e, sendo transitório e
/// havendo tentativas, reagenda com a espera seguinte em vez de parar aqui.
pub(crate) fn schedule_retry(app: &AppHandle, profile_id: String, wait: Duration) {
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

        let Err(error) = crate::commands::start_profile_auto(&state, &profile_id).await else {
            return;
        };
        // Pausa ou pasta editada no meio do preparo não é falha da pasta.
        if !crate::commands::falha_de_retomada(&error, state.paused.load(Ordering::SeqCst)) {
            return;
        }
        let bruto = clean_error(&error.message);
        let amigavel = friendly_error(&bruto);
        let proximo = crate::retry::proximo_passo_da_retentativa(
            &bruto,
            state.attempts_used(&profile_id).await,
        );
        crate::commands::registrar_falha_de_inicio(
            &state,
            &profile_id,
            "Não foi possível repetir",
            "Could not retry",
            &AppError {
                message: amigavel.clone(),
                code: error.code.clone(),
            },
            &amigavel,
        )
        .await;
        if let Some(espera) = proximo {
            state.bump_attempt(&profile_id).await;
            schedule_retry(&app, profile_id, espera);
        }
        let _ = app.emit("sync://changed", ());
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

#[cfg(test)]
mod tests {
    /// O motor que demora a subir, ou nunca sobe, não acumula tentativas.
    #[tokio::test]
    async fn uma_tentativa_de_subir_o_motor_por_vez() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (trava, vezes) = (tokio::sync::Mutex::new(()), AtomicUsize::new(0));
        let tentar = |ms| {
            super::um_por_vez(&trava, async move {
                tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            })
        };
        let contar = |fez: bool| vezes.fetch_add(usize::from(fez), Ordering::SeqCst);
        tokio::join!(
            async { contar(tentar(200).await) },
            async { contar(tentar(0).await) },
            async { contar(tentar(0).await) },
        );
        assert_eq!(vezes.load(Ordering::SeqCst), 1);
        assert!(tentar(0).await, "terminada, a próxima passa");
    }

    #[test]
    fn ciclo_sem_conclusao_so_manda_snapshot() {
        assert_eq!(eventos_do_ciclo(0), ["sync://snapshot"]);
        assert_eq!(eventos_do_ciclo(2), ["sync://changed", "sync://snapshot"]);
    }

    #[test]
    fn aviso_de_daemon_lento_e_por_geracao_da_tarefa() {
        use super::primeiro_aviso_de_daemon_lento as primeiro;
        // Números altos: o registro é global e outros testes podem usá-lo.
        assert!(primeiro(9_000_001, 7));
        assert!(!primeiro(9_000_001, 7));
        // Mesmo id em outro daemon (reiniciado) é outra tarefa.
        assert!(primeiro(9_000_002, 7));
        assert!(!primeiro(9_000_002, 7));
    }

    use super::{
        aplicar_resultado, atualizar_perfil, deve_reparar_contas_de_novo, eventos_do_ciclo,
        ha_erro_visivel, job_inexistente, AppError,
    };

    #[test]
    fn reparo_das_contas_no_maximo_a_cada_10_minutos() {
        let agora = 50 * 60 * 1000;
        assert!(deve_reparar_contas_de_novo(None, agora));
        assert!(!deve_reparar_contas_de_novo(
            Some(agora - 9 * 60 * 1000),
            agora
        ));
        assert!(deve_reparar_contas_de_novo(
            Some(agora - 10 * 60 * 1000),
            agora
        ));
    }
    use crate::models::Profile;
    use crate::state::JobRecord;

    fn perfil(remote_path: &str) -> Profile {
        Profile {
            id: "p1".to_string(),
            account: "conta".to_string(),
            remote_path: remote_path.to_string(),
            local_path: "/tmp/pasta".to_string(),
            enabled: true,
            resync_needed: true,
            last_sync: None,
            last_error: None,
            last_error_code: None,
            last_bytes: 0,
            excluded_folders: Vec::new(),
            sync_interval_min: None,
            filters_applied: None,
            deletes_blocked: false,
            itens_na_ultima_rodada: None,
            modo: Default::default(),
            vazio_aceito: false,
        }
    }

    /// O texto do erro pode trazer um nome de arquivo que imite o bisync.
    #[test]
    fn falha_de_backup_nunca_vira_estado_do_bisync() {
        let mut p = perfil("Docs");
        p.resync_needed = false;
        p.modo = crate::models::Modo::ParaNuvem;
        let mut record = registro(("conta:Docs", "/tmp/pasta"));
        record.resync = false;
        record.modo = p.modo.clone();
        for erro in [
            "open too many deletes --resync.txt: denied",
            "all files were changed.txt: prior lock file found",
        ] {
            assert!(aplicar_resultado(&mut p, &record, false, erro, erro, None));
            assert!(!p.resync_needed && !p.deletes_blocked);
            assert_eq!(
                (p.last_error.as_deref(), &p.last_error_code),
                (Some(erro), &None)
            );
        }
        let rede = "dial tcp: no such host";
        assert!(aplicar_resultado(&mut p, &record, false, rede, rede, None));
        assert_eq!(p.last_error_code.as_deref(), Some("rede"));
    }

    /// O número da conta ficava velho por até 10 minutos depois da rodada.
    #[tokio::test]
    async fn rodada_que_mexeu_na_nuvem_marca_a_cota_da_conta() {
        let dir =
            std::env::temp_dir().join(format!("brisasync-cota-rodada-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = crate::state::AppState::load(dir.clone());
        let caminhos = (String::new(), String::new());
        let fim = |conta: &str, success, moveu| {
            let record = registro((&format!("{conta}:Fotos"), "/tmp/fotos"));
            let (state, caminhos) = (&state, &caminhos);
            async move {
                let movimento = super::Movimento {
                    moveu,
                    incompleta: false,
                    novidade: false,
                };
                super::registrar_na_atividade(state, &record, success, movimento, "", "", caminhos)
                    .await;
            }
        };
        fim("Parada", true, false).await;
        fim("Moveu", true, true).await;
        fim("Falhou", false, false).await;
        super::registrar_rodada_descartada(&state, &registro(("Pausada:", "/tmp/x")), None).await;
        assert_eq!(state.cota_mudou_em("Parada"), None);
        for conta in ["Moveu", "Falhou", "Pausada"] {
            assert!(state.cota_mudou_em(conta).is_some(), "{conta}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn registro(alvo: (&str, &str)) -> JobRecord {
        JobRecord {
            profile_id: "p1".to_string(),
            profile_name: "p".to_string(),
            started_at: 0,
            resync: true,
            done: true,
            misses: 0,
            manual: true,
            filtros: "- x/**".to_string(),
            escritas_locais: None,
            parada_pedida: false,
            geracao: 0,
            alvo: (alvo.0.to_string(), alvo.1.to_string()),
            modo: Default::default(),
            lixeira: None,
        }
    }

    #[test]
    fn resultado_de_rodada_antiga_nao_apaga_resync() {
        let mut p = perfil("B");
        assert!(!aplicar_resultado(
            &mut p,
            &registro(("conta:A", "/tmp/pasta")),
            true,
            "",
            "",
            None
        ));
        assert!(p.resync_needed);
        assert_eq!(p.filters_applied, None);
        assert_eq!(p.last_sync, None);
    }

    #[test]
    fn falha_de_rodada_antiga_nao_grava_erro_na_pasta_nova() {
        let mut p = perfil("B");
        assert!(!aplicar_resultado(
            &mut p,
            &registro(("conta:A", "/tmp/pasta")),
            false,
            "boom",
            "boom",
            None
        ));
        assert_eq!(p.last_error, None);
    }

    #[test]
    fn resync_exigido_pelo_rclone_espera_a_confirmacao() {
        let mut p = perfil("B");
        p.resync_needed = false;
        p.last_sync = Some(1);
        let mut r = registro(("conta:B", "/tmp/pasta"));
        r.resync = false;
        // O texto bruto cita uma trava, mas o pedido de --resync manda.
        let bruto = "prior lock file found. Bisync aborted. Must run --resync to recover.";
        assert!(aplicar_resultado(&mut p, &r, false, bruto, "falhou", None));
        assert!(p.resync_needed);
        assert_eq!(p.last_error_code.as_deref(), Some("ressincronizar"));
        assert!(p.espera_ressincronizar());
        // A rodada confirmada que dá certo destrava a pasta.
        r.resync = true;
        assert!(aplicar_resultado(&mut p, &r, true, "", "", None));
        assert!(!p.espera_ressincronizar());
        assert_eq!(p.last_error_code, None);
    }

    #[test]
    fn todos_os_arquivos_mudados_param_a_pasta_ate_a_confirmacao() {
        let mut p = perfil("B");
        p.resync_needed = false;
        p.last_sync = Some(1);
        let mut r = registro(("conta:B", "/tmp/pasta"));
        r.resync = false;
        assert!(aplicar_resultado(
            &mut p,
            &r,
            false,
            "all files were changed",
            "falhou",
            None
        ));
        assert!(p.deletes_blocked);
        assert!(!p.resync_needed);
        assert_eq!(p.last_error_code.as_deref(), Some("todos_mudaram"));
    }

    #[test]
    fn resync_pedido_que_falha_nao_exige_nova_confirmacao() {
        let mut p = perfil("B");
        let r = registro(("conta:B", "/tmp/pasta"));
        assert!(aplicar_resultado(
            &mut p,
            &r,
            false,
            "dial tcp: i/o timeout",
            "sem rede",
            None
        ));
        assert!(p.resync_needed);
        assert!(!p.espera_ressincronizar());
    }

    #[test]
    fn contagem_so_muda_com_rodada_boa_e_leitura() {
        let mut p = perfil("Docs");
        let mut r = registro(("conta:Docs", "/tmp/pasta"));
        assert!(aplicar_resultado(&mut p, &r, true, "", "", Some(900)));
        assert_eq!(p.itens_na_ultima_rodada, Some(900));
        // Sem leitura ou com falha, a anterior vale.
        assert!(aplicar_resultado(&mut p, &r, true, "", "", None));
        assert!(aplicar_resultado(&mut p, &r, false, "x", "x", Some(5)));
        assert_eq!(p.itens_na_ultima_rodada, Some(900));
        // Regras novas sem leitura: a contagem antiga não serve mais.
        r.filtros = "- y/**".to_string();
        assert!(aplicar_resultado(&mut p, &r, true, "", "", None));
        assert_eq!(p.itens_na_ultima_rodada, None);
    }

    #[test]
    fn resultado_da_rodada_atual_atualiza() {
        let mut p = perfil("B");
        assert!(aplicar_resultado(
            &mut p,
            &registro(("conta:B", "/tmp/pasta")),
            true,
            "",
            "",
            None
        ));
        assert!(!p.resync_needed);
        assert!(p.last_sync.is_some());
    }

    #[test]
    fn distingue_tarefa_inexistente_de_falha_de_transporte() {
        assert!(job_inexistente(&AppError::new(
            "rclone job/status: job not found"
        )));
        assert!(!job_inexistente(&AppError::new(
            "rclone job/status: connection timed out"
        )));
        assert!(!job_inexistente(&AppError::new(
            "não foi possível consultar o estado da tarefa"
        )));
    }

    #[tokio::test]
    async fn perfil_removido_nao_conclui() {
        let dir = std::env::temp_dir().join(format!(
            "brisasync-teste-removido-{}-{}",
            std::process::id(),
            crate::models::now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let state = crate::state::AppState::load(dir.clone());
        // `profile_id` ausente da lista: nada a gravar, nada a anunciar.
        let resultado = atualizar_perfil(
            &state,
            &registro(("conta:B", "/tmp/pasta")),
            true,
            "",
            "",
            None,
        )
        .await;
        assert!(resultado.is_none());
        assert!(!dir.join("profiles.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bandeja_ignora_desativada() {
        let mut p = perfil("B");
        assert!(!ha_erro_visivel(std::slice::from_ref(&p)));
        p.last_error = Some("falhou".to_string());
        assert!(ha_erro_visivel(std::slice::from_ref(&p)));
        p.enabled = false;
        assert!(!ha_erro_visivel(&[p]));
    }

    #[test]
    fn conferencia_sem_resultado_devolve_a_vaga_com_espera_minima() {
        use super::{devolver_vaga, reservar_a_cada};
        let intervalo = crate::cota::INTERVALO_MS;
        let espera = 15 * 60 * 1000;
        let trava = std::sync::Mutex::new(None);
        let inicio = 10 * intervalo;
        assert!(reservar_a_cada(&trava, inicio, intervalo));

        devolver_vaga(&trava, inicio);

        assert!(!reservar_a_cada(&trava, inicio + espera - 1, intervalo));
        assert!(reservar_a_cada(&trava, inicio + espera, intervalo));
    }

    #[test]
    fn faxina_so_uma_vez_por_dia() {
        use super::faxina_vencida;
        let dia = 24 * 60 * 60 * 1000;
        assert!(faxina_vencida(None, 5, dia));
        assert!(!faxina_vencida(Some(1000), 1000 + dia - 1, dia));
        assert!(faxina_vencida(Some(1000), 1000 + dia, dia));
    }

    #[test]
    fn pausa_vencida_nao_retoma_em_manutencao() {
        use super::pausa_deve_acabar;
        assert!(pausa_deve_acabar(true, 100, 100, false));
        assert!(!pausa_deve_acabar(true, 100, 99, false));
        assert!(!pausa_deve_acabar(true, 0, 1_000, false));
        assert!(!pausa_deve_acabar(true, 100, 1_000, true));
    }
}

//! Sincronização automática: intervalo fixo + observação das pastas locais.
//!
//! O usuário não deve precisar clicar em nada. Duas coisas disparam uma tarefa:
//!
//! * o relógio — a cada `syncIntervalMin` minutos, uma verificação de segurança
//!   que também pega mudanças remotas (o rclone não avisa quando alguém mexe na
//!   nuvem);
//! * o sistema de arquivos — `inotify` na pasta local, com silêncio mínimo para não
//!   disparar no meio de uma gravação grande.
//!
//! As próprias escritas do rclone aparecem como eventos. O que chega enquanto
//! uma tarefa daquela pasta roda fica guardado à parte: ao terminar, os
//! caminhos que o próprio rclone escreveu (do log da tarefa) são descontados,
//! e só o que sobrar — uma edição do usuário no meio de uma sincronização
//! longa — pede outra rodada. Ainda há uma carência depois da conclusão.

use crate::{
    commands::start_profile_auto,
    models::{now_ms, Profile},
    state::AppState,
};
use notify::{Event, EventKind, RecursiveMode, Watcher};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};

/// Cadência do supervisor: alinha watches e decide o que sincronizar.
const TICK: Duration = Duration::from_millis(800);
/// Silêncio necessário na pasta antes de sincronizar uma mudança local.
const QUIET: Duration = Duration::from_secs(4);
/// Carência depois da última sincronização: as escritas do rclone não podem
/// disparar outra tarefa em seguida.
const COOLDOWN: Duration = Duration::from_secs(12);
/// Espera antes de tentar de novo observar uma pasta que falhou (quase sempre
/// o limite de inotify do sistema). Cada tentativa percorre a árvore inteira:
/// repetir a cada tique deixaria o app consumindo CPU sem parar.
const RETRY_WATCH: Duration = Duration::from_secs(10 * 60);
/// Eventos guardados por pasta durante uma rodada. Passou disso, a rodada
/// seguinte acontece de qualquer jeito (não dá para provar que foi só o rclone).
const MAX_EVENTOS_DURANTE: usize = 2_000;

/// Eventos que chegaram enquanto a pasta sincronizava.
#[derive(Default)]
pub(crate) struct Durante {
    pub(crate) caminhos: Vec<PathBuf>,
    pub(crate) transbordou: bool,
}

#[derive(Default)]
struct Shared {
    /// Perfis com tarefa em execução (escrito pelo supervisor, lido pelo observador).
    syncing: Mutex<HashSet<String>>,
    /// Primeiro evento recente de cada perfil.
    dirty: Mutex<HashMap<String, Instant>>,
    /// Última tentativa disparada pelo agendador.
    attempted: Mutex<HashMap<String, Instant>>,
    /// Pastas observadas → perfil dono.
    watched: Mutex<HashMap<PathBuf, String>>,
    /// Pastas que não deu para observar → momento da última tentativa.
    watch_failed: Mutex<HashMap<PathBuf, Instant>>,
    /// Eventos recebidos durante a rodada de cada perfil.
    durante: Mutex<HashMap<String, Durante>>,
    /// Pastas com mudança na nuvem ainda não atendida. O cursor de mudanças
    /// avança por conta: se a pasta estava ocupada (ou na carência) quando a
    /// consulta achou a mudança, ela fica guardada aqui em vez de se perder
    /// até a próxima rodada por intervalo.
    nuvem: Mutex<HashSet<String>>,
}

/// Uma pasta que passou a não poder ser observada em tempo real.
struct WatchFalhou {
    path: PathBuf,
    profile_id: String,
    /// O limite `fs.inotify.max_user_watches` acabou.
    limite: bool,
    erro: String,
}

impl Shared {
    fn mark_dirty(&self, profile_id: &str, path: &Path) {
        let ocupado = self
            .syncing
            .lock()
            .map(|syncing| syncing.contains(profile_id))
            .unwrap_or(false);
        if ocupado {
            // Pode ser o rclone escrevendo, pode ser o usuário: decide-se ao
            // fim da rodada (`terminou`).
            if let Ok(mut durante) = self.durante.lock() {
                let registro = durante.entry(profile_id.to_string()).or_default();
                if registro.caminhos.len() < MAX_EVENTOS_DURANTE {
                    registro.caminhos.push(path.to_path_buf());
                } else {
                    registro.transbordou = true;
                }
            }
            return;
        }
        if let Ok(mut dirty) = self.dirty.lock() {
            dirty.insert(profile_id.to_string(), Instant::now());
        }
    }

    /// Há quanto tempo o perfil recebeu um evento (se ainda estiver marcado).
    fn dirty_for(&self, profile_id: &str) -> Option<Duration> {
        self.dirty
            .lock()
            .ok()
            .and_then(|dirty| dirty.get(profile_id).map(Instant::elapsed))
    }

    fn take_dirty(&self, profile_id: &str) {
        if let Ok(mut dirty) = self.dirty.lock() {
            dirty.remove(profile_id);
        }
    }

    fn clear_dirty(&self) {
        if let Ok(mut dirty) = self.dirty.lock() {
            dirty.clear();
        }
        if let Ok(mut durante) = self.durante.lock() {
            durante.clear();
        }
    }

    /// A rodada do perfil acabou: se sobrou evento que não foi do rclone, a
    /// pasta fica marcada e roda de novo depois do silêncio e da carência.
    fn terminou(&self, profile_id: &str, escritas: Option<&[String]>) {
        let Some(registro) = self
            .durante
            .lock()
            .ok()
            .and_then(|mut durante| durante.remove(profile_id))
        else {
            return;
        };
        if sobrou_mudanca(&registro, escritas) {
            if let Ok(mut dirty) = self.dirty.lock() {
                dirty.insert(profile_id.to_string(), Instant::now());
            }
        }
    }

    fn idle_since_attempt(&self, profile_id: &str) -> Option<Duration> {
        self.attempted
            .lock()
            .ok()
            .and_then(|map| map.get(profile_id).map(Instant::elapsed))
    }

    fn marcar_nuvem(&self, profile_id: &str) {
        if let Ok(mut nuvem) = self.nuvem.lock() {
            nuvem.insert(profile_id.to_string());
        }
    }

    fn tem_nuvem(&self, profile_id: &str) -> bool {
        self.nuvem
            .lock()
            .map(|nuvem| nuvem.contains(profile_id))
            .unwrap_or(false)
    }

    fn take_nuvem(&self, profile_id: &str) {
        if let Ok(mut nuvem) = self.nuvem.lock() {
            nuvem.remove(profile_id);
        }
    }

    fn note_attempt(&self, profile_id: &str) {
        if let Ok(mut attempted) = self.attempted.lock() {
            attempted.insert(profile_id.to_string(), Instant::now());
        }
    }
}

/// Algum evento da rodada não é explicado pelo que o próprio rclone escreveu?
///
/// São do rclone: o arquivo que ele copiou para cá ou apagou daqui, as pastas
/// acima deles (criação, data alterada), os temporários `.partial` e as cópias
/// de conflito (`..path1`/`..path2`). Sem a lista do rclone, vale a dúvida.
/// Há quanto tempo a pasta sincronizou, para o agendador. Pasta nunca
/// sincronizada — ou à espera de resync depois de uma edição (conta, remoto,
/// excluídas), que mantém o `last_sync` — conta como "muito tempo atrás": a
/// configuração nova vale já no próximo tique, não só no fim do intervalo.
pub(crate) fn desde_a_ultima_rodada(
    profile: &Profile,
    intervalo: Duration,
    agora_ms: u64,
) -> Duration {
    match profile.last_sync {
        Some(at) if !profile.resync_needed => Duration::from_millis(agora_ms.saturating_sub(at)),
        _ => intervalo,
    }
}

pub(crate) fn sobrou_mudanca(registro: &Durante, escritas: Option<&[String]>) -> bool {
    if registro.caminhos.is_empty() && !registro.transbordou {
        return false;
    }
    let Some(escritas) = escritas else {
        return true;
    };
    if registro.transbordou {
        return true;
    }
    let mut do_rclone: HashSet<&Path> = HashSet::new();
    for escrita in escritas {
        let mut atual = Some(Path::new(escrita.as_str()));
        while let Some(caminho) = atual {
            if !do_rclone.insert(caminho) {
                break;
            }
            atual = caminho.parent();
        }
    }
    registro.caminhos.iter().any(|caminho| {
        let nome = caminho
            .file_name()
            .and_then(|nome| nome.to_str())
            .unwrap_or_default();
        let temporario =
            nome.ends_with(".partial") || nome.contains("..path1") || nome.contains("..path2");
        !temporario && !do_rclone.contains(caminho.as_path())
    })
}

/// Eventos que interessam (criação, alteração, remoção, renomeação).
fn relevant(event: &Event) -> bool {
    matches!(
        event.kind,
        EventKind::Any | EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    )
}

/// Arquivos que nunca devem acordar a sincronização: travas de escritório,
/// temporários de editor e o próprio marcador do bisync.
fn ignored(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    name.starts_with(".~")
        || name.starts_with("~$")
        || name.starts_with(".goutputstream")
        || name.ends_with(".tmp")
        || name.ends_with(".swp")
        || name.ends_with(".lck")
        || name == ".brisasync_check"
        || path.components().any(|part| part.as_os_str() == ".git")
}

fn handle_event(shared: &Shared, event: Event) {
    if !relevant(&event) {
        return;
    }
    let Ok(watched) = shared.watched.lock() else {
        return;
    };
    for path in &event.paths {
        if ignored(path) {
            continue;
        }
        // A pasta observada mais específica é a dona do arquivo.
        let owner = watched
            .iter()
            .filter(|(root, _)| path.starts_with(root))
            .max_by_key(|(root, _)| root.as_os_str().len())
            .map(|(_, profile_id)| profile_id.clone());
        if let Some(profile_id) = owner {
            shared.mark_dirty(&profile_id, path);
        }
    }
}

/// Alinha as pastas observadas com os perfis ativos, criando e removendo watches.
///
/// Devolve as pastas que acabaram de falhar pela primeira vez (as que voltam a
/// falhar nas novas tentativas não são repetidas), para a atividade avisar.
fn sync_watches<W: Watcher + ?Sized>(
    watcher: &mut W,
    shared: &Shared,
    wanted: &HashMap<PathBuf, String>,
) -> Vec<WatchFalhou> {
    if let Ok(mut falhas) = shared.watch_failed.lock() {
        falhas.retain(|path, _| wanted.contains_key(path));
    }
    let atuais: Vec<PathBuf> = shared
        .watched
        .lock()
        .map(|watched| watched.keys().cloned().collect())
        .unwrap_or_default();

    for path in atuais {
        if wanted.contains_key(&path) {
            continue;
        }
        let _ = watcher.unwatch(&path);
        if let Ok(mut watched) = shared.watched.lock() {
            watched.remove(&path);
        }
    }

    let mut novas_falhas = Vec::new();
    for (path, profile_id) in wanted {
        let ja_observada = shared
            .watched
            .lock()
            .map(|watched| watched.contains_key(path))
            .unwrap_or(false);
        if ja_observada {
            continue;
        }
        let tentou_ha_pouco = shared
            .watch_failed
            .lock()
            .map(|falhas| {
                falhas
                    .get(path)
                    .is_some_and(|quando| quando.elapsed() < RETRY_WATCH)
            })
            .unwrap_or(false);
        if tentou_ha_pouco {
            continue;
        }
        match watcher.watch(path, RecursiveMode::Recursive) {
            Ok(()) => {
                if let Ok(mut watched) = shared.watched.lock() {
                    watched.insert(path.clone(), profile_id.clone());
                }
                if let Ok(mut falhas) = shared.watch_failed.lock() {
                    falhas.remove(path);
                }
            }
            Err(error) => {
                // O inotify registra subpasta por subpasta e para no meio quando
                // bate no limite: as que entraram ficariam ocupando o limite das
                // outras pastas (e avisando só de parte desta). Libera todas.
                let _ = watcher.unwatch(path);
                let primeira = shared
                    .watch_failed
                    .lock()
                    .map(|mut falhas| falhas.insert(path.clone(), Instant::now()).is_none())
                    .unwrap_or(false);
                if primeira {
                    novas_falhas.push(WatchFalhou {
                        path: path.clone(),
                        profile_id: profile_id.clone(),
                        limite: matches!(error.kind, notify::ErrorKind::MaxFilesWatch),
                        erro: error.to_string(),
                    });
                }
            }
        }
    }
    novas_falhas
}

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        // Contas OneDrive antigas ganham o `client_id` do app em tarefa própria:
        // renovar o token pode levar até 30 s por conta, e o primeiro tique não
        // deve esperar por isso. Falha só vira log; o app abre do mesmo jeito.
        crate::monitor::reparar_contas_em_segundo_plano(&app);

        let shared = Arc::new(Shared::default());

        // Sem observador (cota de instâncias do inotify esgotada, por exemplo)
        // o laço segue: a checagem da nuvem e o intervalo continuam valendo, e
        // uma nova tentativa de criar o observador acontece a cada RETRY_WATCH.
        let mut watcher = criar_observador(&shared);
        let mut ultima_tentativa = Instant::now();
        let mut avisado = false;

        let mut remote_watcher = crate::remote_changes::RemoteWatcher::default();

        loop {
            let state = app.state::<AppState>();
            if watcher.is_none() && ultima_tentativa.elapsed() >= RETRY_WATCH {
                ultima_tentativa = Instant::now();
                watcher = criar_observador(&shared);
                if watcher.is_some() {
                    avisado = false;
                    // O observador novo começa sem pasta nenhuma.
                    if let Ok(mut watched) = shared.watched.lock() {
                        watched.clear();
                    }
                    if let Ok(mut falhas) = shared.watch_failed.lock() {
                        falhas.clear();
                    }
                }
            }
            if watcher.is_none() && !avisado {
                avisado = true;
                avisar_sem_observador(&state).await;
            }
            supervise(&app, &state, &shared, watcher.as_mut(), &mut remote_watcher).await;
            tokio::time::sleep(TICK).await;
        }
    });
}

fn criar_observador(shared: &Arc<Shared>) -> Option<notify::RecommendedWatcher> {
    let callback_shared = shared.clone();
    match notify::recommended_watcher(move |result: notify::Result<Event>| {
        if let Ok(event) = result {
            handle_event(&callback_shared, event);
        }
    }) {
        Ok(watcher) => Some(watcher),
        Err(error) => {
            eprintln!("observador de arquivos indisponível: {error}");
            None
        }
    }
}

async fn avisar_sem_observador(state: &AppState) {
    state
        .push_activity(
            "info",
            crate::idioma::texto(
                "Pastas sem acompanhamento em tempo real",
                "Folders not watched in real time",
            ),
            crate::idioma::texto(
                "O sistema recusou o observador de arquivos (limite de instâncias do inotify, fs.inotify.max_user_instances). A sincronização automática continua pelo intervalo e pela checagem da nuvem; o app tenta observar de novo a cada 10 minutos.",
                "The system refused the file watcher (inotify instance limit, fs.inotify.max_user_instances). Automatic sync continues by interval and cloud checks; the app retries watching every 10 minutes.",
            ),
            None,
        )
        .await;
}

/// Explica na atividade por que a pasta deixou de reagir na hora às mudanças
/// locais. Ela continua sincronizando pelo intervalo e pela checagem da nuvem.
async fn avisar_falha_de_watch(state: &AppState, falha: &WatchFalhou) {
    let pasta = falha.path.display();
    let detalhe = if falha.limite {
        crate::idioma::escolhe(
            format!(
                "{pasta}: tem subpastas demais para o limite do sistema (fs.inotify.max_user_watches). As mudanças deste computador sobem no intervalo da pasta. Para reagir na hora, aumente o limite: sudo sysctl fs.inotify.max_user_watches=524288"
            ),
            format!(
                "{pasta}: has more subfolders than the system limit (fs.inotify.max_user_watches). Changes on this computer are uploaded at the folder's interval. To react right away, raise the limit: sudo sysctl fs.inotify.max_user_watches=524288"
            ),
        )
    } else {
        crate::idioma::escolhe(
            format!(
                "{pasta}: não foi possível observar a pasta ({}). As mudanças deste computador sobem no intervalo da pasta.",
                falha.erro
            ),
            format!(
                "{pasta}: the folder could not be watched ({}). Changes on this computer are uploaded at the folder's interval.",
                falha.erro
            ),
        )
    };
    state
        .push_activity(
            "info",
            crate::idioma::texto(
                "Pasta sem acompanhamento em tempo real",
                "Folder not watched in real time",
            ),
            &detalhe,
            Some(&falha.profile_id),
        )
        .await;
}

async fn supervise<W: Watcher + ?Sized>(
    app: &AppHandle,
    state: &AppState,
    shared: &Shared,
    mut watcher: Option<&mut W>,
    remote_watcher: &mut crate::remote_changes::RemoteWatcher,
) {
    if state.paused.load(Ordering::SeqCst) {
        shared.clear_dirty();
        return;
    }

    let settings = state.settings.lock().await.clone();
    if !settings.auto_sync {
        shared.clear_dirty();
        // Sem sincronização automática não há motivo para observar pastas.
        if let Some(watcher) = watcher.as_deref_mut() {
            let _ = sync_watches(watcher, shared, &HashMap::new());
        }
        return;
    }

    let profiles = state.profiles.lock().await.clone();
    let pending: HashSet<String> = state
        .pending_jobs()
        .await
        .into_iter()
        .map(|(_, record)| record.profile_id)
        .collect();

    let anteriores = shared
        .syncing
        .lock()
        .map(|mut syncing| std::mem::replace(&mut *syncing, pending.clone()))
        .unwrap_or_default();
    for profile_id in anteriores.difference(&pending) {
        let escritas = state.escritas_da_ultima_rodada(profile_id).await;
        shared.terminou(profile_id, escritas.as_deref());
    }

    let wanted: HashMap<PathBuf, String> = profiles
        .iter()
        .filter(|profile| profile.enabled)
        .filter_map(|profile| {
            let path = PathBuf::from(&profile.local_path);
            path.is_dir().then(|| (path, profile.id.clone()))
        })
        .collect();
    if let Some(watcher) = watcher {
        for falha in sync_watches(watcher, shared, &wanted) {
            avisar_falha_de_watch(state, &falha).await;
        }
    }
    // Em preparação (listagem, conferência dos lados) conta como ocupada: a
    // preparação de uma pasta roda à parte e não segura as outras.
    let ocupadas: HashSet<String> = state.pastas_em_andamento().await.into_iter().collect();

    let interval = Duration::from_secs(settings.sync_interval_min.max(1) * 60);

    let active_accounts: HashSet<String> = profiles
        .iter()
        .filter(|profile| profile.enabled && !pending.contains(&profile.id))
        .map(|profile| profile.account.clone())
        .collect();
    let changed_accounts = remote_watcher.check_accounts(state, &active_accounts).await;

    // Pasta com exclusões barradas espera o usuário decidir (confirmar ou
    // restaurar); rodá-la de novo só repetiria o mesmo erro.
    for profile in profiles
        .iter()
        .filter(|profile| profile.enabled && !profile.deletes_blocked)
    {
        // Guardada antes de olhar se a pasta está ocupada: o cursor da conta
        // já avançou, então esta é a única chance de não perder a mudança.
        if changed_accounts
            .get(&profile.account)
            .is_some_and(|alcance| alcance.afeta(&profile.remote_path))
        {
            shared.marcar_nuvem(&profile.id);
        }

        if pending.contains(&profile.id) || ocupadas.contains(&profile.id) {
            shared.take_dirty(&profile.id);
            continue;
        }

        let profile_interval = profile
            .sync_interval_min
            .map(|m| Duration::from_secs(m.max(1) * 60))
            .unwrap_or(interval);

        let since_sync = desde_a_ultima_rodada(profile, profile_interval, now_ms());

        // Referência: o que aconteceu por último — a conclusão da sincronização ou
        // o pedido anterior do agendador. Evita repetir a cada tique quando a
        // tentativa anterior falhou.
        let ocioso = match shared.idle_since_attempt(&profile.id) {
            Some(attempt) => since_sync.min(attempt),
            None => since_sync,
        };

        let por_intervalo = ocioso >= profile_interval;
        let por_mudanca = shared
            .dirty_for(&profile.id)
            .map(|parado| parado >= QUIET && ocioso >= COOLDOWN)
            .unwrap_or(false);
        // Só a pasta que contém a mudança: um arquivo novo em outro canto da
        // conta não acorda todas as pastas dela.
        let por_nuvem = shared.tem_nuvem(&profile.id) && ocioso >= COOLDOWN;

        if !por_intervalo && !por_mudanca && !por_nuvem {
            continue;
        }

        shared.take_dirty(&profile.id);
        shared.take_nuvem(&profile.id);
        shared.note_attempt(&profile.id);

        // Cada pasta prepara a própria rodada em tarefa separada: a conferência
        // de segurança de uma árvore lenta não atrasa as outras pastas.
        let app = app.clone();
        let id = profile.id.clone();
        let local_path = profile.local_path.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            iniciar_automatica(&app, &state, &id, &local_path).await;
        });
    }
}

/// Uma rodada pedida pelo agendador. Erro vira aviso na pasta e na atividade.
async fn iniciar_automatica(app: &AppHandle, state: &AppState, id: &str, local_path: &str) {
    let Err(error) = start_profile_auto(state, id).await else {
        return;
    };
    // Pausa que chegou durante a preparação não é falha da pasta, nem a pasta
    // ter sido editada, desativada ou removida no meio do caminho.
    if state.paused.load(Ordering::SeqCst)
        || error.code.as_deref() == Some(crate::commands::PASTA_ALTERADA)
    {
        return;
    }
    // Se o pedido nem chegou ao rclone, a pasta precisa mostrar o erro —
    // senão o cartão continua “em dia” enquanto a atividade diz o contrário.
    {
        let mut profiles = state.profiles.lock().await;
        if let Some(alvo) = profiles.iter_mut().find(|item| item.id == id) {
            alvo.last_error = Some(error.to_string());
        }
        if let Err(erro) = state.save_profiles(&profiles) {
            eprintln!("autosync: não foi possível salvar as pastas: {erro}");
        }
    }
    state
        .push_activity(
            "error",
            crate::idioma::texto("Sincronização automática", "Automatic sync"),
            &format!("{local_path}: {error}"),
            Some(id),
        )
        .await;
    let _ = app.emit("sync://changed", ());
}

#[cfg(test)]
mod tests {
    use super::{
        desde_a_ultima_rodada, ignored, relevant, sobrou_mudanca, sync_watches, Durante, Shared,
        MAX_EVENTOS_DURANTE, RETRY_WATCH,
    };
    use notify::{event::ModifyKind, Event, EventKind, RecursiveMode, Watcher};
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    /// Watcher de mentira: falha nas pastas de `cheias` como o inotify falha
    /// quando o limite acaba, e anota cada chamada.
    #[derive(Default)]
    struct WatcherFalso {
        cheias: Vec<PathBuf>,
        watches: Vec<PathBuf>,
        unwatches: Vec<PathBuf>,
    }

    impl Watcher for WatcherFalso {
        fn new<F: notify::EventHandler>(_: F, _: notify::Config) -> notify::Result<Self> {
            Ok(Self::default())
        }
        fn watch(&mut self, path: &Path, _: RecursiveMode) -> notify::Result<()> {
            self.watches.push(path.to_path_buf());
            if self.cheias.iter().any(|cheia| cheia == path) {
                Err(notify::Error::new(notify::ErrorKind::MaxFilesWatch))
            } else {
                Ok(())
            }
        }
        fn unwatch(&mut self, path: &Path) -> notify::Result<()> {
            self.unwatches.push(path.to_path_buf());
            Ok(())
        }
        fn kind() -> notify::WatcherKind {
            notify::WatcherKind::NullWatcher
        }
    }

    #[test]
    fn pasta_que_estoura_o_limite_nao_e_tentada_a_cada_tique() {
        let grande = PathBuf::from("/p/grande");
        let pequena = PathBuf::from("/p/pequena");
        let mut watcher = WatcherFalso {
            cheias: vec![grande.clone()],
            ..Default::default()
        };
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, String> = [
            (grande.clone(), "g".to_string()),
            (pequena.clone(), "p".to_string()),
        ]
        .into();

        let falhas = sync_watches(&mut watcher, &shared, &wanted);
        assert_eq!(falhas.len(), 1);
        assert_eq!(falhas[0].profile_id, "g");
        assert!(falhas[0].limite);
        // As subpastas registradas até o erro são liberadas.
        assert_eq!(watcher.unwatches, vec![grande.clone()]);
        assert!(shared.watched.lock().unwrap().contains_key(&pequena));

        // Os próximos tiques não percorrem a pasta grande de novo.
        for _ in 0..5 {
            assert!(sync_watches(&mut watcher, &shared, &wanted).is_empty());
        }
        assert_eq!(watcher.watches.iter().filter(|p| **p == grande).count(), 1);

        // Passada a espera, tenta de novo, sem repetir o aviso.
        let antes = Instant::now().checked_sub(RETRY_WATCH).unwrap();
        shared
            .watch_failed
            .lock()
            .unwrap()
            .insert(grande.clone(), antes);
        assert!(sync_watches(&mut watcher, &shared, &wanted).is_empty());
        assert_eq!(watcher.watches.iter().filter(|p| **p == grande).count(), 2);

        // Com o limite aumentado, a pasta passa a ser observada e sai das falhas.
        watcher.cheias.clear();
        shared
            .watch_failed
            .lock()
            .unwrap()
            .insert(grande.clone(), antes);
        assert!(sync_watches(&mut watcher, &shared, &wanted).is_empty());
        assert!(shared.watched.lock().unwrap().contains_key(&grande));
        assert!(shared.watch_failed.lock().unwrap().is_empty());
    }

    /// Com o inotify de verdade: precisa de um limite baixo, por exemplo
    /// `echo 200 | sudo tee /proc/sys/fs/inotify/max_user_watches`, e depois
    /// `cargo test -- --ignored inotify_real`.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn inotify_real_libera_o_limite_depois_da_falha() {
        let raiz = std::env::temp_dir().join(format!("brisasync-inotify-{}", std::process::id()));
        let grande = raiz.join("grande");
        let pequena = raiz.join("pequena");
        for i in 0..2000 {
            std::fs::create_dir_all(grande.join(format!("d{i}"))).unwrap();
        }
        for i in 0..10 {
            std::fs::create_dir_all(pequena.join(format!("d{i}"))).unwrap();
        }

        let mut watcher = notify::recommended_watcher(|_| {}).unwrap();
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, String> = [(grande.clone(), "g".to_string())].into();
        let falhas = sync_watches(&mut watcher, &shared, &wanted);
        assert_eq!(falhas.len(), 1, "a pasta grande devia estourar o limite");
        assert!(falhas[0].limite, "erro inesperado: {}", falhas[0].erro);

        // Se as subpastas da grande tivessem ficado registradas, não sobraria
        // limite para a pequena.
        let wanted: HashMap<PathBuf, String> = [
            (grande.clone(), "g".to_string()),
            (pequena.clone(), "p".to_string()),
        ]
        .into();
        assert!(sync_watches(&mut watcher, &shared, &wanted).is_empty());
        assert!(shared.watched.lock().unwrap().contains_key(&pequena));

        let _ = std::fs::remove_dir_all(&raiz);
    }

    fn durante(caminhos: &[&str]) -> Durante {
        Durante {
            caminhos: caminhos.iter().map(PathBuf::from).collect(),
            transbordou: false,
        }
    }

    #[test]
    fn eventos_do_proprio_rclone_nao_pedem_outra_rodada() {
        let escritas = vec![
            "/home/ana/Brisa/sub/novo.txt".to_string(),
            "/home/ana/Brisa/velho.txt".to_string(),
        ];
        let do_rclone = durante(&[
            "/home/ana/Brisa/sub/novo.txt",
            "/home/ana/Brisa/sub/novo.txt.abc123.partial",
            "/home/ana/Brisa/sub",
            "/home/ana/Brisa",
            "/home/ana/Brisa/velho.txt",
            "/home/ana/Brisa/nota.txt..path1",
        ]);
        assert!(!sobrou_mudanca(&do_rclone, Some(&escritas)));
        assert!(!sobrou_mudanca(&Durante::default(), None));
    }

    #[test]
    fn edicao_do_usuario_no_meio_da_rodada_pede_outra() {
        let escritas = vec!["/home/ana/Brisa/sub/novo.txt".to_string()];
        let misturado = durante(&[
            "/home/ana/Brisa/sub/novo.txt",
            "/home/ana/Brisa/relatorio.docx",
        ]);
        assert!(sobrou_mudanca(&misturado, Some(&escritas)));
        // Sem o log do rclone não dá para provar que foi ele.
        assert!(sobrou_mudanca(
            &durante(&["/home/ana/Brisa/sub/novo.txt"]),
            None
        ));
        // Rodada que não escreveu nada: qualquer evento é do usuário.
        assert!(sobrou_mudanca(
            &durante(&["/home/ana/Brisa/a.txt"]),
            Some(&[])
        ));
        let cheio = Durante {
            caminhos: vec![],
            transbordou: true,
        };
        assert!(sobrou_mudanca(&cheio, Some(&escritas)));
    }

    #[test]
    fn fim_da_rodada_marca_a_pasta_so_quando_sobra_evento() {
        let shared = Shared::default();
        shared.syncing.lock().unwrap().insert("p".to_string());
        shared.mark_dirty("p", Path::new("/home/ana/Brisa/sub/novo.txt"));
        // Durante a rodada, nada fica marcado para já.
        assert!(shared.dirty_for("p").is_none());
        shared.syncing.lock().unwrap().clear();
        shared.terminou("p", Some(&["/home/ana/Brisa/sub/novo.txt".to_string()]));
        assert!(shared.dirty_for("p").is_none(), "o evento era do rclone");

        shared.syncing.lock().unwrap().insert("p".to_string());
        shared.mark_dirty("p", Path::new("/home/ana/Brisa/relatorio.docx"));
        shared.syncing.lock().unwrap().clear();
        shared.terminou("p", Some(&["/home/ana/Brisa/sub/novo.txt".to_string()]));
        assert!(
            shared.dirty_for("p").is_some(),
            "a edição do usuário ficou para trás"
        );
        assert!(shared.durante.lock().unwrap().is_empty());
    }

    #[test]
    fn eventos_demais_durante_a_rodada_transbordam() {
        let shared = Shared::default();
        shared.syncing.lock().unwrap().insert("p".to_string());
        for i in 0..=MAX_EVENTOS_DURANTE {
            shared.mark_dirty("p", Path::new(&format!("/b/{i}")));
        }
        let durante = shared.durante.lock().unwrap();
        assert!(durante["p"].transbordou);
        assert_eq!(durante["p"].caminhos.len(), MAX_EVENTOS_DURANTE);
    }

    #[test]
    fn pasta_removida_esquece_a_falha() {
        let grande = PathBuf::from("/p/grande");
        let mut watcher = WatcherFalso {
            cheias: vec![grande.clone()],
            ..Default::default()
        };
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, String> = [(grande.clone(), "g".to_string())].into();
        assert_eq!(sync_watches(&mut watcher, &shared, &wanted).len(), 1);

        // Sem a pasta (desativada ou removida), a falha some; se ela voltar, o
        // aviso volta junto.
        assert!(sync_watches(&mut watcher, &shared, &HashMap::new()).is_empty());
        assert!(shared.watch_failed.lock().unwrap().is_empty());
        assert_eq!(sync_watches(&mut watcher, &shared, &wanted).len(), 1);
    }

    #[test]
    fn ignora_lixo_de_editor_e_de_escritorio() {
        assert!(ignored(Path::new("/p/.~TABELA.xls")));
        assert!(ignored(Path::new("/p/~$contrato.docx")));
        assert!(ignored(Path::new("/p/.goutputstream-ABC123")));
        assert!(ignored(Path::new("/p/nota.tmp")));
        assert!(ignored(Path::new("/p/.git/HEAD")));
        assert!(ignored(Path::new("/p/.brisasync_check")));
        assert!(!ignored(Path::new("/p/foto.jpg")));
        assert!(!ignored(Path::new("/p/pasta/relatorio.docx")));
    }

    #[test]
    fn considera_criacao_alteracao_e_remocao() {
        let evento = |kind| Event {
            kind,
            paths: vec![],
            attrs: Default::default(),
        };
        assert!(relevant(&evento(EventKind::Create(
            notify::event::CreateKind::File
        ))));
        assert!(relevant(&evento(EventKind::Modify(ModifyKind::Any))));
        assert!(relevant(&evento(EventKind::Remove(
            notify::event::RemoveKind::File
        ))));
        assert!(!relevant(&evento(EventKind::Access(
            notify::event::AccessKind::Any
        ))));
    }

    #[test]
    fn pasta_editada_a_espera_de_resync_roda_no_proximo_tique() {
        let mut p = crate::models::Profile {
            id: "p".into(),
            account: "A".into(),
            remote_path: "Docs".into(),
            local_path: "/home/a".into(),
            enabled: true,
            resync_needed: false,
            last_sync: Some(1_000),
            last_error: None,
            last_bytes: 0,
            excluded_folders: vec![],
            sync_interval_min: None,
            filters_applied: None,
            deletes_blocked: false,
        };
        let intervalo = std::time::Duration::from_secs(600);
        assert_eq!(
            desde_a_ultima_rodada(&p, intervalo, 61_000),
            std::time::Duration::from_secs(60)
        );
        p.resync_needed = true;
        assert_eq!(desde_a_ultima_rodada(&p, intervalo, 61_000), intervalo);
        p.resync_needed = false;
        p.last_sync = None;
        assert_eq!(desde_a_ultima_rodada(&p, intervalo, 61_000), intervalo);
    }
}

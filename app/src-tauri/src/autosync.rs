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
    commands::{regras_de_filtro, start_profile_auto},
    condicoes::{Motivo, FORA_DAS_CONDICOES},
    filtro::Filtro,
    models::{now_ms, Modo, Profile, Settings},
    remote_changes::{Alcance, RemoteWatcher},
    state::AppState,
};
use notify::{
    event::{CreateKind, ModifyKind, RemoveKind, RenameMode},
    Event, EventKind, RecursiveMode, Watcher,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, watch};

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
/// No Linux, um watch não recursivo por subpasta: o modo recursivo do
/// `notify` registraria também as pastas que a rodada nem leva
/// (`node_modules`, excluídas), gastando `fs.inotify.max_user_watches`. Nos
/// outros sistemas o watch recursivo é um só para a árvore inteira.
const POR_PASTA: bool = cfg!(target_os = "linux");

/// Uma pasta de perfil que o observador quer acompanhar.
#[derive(Clone)]
struct Alvo {
    profile_id: String,
    /// As regras de filtro em texto, para saber quando mudaram.
    chave: String,
    filtro: Filtro,
}

/// Uma pasta de perfil observada.
struct Observada {
    profile_id: String,
    /// Regras da rodada: o que elas deixam de fora não acorda a pasta.
    filtro: Filtro,
    chave: String,
    /// Diretórios com watch (no Linux, a raiz e cada subpasta incluída).
    pastas: HashSet<PathBuf>,
}

/// Regras calculadas para um perfil e o que as gerou.
struct FiltroGuardado {
    origem: String,
    alvo: Alvo,
    /// `regras_de_filtro` falhou: o alvo é provisório (observa tudo).
    falhou_em: Option<Instant>,
}

impl FiltroGuardado {
    /// Ainda vale para as entradas `origem`? A falha é tentada de novo
    /// depois de `RETRY_WATCH`.
    fn vale_para(&self, origem: &str) -> bool {
        self.origem == origem
            && self
                .falhou_em
                .is_none_or(|quando| quando.elapsed() < RETRY_WATCH)
    }
}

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
    /// Pastas observadas → perfil dono e as regras dele.
    watched: Mutex<HashMap<PathBuf, Observada>>,
    /// Diretórios criados (ou trazidos de fora) numa pasta observada, à espera
    /// do próximo tique para ganhar watch.
    novas_pastas: Mutex<HashSet<PathBuf>>,
    /// Diretórios que saíram da árvore (apagados ou levados embora), à espera
    /// de `unwatch`: o notify não larga os watches de baixo quando a própria
    /// raiz é movida.
    largar: Mutex<HashSet<PathBuf>>,
    /// Regras calculadas por perfil, com o que as gerou: `regras_de_filtro`
    /// pode consultar o rclone, então só é chamada de novo quando muda algo.
    filtros: Mutex<HashMap<String, FiltroGuardado>>,
    /// Pastas que não deu para observar → momento da última tentativa.
    watch_failed: Mutex<HashMap<PathBuf, Instant>>,
    /// Eventos recebidos durante a rodada de cada perfil.
    durante: Mutex<HashMap<String, Durante>>,
    /// Pastas com mudança na nuvem ainda não atendida. O cursor de mudanças
    /// avança por conta: se a pasta estava ocupada (ou na carência) quando a
    /// consulta achou a mudança, ela fica guardada aqui em vez de se perder
    /// até a próxima rodada por intervalo. As rodadas adiadas pelas condições dos
    /// Ajustes voltam por aqui.
    nuvem: Mutex<HashSet<String>>,
    /// Perfis cujas marcas já voltaram à fila depois de uma preparação que
    /// falhou: uma vez por sequência de falhas, para não girar sem fim.
    restauradas: Mutex<HashSet<String>>,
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
        self.rodada_comecou(profile_id);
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

    #[cfg(test)]
    fn take_nuvem(&self, profile_id: &str) {
        if let Ok(mut nuvem) = self.nuvem.lock() {
            nuvem.remove(profile_id);
        }
    }

    /// A preparação falhou antes de a rodada começar: devolve as marcas que o
    /// agendador consumiu, uma vez por sequência de falhas. `attempted` fica
    /// como está, então a nova tentativa ainda espera o COOLDOWN.
    fn restaurar_marcas(&self, profile_id: &str, nuvem: bool, mudanca: Option<Instant>) -> bool {
        // Rodada só por intervalo não tem marca; não gasta a restauração.
        if !nuvem && mudanca.is_none() {
            return false;
        }
        let primeira = self
            .restauradas
            .lock()
            .map(|mut restauradas| restauradas.insert(profile_id.to_string()))
            .unwrap_or(false);
        if !primeira {
            return false;
        }
        if nuvem {
            self.marcar_nuvem(profile_id);
        }
        if let Some(instante) = mudanca {
            // Volta com o instante original (já cumpriu a quietude); um evento
            // que chegou durante a preparação fica com o dele (e a quietude dele).
            if let Ok(mut dirty) = self.dirty.lock() {
                dirty.entry(profile_id.to_string()).or_insert(instante);
            }
        }
        true
    }

    /// Consome só as marcas que dispararam a rodada e devolve o que consumiu
    /// `(nuvem, instante da mudança local)`, para `restaurar_marcas` devolver
    /// exatamente isso se a preparação falhar. A marca local só sai se ainda
    /// estiver pronta agora, sob a trava: um evento que chegou depois da
    /// decisão renova o instante e continua marcado (com a quietude dele). Uma
    /// mudança local ainda em quietude não é levada por uma rodada da nuvem.
    fn consumir_marcas(
        &self,
        profile_id: &str,
        por_mudanca: bool,
        por_nuvem: bool,
    ) -> (bool, Option<Instant>) {
        let mudanca = if por_mudanca {
            self.dirty.lock().ok().and_then(|mut dirty| {
                let pronta = dirty.get(profile_id).is_some_and(|t| t.elapsed() >= QUIET);
                if pronta {
                    dirty.remove(profile_id)
                } else {
                    None
                }
            })
        } else {
            None
        };
        let nuvem = por_nuvem
            && self
                .nuvem
                .lock()
                .map(|mut nuvem| nuvem.remove(profile_id))
                .unwrap_or(false);
        (nuvem, mudanca)
    }

    /// A rodada começou (ou terminou): a próxima falha pode restaurar de novo.
    fn rodada_comecou(&self, profile_id: &str) {
        if let Ok(mut restauradas) = self.restauradas.lock() {
            restauradas.remove(profile_id);
        }
    }

    /// `(por_mudanca, por_nuvem)`: o que pede rodada, dado o tempo `ocioso`
    /// desde a última rodada ou tentativa.
    fn gatilhos(&self, profile_id: &str, ocioso: Duration) -> (bool, bool) {
        let por_mudanca = self
            .dirty_for(profile_id)
            .map(|parado| parado >= QUIET && ocioso >= COOLDOWN)
            .unwrap_or(false);
        // Só a pasta que contém a mudança: um arquivo novo em outro canto da
        // conta não acorda todas as pastas dela.
        let por_nuvem = self.tem_nuvem(profile_id) && ocioso >= COOLDOWN;
        (por_mudanca, por_nuvem)
    }

    fn note_attempt(&self, profile_id: &str) {
        if let Ok(mut attempted) = self.attempted.lock() {
            attempted.insert(profile_id.to_string(), Instant::now());
        }
    }
}

/// Quanto a última sincronização pode estar no futuro por um acerto do relógio.
const FOLGA_DO_RELOGIO: Duration = Duration::from_secs(60);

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
    // Num backup não há o que ressincronizar: a edição só esquece as regras da
    // última rodada (`perfis::aplicar_edicao`).
    let backup_editado = profile.modo.e_backup() && profile.filters_applied.is_none();
    match profile.last_sync {
        // O relógio esteve adiantado: a pasta não espera ele alcançar a data. A
        // tentativa que isto dispara segura as seguintes até o próximo intervalo.
        Some(at) if Duration::from_millis(at.saturating_sub(agora_ms)) > FOLGA_DO_RELOGIO => {
            intervalo
        }
        Some(at) if !profile.resync_needed && !backup_editado => {
            Duration::from_millis(agora_ms.saturating_sub(at))
        }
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
        // Arquivo parcial do rclone durante um download da aba Arquivos.
        || name.ends_with(".partial")
        || name == ".brisasync_check"
        || path.components().any(|part| part.as_os_str() == ".git")
}

/// Caminho relativo à raiz da sincronização, com `/`, como o filtro espera.
fn relativo(raiz: &Path, caminho: &Path) -> String {
    caminho
        .strip_prefix(raiz)
        .map(|resto| {
            resto
                .components()
                .map(|parte| parte.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

/// O caminho (relativo, não vazio) fica fora da rodada: ele mesmo ou alguma
/// pasta acima dele é recusada pelo filtro.
fn fora_do_filtro(filtro: &Filtro, relativo: &str, pasta: bool) -> bool {
    let mut acima = 0;
    while let Some(barra) = relativo[acima..].find('/') {
        acima += barra;
        if filtro.exclui_pasta(&relativo[..acima]) {
            return true;
        }
        acima += 1;
    }
    if pasta {
        filtro.exclui_pasta(relativo)
    } else {
        filtro.exclui(relativo, false)
    }
}

/// O `i`-ésimo caminho do evento deixou a árvore (apagado ou levado embora)?
fn saiu(kind: &EventKind, i: usize) -> bool {
    match kind {
        EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(RenameMode::From)) => true,
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => i == 0,
        _ => false,
    }
}

/// O `i`-ésimo caminho do evento apareceu na árvore (criado ou trazido)?
fn entrou(kind: &EventKind, i: usize) -> bool {
    match kind {
        EventKind::Create(_)
        | EventKind::Modify(ModifyKind::Name(RenameMode::To | RenameMode::Any)) => true,
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => i == 1,
        _ => false,
    }
}

fn handle_event(shared: &Shared, event: Event) {
    if !relevant(&event) {
        return;
    }
    let Ok(mut watched) = shared.watched.lock() else {
        return;
    };
    for (i, path) in event.paths.iter().enumerate() {
        if ignored(path) {
            continue;
        }
        // A pasta observada mais específica é a dona do arquivo.
        let Some((root, observada)) = watched
            .iter_mut()
            .filter(|(root, _)| path.starts_with(root))
            .max_by_key(|(root, _)| root.as_os_str().len())
        else {
            continue;
        };
        if saiu(&event.kind, i) {
            // O que saiu vai para `largar`: se foi a raiz que se mudou, o
            // notify não larga os watches das subpastas sozinho.
            let saidas: Vec<PathBuf> = observada
                .pastas
                .iter()
                .filter(|pasta| pasta.starts_with(path))
                .cloned()
                .collect();
            if !saidas.is_empty() {
                observada.pastas.retain(|pasta| !pasta.starts_with(path));
                if let Ok(mut largar) = shared.largar.lock() {
                    largar.extend(saidas);
                }
            }
        }
        let pasta = match event.kind {
            EventKind::Create(CreateKind::Folder) | EventKind::Remove(RemoveKind::Folder) => true,
            EventKind::Remove(_) => false,
            _ => path.is_dir(),
        };
        let rel = relativo(root, path);
        if !rel.is_empty() && fora_do_filtro(&observada.filtro, &rel, pasta) {
            continue;
        }
        if POR_PASTA && pasta && entrou(&event.kind, i) {
            if let Ok(mut novas) = shared.novas_pastas.lock() {
                novas.insert(path.clone());
            }
        }
        let profile_id = observada.profile_id.clone();
        shared.mark_dirty(&profile_id, path);
    }
}

/// As subpastas diretas de cada uma das `pastas` que a rodada leva (sem o
/// `.git` e o que o filtro deixa de fora). Links não são seguidos (o rclone
/// também não segue). Lê o disco: chame fora do executor assíncrono.
fn subpastas(raiz: &Path, pastas: &[PathBuf], filtro: &Filtro) -> Vec<PathBuf> {
    let mut filhas = Vec::new();
    for pasta in pastas {
        let Ok(entradas) = std::fs::read_dir(pasta) else {
            continue;
        };
        for entrada in entradas.flatten() {
            if !entrada.file_type().is_ok_and(|tipo| tipo.is_dir()) {
                continue;
            }
            let caminho = entrada.path();
            if ignored(&caminho) || filtro.exclui_pasta(&relativo(raiz, &caminho)) {
                continue;
            }
            filhas.push(caminho);
        }
    }
    filhas
}

/// Registra os `diretorios` da pasta `raiz` que ainda não têm watch. Devolve
/// os que ficaram observados (os de antes e os novos) e o primeiro erro. Para
/// no limite do inotify: os seguintes falhariam igual.
fn observar<W: Watcher + ?Sized>(
    watcher: &mut W,
    shared: &Shared,
    raiz: &Path,
    diretorios: Vec<PathBuf>,
) -> (Vec<PathBuf>, Option<notify::Error>) {
    let modo = if POR_PASTA {
        RecursiveMode::NonRecursive
    } else {
        RecursiveMode::Recursive
    };
    let mut observados = Vec::new();
    let mut primeiro_erro = None;
    for diretorio in diretorios {
        let ja_tem = shared
            .watched
            .lock()
            .map(|watched| {
                watched
                    .get(raiz)
                    .map(|observada| observada.pastas.contains(&diretorio))
            })
            .unwrap_or(None);
        match ja_tem {
            // A pasta deixou de ser observada no meio do caminho.
            None => break,
            Some(true) => {
                observados.push(diretorio);
                continue;
            }
            Some(false) => {}
        }
        match watcher.watch(&diretorio, modo) {
            Ok(()) => {
                if let Ok(mut watched) = shared.watched.lock() {
                    if let Some(observada) = watched.get_mut(raiz) {
                        observada.pastas.insert(diretorio.clone());
                    }
                }
                observados.push(diretorio);
            }
            Err(error) => {
                if !POR_PASTA {
                    // O watch recursivo registra subpasta por subpasta e para
                    // no meio quando bate no limite: libera o que entrou.
                    let _ = watcher.unwatch(&diretorio);
                }
                let limite = matches!(error.kind, notify::ErrorKind::MaxFilesWatch);
                primeiro_erro.get_or_insert(error);
                if limite {
                    break;
                }
            }
        }
    }
    (observados, primeiro_erro)
}

/// Observa `inicio` e, no Linux, a subárvore dele, nível por nível: cada
/// pasta ganha watch **antes** de ter as filhas listadas, então uma subpasta
/// criada no meio do percurso (`cp -r`, `unzip`, `git clone`) ou aparece na
/// listagem ou gera um evento de criação. A listagem roda em
/// `spawn_blocking`. Devolve o primeiro erro; os watches que entraram ficam.
async fn observar_arvore<W: Watcher + ?Sized>(
    watcher: &mut W,
    shared: &Shared,
    raiz: &Path,
    inicio: &Path,
    filtro: &Filtro,
) -> Option<notify::Error> {
    let mut nivel = vec![inicio.to_path_buf()];
    let mut primeiro_erro = None;
    loop {
        let (observados, erro) = observar(watcher, shared, raiz, nivel);
        if let Some(erro) = erro {
            let limite = matches!(erro.kind, notify::ErrorKind::MaxFilesWatch);
            primeiro_erro.get_or_insert(erro);
            if limite {
                break;
            }
        }
        if !POR_PASTA || observados.is_empty() {
            break;
        }
        let (raiz_, filtro_) = (raiz.to_path_buf(), filtro.clone());
        nivel = tokio::task::spawn_blocking(move || subpastas(&raiz_, &observados, &filtro_))
            .await
            .unwrap_or_default();
        if nivel.is_empty() {
            break;
        }
    }
    primeiro_erro
}

/// Anota a falha da pasta `raiz`; devolve o aviso só na primeira vez.
fn anotar_falha(
    shared: &Shared,
    raiz: &Path,
    profile_id: &str,
    error: notify::Error,
) -> Option<WatchFalhou> {
    let primeira = shared
        .watch_failed
        .lock()
        .map(|mut falhas| falhas.insert(raiz.to_path_buf(), Instant::now()).is_none())
        .unwrap_or(false);
    primeira.then(|| WatchFalhou {
        path: raiz.to_path_buf(),
        profile_id: profile_id.to_string(),
        limite: matches!(error.kind, notify::ErrorKind::MaxFilesWatch),
        erro: error.to_string(),
    })
}

/// Alinha as pastas observadas com os perfis ativos, criando e removendo watches.
///
/// Devolve as pastas que acabaram de falhar pela primeira vez (as que voltam a
/// falhar nas novas tentativas não são repetidas), para a atividade avisar.
async fn sync_watches<W: Watcher + ?Sized>(
    watcher: &mut W,
    shared: &Shared,
    wanted: &HashMap<PathBuf, Alvo>,
) -> Vec<WatchFalhou> {
    // Pasta que saiu da lista, mudou de dono ou de regras, ou cuja raiz foi
    // apagada ou levada embora: larga tudo dela (se continuar na lista, a
    // árvore é percorrida de novo logo abaixo).
    let largadas: Vec<(PathBuf, HashSet<PathBuf>)> = shared
        .watched
        .lock()
        .map(|mut watched| {
            let sair: Vec<PathBuf> = watched
                .iter()
                .filter(|(root, observada)| {
                    !observada.pastas.contains(*root)
                        || wanted.get(*root).is_none_or(|alvo| {
                            alvo.profile_id != observada.profile_id || alvo.chave != observada.chave
                        })
                })
                .map(|(root, _)| root.clone())
                .collect();
            sair.into_iter()
                .filter_map(|root| watched.remove(&root).map(|obs| (root, obs.pastas)))
                .collect()
        })
        .unwrap_or_default();
    if let Ok(mut falhas) = shared.watch_failed.lock() {
        falhas.retain(|path, _| {
            wanted.contains_key(path) && !largadas.iter().any(|(root, _)| root == path)
        });
    }
    for (_, pastas) in &largadas {
        for pasta in pastas {
            let _ = watcher.unwatch(pasta);
        }
    }
    // Diretórios que saíram da árvore. O notify pode já ter largado o watch
    // (o erro de "não observado" não importa); o que voltou a ser observado
    // desde o evento fica.
    let sairam: Vec<PathBuf> = shared
        .largar
        .lock()
        .map(|mut largar| std::mem::take(&mut *largar).into_iter().collect())
        .unwrap_or_default();
    for pasta in sairam {
        let de_novo = shared
            .watched
            .lock()
            .map(|watched| watched.values().any(|obs| obs.pastas.contains(&pasta)))
            .unwrap_or(false);
        if !de_novo {
            let _ = watcher.unwatch(&pasta);
        }
    }

    let mut novas_falhas = Vec::new();

    // Diretórios criados desde o último tique.
    let novas: HashSet<PathBuf> = shared
        .novas_pastas
        .lock()
        .map(|mut novas| std::mem::take(&mut *novas))
        .unwrap_or_default();
    for nova in novas {
        let dona = shared.watched.lock().ok().and_then(|watched| {
            watched
                .iter()
                .filter(|(root, _)| nova.starts_with(root))
                .max_by_key(|(root, _)| root.as_os_str().len())
                .map(|(root, obs)| (root.clone(), obs.profile_id.clone(), obs.filtro.clone()))
        });
        let Some((root, profile_id, filtro)) = dona else {
            continue;
        };
        if let Some(error) = observar_arvore(watcher, shared, &root, &nova, &filtro).await {
            novas_falhas.extend(anotar_falha(shared, &root, &profile_id, error));
        }
    }

    for (path, alvo) in wanted {
        let (ja_observada, falhou_em) = (
            shared
                .watched
                .lock()
                .map(|watched| watched.contains_key(path))
                .unwrap_or(false),
            shared
                .watch_failed
                .lock()
                .ok()
                .and_then(|falhas| falhas.get(path).copied()),
        );
        match falhou_em {
            // Cada tentativa percorre a árvore inteira: só depois da espera.
            Some(quando) if quando.elapsed() < RETRY_WATCH => continue,
            // Observada por inteiro.
            None if ja_observada => continue,
            _ => {}
        }
        if !ja_observada {
            if let Ok(mut watched) = shared.watched.lock() {
                watched.insert(
                    path.clone(),
                    Observada {
                        profile_id: alvo.profile_id.clone(),
                        filtro: alvo.filtro.clone(),
                        chave: alvo.chave.clone(),
                        pastas: HashSet::new(),
                    },
                );
            }
        }
        match observar_arvore(watcher, shared, path, path, &alvo.filtro).await {
            None => {
                if let Ok(mut falhas) = shared.watch_failed.lock() {
                    falhas.remove(path);
                }
            }
            Some(error) => {
                // Sem a raiz não chega evento nenhum: a pasta não conta como
                // observada e é tentada de novo depois da espera.
                let sem_raiz = shared
                    .watched
                    .lock()
                    .map(|mut watched| {
                        let sem_raiz = watched
                            .get(path)
                            .is_some_and(|observada| !observada.pastas.contains(path));
                        if sem_raiz {
                            if let Some(observada) = watched.remove(path) {
                                return Some(observada.pastas);
                            }
                        }
                        None
                    })
                    .unwrap_or_default();
                for pasta in sem_raiz.into_iter().flatten() {
                    let _ = watcher.unwatch(&pasta);
                }
                novas_falhas.extend(anotar_falha(shared, path, &alvo.profile_id, error));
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

        let mut nuvem = vigiar_nuvem(app.clone());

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
            supervise(&app, &state, &shared, watcher.as_mut(), &mut nuvem).await;
            tokio::time::sleep(TICK).await;
        }
    });
}

/// Ponta do supervisor na checagem da nuvem, que roda em tarefa própria: uma
/// rede lenta (até 10 s por requisição, várias páginas, renovação de token)
/// não pode segurar as decisões das pastas.
struct Nuvem {
    /// Contas a consultar; a tarefa lê sempre a lista mais recente.
    contas: watch::Sender<HashSet<String>>,
    /// Contas com mudança e onde ela caiu.
    mudancas: mpsc::UnboundedReceiver<HashMap<String, Alcance>>,
}

impl Nuvem {
    fn publicar(&self, contas: HashSet<String>) {
        self.contas.send_if_modified(|atuais| {
            let mudou = *atuais != contas;
            if mudou {
                *atuais = contas;
            }
            mudou
        });
    }

    /// O que a checagem já achou. Nunca espera.
    fn recebidas(&mut self) -> Vec<HashMap<String, Alcance>> {
        let mut recebidas = Vec::new();
        while let Ok(mudancas) = self.mudancas.try_recv() {
            recebidas.push(mudancas);
        }
        recebidas
    }
}

/// Intervalo mínimo entre duas confirmações de autorização da mesma conta.
const CONFIRMAR_AUTORIZACAO_A_CADA: Duration = Duration::from_secs(5 * 60);

fn vigiar_nuvem(app: AppHandle) -> Nuvem {
    let (contas, leitor) = watch::channel(HashSet::new());
    let (envio, mudancas) = mpsc::unbounded_channel();
    tauri::async_runtime::spawn(async move {
        // O próprio `RemoteWatcher` espera o intervalo entre as consultas
        // (`REMOTE_POLL_INTERVAL`); aqui só se olha a lista de contas de novo.
        let mut remote_watcher = RemoteWatcher::default();
        // Última confirmação de autorização por conta: no máximo uma a cada
        // `CONFIRMAR_AUTORIZACAO_A_CADA`, para um 401 que se repete não virar
        // uma listagem a cada consulta.
        let mut confirmadas: HashMap<String, Instant> = HashMap::new();
        loop {
            let ativas = leitor.borrow().clone();
            let state = app.state::<AppState>();
            let achadas = remote_watcher.check_accounts(&state, &ativas).await;
            for conta in remote_watcher.tomar_recusadas() {
                if confirmadas
                    .get(&conta)
                    .is_some_and(|quando| quando.elapsed() < CONFIRMAR_AUTORIZACAO_A_CADA)
                {
                    continue;
                }
                confirmadas.insert(conta.clone(), Instant::now());
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app.state::<AppState>();
                    if crate::commands::confirmar_autorizacao_recusada(&state, &conta).await {
                        let _ = app.emit("sync://changed", ());
                    }
                });
            }
            if !achadas.is_empty() && envio.send(achadas).is_err() {
                break;
            }
            tokio::time::sleep(TICK).await;
        }
    });
    Nuvem { contas, mudancas }
}

/// A pasta não pode começar outra rodada agora? Com tarefa registrada, os
/// eventos vão para `durante` e o que estava marcado antes entra nela. Em
/// preparação ainda não há tarefa: a marca fica, senão uma edição feita
/// nesse meio-tempo se perderia se a preparação não chegar ao rclone.
fn ocupada(
    shared: &Shared,
    profile_id: &str,
    pending: &HashSet<String>,
    ocupadas: &HashSet<String>,
) -> bool {
    if pending.contains(profile_id) {
        shared.take_dirty(profile_id);
        return true;
    }
    ocupadas.contains(profile_id)
}

/// As pastas a observar, com as regras de filtro da rodada de cada uma.
async fn alvos(state: &AppState, shared: &Shared, profiles: &[Profile]) -> HashMap<PathBuf, Alvo> {
    let ignorar = state.settings.lock().await.ignore_rules.clone();
    let mut alvos = HashMap::new();
    // Num backup da nuvem, o que muda no computador não pede rodada.
    for profile in profiles
        .iter()
        .filter(|profile| profile.enabled && profile.modo != Modo::DaNuvem)
    {
        let path = PathBuf::from(&profile.local_path);
        if !path.is_dir() {
            continue;
        }
        // O que entra nas regras; a conta só muda o Cofre Pessoal, na raiz.
        let origem = format!(
            "{ignorar:?}|{:?}|{}|{}",
            profile.excluded_folders, profile.remote_path, profile.account
        );
        let guardado = shared.filtros.lock().ok().and_then(|filtros| {
            filtros
                .get(&profile.id)
                .filter(|guardado| guardado.vale_para(&origem))
                .map(|guardado| guardado.alvo.clone())
        });
        let alvo = match guardado {
            Some(alvo) => alvo,
            None => {
                // Sem as regras (provedor desconhecido), observa tudo, como
                // antes, e tenta de novo depois da espera; a rodada em si
                // não começa sem elas.
                let lidas = regras_de_filtro(state, profile).await;
                let falhou_em = lidas.is_err().then(Instant::now);
                let regras = lidas.unwrap_or_default();
                let alvo = Alvo {
                    profile_id: profile.id.clone(),
                    chave: regras.join("\n"),
                    filtro: Filtro::novo(&regras),
                };
                if let Ok(mut filtros) = shared.filtros.lock() {
                    filtros.insert(
                        profile.id.clone(),
                        FiltroGuardado {
                            origem,
                            alvo: alvo.clone(),
                            falhou_em,
                        },
                    );
                }
                alvo
            }
        };
        alvos.insert(path, alvo);
    }
    if let Ok(mut filtros) = shared.filtros.lock() {
        filtros.retain(|id, _| profiles.iter().any(|profile| profile.id == *id));
    }
    alvos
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
    shared: &Arc<Shared>,
    mut watcher: Option<&mut W>,
    nuvem: &mut Nuvem,
) {
    if crate::commands::rodadas_suspensas(state) {
        shared.clear_dirty();
        nuvem.publicar(HashSet::new());
        mostrar_espera(app, state, None, None).await;
        return;
    }

    let settings = state.settings.lock().await.clone();
    if !settings.auto_sync {
        shared.clear_dirty();
        nuvem.publicar(HashSet::new());
        // Sem sincronização automática não há motivo para observar pastas.
        if let Some(watcher) = watcher.as_deref_mut() {
            let _ = sync_watches(watcher, shared, &HashMap::new()).await;
        }
        repetir_as_adiadas(app, state, &settings).await;
        return;
    }

    let motivo = state.condicoes.avaliar(&settings).await;
    mostrar_espera(app, state, motivo, None).await;
    if motivo.is_none() {
        // Uma rodada que não pôde começar volta como uma mudança por atender.
        for id in state.condicoes.tomar_adiadas() {
            shared.marcar_nuvem(&id);
        }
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

    if let Some(watcher) = watcher {
        let wanted = alvos(state, shared, &profiles).await;
        for falha in sync_watches(watcher, shared, &wanted).await {
            avisar_falha_de_watch(state, &falha).await;
        }
    }
    // Em preparação (listagem, conferência dos lados) ou na fila conta como
    // ocupada. A preparação roda à parte, antes da vez, e não segura as outras.
    let ocupadas: HashSet<String> = state.pastas_em_andamento().await.into_iter().collect();

    let interval = Duration::from_secs(settings.sync_interval_min.max(1) * 60);

    let active_accounts: HashSet<String> = profiles
        .iter()
        .filter(|profile| profile.enabled && !pending.contains(&profile.id))
        .filter(|profile| profile.modo != Modo::ParaNuvem)
        .map(|profile| profile.account.clone())
        .collect();
    nuvem.publicar(active_accounts);
    let changed_accounts = nuvem.recebidas();

    let vez = pastas_da_vez(
        shared,
        &profiles,
        &pending,
        &ocupadas,
        &changed_accounts,
        interval,
        motivo.is_some(),
    );
    for (profile, marcas) in vez {
        // Cada pasta prepara a própria rodada em tarefa separada: a conferência
        // de segurança de uma árvore lenta não atrasa as outras pastas.
        let app = app.clone();
        let shared = Arc::clone(shared);
        let id = profile.id.clone();
        let local_path = profile.local_path.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            iniciar_automatica(&app, &state, &shared, &id, &local_path, marcas).await;
        });
    }
}

/// Põe na tela por que o automático espera, só quando muda.
async fn mostrar_espera(
    app: &AppHandle,
    state: &AppState,
    motivo: Option<Motivo>,
    so_estas: Option<Vec<String>>,
) {
    if state.condicoes.mostrar(motivo, so_estas) {
        let _ = app.emit("sync://snapshot", crate::commands::snapshot(state).await);
    }
}

/// Com a sincronização automática desligada ainda há as novas tentativas depois de
/// uma falha: as que esperavam o horário, a bateria ou a rede saem ao liberar.
async fn repetir_as_adiadas(app: &AppHandle, state: &AppState, settings: &Settings) {
    state.condicoes.esquecer_as_do_automatico();
    let motivo = if state.condicoes.ha_adiadas() {
        state.condicoes.avaliar(settings).await
    } else {
        None
    };
    let so_estas = Some(state.condicoes.adiadas());
    mostrar_espera(app, state, motivo, so_estas).await;
    if motivo.is_none() {
        for id in state.condicoes.tomar_adiadas() {
            crate::monitor::schedule_retry(app, id, Duration::ZERO);
        }
    }
}

/// O que o agendador consumiu para pedir a rodada: `(por_nuvem, por_mudanca)`.
type Marcas = (bool, Option<Instant>);

/// As pastas que pedem rodada agora, com as marcas delas já consumidas.
/// `barrado` = o horário, a bateria ou a rede não deixam (`condicoes`): ninguém
/// roda, e as marcas ficam para quando liberar.
fn pastas_da_vez<'a>(
    shared: &Shared,
    profiles: &'a [Profile],
    pending: &HashSet<String>,
    ocupadas: &HashSet<String>,
    changed_accounts: &[HashMap<String, Alcance>],
    interval: Duration,
    barrado: bool,
) -> Vec<(&'a Profile, Marcas)> {
    let mut vez = Vec::new();
    // Pasta com exclusões barradas espera o usuário decidir (confirmar ou
    // restaurar); rodá-la de novo só repetiria o mesmo erro. A que espera a
    // confirmação de um resync também: rodá-la seria ressincronizar sem ela.
    for profile in profiles.iter().filter(|profile| {
        profile.enabled && !profile.deletes_blocked && !profile.espera_ressincronizar()
    }) {
        // Guardada antes de olhar se a pasta está ocupada: o cursor da conta
        // já avançou, então esta é a única chance de não perder a mudança.
        if mudou_na_nuvem(profile, changed_accounts) {
            shared.marcar_nuvem(&profile.id);
        }

        if ocupada(shared, &profile.id, pending, ocupadas) {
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
        let (por_mudanca, por_nuvem) = shared.gatilhos(&profile.id, ocioso);

        if barrado || (!por_intervalo && !por_mudanca && !por_nuvem) {
            continue;
        }

        let marcas = shared.consumir_marcas(&profile.id, por_mudanca, por_nuvem);
        shared.note_attempt(&profile.id);
        vez.push((profile, marcas));
    }
    vez
}

/// Alguma das mudanças achadas nas contas pede rodada da pasta? Num backup do
/// computador, o que muda na nuvem não pede.
fn mudou_na_nuvem(profile: &Profile, contas: &[HashMap<String, Alcance>]) -> bool {
    profile.modo != Modo::ParaNuvem
        && contas.iter().any(|mudancas| {
            mudancas
                .get(&profile.account)
                .is_some_and(|alcance| alcance.afeta(&profile.remote_path))
        })
}

/// Uma rodada pedida pelo agendador. Erro vira aviso na pasta e na atividade.
/// `marcas`: `(por_nuvem, por_mudanca)` que o agendador consumiu para pedi-la.
async fn iniciar_automatica(
    app: &AppHandle,
    state: &AppState,
    shared: &Shared,
    id: &str,
    local_path: &str,
    (por_nuvem, por_mudanca): Marcas,
) {
    let Err(error) = start_profile_auto(state, id).await else {
        shared.rodada_comecou(id);
        return;
    };
    // Pausa que chegou durante a preparação não é falha da pasta, nem a pasta
    // ter sido editada, desativada ou removida no meio do caminho: a retomada
    // e a próxima leitura das pastas já pedem a rodada de novo.
    if crate::commands::rodadas_suspensas(state) || !deve_restaurar(&error) {
        return;
    }
    // Falhou antes de a rodada existir (listagem, rede, rclone recusou): a
    // mudança volta à fila em vez de esperar o intervalo inteiro.
    shared.restaurar_marcas(id, por_nuvem, por_mudanca);
    // Token recusado na preparação: o mesmo reparo de contas que o monitor
    // faz quando uma rodada falha assim (no máximo a cada 10 minutos).
    if crate::monitor::texto::falha_de_token(&error.message) {
        crate::monitor::reparar_contas_em_segundo_plano(app);
    }
    // Se o pedido nem chegou ao rclone, a pasta precisa mostrar o erro —
    // senão o cartão continua “em dia” enquanto a atividade diz o contrário.
    crate::commands::registrar_falha_de_inicio(
        state,
        id,
        "Sincronização automática",
        "Automatic sync",
        &error,
        &format!("{local_path}: {error}"),
    )
    .await;
    let _ = app.emit("sync://changed", ());
}

/// Falha de preparação que devolve as marcas e vira erro na pasta. Pausa
/// (inclusive manutenção), pasta alterada e pasta já ocupada não: quem as
/// causou dispara a pasta de novo. Automático desligado também não: religado,
/// o intervalo pede a rodada. Nem fora das condições: a pasta já está guardada em
/// `Condicoes::adiar`.
fn deve_restaurar(error: &crate::error::AppError) -> bool {
    use crate::commands::{
        AUTOMATICO_DESLIGADO, EM_ESPERA, ESCOLHA_PENDENTE, PASTA_ALTERADA, PASTA_SINCRONIZANDO,
        PAUSADA, RESSINCRONIZAR_PENDENTE,
    };
    !matches!(
        error.code.as_deref(),
        Some(
            PAUSADA
                | PASTA_ALTERADA
                | PASTA_SINCRONIZANDO
                | RESSINCRONIZAR_PENDENTE
                | ESCOLHA_PENDENTE
                | AUTOMATICO_DESLIGADO
                | EM_ESPERA
                | FORA_DAS_CONDICOES
        )
    )
}

#[cfg(test)]
mod tests {
    use super::{alvos, mudou_na_nuvem, pastas_da_vez, Marcas};
    use super::{
        desde_a_ultima_rodada, deve_restaurar, handle_event, ignored, ocupada, relevant,
        sobrou_mudanca, sync_watches, Alvo, Durante, FiltroGuardado, Observada, Shared, COOLDOWN,
        MAX_EVENTOS_DURANTE, QUIET, RETRY_WATCH,
    };
    use crate::filtro::Filtro;
    use crate::models::{Modo, Profile};
    use crate::remote_changes::Alcance;
    use crate::state::AppState;
    use notify::{
        event::{CreateKind, ModifyKind},
        Event, EventKind, RecursiveMode, Watcher,
    };
    use std::collections::{HashMap, HashSet};
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    /// Watcher de mentira: falha nas pastas de `cheias` como o inotify falha
    /// quando o limite acaba, e anota cada chamada.
    #[derive(Default)]
    struct WatcherFalso {
        cheias: Vec<PathBuf>,
        watches: Vec<PathBuf>,
        modos: Vec<RecursiveMode>,
        unwatches: Vec<PathBuf>,
        /// Ao observar a primeira pasta do par, cria a segunda no disco: uma
        /// subpasta que aparece depois da listagem (`cp -r`, `unzip`).
        cria_ao_observar: Option<(PathBuf, PathBuf)>,
    }

    impl Watcher for WatcherFalso {
        fn new<F: notify::EventHandler>(_: F, _: notify::Config) -> notify::Result<Self> {
            Ok(Self::default())
        }
        fn watch(&mut self, path: &Path, modo: RecursiveMode) -> notify::Result<()> {
            self.watches.push(path.to_path_buf());
            self.modos.push(modo);
            if let Some((gatilho, nova)) = &self.cria_ao_observar {
                if gatilho == path {
                    std::fs::create_dir_all(nova).unwrap();
                }
            }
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

    #[tokio::test]
    async fn pasta_que_estoura_o_limite_nao_e_tentada_a_cada_tique() {
        let grande = PathBuf::from("/p/grande");
        let pequena = PathBuf::from("/p/pequena");
        let mut watcher = WatcherFalso {
            cheias: vec![grande.clone()],
            ..Default::default()
        };
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, Alvo> = [
            (grande.clone(), alvo("g", &[])),
            (pequena.clone(), alvo("p", &[])),
        ]
        .into();

        let falhas = sync_watches(&mut watcher, &shared, &wanted).await;
        assert_eq!(falhas.len(), 1);
        assert_eq!(falhas[0].profile_id, "g");
        assert!(falhas[0].limite);
        // Sem a raiz, a pasta não conta como observada.
        assert!(!shared.watched.lock().unwrap().contains_key(&grande));
        assert!(shared.watched.lock().unwrap().contains_key(&pequena));

        // Os próximos tiques não percorrem a pasta grande de novo.
        for _ in 0..5 {
            assert!(sync_watches(&mut watcher, &shared, &wanted)
                .await
                .is_empty());
        }
        assert_eq!(watcher.watches.iter().filter(|p| **p == grande).count(), 1);

        // Passada a espera, tenta de novo, sem repetir o aviso.
        let antes = Instant::now().checked_sub(RETRY_WATCH).unwrap();
        shared
            .watch_failed
            .lock()
            .unwrap()
            .insert(grande.clone(), antes);
        assert!(sync_watches(&mut watcher, &shared, &wanted)
            .await
            .is_empty());
        assert_eq!(watcher.watches.iter().filter(|p| **p == grande).count(), 2);

        // Com o limite aumentado, a pasta passa a ser observada e sai das falhas.
        watcher.cheias.clear();
        shared
            .watch_failed
            .lock()
            .unwrap()
            .insert(grande.clone(), antes);
        assert!(sync_watches(&mut watcher, &shared, &wanted)
            .await
            .is_empty());
        assert!(shared.watched.lock().unwrap().contains_key(&grande));
        assert!(shared.watch_failed.lock().unwrap().is_empty());
    }

    /// Com o inotify de verdade: precisa de um limite baixo, por exemplo
    /// `echo 200 | sudo tee /proc/sys/fs/inotify/max_user_watches`, e depois
    /// `cargo test -- --ignored inotify_real`.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore]
    async fn inotify_real_libera_o_limite_quando_a_pasta_sai() {
        let raiz = std::env::temp_dir().join(format!("brisasync-inotify-{}", std::process::id()));
        let grande = raiz.join("grande");
        let pequena = raiz.join("pequena");
        for i in 0..2000 {
            std::fs::create_dir_all(grande.join(format!("d{i}"))).unwrap();
            // Excluídas pelo filtro: não gastam watch.
            std::fs::create_dir_all(pequena.join(format!("node_modules/d{i}"))).unwrap();
        }
        for i in 0..10 {
            std::fs::create_dir_all(pequena.join(format!("d{i}"))).unwrap();
        }

        let mut watcher = notify::recommended_watcher(|_| {}).unwrap();
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, Alvo> = [(grande.clone(), alvo("g", &[]))].into();
        let falhas = sync_watches(&mut watcher, &shared, &wanted).await;
        assert_eq!(falhas.len(), 1, "a pasta grande devia estourar o limite");
        assert!(falhas[0].limite, "erro inesperado: {}", falhas[0].erro);
        // Continua observada no que deu.
        assert!(shared.watched.lock().unwrap().contains_key(&grande));

        // Sem a grande, o limite volta para a pequena.
        let wanted: HashMap<PathBuf, Alvo> =
            [(pequena.clone(), alvo("p", &["- node_modules/"]))].into();
        assert!(sync_watches(&mut watcher, &shared, &wanted)
            .await
            .is_empty());
        assert_eq!(shared.watched.lock().unwrap()[&pequena].pastas.len(), 11);

        let _ = std::fs::remove_dir_all(&raiz);
    }

    /// Com o inotify de verdade: só subpastas incluídas ganham watch, e uma
    /// pasta criada depois passa a avisar depois do tique seguinte.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn inotify_real_acompanha_pasta_nova_e_ignora_excluida() {
        let raiz = arvore("inotify-nova", &["node_modules/x", "a"]);
        let shared = std::sync::Arc::new(Shared::default());
        let mut watcher = super::criar_observador(&shared).unwrap();
        let wanted: HashMap<PathBuf, Alvo> =
            [(raiz.clone(), alvo("p", &["- node_modules/"]))].into();
        assert!(sync_watches(&mut watcher, &shared, &wanted)
            .await
            .is_empty());
        assert_eq!(shared.watched.lock().unwrap()[&raiz].pastas.len(), 2);

        let espera_sujar = |esperado: bool| {
            let shared = shared.clone();
            async move {
                for _ in 0..100 {
                    if shared.dirty_for("p").is_some() == esperado {
                        return true;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                false
            }
        };

        std::fs::write(raiz.join("node_modules/x/y.js"), "x").unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(
            shared.dirty_for("p").is_none(),
            "node_modules sujou a pasta"
        );

        std::fs::create_dir(raiz.join("nova")).unwrap();
        assert!(espera_sujar(true).await);
        shared.take_dirty("p");
        sync_watches(&mut watcher, &shared, &wanted).await;
        std::fs::write(raiz.join("nova/z.txt"), "z").unwrap();
        assert!(espera_sujar(true).await, "a pasta nova não avisou");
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

    #[tokio::test]
    async fn pasta_removida_esquece_a_falha() {
        let grande = PathBuf::from("/p/grande");
        let mut watcher = WatcherFalso {
            cheias: vec![grande.clone()],
            ..Default::default()
        };
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, Alvo> = [(grande.clone(), alvo("g", &[]))].into();
        assert_eq!(sync_watches(&mut watcher, &shared, &wanted).await.len(), 1);

        // Sem a pasta (desativada ou removida), a falha some; se ela voltar, o
        // aviso volta junto.
        assert!(sync_watches(&mut watcher, &shared, &HashMap::new())
            .await
            .is_empty());
        assert!(shared.watch_failed.lock().unwrap().is_empty());
        assert_eq!(sync_watches(&mut watcher, &shared, &wanted).await.len(), 1);
    }

    fn evento(kind: EventKind, caminho: &str) -> Event {
        Event {
            kind,
            paths: vec![PathBuf::from(caminho)],
            attrs: Default::default(),
        }
    }

    fn alvo(profile_id: &str, regras: &[&str]) -> Alvo {
        let regras: Vec<String> = regras.iter().map(|r| r.to_string()).collect();
        Alvo {
            profile_id: profile_id.to_string(),
            chave: regras.join("\n"),
            filtro: Filtro::novo(&regras),
        }
    }

    /// `Shared` com o perfil `p` observando `raiz` sob as `regras`.
    fn observando(raiz: &str, regras: &[&str]) -> Shared {
        let shared = Shared::default();
        let alvo = alvo("p", regras);
        shared.watched.lock().unwrap().insert(
            PathBuf::from(raiz),
            Observada {
                profile_id: alvo.profile_id,
                filtro: alvo.filtro,
                chave: alvo.chave,
                pastas: Default::default(),
            },
        );
        shared
    }

    #[test]
    fn evento_em_node_modules_nao_suja() {
        let shared = observando("/r", &["- node_modules/"]);
        handle_event(
            &shared,
            evento(
                EventKind::Create(CreateKind::File),
                "/r/node_modules/x/y.js",
            ),
        );
        assert!(shared.dirty_for("p").is_none());
        handle_event(
            &shared,
            evento(EventKind::Create(CreateKind::Folder), "/r/node_modules"),
        );
        assert!(shared.dirty_for("p").is_none());
        handle_event(
            &shared,
            evento(EventKind::Modify(ModifyKind::Any), "/r/src/y.js"),
        );
        assert!(shared.dirty_for("p").is_some());
    }

    #[test]
    fn evento_em_pasta_excluida_nao_suja() {
        // As mesmas regras que `regras_de_filtro` monta para a excluída `Fotos`.
        let shared = observando("/r", &["- *.bak", "- /Fotos/**"]);
        for caminho in ["/r/Fotos/a.jpg", "/r/Fotos/2024/b.jpg", "/r/Docs/velho.bak"] {
            handle_event(&shared, evento(EventKind::Modify(ModifyKind::Any), caminho));
            assert!(shared.dirty_for("p").is_none(), "{caminho} sujou a pasta");
        }
        handle_event(
            &shared,
            evento(EventKind::Modify(ModifyKind::Any), "/r/Docs/a.txt"),
        );
        assert!(shared.dirty_for("p").is_some());
    }

    #[test]
    fn evento_durante_preparacao_nao_some() {
        let shared = Shared::default();
        shared.mark_dirty("p", Path::new("/r/a.txt"));
        let ocupadas: HashSet<String> = ["p".to_string()].into();
        // Em preparação, ainda sem tarefa registrada: a marca fica.
        assert!(ocupada(&shared, "p", &HashSet::new(), &ocupadas));
        assert!(shared.dirty_for("p").is_some());
        // Com a tarefa registrada, os eventos passam a ir para `durante`.
        assert!(ocupada(&shared, "p", &ocupadas, &ocupadas));
        assert!(shared.dirty_for("p").is_none());
        assert!(!ocupada(&shared, "q", &HashSet::new(), &ocupadas));
    }

    fn arvore(nome: &str, pastas: &[&str]) -> PathBuf {
        let raiz =
            std::env::temp_dir().join(format!("brisasync-autosync-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        for pasta in pastas {
            std::fs::create_dir_all(raiz.join(pasta)).unwrap();
        }
        std::fs::write(raiz.join("solto.txt"), "x").unwrap();
        raiz
    }

    #[tokio::test]
    async fn observa_cada_subpasta_menos_as_excluidas() {
        let raiz = arvore(
            "subpastas",
            &["a/b", "node_modules/x", "Fotos/2024", ".git/objects"],
        );
        let mut watcher = WatcherFalso::default();
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, Alvo> =
            [(raiz.clone(), alvo("p", &["- node_modules/", "- /Fotos/**"]))].into();
        assert!(sync_watches(&mut watcher, &shared, &wanted)
            .await
            .is_empty());
        let mut vistas = watcher.watches.clone();
        vistas.sort();
        assert_eq!(vistas, vec![raiz.clone(), raiz.join("a"), raiz.join("a/b")]);
        assert!(watcher
            .modos
            .iter()
            .all(|modo| *modo == RecursiveMode::NonRecursive));

        // Pasta que sai da lista larga todas as subpastas.
        assert!(sync_watches(&mut watcher, &shared, &HashMap::new())
            .await
            .is_empty());
        let mut largadas = watcher.unwatches.clone();
        largadas.sort();
        assert_eq!(largadas, vistas);
        assert!(shared.watched.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[tokio::test]
    async fn pasta_criada_ganha_watch_e_excluida_nao() {
        let raiz = arvore("criada", &["a"]);
        let mut watcher = WatcherFalso::default();
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, Alvo> =
            [(raiz.clone(), alvo("p", &["- node_modules/"]))].into();
        sync_watches(&mut watcher, &shared, &wanted).await;
        assert_eq!(watcher.watches.len(), 2);

        std::fs::create_dir_all(raiz.join("nova/funda")).unwrap();
        std::fs::create_dir_all(raiz.join("node_modules/pacote")).unwrap();
        for nome in ["nova", "node_modules"] {
            handle_event(
                &shared,
                evento(
                    EventKind::Create(CreateKind::Folder),
                    raiz.join(nome).to_str().unwrap(),
                ),
            );
        }
        assert!(sync_watches(&mut watcher, &shared, &wanted)
            .await
            .is_empty());
        let novas: Vec<PathBuf> = watcher.watches[2..].to_vec();
        assert_eq!(novas, vec![raiz.join("nova"), raiz.join("nova/funda")]);

        // Pasta apagada some da conta: se voltar, é observada de novo.
        handle_event(
            &shared,
            evento(
                EventKind::Remove(notify::event::RemoveKind::Folder),
                raiz.join("nova").to_str().unwrap(),
            ),
        );
        let pastas = shared.watched.lock().unwrap()[&raiz].pastas.clone();
        assert!(!pastas.contains(&raiz.join("nova")));
        assert!(!pastas.contains(&raiz.join("nova/funda")));
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[tokio::test]
    async fn subpasta_que_falha_nao_derruba_a_pasta() {
        let raiz = arvore("falha", &["a/b", "c"]);
        let mut watcher = WatcherFalso {
            cheias: vec![raiz.join("a/b")],
            ..Default::default()
        };
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, Alvo> = [(raiz.clone(), alvo("p", &[]))].into();
        let falhas = sync_watches(&mut watcher, &shared, &wanted).await;
        assert_eq!(falhas.len(), 1);
        assert_eq!(falhas[0].path, raiz);
        assert!(falhas[0].limite);
        // A pasta continua observada no que deu.
        let pastas = shared.watched.lock().unwrap()[&raiz].pastas.clone();
        assert!(pastas.contains(&raiz));
        assert!(!pastas.contains(&raiz.join("a/b")));
        assert!(watcher.unwatches.is_empty());

        // Sem aviso repetido nem nova tentativa antes da espera.
        let tentativas = watcher.watches.len();
        assert!(sync_watches(&mut watcher, &shared, &wanted)
            .await
            .is_empty());
        assert_eq!(watcher.watches.len(), tentativas);

        // Passada a espera, só o que faltou é tentado de novo.
        watcher.cheias.clear();
        let antes = Instant::now().checked_sub(RETRY_WATCH).unwrap();
        shared
            .watch_failed
            .lock()
            .unwrap()
            .insert(raiz.clone(), antes);
        assert!(sync_watches(&mut watcher, &shared, &wanted)
            .await
            .is_empty());
        let tentadas: HashSet<PathBuf> = watcher.watches[tentativas..].iter().cloned().collect();
        assert!(tentadas.contains(&raiz.join("a/b")));
        assert!(tentadas.is_disjoint(&pastas), "repetiu pasta já observada");
        assert_eq!(shared.watched.lock().unwrap()[&raiz].pastas.len(), 4);
        assert!(shared.watch_failed.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[tokio::test]
    async fn raiz_apagada_e_recriada_volta_a_ser_observada() {
        let raiz = arvore("recriada", &["a"]);
        let mut watcher = WatcherFalso::default();
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, Alvo> = [(raiz.clone(), alvo("p", &[]))].into();
        sync_watches(&mut watcher, &shared, &wanted).await;
        handle_event(
            &shared,
            evento(
                EventKind::Remove(notify::event::RemoveKind::Folder),
                raiz.to_str().unwrap(),
            ),
        );
        sync_watches(&mut watcher, &shared, &wanted).await;
        assert_eq!(
            watcher.watches.len(),
            4,
            "a raiz devia ser observada de novo"
        );
        assert!(shared.watched.lock().unwrap()[&raiz].pastas.contains(&raiz));
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[tokio::test]
    async fn raiz_levada_embora_larga_todas_as_subpastas() {
        let raiz = arvore("levada", &["a/b", "c"]);
        let mut watcher = WatcherFalso::default();
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, Alvo> = [(raiz.clone(), alvo("p", &[]))].into();
        sync_watches(&mut watcher, &shared, &wanted).await;
        let observadas: HashSet<PathBuf> = watcher.watches.iter().cloned().collect();
        assert_eq!(observadas.len(), 4);

        // Para a Lixeira: o notify avisa só a raiz (MOVE_SELF).
        handle_event(
            &shared,
            evento(
                EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::From)),
                raiz.to_str().unwrap(),
            ),
        );
        sync_watches(&mut watcher, &shared, &HashMap::new()).await;
        let largadas: HashSet<PathBuf> = watcher.unwatches.iter().cloned().collect();
        assert_eq!(largadas, observadas);
        assert!(shared.largar.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[tokio::test]
    async fn subpasta_criada_durante_o_percurso_ganha_watch() {
        let raiz = arvore("tardia", &["a"]);
        let tardia = raiz.join("a/tardia/funda");
        let mut watcher = WatcherFalso {
            cria_ao_observar: Some((raiz.clone(), tardia.clone())),
            ..Default::default()
        };
        let shared = Shared::default();
        let wanted: HashMap<PathBuf, Alvo> = [(raiz.clone(), alvo("p", &[]))].into();
        assert!(sync_watches(&mut watcher, &shared, &wanted)
            .await
            .is_empty());
        let pastas = shared.watched.lock().unwrap()[&raiz].pastas.clone();
        assert!(pastas.contains(&raiz.join("a/tardia")));
        assert!(pastas.contains(&tardia));
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn regras_que_falharam_sao_lidas_de_novo_depois_da_espera() {
        let mut guardado = FiltroGuardado {
            origem: "x".to_string(),
            alvo: alvo("p", &[]),
            falhou_em: None,
        };
        assert!(guardado.vale_para("x"));
        assert!(!guardado.vale_para("y"));
        guardado.falhou_em = Some(Instant::now());
        assert!(guardado.vale_para("x"));
        guardado.falhou_em = Instant::now().checked_sub(RETRY_WATCH);
        assert!(!guardado.vale_para("x"));
    }

    #[test]
    fn renomear_nao_enfileira_a_pasta_duas_vezes() {
        let raiz = arvore("renomeada", &["nova"]);
        let shared = observando(raiz.to_str().unwrap(), &[]);
        let nova = raiz.join("nova");
        handle_event(
            &shared,
            evento(
                EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::To)),
                nova.to_str().unwrap(),
            ),
        );
        handle_event(
            &shared,
            Event {
                kind: EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::Both)),
                paths: vec![raiz.join("velha"), nova.clone()],
                attrs: Default::default(),
            },
        );
        assert_eq!(shared.novas_pastas.lock().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[tokio::test]
    async fn regras_novas_refazem_os_watches() {
        let raiz = arvore("regras", &["build/x", "src"]);
        let mut watcher = WatcherFalso::default();
        let shared = Shared::default();
        let antes: HashMap<PathBuf, Alvo> = [(raiz.clone(), alvo("p", &[]))].into();
        sync_watches(&mut watcher, &shared, &antes).await;
        assert_eq!(watcher.watches.len(), 4);

        let depois: HashMap<PathBuf, Alvo> = [(raiz.clone(), alvo("p", &["- build/"]))].into();
        sync_watches(&mut watcher, &shared, &depois).await;
        assert_eq!(watcher.unwatches.len(), 4);
        let pastas = shared.watched.lock().unwrap()[&raiz].pastas.clone();
        assert_eq!(pastas, [raiz.clone(), raiz.join("src")].into());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn ignora_lixo_de_editor_e_de_escritorio() {
        assert!(ignored(Path::new("/p/.~TABELA.xls")));
        assert!(ignored(Path::new(
            "/p/.brisasync-0123456789abcdef.tmp.a1b2.partial"
        )));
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
            last_error_code: None,
            last_bytes: 0,
            excluded_folders: vec![],
            sync_interval_min: None,
            filters_applied: None,
            deletes_blocked: false,
            itens_na_ultima_rodada: None,
            modo: Default::default(),
            vazio_aceito: false,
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

        // Backup editado: sem ressincronização, a falta das regras diz o mesmo.
        p.last_sync = Some(1_000);
        p.modo = Modo::ParaNuvem;
        assert_eq!(desde_a_ultima_rodada(&p, intervalo, 61_000), intervalo);
        p.filters_applied = Some(String::new());
        assert_eq!(
            desde_a_ultima_rodada(&p, intervalo, 61_000),
            std::time::Duration::from_secs(60)
        );
    }

    /// Cada modo só acorda com a mudança da origem.
    #[tokio::test]
    async fn backup_so_acorda_com_a_mudanca_da_origem() {
        let dir = std::env::temp_dir().join(format!("brisasync-acorda-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::load(dir.join("dados"));
        let mut p: Profile = serde_json::from_value(serde_json::json!({
            "id": "p", "account": "A", "remotePath": "Docs",
            "localPath": dir.to_string_lossy(), "enabled": true, "resyncNeeded": false,
        }))
        .unwrap();
        let mudancas = [HashMap::from([("A".to_string(), Alcance::Conta)])];
        for (modo, da_nuvem, do_computador) in [
            (Modo::DoisSentidos, true, true),
            (Modo::ParaNuvem, false, true),
            (Modo::DaNuvem, true, false),
        ] {
            p.modo = modo.clone();
            assert_eq!(mudou_na_nuvem(&p, &mudancas), da_nuvem, "{modo:?}");
            let observadas = alvos(&state, &Shared::default(), std::slice::from_ref(&p)).await;
            assert_eq!(observadas.len(), usize::from(do_computador), "{modo:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn pasta_em_dia(id: &str) -> Profile {
        serde_json::from_value(serde_json::json!({
            "id": id, "account": "A", "remotePath": id, "localPath": format!("/x/{id}"),
            "enabled": true, "resyncNeeded": false,
            "lastSync": crate::models::now_ms() - 60_000,
        }))
        .unwrap()
    }

    /// Um tique do agendador com o intervalo de uma hora: quem roda e com quê.
    fn tique(
        shared: &Shared,
        perfis: &[Profile],
        nuvem: &[HashMap<String, Alcance>],
        barrado: bool,
    ) -> Vec<(String, Marcas)> {
        let vazio = HashSet::new();
        let hora = std::time::Duration::from_secs(3600);
        pastas_da_vez(shared, perfis, &vazio, &vazio, nuvem, hora, barrado)
            .into_iter()
            .map(|(perfil, marcas)| (perfil.id.clone(), marcas))
            .collect()
    }

    /// O que muda com o automático barrado espera, e roda uma vez ao liberar.
    #[test]
    fn mudanca_vista_enquanto_barrado_roda_uma_vez_ao_liberar() {
        let shared = Shared::default();
        let mut perfis = vec![
            pasta_em_dia("local"),
            pasta_em_dia("nuvem"),
            pasta_em_dia("parada"),
            pasta_em_dia("vencida"),
            pasta_em_dia("para-nuvem"),
            pasta_em_dia("da-nuvem"),
        ];
        perfis[1].account = "B".into();
        perfis[3].last_sync = Some(1);
        perfis[4].modo = Modo::ParaNuvem;
        perfis[5].modo = Modo::DaNuvem;
        perfis[5].account = "B".into();
        let edicao = pronta();
        for id in ["local", "para-nuvem"] {
            shared.dirty.lock().unwrap().insert(id.into(), edicao);
        }
        // O cursor da conta avança uma vez só: a notícia não volta.
        let noticia = [HashMap::from([("B".to_string(), Alcance::Conta)])];
        assert!(tique(&shared, &perfis, &noticia, true).is_empty());
        for _ in 0..20 {
            assert!(tique(&shared, &perfis, &[], true).is_empty());
        }

        let mut vez = tique(&shared, &perfis, &[], false);
        vez.sort();
        assert_eq!(
            vez,
            [
                ("da-nuvem".to_string(), (true, None)),
                ("local".to_string(), (false, Some(edicao))),
                ("nuvem".to_string(), (true, None)),
                ("para-nuvem".to_string(), (false, Some(edicao))),
                ("vencida".to_string(), (false, None)),
            ]
        );
        for _ in 0..20 {
            assert!(tique(&shared, &perfis, &[], false).is_empty(), "repetiu");
        }
    }

    /// O relógio esteve adiantado e voltou: a pasta não pode esperar ele alcançar a
    /// última sincronização. Roda uma vez e volta ao ritmo.
    #[test]
    fn ultima_sincronizacao_no_futuro_conta_como_vencida() {
        let shared = Shared::default();
        let agora = crate::models::now_ms();
        let mut perfil = pasta_em_dia("p");
        perfil.last_sync = Some(agora + 24 * 3_600_000);
        let rodou = |perfil: &Profile| tique(&shared, std::slice::from_ref(perfil), &[], false);
        assert_eq!(rodou(&perfil).len(), 1);
        // Enquanto ela roda, e também se falhar sem trocar a data.
        for _ in 0..20 {
            assert!(rodou(&perfil).is_empty(), "repetiu");
        }
        perfil.last_sync = Some(crate::models::now_ms());
        for _ in 0..20 {
            assert!(rodou(&perfil).is_empty(), "repetiu");
        }
        // O ritmo de sempre: uma hora depois da rodada e da tentativa.
        let hora = std::time::Duration::from_secs(3600);
        perfil.last_sync = Some(crate::models::now_ms() - 3_600_000);
        assert!(rodou(&perfil).is_empty());
        if let Some(antes) = Instant::now().checked_sub(hora) {
            shared.attempted.lock().unwrap().insert("p".into(), antes);
            assert_eq!(rodou(&perfil).len(), 1);
        }

        // Um acerto de poucos segundos do relógio não pede rodada.
        perfil.last_sync = Some(agora + 5_000);
        assert!(desde_a_ultima_rodada(&perfil, hora, agora).is_zero());
        perfil.last_sync = Some(agora + 24 * 3_600_000);
        assert_eq!(desde_a_ultima_rodada(&perfil, hora, agora), hora);
    }

    /// Reaberto, o app não lembra das mudanças: o intervalo vencido as cobre.
    #[test]
    fn reaberto_barrado_a_conferencia_periodica_cobre() {
        let shared = Shared::default();
        let mut perfil = pasta_em_dia("p");
        perfil.last_sync = Some(1);
        assert!(tique(&shared, &[perfil.clone()], &[], true).is_empty());
        assert_eq!(tique(&shared, &[perfil], &[], false).len(), 1);
    }

    #[test]
    fn restaurar_marcas_devolve_a_mudanca_da_nuvem_uma_vez_por_sequencia_de_falhas() {
        let shared = Shared::default();
        shared.marcar_nuvem("p");
        shared.take_nuvem("p");
        assert!(shared.restaurar_marcas("p", true, None));
        assert!(shared.tem_nuvem("p"));
        shared.take_nuvem("p");
        assert!(!shared.restaurar_marcas("p", true, None));
        assert!(!shared.tem_nuvem("p"));
        shared.terminou("p", None);
        assert!(shared.restaurar_marcas("p", true, None));
        assert!(shared.tem_nuvem("p"));
    }

    #[test]
    fn restaurar_marcas_da_mudanca_local_fica_pronta_depois_da_quietude() {
        let shared = Shared::default();
        assert!(shared.restaurar_marcas("p", false, Some(pronta())));
        assert!(shared.dirty_for("p").is_some_and(|d| d >= QUIET));
    }

    #[test]
    fn restaurar_marcas_sem_marca_nao_gasta_a_restauracao() {
        let shared = Shared::default();
        assert!(!shared.restaurar_marcas("p", false, None));
        assert!(shared.restaurar_marcas("p", false, Some(pronta())));
    }

    #[test]
    fn restaurar_marcas_nao_atropela_marca_nova_concorrente() {
        let shared = Shared::default();
        // Evento novo chegou durante a preparação que falhou.
        shared.mark_dirty("p", Path::new("/x/a"));
        shared.marcar_nuvem("p");
        assert!(shared.restaurar_marcas("p", true, Some(pronta())));
        // A marca nova mantém a quietude dela (não vira "pronta").
        assert!(shared.dirty_for("p").is_some_and(|d| d < QUIET));
        // A nuvem não duplica: um take basta.
        shared.take_nuvem("p");
        assert!(!shared.tem_nuvem("p"));
    }

    #[test]
    fn restaurar_marcas_respeita_backoff() {
        let shared = Shared::default();
        shared.note_attempt("p");
        assert!(shared.restaurar_marcas("p", true, Some(pronta())));
        let ocioso = shared.idle_since_attempt("p").unwrap();
        assert_eq!(shared.gatilhos("p", ocioso), (false, false));
        assert_eq!(shared.gatilhos("p", COOLDOWN), (true, true));
    }

    #[test]
    fn restaurar_marcas_limpa_quando_a_rodada_comeca() {
        let shared = Shared::default();
        assert!(shared.restaurar_marcas("p", true, None));
        shared.rodada_comecou("p");
        assert!(shared.restaurar_marcas("p", true, None));
    }

    fn pronta() -> Instant {
        Instant::now()
            .checked_sub(QUIET)
            .unwrap_or_else(Instant::now)
    }

    #[test]
    fn consumir_marcas_so_leva_o_que_disparou_e_devolve_o_consumido() {
        let shared = Shared::default();
        // Rodada da nuvem com mudança local ainda em quietude: a local fica.
        shared.mark_dirty("p", Path::new("/x/a"));
        shared.marcar_nuvem("p");
        let (nuvem, mudanca) = shared.consumir_marcas("p", false, true);
        assert!(nuvem && mudanca.is_none());
        assert!(shared.dirty_for("p").is_some());
        assert!(!shared.tem_nuvem("p"));
        // Decidiu pela mudança, mas um evento novo renovou o instante antes do
        // consumo: a marca nova não é levada.
        let (_, mudanca) = shared.consumir_marcas("p", true, false);
        assert!(mudanca.is_none());
        assert!(shared.dirty_for("p").is_some());
        // Mudança pronta: consumida e devolvida com o instante original.
        let antigo = pronta();
        shared.dirty.lock().unwrap().insert("p".into(), antigo);
        let (_, mudanca) = shared.consumir_marcas("p", true, false);
        assert_eq!(mudanca, Some(antigo));
        assert!(shared.dirty_for("p").is_none());
        assert!(shared.restaurar_marcas("p", false, mudanca));
        assert!(shared.dirty_for("p").is_some_and(|d| d >= QUIET));
    }

    #[test]
    fn deve_restaurar_so_falha_antes_do_registro() {
        use crate::commands::{
            AUTOMATICO_DESLIGADO, ESCOLHA_PENDENTE, PASTA_ALTERADA, PASTA_SINCRONIZANDO, PAUSADA,
        };
        use crate::error::AppError;
        assert!(!deve_restaurar(&AppError::com_codigo(PAUSADA, "x")));
        assert!(!deve_restaurar(&AppError::com_codigo(PASTA_ALTERADA, "x")));
        for codigo in [AUTOMATICO_DESLIGADO, ESCOLHA_PENDENTE] {
            assert!(!deve_restaurar(&AppError::com_codigo(codigo, "x")));
        }
        assert!(!deve_restaurar(&AppError::com_codigo(
            PASTA_SINCRONIZANDO,
            "x"
        )));
        assert!(deve_restaurar(&AppError::new("falha de rede na listagem")));
        assert!(deve_restaurar(&AppError::com_codigo("outro", "x")));
    }
}

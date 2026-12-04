use super::{
    completar_onedrive, list_accounts_inner, remote_fs, require_account, snapshot, split_remote,
    start_profile,
};
use crate::{
    error::{AppError, AppResult},
    models::*,
    state::AppState,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{AppHandle, Emitter, State};

/// Tira da listagem da raiz da conta o que a sincronização já deixa de fora: o
/// Cofre Pessoal do OneDrive (a API bloqueia a pasta e ela só confundiria) e a
/// lixeira da nuvem do app (`.brisasync-lixeira`), em qualquer provedor — assim
/// ela não aparece na aba Arquivos nem na escolha de pastas.
pub(crate) fn ocultar_cofre(
    entradas: Vec<RemoteEntry>,
    provider: &str,
    caminho: &str,
) -> Vec<RemoteEntry> {
    if !caminho.trim_matches('/').is_empty() {
        return entradas;
    }
    entradas
        .into_iter()
        .filter(|entrada| entrada.name != ".brisasync-lixeira")
        .filter(|entrada| {
            provider != "onedrive"
                || !matches!(entrada.name.as_str(), "Cofre Pessoal" | "Personal Vault")
        })
        .collect()
}

#[tauri::command]
pub async fn list_remote(
    state: State<'_, AppState>,
    account: String,
    path: String,
) -> AppResult<Vec<RemoteEntry>> {
    let provider = match list_accounts_inner(&state)
        .await?
        .into_iter()
        .find(|item| item.name == account)
    {
        Some(conta) => conta.provider,
        None => return Err(AppError::new("conta não encontrada")),
    };
    state.rclone.ensure().await?;

    let params = json!({
        "fs": format!("{account}:"),
        "remote": path.trim_matches('/'),
        "opt": { "recurse": false }
    });
    let response = match state
        .rclone
        .call("operations/list", params.clone(), Duration::from_secs(45))
        .await
    {
        Ok(value) => value,
        // Conta OneDrive antiga, sem `drive_id`: conserta e tenta de novo.
        Err(error) if error.to_string().contains("drive_id and drive_type") => {
            completar_onedrive(&state, &account).await?;
            state
                .rclone
                .call("operations/list", params, Duration::from_secs(45))
                .await?
        }
        Err(error) => {
            return Err(AppError::new(crate::monitor::texto::friendly_error(
                &error.to_string(),
            )))
        }
    };

    let mut entries: Vec<RemoteEntry> = response
        .get("list")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| RemoteEntry {
                    name: item
                        .get("Name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    path: item
                        .get("Path")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    size: item.get("Size").and_then(Value::as_u64).unwrap_or(0),
                    is_dir: item.get("IsDir").and_then(Value::as_bool).unwrap_or(false),
                    modified: item
                        .get("ModTime")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                })
                .collect()
        })
        .unwrap_or_default();

    entries.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    Ok(ocultar_cofre(entries, &provider, &path))
}

/// Detecta os arquivos de conflito gerados pelo bisync (`..path1` / `..path2`).
#[derive(Default)]
pub(super) struct ConflictSlot {
    pub(super) dir: String,
    pub(super) base: String,
    pub(super) path1: Option<String>,
    pub(super) path2: Option<String>,
}

async fn scan_conflicts_inner(state: &AppState) -> Vec<Conflict> {
    let profiles = state.profiles.lock().await.clone();
    let mut conflicts = Vec::new();

    for profile in profiles {
        // A varredura é E/S síncrona e recursiva: fora do executor async, para
        // não travar os outros comandos em pastas grandes.
        let local = profile.local_path.clone();
        let varrida = tokio::task::spawn_blocking(move || {
            let mut found = HashMap::<String, ConflictSlot>::new();
            collect_conflict_files(&local, 0, &mut found);
            found
                .into_values()
                .map(|slot| {
                    let p1 = file_meta(&slot.path1);
                    let p2 = file_meta(&slot.path2);
                    (slot, p1, p2)
                })
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();

        for (slot, (path1_size, path1_modified), (path2_size, path2_modified)) in varrida {
            conflicts.push(Conflict {
                id: format!("{}::{}::{}", profile.id, slot.dir, slot.base),
                folder: if profile.remote_path.is_empty() {
                    profile.account.clone()
                } else {
                    profile.remote()
                },
                local_folder: slot.dir,
                base_name: slot.base,
                path1: slot.path1,
                path2: slot.path2,
                path1_size,
                path2_size,
                path1_modified,
                path2_modified,
            });
        }
    }

    conflicts.sort_by(|left, right| left.base_name.cmp(&right.base_name));
    conflicts
}

fn file_meta(path: &Option<String>) -> (Option<u64>, Option<u64>) {
    let Some(path) = path else {
        return (None, None);
    };
    match std::fs::metadata(path) {
        Ok(metadata) => {
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_millis() as u64);
            (Some(metadata.len()), modified)
        }
        Err(_) => (None, None),
    }
}

/// Sufixos que o bisync usa para guardar as duas versões de um arquivo em
/// conflito, na ordem (nuvem, este computador).
///
/// O primeiro par é o que pedimos em `start_sync` (`conflictLoser: pathname`
/// com `conflictSuffix: ".path1,.path2"`). O segundo é o padrão do rclone
/// (`--conflict-loser num`), que fica para trás em pastas sincronizadas por
/// versões anteriores do app — sem ele, esses arquivos ficariam invisíveis na
/// aba Conflitos.
const SUFIXOS_DE_CONFLITO: [(&str, &str); 2] =
    [("..path1", "..path2"), (".conflict1", ".conflict2")];

#[derive(Clone, Copy)]
enum LadoDoConflito {
    Nuvem,
    Local,
}

/// Profundidade máxima da varredura de conflitos. Com links ignorados não há
/// laço; o limite só protege contra árvores absurdamente fundas.
const PROFUNDIDADE_MAXIMA: usize = 64;

/// Diz se a entrada é um link que a varredura não deve seguir. No Windows o
/// `std` já reporta como `is_symlink()` todo ponto de reanálise com o bit
/// "name surrogate" — links simbólicos e junções NTFS incluídos —, então uma
/// junção para um ancestral não vira laço. Checar o atributo de reanálise
/// inteiro daria falso positivo: os marcadores do OneDrive (arquivos sob
/// demanda), Dropbox, Google Drive e iCloud também são pontos de reanálise,
/// mas sem esse bit, e os conflitos dentro dessas pastas sumiriam da varredura.
fn e_link(entry: &std::fs::DirEntry) -> bool {
    entry.file_type().map(|t| t.is_symlink()).unwrap_or(false)
}

pub(super) fn collect_conflict_files(
    dir: &str,
    depth: usize,
    found: &mut HashMap<String, ConflictSlot>,
) {
    if depth > PROFUNDIDADE_MAXIMA {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        // `file_type()` não segue links. Links (a pasta sincronizada pode ter um
        // apontando para fora ou para um ancestral) são ignorados por inteiro:
        // não entram, não listam — também evita laços infinitos.
        let Ok(tipo) = entry.file_type() else {
            continue;
        };
        if e_link(&entry) {
            continue;
        }
        let path = entry.path();
        if tipo.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name != ".git" && name != "node_modules" {
                collect_conflict_files(&path.to_string_lossy(), depth + 1, found);
            }
            continue;
        }

        let name = entry.file_name().to_string_lossy().to_string();
        let full = path.to_string_lossy().to_string();
        for (lado, suffix) in SUFIXOS_DE_CONFLITO
            .iter()
            .flat_map(|(nuvem, local)| [("nuvem", *nuvem), ("local", *local)])
        {
            if let Some(base) = name.strip_suffix(suffix) {
                let key = format!("{dir}\u{0}{base}");
                let slot = found.entry(key).or_insert_with(|| ConflictSlot {
                    dir: dir.to_string(),
                    base: base.to_string(),
                    ..Default::default()
                });
                if lado == "nuvem" {
                    slot.path1 = Some(full.clone());
                } else {
                    slot.path2 = Some(full.clone());
                }
            }
        }
    }
}

#[tauri::command]
pub async fn folder_size(
    state: State<'_, AppState>,
    account: String,
    path: String,
) -> AppResult<FolderSize> {
    require_account(&state, &account).await?;
    state.rclone.ensure().await?;

    let response = state
        .rclone
        .call(
            "operations/size",
            json!({ "fs": format!("{account}:"), "remote": path.trim_matches('/') }),
            Duration::from_secs(300),
        )
        .await?;

    Ok(FolderSize {
        count: response.get("count").and_then(Value::as_u64).unwrap_or(0),
        bytes: response.get("bytes").and_then(Value::as_u64).unwrap_or(0),
        sizeless: response
            .get("sizeless")
            .and_then(Value::as_u64)
            .unwrap_or(0),
    })
}

/// Lê a resposta de `operations/stat`. O rclone devolve `{"item": null}`
/// (HTTP 200) para caminho inexistente; isso é "não existe". Já uma falha da
/// consulta (rede caiu, prazo estourou) não diz nada: tratá-la como ausente
/// faria o envio sobrescrever sem perguntar e sem cópia, então vira erro e o
/// usuário tenta de novo. Com `pasta`, só uma pasta conta como existente.
pub(crate) fn existe_no_stat(resposta: AppResult<Value>, pasta: bool) -> AppResult<bool> {
    let resposta = resposta.map_err(|_| {
        AppError::new(crate::idioma::texto(
            "não foi possível conferir se já existe na nuvem; tente de novo",
            "couldn't check whether it already exists in the cloud; try again",
        ))
    })?;
    let item = resposta.get("item").filter(|item| !item.is_null());
    Ok(match item {
        None => false,
        Some(item) if pasta => item.get("IsDir").and_then(Value::as_bool).unwrap_or(false),
        Some(_) => true,
    })
}

/// Consulta o caminho na nuvem com `operations/stat`; ver `existe_no_stat`.
async fn existe_na_nuvem(state: &AppState, fs: &str, remote: &str, pasta: bool) -> AppResult<bool> {
    let resposta = state
        .rclone
        .call(
            "operations/stat",
            json!({ "fs": fs, "remote": remote }),
            Duration::from_secs(30),
        )
        .await;
    existe_no_stat(resposta, pasta)
}

/// O item de `operations/stat` (com hashes), ou `None` se não existe ou não
/// deu para ler.
async fn ler_stat(state: &AppState, fs: &str, remote: &str) -> Option<Value> {
    let resposta = state
        .rclone
        .call(
            "operations/stat",
            json!({ "fs": fs, "remote": remote, "opt": { "showHash": true } }),
            Duration::from_secs(30),
        )
        .await
        .ok()?;
    resposta.get("item").filter(|item| !item.is_null()).cloned()
}

/// O original continua igual à cópia de segurança? Mesmo tamanho e, se houver
/// um hash em comum, mesmo hash; sem hash, mesma data de modificação. Faltando
/// qualquer um dos dois, ou na dúvida, não.
pub(crate) fn original_igual_a_copia(original: Option<&Value>, copia: Option<&Value>) -> bool {
    let (Some(original), Some(copia)) = (original, copia) else {
        return false;
    };
    let arquivo = |item: &Value| !item.get("IsDir").and_then(Value::as_bool).unwrap_or(false);
    let tamanho = |item: &Value| item.get("Size").and_then(Value::as_i64);
    if !arquivo(original) || !arquivo(copia) {
        return false;
    }
    match (tamanho(original), tamanho(copia)) {
        (Some(a), Some(b)) if a == b && a >= 0 => {}
        _ => return false,
    }
    let hashes = |item: &Value| item.get("Hashes").and_then(Value::as_object).cloned();
    if let (Some(a), Some(b)) = (hashes(original), hashes(copia)) {
        let comuns: Vec<_> = a
            .iter()
            .filter_map(|(tipo, valor)| {
                let outro = b.get(tipo)?.as_str()?;
                let valor = valor.as_str()?;
                (!valor.is_empty() && !outro.is_empty()).then_some(valor == outro)
            })
            .collect();
        if !comuns.is_empty() {
            return comuns.iter().all(|&igual| igual);
        }
    }
    match (
        original.get("ModTime").and_then(Value::as_str),
        copia.get("ModTime").and_then(Value::as_str),
    ) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Pasta de segurança do `sync/copy`: irmã do destino (nunca dentro dele, o
/// rclone recusa `BackupDir` sobreposto) e na mesma conta, para que os arquivos
/// substituídos sejam movidos em vez de apagados.
pub(crate) fn backup_do_envio(account: &str, remote_path: &str, agora: u64) -> String {
    format!("{account}:{remote_path}.anterior-{agora}")
}

/// Envia um arquivo ou pasta local para a pasta que está aberta na aba Arquivos.
#[tauri::command]
pub async fn upload_file(
    app: AppHandle,
    state: State<'_, AppState>,
    account: String,
    remote_dir: String,
    local_path: String,
    overwrite: Option<bool>,
) -> AppResult<String> {
    require_account(&state, &account).await?;

    let source = PathBuf::from(&local_path);
    let is_dir = source.is_dir();
    if !source.is_file() && !is_dir {
        return Err(AppError::new(format!(
            "arquivo ou pasta local não encontrado: {local_path}"
        )));
    }
    let name = source
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .ok_or_else(|| AppError::new("nome de arquivo inválido"))?;

    let remote_path = if remote_dir.trim_matches('/').is_empty() {
        name.clone()
    } else {
        format!("{}/{}", remote_dir.trim_matches('/'), name)
    };

    state.rclone.ensure().await?;
    if is_dir {
        let dst_fs = remote_fs(&account, &remote_path);
        // Mesmo cuidado do arquivo: o `sync/copy` sobrescreveria em silêncio os
        // arquivos de mesmo nome. Pasta já existente só segue com confirmação, e
        // o que for substituído vai para `{pasta}.anterior-…` (BackupDir).
        let mut corpo = json!({ "srcFs": local_path, "dstFs": dst_fs });
        if existe_na_nuvem(&state, &format!("{account}:"), &remote_path, true).await? {
            if !overwrite.unwrap_or(false) {
                return Err(AppError::com_codigo(
                    "pasta_existe",
                    format!("já existe a pasta \"{name}\" na nuvem"),
                ));
            }
            corpo["_config"] = json!({
                "BackupDir": backup_do_envio(&account, &remote_path, now_ms())
            });
        }
        state
            .rclone
            .call("sync/copy", corpo, Duration::from_secs(3600))
            .await?;
    } else {
        let parent = source
            .parent()
            .map(|value| value.to_string_lossy().to_string())
            .ok_or_else(|| AppError::new("arquivo sem pasta de origem"))?;
        let destination = remote_fs(&account, &remote_dir);

        // Já existe um arquivo com esse nome na nuvem? Sem esta checagem o upload
        // sobrescrevia o arquivo remoto em silêncio (o `contrato.pdf` antigo
        // sumia sem cópia). Só sobrescreve quando o usuário confirma, e mesmo
        // assim a versão anterior é preservada com sufixo `.anterior-…`.
        let conta_fs = format!("{account}:");
        let mut anterior = None;
        if existe_na_nuvem(&state, &conta_fs, &remote_path, false).await? {
            if !overwrite.unwrap_or(false) {
                return Err(AppError::com_codigo(
                    "arquivo_existe",
                    format!("já existe \"{name}\" nessa pasta da nuvem"),
                ));
            }
            // A versão atual é *copiada* para `.anterior-…` (no servidor,
            // quando o provedor permite) e o original fica no lugar até o
            // envio novo terminar. Antes ela era movida primeiro: se o envio
            // falhasse, o caminho original ficava vazio e uma sincronização
            // bidirecional podia propagar o sumiço.
            let copia = format!("{remote_path}.anterior-{}", now_ms());
            state
                .rclone
                .call(
                    "operations/copyfile",
                    json!({
                        "srcFs": conta_fs,
                        "srcRemote": remote_path,
                        "dstFs": conta_fs,
                        "dstRemote": copia
                    }),
                    Duration::from_secs(3600),
                )
                .await?;
            anterior = Some(copia);
        }

        let envio = state
            .rclone
            .call(
                "operations/copyfile",
                json!({
                    "srcFs": parent,
                    "srcRemote": name,
                    "dstFs": destination,
                    "dstRemote": name
                }),
                Duration::from_secs(3600),
            )
            .await;
        if let Err(erro) = envio {
            let Some(copia) = anterior else {
                return Err(erro);
            };
            // Uma falha no envio não garante que o original ficou como estava:
            // o rclone pode ter gravado direto no destino e apagado o objeto
            // quando a verificação falhou. A cópia só sai se o original ainda
            // existe e é comprovadamente igual a ela; em qualquer dúvida, fica.
            let original = ler_stat(&state, &conta_fs, &remote_path).await;
            let guardada = ler_stat(&state, &conta_fs, &copia).await;
            if original_igual_a_copia(original.as_ref(), guardada.as_ref()) {
                let _ = state
                    .rclone
                    .call(
                        "operations/deletefile",
                        json!({ "fs": conta_fs, "remote": copia }),
                        Duration::from_secs(60),
                    )
                    .await;
                return Err(erro);
            }
            return Err(AppError::new(crate::idioma::escolhe(
                format!("{erro}. A versão anterior está guardada em {account}:{copia}."),
                format!("{erro}. The previous version is kept at {account}:{copia}."),
            )));
        }
    }

    state
        .push_activity_with_files(
            "upload",
            crate::idioma::texto("Enviado para a nuvem", "Uploaded to the cloud"),
            &format!("{} → {account}:{remote_path}", name),
            None,
            vec![FileChange {
                name: name.clone(),
                action: "sent".to_string(),
            }],
        )
        .await;
    let _ = app.emit("sync://changed", ());
    Ok(remote_path)
}

/// Baixa um arquivo da nuvem para a pasta local escolhida.
#[tauri::command]
pub async fn download_file(
    app: AppHandle,
    state: State<'_, AppState>,
    account: String,
    remote_path: String,
    local_dir: String,
) -> AppResult<String> {
    require_account(&state, &account).await?;
    let (parent, name) = split_remote(&remote_path)?;

    let target_dir = PathBuf::from(&local_dir);
    std::fs::create_dir_all(&target_dir).map_err(|error| {
        AppError::new(format!(
            "não foi possível criar a pasta {local_dir}: {error}"
        ))
    })?;
    let target = target_dir.join(&name);
    if target.exists() {
        return Err(AppError::new(format!(
            "já existe um arquivo em {}",
            target.display()
        )));
    }

    state.rclone.ensure().await?;
    state
        .rclone
        .call(
            "operations/copyfile",
            json!({
                "srcFs": remote_fs(&account, &parent),
                "srcRemote": name,
                "dstFs": local_dir,
                "dstRemote": name
            }),
            Duration::from_secs(3600),
        )
        .await?;

    state
        .push_activity_with_files(
            "download",
            crate::idioma::texto("Baixado da nuvem", "Downloaded from the cloud"),
            &format!("{account}:{remote_path} → {}", target.display()),
            None,
            vec![FileChange {
                name: name.clone(),
                action: "received".to_string(),
            }],
        )
        .await;
    let _ = app.emit("sync://changed", ());
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn scan_conflicts(state: State<'_, AppState>) -> AppResult<Vec<Conflict>> {
    Ok(scan_conflicts_inner(&state).await)
}

/// Resolve uma cópia do conflito. A versão descartada vai para a lixeira do
/// BrisaSync, nunca é apagada; a escolhida volta ao nome original. Os mesmos
/// passos são repetidos na nuvem e, em seguida, uma rodada normal (sem
/// `force`) confirma a pasta.
/// Resolver um conflito mexe na pasta local e espelha na nuvem; com um bisync
/// da mesma pasta em preparação ou rodando, os dois brigariam pelos mesmos
/// arquivos. `reservou` diz se a resolução conseguiu a reserva de início da
/// pasta (ninguém está preparando uma rodada); `job_pendente`, se há rodada.
pub(crate) fn conflito_pode_ser_resolvido(reservou: bool, job_pendente: bool) -> AppResult<()> {
    if reservou && !job_pendente {
        return Ok(());
    }
    Err(AppError::new(crate::idioma::texto(
        "aguarde a sincronização desta pasta terminar e tente de novo",
        "wait for this folder's sync to finish and try again",
    )))
}

#[tauri::command]
pub async fn resolve_conflict(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    local_folder: String,
    base_name: String,
    path1: Option<String>,
    path2: Option<String>,
) -> AppResult<Vec<Conflict>> {
    if !matches!(action.as_str(), "remote" | "local" | "both") {
        return Err(AppError::new("ação de resolução inválida"));
    }

    let base = Path::new(&base_name);
    if base_name.is_empty()
        || base
            .file_name()
            .map(|name| name != std::ffi::OsStr::new(&base_name))
            .unwrap_or(true)
        || base_name.contains(['/', '\\'])
    {
        return Err(AppError::new("nome de arquivo inválido"));
    }

    let folder = std::fs::canonicalize(&local_folder)
        .map_err(|_| AppError::new("a pasta local do conflito não existe mais"))?;

    // Raiz canônica e remoto do perfil dono da pasta: o espelho na nuvem
    // precisa saber onde, dentro do remoto, fica a pasta do conflito.
    let (profile_id, raiz, remote) = {
        let profiles = state.profiles.lock().await;
        profiles
            .iter()
            .find_map(|profile| {
                let raiz = std::fs::canonicalize(&profile.local_path).ok()?;
                folder
                    .starts_with(&raiz)
                    .then(|| (profile.id.clone(), raiz, profile.remote()))
            })
            .ok_or_else(|| {
                AppError::new("a pasta não pertence a nenhuma sincronização do BrisaSync")
            })?
    };

    // Reserva a pasta como se fosse iniciar uma rodada: enquanto a resolução
    // mexe no disco e na nuvem, nenhum bisync dela começa (e, se já há um, a
    // resolução espera). A reserva é liberada antes da rodada do fim.
    let reservou = state.begin_start(&profile_id).await;
    let job_pendente = state.perfil_tem_job_pendente(&profile_id).await;
    if let Err(erro) = conflito_pode_ser_resolvido(reservou, job_pendente) {
        if reservou {
            state.end_start(&profile_id).await;
        }
        return Err(erro);
    }
    let resultado = resolver_com_a_pasta_reservada(
        &state,
        &action,
        &base_name,
        &folder,
        (&profile_id, &raiz, &remote),
        (path1, path2),
    )
    .await;
    state.end_start(&profile_id).await;
    resultado?;

    // Rodada normal, sem `force`: o `force` só sai do botão "Confirmar
    // exclusões".
    state.reset_attempts(&profile_id).await;
    let _ = start_profile(&state, &profile_id, false).await;
    let _ = app.emit("sync://changed", ());
    let _ = app.emit("sync://snapshot", snapshot(&state).await);

    Ok(scan_conflicts_inner(&state).await)
}

/// O trabalho de `resolve_conflict` no disco e na nuvem, com a pasta já
/// reservada (sem rodada dela começando no meio).
async fn resolver_com_a_pasta_reservada(
    state: &AppState,
    action: &str,
    base_name: &str,
    folder: &Path,
    (profile_id, raiz, remote): (&str, &Path, &str),
    (path1, path2): (Option<String>, Option<String>),
) -> AppResult<()> {
    let target = folder.join(base_name);
    if target.exists() {
        return Err(AppError::new(format!(
            "já existe \"{base_name}\" nesta pasta; mova ou renomeie antes de resolver"
        )));
    }

    // `nuvem` = o arquivo que veio do path1; `local` = o do path2. Os sufixos
    // aceitos são os mesmos que `collect_conflict_files` reconhece, porque o
    // conflito pode ter sido criado por esta versão (`..path1`) ou por uma
    // anterior (`.conflict1`).
    let verify = |candidate: &Option<String>, lado: LadoDoConflito| -> AppResult<PathBuf> {
        let raw = candidate
            .as_ref()
            .ok_or_else(|| AppError::new("a versão escolhida não está mais disponível"))?;
        let path = std::fs::canonicalize(raw)
            .map_err(|_| AppError::new("a versão escolhida não está mais disponível"))?;
        if path.parent() != Some(folder) {
            return Err(AppError::new(
                "a versão escolhida não está na pasta esperada",
            ));
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let conhecido = SUFIXOS_DE_CONFLITO.iter().any(|(nuvem, local)| {
            let sufixo = match lado {
                LadoDoConflito::Nuvem => nuvem,
                LadoDoConflito::Local => local,
            };
            name.ends_with(sufixo)
        });
        if !conhecido {
            return Err(AppError::new("arquivo de conflito inesperado"));
        }
        Ok(path)
    };

    let backup_dir = state
        .dir
        .join("lixeira")
        .join("conflitos")
        .join(now_ms().to_string());

    // Só os nomes entram no plano: tudo acontece dentro de `folder`, e é com
    // esses mesmos nomes que o bisync deixou as cópias na nuvem.
    let nome = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    // A vencedora precisa existir; a perdedora pode já ter sumido (o usuário
    // apagou à mão) e então simplesmente não há o que descartar.
    let (nome1, nome2, variantes) = match action {
        "remote" => (
            nome(&verify(&path1, LadoDoConflito::Nuvem)?),
            verify(&path2, LadoDoConflito::Local)
                .map(|p| nome(&p))
                .unwrap_or_default(),
            (String::new(), String::new()),
        ),
        "local" => (
            verify(&path1, LadoDoConflito::Nuvem)
                .map(|p| nome(&p))
                .unwrap_or_default(),
            nome(&verify(&path2, LadoDoConflito::Local)?),
            (String::new(), String::new()),
        ),
        _ => {
            let remote = verify(&path1, LadoDoConflito::Nuvem)?;
            let local = verify(&path2, LadoDoConflito::Local)?;
            (
                nome(&remote),
                nome(&local),
                (
                    nome(&unique_path(folder, &variant_name(base_name, "nuvem"))?),
                    nome(&unique_path(folder, &variant_name(base_name, "local"))?),
                ),
            )
        }
    };
    let passos = plano_de_resolucao(
        action,
        base_name,
        &nome1,
        &nome2,
        (&variantes.0, &variantes.1),
    )?;
    aplicar_no_disco(folder, &passos, &backup_dir)?;

    state
        .push_activity(
            "conflict",
            crate::idioma::texto("Conflito resolvido", "Conflict resolved"),
            &format!("{base_name} · {}", action_label(action)),
            None,
        )
        .await;

    // Os mesmos passos, na nuvem. Assim a rodada seguinte encontra os dois
    // lados iguais e não precisa de `force`: antes, a resolução rodava com
    // `force` e, de carona, liberava qualquer outra exclusão pendente da pasta
    // que a trava `maxDelete` estava segurando (achado A1). Se o espelho
    // falhar, a rodada normal ainda propaga a resolução — ou para na trava,
    // e aí quem decide é o usuário, pelo botão "Confirmar exclusões". A trava
    // também pode disparar com o espelho em dia: o bisync conta as exclusões
    // de cada lado mesmo quando os dois mudaram igual, e numa pasta de poucos
    // arquivos as duas cópias passam dos 50%. Mesmo assim a resolução já está
    // nos dois lados, e confirmar só acerta as listagens.
    if let Some(pasta_rel) = pasta_relativa(raiz, folder) {
        if let Err(erro) = espelhar_na_nuvem(state, remote, &pasta_rel, &passos).await {
            state
                .push_activity(
                    "info",
                    crate::idioma::texto(
                        "Resolução ainda não chegou à nuvem",
                        "Resolution not yet in the cloud",
                    ),
                    &crate::idioma::escolhe(
                        format!(
                            "{base_name}: a próxima sincronização vai levar a escolha ({})",
                            erro.message
                        ),
                        format!(
                            "{base_name}: the next sync will carry the choice ({})",
                            erro.message
                        ),
                    ),
                    Some(profile_id),
                )
                .await;
        }
    }

    Ok(())
}

/// Um passo da resolução de conflito, com nomes de arquivo dentro da pasta do
/// conflito. O mesmo plano é aplicado no disco e repetido na nuvem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Passo {
    Renomear { de: String, para: String },
    Descartar(String),
}

/// Monta os passos de uma resolução. Os `Renomear` vêm sempre antes dos
/// `Descartar` (achado B3): se algo falhar no meio, a versão escolhida já está
/// no lugar e nada foi descartado antes dela. Um nome perdedor vazio quer
/// dizer que aquela cópia não existe mais, e não há o que descartar.
pub(crate) fn plano_de_resolucao(
    acao: &str,
    base: &str,
    path1: &str,
    path2: &str,
    variantes: (&str, &str),
) -> AppResult<Vec<Passo>> {
    let indisponivel = || AppError::new("a versão escolhida não está mais disponível");
    let manter = |vencedora: &str, perdedora: &str| -> AppResult<Vec<Passo>> {
        if vencedora.is_empty() {
            return Err(indisponivel());
        }
        let mut passos = vec![Passo::Renomear {
            de: vencedora.to_string(),
            para: base.to_string(),
        }];
        if !perdedora.is_empty() {
            passos.push(Passo::Descartar(perdedora.to_string()));
        }
        Ok(passos)
    };
    match acao {
        "remote" => manter(path1, path2),
        "local" => manter(path2, path1),
        "both" => {
            if path1.is_empty() || path2.is_empty() {
                return Err(indisponivel());
            }
            Ok(vec![
                Passo::Renomear {
                    de: path1.to_string(),
                    para: variantes.0.to_string(),
                },
                Passo::Renomear {
                    de: path2.to_string(),
                    para: variantes.1.to_string(),
                },
            ])
        }
        _ => Err(AppError::new("ação de resolução inválida")),
    }
}

/// Caminho de `pasta` dentro de `raiz`, separado por `/` como o rclone espera
/// (também no Windows); `""` é a própria raiz e `None`, uma pasta de fora.
pub(crate) fn pasta_relativa(raiz: &Path, pasta: &Path) -> Option<String> {
    let resto = pasta.strip_prefix(raiz).ok()?;
    Some(
        resto
            .components()
            .map(|parte| parte.as_os_str().to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// Aplica o plano em `pasta`. O que é descartado vai para a lixeira do
/// BrisaSync, nunca é apagado.
pub(crate) fn aplicar_no_disco(pasta: &Path, passos: &[Passo], lixeira: &Path) -> AppResult<()> {
    for passo in passos {
        match passo {
            Passo::Renomear { de, para } => std::fs::rename(pasta.join(de), pasta.join(para))
                .map_err(|error| {
                    AppError::new(crate::idioma::escolhe(
                        format!("não foi possível renomear \"{de}\": {error}"),
                        format!("could not rename \"{de}\": {error}"),
                    ))
                })?,
            Passo::Descartar(nome) => move_to_backup(&pasta.join(nome), lixeira)?,
        }
    }
    Ok(())
}

/// Repete o plano na nuvem (`fs` é o remoto do perfil, `pasta_rel` a pasta do
/// conflito dentro dele). Para no primeiro erro: um `Descartar` depois de um
/// `Renomear` que falhou apagaria a única cópia da versão escolhida.
pub(crate) async fn espelhar_na_nuvem(
    state: &AppState,
    fs: &str,
    pasta_rel: &str,
    passos: &[Passo],
) -> AppResult<()> {
    let caminho = |nome: &str| {
        if pasta_rel.is_empty() {
            nome.to_string()
        } else {
            format!("{pasta_rel}/{nome}")
        }
    };
    state.rclone.ensure().await?;
    for passo in passos {
        match passo {
            Passo::Renomear { de, para } => {
                // `movefile` sobrescreve o destino sem avisar. Um arquivo com
                // esse nome na nuvem (criado depois do conflito e ainda não
                // baixado, ou uma variante antiga) seria perdido; o disco local
                // não sabe dele. Destino ocupado, ou consulta que falhou, para o
                // espelho: a rodada normal trata a colisão como conflito.
                let destino = state
                    .rclone
                    .call(
                        "operations/stat",
                        json!({ "fs": fs, "remote": caminho(para) }),
                        Duration::from_secs(60),
                    )
                    .await?;
                if !destino["item"].is_null() {
                    return Err(AppError::new(format!(
                        "já existe \"{para}\" na nuvem; a resolução não foi repetida lá"
                    )));
                }
                state
                    .rclone
                    .call(
                        "operations/movefile",
                        json!({
                            "srcFs": fs,
                            "srcRemote": caminho(de),
                            "dstFs": fs,
                            "dstRemote": caminho(para)
                        }),
                        Duration::from_secs(600),
                    )
                    .await?;
            }
            Passo::Descartar(nome) => {
                state
                    .rclone
                    .call(
                        "operations/deletefile",
                        json!({ "fs": fs, "remote": caminho(nome) }),
                        Duration::from_secs(120),
                    )
                    .await?;
            }
        }
    }
    Ok(())
}

fn action_label(action: &str) -> &'static str {
    match action {
        "remote" => crate::idioma::texto("mantida a versão da nuvem", "kept the cloud version"),
        "local" => crate::idioma::texto("mantida a versão local", "kept the local version"),
        _ => crate::idioma::texto("mantidas as duas versões", "kept both versions"),
    }
}

fn move_to_backup(path: &Path, backup_dir: &Path) -> AppResult<()> {
    std::fs::create_dir_all(backup_dir)?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "arquivo".to_string());
    let destination = backup_dir.join(name);
    if std::fs::rename(path, &destination).is_ok() {
        return Ok(());
    }
    std::fs::copy(path, &destination)?;
    std::fs::remove_file(path)?;
    Ok(())
}

fn variant_name(base: &str, label: &str) -> String {
    let path = Path::new(base);
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| base.to_string());
    match path.extension() {
        Some(extension) => format!("{stem} ({label}).{}", extension.to_string_lossy()),
        None => format!("{stem} ({label})"),
    }
}

/// Devolve um caminho livre em `folder`. Esgotadas as 99 tentativas, recusa:
/// devolver o último candidato (ocupado) faria o chamador sobrescrever um
/// arquivo existente.
fn unique_path(folder: &Path, name: &str) -> AppResult<PathBuf> {
    let candidate = folder.join(name);
    if !candidate.exists() {
        return Ok(candidate);
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    let extension = path
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    for index in 2..100 {
        let candidate = folder.join(format!("{stem} {index}{extension}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(AppError::new(crate::idioma::texto(
        "já há versões demais com esse nome",
        "there are already too many versions with this name",
    )))
}

const TRASH_TTL_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// Caminho do índice de datas de exclusão. Fica **fora** da pasta `lixeira/` de
/// propósito, para não aparecer como item dela (nem seus `.tmp`/`.bak`).
fn indice_lixeira(state: &AppState) -> PathBuf {
    state.dir.join("lixeira-indice.json")
}

fn carregar_indice_lixeira(path: &Path) -> HashMap<String, u64> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn collect_trash_items(
    root: &Path,
    dir: &Path,
    cutoff_ms: u64,
    agora: u64,
    indice: &mut HashMap<String, u64>,
    items: &mut Vec<TrashItem>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        // `file_type()` não segue links: um link dentro da lixeira apontando para
        // fora faria a purga apagar arquivos alheios. Links são ignorados: não
        // entram, não aparecem na lista e nunca são apagados.
        let Ok(tipo) = entry.file_type() else {
            continue;
        };
        if e_link(&entry) {
            continue;
        }
        let path = entry.path();
        if tipo.is_dir() {
            collect_trash_items(root, &path, cutoff_ms, agora, indice, items);
            if std::fs::read_dir(&path)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false)
            {
                let _ = std::fs::remove_dir(&path);
            }
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        // Data de exclusão: quando o arquivo entrou na lixeira, registrada no
        // índice na primeira vez que o vemos. Não é o mtime do conteúdo — que o
        // rclone preserva ao mover, e faria um arquivo antigo recém-excluído ser
        // purgado na hora.
        let deleted_at = *indice.entry(rel_str.clone()).or_insert(agora);
        if deleted_at < cutoff_ms {
            let _ = std::fs::remove_file(&path);
            indice.remove(&rel_str);
            continue;
        }
        let profile_id = rel
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .filter(|s| s != "conflitos");
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| rel_str.clone());
        items.push(TrashItem {
            id: rel_str.clone(),
            name,
            relative_path: rel_str,
            size: meta.len(),
            deleted_at,
            profile_id,
        });
    }
}

#[tauri::command]
pub async fn list_trash(state: State<'_, AppState>) -> AppResult<Vec<TrashItem>> {
    let root = state.dir.join("lixeira");
    if !root.exists() {
        return Ok(Vec::new());
    }
    let agora = now_ms();
    let cutoff = agora.saturating_sub(TRASH_TTL_MS);
    let index_path = indice_lixeira(&state);
    let mut indice = carregar_indice_lixeira(&index_path);
    let mut items = Vec::new();
    collect_trash_items(&root, &root, cutoff, agora, &mut indice, &mut items);
    // Tira do índice o que não está mais no disco (purgado, restaurado ou
    // apagado por fora), para o arquivo não crescer sem limite.
    indice.retain(|rel, _| std::fs::symlink_metadata(root.join(rel)).is_ok_and(|m| m.is_file()));
    let _ = crate::state::write_json(&index_path, &indice);
    items.sort_by_key(|a| std::cmp::Reverse(a.deleted_at));
    Ok(items)
}

#[tauri::command]
pub async fn restore_trash_item(
    state: State<'_, AppState>,
    id: String,
    destination_dir: String,
) -> AppResult<String> {
    let root = state
        .dir
        .join("lixeira")
        .canonicalize()
        .map_err(|_| AppError::new("lixeira vazia"))?;
    let candidate = root
        .join(&id)
        .canonicalize()
        .map_err(|_| AppError::new("item não encontrado na lixeira"))?;
    if !candidate.starts_with(&root) || !candidate.is_file() {
        return Err(AppError::new("caminho inválido na lixeira"));
    }
    let dest_folder = PathBuf::from(&destination_dir);
    if !dest_folder.is_dir() {
        return Err(AppError::new("pasta de destino inválida"));
    }
    let file_name = candidate
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| AppError::new("nome de arquivo inválido"))?;
    let target = unique_path(&dest_folder, &file_name)?;
    if std::fs::rename(&candidate, &target).is_err() {
        std::fs::copy(&candidate, &target)
            .map_err(|e| AppError::new(format!("não foi possível restaurar: {e}")))?;
        let _ = std::fs::remove_file(&candidate);
    }
    let index_path = indice_lixeira(&state);
    let mut indice = carregar_indice_lixeira(&index_path);
    if indice.remove(&id).is_some() {
        let _ = crate::state::write_json(&index_path, &indice);
    }
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn empty_trash(state: State<'_, AppState>) -> AppResult<()> {
    let root = state.dir.join("lixeira");
    if root.exists() {
        std::fs::remove_dir_all(&root)
            .map_err(|e| AppError::new(format!("não foi possível esvaziar a lixeira: {e}")))?;
    }
    let _ = std::fs::remove_file(indice_lixeira(&state));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn stat_que_falhou_nao_vale_como_ausente() {
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");
        let arquivo = json!({ "item": { "Name": "a.txt", "IsDir": false } });
        let pasta = json!({ "item": { "Name": "Docs", "IsDir": true } });
        let nada = json!({ "item": null });
        assert!(existe_no_stat(Ok(arquivo.clone()), false).unwrap());
        assert!(!existe_no_stat(Ok(nada.clone()), false).unwrap());
        assert!(existe_no_stat(Ok(pasta.clone()), true).unwrap());
        assert!(!existe_no_stat(Ok(arquivo), true).unwrap());
        assert!(!existe_no_stat(Ok(nada), true).unwrap());
        // Rede caiu: não dá para saber; o envio para em vez de sobrescrever.
        for e_pasta in [false, true] {
            let erro = existe_no_stat(Err(AppError::new("connection reset")), e_pasta).unwrap_err();
            assert!(
                erro.message.contains("não foi possível conferir"),
                "{}",
                erro.message
            );
        }
        crate::idioma::definir("en");
        let erro = existe_no_stat(Err(AppError::new("timeout")), false).unwrap_err();
        crate::idioma::definir("pt");
        assert!(erro
            .message
            .contains("couldn't check whether it already exists in the cloud"));
    }

    #[test]
    fn conflito_so_se_resolve_sem_rodada_da_pasta() {
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");
        assert!(conflito_pode_ser_resolvido(true, false).is_ok());
        let erro = conflito_pode_ser_resolvido(false, false).unwrap_err();
        assert!(erro
            .message
            .contains("aguarde a sincronização desta pasta terminar"));
        assert!(conflito_pode_ser_resolvido(true, true).is_err());
        crate::idioma::definir("en");
        let erro = conflito_pode_ser_resolvido(true, true).unwrap_err();
        crate::idioma::definir("pt");
        assert!(erro
            .message
            .contains("wait for this folder's sync to finish"));
    }

    fn entrada(nome: &str) -> RemoteEntry {
        RemoteEntry {
            name: nome.to_string(),
            path: nome.to_string(),
            size: 0,
            is_dir: true,
            modified: None,
        }
    }

    #[test]
    fn backup_do_envio_fica_ao_lado_da_pasta_de_destino() {
        assert_eq!(
            backup_do_envio("conta", "Fotos/2020", 7),
            "conta:Fotos/2020.anterior-7"
        );
    }

    #[test]
    fn plano_remote_renomeia_antes_de_descartar() {
        let p = plano_de_resolucao(
            "remote",
            "nota.txt",
            "nota.txt..path1",
            "nota.txt..path2",
            ("nota (nuvem).txt", "nota (local).txt"),
        )
        .unwrap();
        assert_eq!(
            p,
            vec![
                Passo::Renomear {
                    de: "nota.txt..path1".into(),
                    para: "nota.txt".into()
                },
                Passo::Descartar("nota.txt..path2".into()),
            ]
        );
    }

    #[test]
    fn plano_local_renomeia_antes_de_descartar() {
        let p = plano_de_resolucao(
            "local",
            "nota.txt",
            "nota.txt..path1",
            "nota.txt..path2",
            ("nota (nuvem).txt", "nota (local).txt"),
        )
        .unwrap();
        assert_eq!(
            p,
            vec![
                Passo::Renomear {
                    de: "nota.txt..path2".into(),
                    para: "nota.txt".into()
                },
                Passo::Descartar("nota.txt..path1".into()),
            ]
        );
    }

    #[test]
    fn plano_both_so_renomeia_para_as_variantes() {
        let p = plano_de_resolucao(
            "both",
            "nota.txt",
            "nota.txt..path1",
            "nota.txt..path2",
            ("nota (nuvem).txt", "nota (local).txt"),
        )
        .unwrap();
        assert_eq!(
            p,
            vec![
                Passo::Renomear {
                    de: "nota.txt..path1".into(),
                    para: "nota (nuvem).txt".into()
                },
                Passo::Renomear {
                    de: "nota.txt..path2".into(),
                    para: "nota (local).txt".into()
                },
            ]
        );
    }

    #[test]
    fn plano_sem_a_copia_perdedora_so_renomeia() {
        let p = plano_de_resolucao(
            "remote",
            "nota.txt",
            "nota.txt..path1",
            "",
            ("nota (nuvem).txt", "nota (local).txt"),
        )
        .unwrap();
        assert_eq!(
            p,
            vec![Passo::Renomear {
                de: "nota.txt..path1".into(),
                para: "nota.txt".into()
            }]
        );
    }

    #[test]
    fn plano_recusa_acao_desconhecida_ou_vencedora_ausente() {
        let v = ("nota (nuvem).txt", "nota (local).txt");
        assert!(plano_de_resolucao("apagar", "nota.txt", "a..path1", "a..path2", v).is_err());
        assert!(plano_de_resolucao("local", "nota.txt", "a..path1", "", v).is_err());
        assert!(plano_de_resolucao("both", "nota.txt", "", "a..path2", v).is_err());
    }

    #[test]
    fn pasta_relativa_usa_barra() {
        assert_eq!(
            pasta_relativa(Path::new("/h/Docs"), Path::new("/h/Docs/a/b")),
            Some("a/b".into())
        );
        assert_eq!(
            pasta_relativa(Path::new("/h/Docs"), Path::new("/h/Docs")),
            Some(String::new())
        );
        assert_eq!(
            pasta_relativa(Path::new("/h/Docs"), Path::new("/h/Outra")),
            None
        );
    }

    #[test]
    fn ocultar_cofre_so_na_raiz_do_onedrive() {
        let lista = || {
            vec![
                entrada("Cofre Pessoal"),
                entrada("Personal Vault"),
                entrada("Docs"),
            ]
        };
        let nomes = |v: Vec<RemoteEntry>| v.into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(nomes(ocultar_cofre(lista(), "onedrive", "")), vec!["Docs"]);
        assert_eq!(ocultar_cofre(lista(), "onedrive", "Docs").len(), 3);
        assert_eq!(ocultar_cofre(lista(), "drive", "").len(), 3);
    }

    #[test]
    fn lixeira_da_nuvem_oculta_na_raiz_de_qualquer_conta() {
        let lista = || vec![entrada(".brisasync-lixeira"), entrada("Docs")];
        let nomes = |v: Vec<RemoteEntry>| v.into_iter().map(|e| e.name).collect::<Vec<_>>();
        for provedor in ["drive", "onedrive", "dropbox"] {
            assert_eq!(nomes(ocultar_cofre(lista(), provedor, "/")), vec!["Docs"]);
            assert_eq!(ocultar_cofre(lista(), provedor, "Docs").len(), 2);
        }
    }

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("brisasync-lixeira-{nome}-{}", now_ms()));
        std::fs::create_dir_all(&dir).expect("criar pasta temporária");
        dir
    }

    #[test]
    fn data_de_exclusao_vem_do_indice_nao_do_mtime() {
        let root = pasta_temporaria("indice");
        let arquivo = root.join("doc.txt");
        std::fs::write(&arquivo, b"x").expect("escrever");

        let agora = 1_000_000_000_000_u64;
        let cutoff = agora.saturating_sub(TRASH_TTL_MS);
        let mut indice = HashMap::new();
        let mut itens = Vec::new();
        collect_trash_items(&root, &root, cutoff, agora, &mut indice, &mut itens);

        assert_eq!(itens.len(), 1);
        assert_eq!(itens[0].deleted_at, agora);
        assert_eq!(indice.get("doc.txt"), Some(&agora));
        assert!(
            arquivo.is_file(),
            "arquivo recém-visto não pode ser purgado"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn purga_quando_a_data_de_exclusao_passou_do_ttl() {
        let root = pasta_temporaria("purga");
        let arquivo = root.join("velho.txt");
        std::fs::write(&arquivo, b"x").expect("escrever");

        let agora = 2_000_000_000_000_u64;
        let cutoff = agora.saturating_sub(TRASH_TTL_MS);
        // Registrado como excluído antes do cutoff: deve ser purgado.
        let mut indice = HashMap::from([("velho.txt".to_string(), cutoff - 1)]);
        let mut itens = Vec::new();
        collect_trash_items(&root, &root, cutoff, agora, &mut indice, &mut itens);

        assert!(itens.is_empty());
        assert!(!arquivo.exists(), "arquivo além do TTL deve ser purgado");
        assert!(!indice.contains_key("velho.txt"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn lixeira_nao_segue_link_simbolico() {
        let root = pasta_temporaria("link-lixeira");
        let fora = pasta_temporaria("link-lixeira-fora");
        let externo = fora.join("x.txt");
        std::fs::write(&externo, b"x").expect("escrever");
        std::os::unix::fs::symlink(&fora, root.join("link")).expect("criar link");

        let agora = 2_000_000_000_000_u64;
        let cutoff = agora.saturating_sub(TRASH_TTL_MS);
        let mut indice = HashMap::from([("link/x.txt".to_string(), cutoff - 1)]);
        let mut itens = Vec::new();
        collect_trash_items(&root, &root, cutoff, agora, &mut indice, &mut itens);

        assert!(
            externo.exists(),
            "arquivo fora da lixeira não pode ser apagado"
        );
        assert!(itens.is_empty());

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&fora);
    }

    #[cfg(unix)]
    #[test]
    fn conflitos_ignoram_link_simbolico() {
        let root = pasta_temporaria("link-conflitos");
        let fora = pasta_temporaria("link-conflitos-fora");
        std::fs::write(fora.join("a..path1"), b"x").expect("escrever");
        std::os::unix::fs::symlink(&fora, root.join("link")).expect("criar link");

        let mut found = HashMap::new();
        collect_conflict_files(&root.to_string_lossy(), 0, &mut found);

        assert!(found.is_empty(), "conflito atrás de link não deve aparecer");

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&fora);
    }

    #[test]
    fn unique_path_recusa_depois_de_99() {
        let root = pasta_temporaria("unique-99");
        std::fs::write(root.join("n.txt"), b"x").expect("escrever");
        for i in 2..=99 {
            std::fs::write(root.join(format!("n {i}.txt")), b"x").expect("escrever");
        }
        assert!(unique_path(&root, "n.txt").is_err());
        std::fs::remove_file(root.join("n 99.txt")).expect("remover");
        assert!(unique_path(&root, "n.txt").is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn conflito_a_sete_niveis_aparece() {
        let root = pasta_temporaria("sete-niveis");
        let fundo = root.join("a/b/c/d/e/f/g");
        std::fs::create_dir_all(&fundo).expect("criar");
        std::fs::write(fundo.join("x.txt..path1"), b"x").expect("escrever");

        let mut found = HashMap::new();
        collect_conflict_files(&root.to_string_lossy(), 0, &mut found);

        assert_eq!(found.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod testes_da_copia_de_seguranca {
    use super::original_igual_a_copia;
    use serde_json::json;

    #[test]
    fn copia_so_sai_com_o_original_comprovadamente_igual() {
        let item = |size: i64, md5: &str, mod_time: &str| json!({"IsDir": false, "Size": size, "Hashes": {"md5": md5}, "ModTime": mod_time});
        let copia = item(10, "abc", "2026-01-01T00:00:00Z");
        // Original sumiu (o rclone apagou o destino após a verificação falhar).
        assert!(!original_igual_a_copia(None, Some(&copia)));
        // Original gravado pela metade ou com outro conteúdo.
        assert!(!original_igual_a_copia(
            Some(&item(4, "abc", "x")),
            Some(&copia)
        ));
        assert!(!original_igual_a_copia(
            Some(&item(10, "def", "2026-01-01T00:00:00Z")),
            Some(&copia)
        ));
        // Igual de fato: a cópia pode sair.
        assert!(original_igual_a_copia(
            Some(&item(10, "abc", "2026-05-05T00:00:00Z")),
            Some(&copia)
        ));
        // Sem hash em comum, vale a data; sem data, fica.
        let sem_hash = |mod_time: Option<&str>| {
            let mut v = json!({"IsDir": false, "Size": 10});
            if let Some(m) = mod_time {
                v["ModTime"] = json!(m);
            }
            v
        };
        assert!(original_igual_a_copia(
            Some(&sem_hash(Some("t1"))),
            Some(&sem_hash(Some("t1")))
        ));
        assert!(!original_igual_a_copia(
            Some(&sem_hash(Some("t1"))),
            Some(&sem_hash(Some("t2")))
        ));
        assert!(!original_igual_a_copia(
            Some(&sem_hash(None)),
            Some(&sem_hash(None))
        ));
    }
}

use super::{
    completar_onedrive, falha_manual_conta, list_accounts_inner, remote_fs, require_account,
    sincronia::start_profile_depois_do_envio, snapshot, split_remote, start_profile,
    versoes::mover_sem_substituir,
};
use crate::{
    error::{AppError, AppResult},
    models::*,
    state::AppState,
    volume::Sentido,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};

/// Regras de filtro do `operations/size`: na raiz, deixa de fora a lixeira da
/// nuvem do app e o Cofre Pessoal, como `ocultar_cofre` faz na listagem.
pub(crate) fn filtro_do_tamanho(provider: &str, caminho: &str) -> Vec<String> {
    if !caminho.trim_matches('/').is_empty() {
        return Vec::new();
    }
    let mut regras = vec!["- /.brisasync-lixeira/**".to_string()];
    if provider == "onedrive" {
        regras.push("- /Personal Vault/**".into());
        regras.push("- /Cofre Pessoal/**".into());
    }
    regras
}

/// `fs` do `operations/size` de uma pasta da conta. O rclone só lê `fs` nessa
/// chamada (um `remote` à parte é ignorado e mediria a conta inteira), então o
/// caminho vai junto: `conta:Docs/Sub`.
pub(crate) fn fs_do_tamanho(account: &str, caminho: &str) -> String {
    format!("{account}:{}", caminho.trim_matches('/'))
}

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
        None => {
            return Err(AppError::new(crate::idioma::texto(
                "conta não encontrada",
                "account not found",
            )))
        }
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
    /// Veio do sufixo antigo (`.conflictN`): só vale com os dois lados.
    pub(super) legado: bool,
}

/// Um `.conflict1` ou `.conflict2` sozinho é só um arquivo com esse nome (o
/// usuário apagou o outro à mão), não um conflito. O par atual (`..pathN`)
/// vale mesmo com um lado só.
pub(super) fn conflito_valido(slot: &ConflictSlot) -> bool {
    !slot.legado || (slot.path1.is_some() && slot.path2.is_some())
}

pub(super) async fn scan_conflicts_inner(state: &AppState) -> Vec<Conflict> {
    let _varredura = state.varredura_conflitos.lock().await;
    let profiles = state.profiles.lock().await.clone();
    let mut conflicts = Vec::new();
    let mut incompletas_geral: Vec<String> = Vec::new();

    // Backup não gera conflito: um `..path1` lá é um arquivo da pessoa.
    for profile in profiles.into_iter().filter(|p| !p.modo.e_backup()) {
        // A varredura é E/S síncrona e recursiva: fora do executor async, para
        // não travar os outros comandos em pastas grandes.
        let local = profile.local_path.clone();
        let varrida = tokio::task::spawn_blocking(move || {
            let mut found = HashMap::<String, ConflictSlot>::new();
            let mut incompletas = Vec::new();
            collect_conflict_files(&local, 0, &mut found, &mut incompletas);
            let achados = found
                .into_values()
                .filter(conflito_valido)
                .map(|slot| {
                    let p1 = file_meta(&slot.path1);
                    let p2 = file_meta(&slot.path2);
                    (slot, p1, p2)
                })
                .collect::<Vec<_>>();
            (achados, incompletas)
        })
        .await
        .unwrap_or_default();
        incompletas_geral.extend(varrida.1);
        let varrida = varrida.0;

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

    avisar_varredura_incompleta(state, incompletas_geral).await;
    conflicts.sort_by(|left, right| left.base_name.cmp(&right.base_name));
    conflicts
}

/// Registra uma atividade quando o conjunto de pastas que a varredura não
/// conseguiu ler muda; varreduras iguais em seguida não repetem o aviso.
async fn avisar_varredura_incompleta(state: &AppState, mut incompletas: Vec<String>) {
    incompletas.sort();
    incompletas.dedup();
    {
        let mut anterior = state.conflitos_incompletos.lock().await;
        if *anterior == incompletas {
            return;
        }
        anterior.clone_from(&incompletas);
    }
    if incompletas.is_empty() {
        return;
    }
    let mut detalhe = incompletas
        .iter()
        .take(5)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    if incompletas.len() > 5 {
        detalhe.push_str(&crate::idioma::escolhe(
            format!("\ne outras {}", incompletas.len() - 5),
            format!("\nand {} more", incompletas.len() - 5),
        ));
    }
    state
        .push_activity(
            "info",
            crate::idioma::texto(
                "Conflitos: parte das pastas não pôde ser verificada",
                "Conflicts: some folders could not be checked",
            ),
            &detalhe,
            None,
        )
        .await;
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
    incompletas: &mut Vec<String>,
) {
    if depth > PROFUNDIDADE_MAXIMA {
        incompletas.push(dir.to_string());
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(erro) => {
            if erro.kind() != std::io::ErrorKind::NotFound {
                incompletas.push(dir.to_string());
            }
            return;
        }
    };
    for entry in entries {
        let Ok(entry) = entry else {
            incompletas.push(dir.to_string());
            continue;
        };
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
                collect_conflict_files(&path.to_string_lossy(), depth + 1, found, incompletas);
            }
            continue;
        }

        let name = entry.file_name().to_string_lossy().to_string();
        let full = path.to_string_lossy().to_string();
        for (lado, suffix, legado) in SUFIXOS_DE_CONFLITO
            .iter()
            .enumerate()
            .flat_map(|(i, (nuvem, local))| [("nuvem", *nuvem, i > 0), ("local", *local, i > 0)])
        {
            if let Some(base) = name.strip_suffix(suffix) {
                let key = format!("{dir}\u{0}{base}");
                let slot = found.entry(key).or_insert_with(|| ConflictSlot {
                    dir: dir.to_string(),
                    base: base.to_string(),
                    ..Default::default()
                });
                slot.legado |= legado;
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
    let provider = list_accounts_inner(&state)
        .await?
        .into_iter()
        .find(|item| item.name == account)
        .map(|conta| conta.provider)
        .unwrap_or_default();
    state.rclone.ensure().await?;

    let geracao = state.rclone.geracao();
    let jobid = {
        // Um pedido novo cancela o anterior (a pasta já mudou na tela). O job
        // fica fora de `state.jobs`: não é rodada de sincronização.
        let mut em_curso = state.tamanho_em_curso.lock().await;
        if let Some((anterior, geracao_anterior)) = em_curso.take() {
            let _ = state
                .rclone
                .call_na_geracao(
                    geracao_anterior,
                    "job/stop",
                    json!({ "jobid": anterior }),
                    Duration::from_secs(10),
                )
                .await;
        }
        let resposta = state
            .rclone
            .call_na_geracao(
                geracao,
                "operations/size",
                json!({
                    "fs": fs_do_tamanho(&account, &path),
                    "_async": true,
                    "_filter": { "FilterRule": filtro_do_tamanho(&provider, &path) },
                }),
                Duration::from_secs(30),
            )
            .await?;
        let jobid = resposta
            .get("jobid")
            .and_then(Value::as_u64)
            .ok_or_else(|| {
                AppError::new(crate::idioma::texto(
                    "não foi possível medir a pasta; tente de novo",
                    "could not measure the folder; try again",
                ))
            })?;
        *em_curso = Some((jobid, geracao));
        jobid
    };

    let resultado = esperar_tamanho(&state, jobid, geracao).await;
    let mut em_curso = state.tamanho_em_curso.lock().await;
    if *em_curso == Some((jobid, geracao)) {
        *em_curso = None;
    }
    resultado
}

/// Consulta o `job/status` do tamanho a cada 500 ms, por até 300 s. Se outro
/// pedido trocou o job guardado, este foi cancelado: `tamanho_cancelado`.
async fn esperar_tamanho(state: &AppState, jobid: u64, geracao: u64) -> AppResult<FolderSize> {
    let cancelado = || {
        AppError::com_codigo(
            "tamanho_cancelado",
            crate::idioma::texto("tamanho cancelado", "size canceled"),
        )
    };
    let limite = tokio::time::Instant::now() + Duration::from_secs(300);
    loop {
        if *state.tamanho_em_curso.lock().await != Some((jobid, geracao)) {
            return Err(cancelado());
        }
        let status = state
            .rclone
            .call_na_geracao(
                geracao,
                "job/status",
                json!({ "jobid": jobid }),
                Duration::from_secs(10),
            )
            .await?;
        if status.get("finished").and_then(Value::as_bool) == Some(true) {
            if status.get("success").and_then(Value::as_bool) != Some(true) {
                if *state.tamanho_em_curso.lock().await != Some((jobid, geracao)) {
                    return Err(cancelado());
                }
                let erro = status.get("error").and_then(Value::as_str).unwrap_or("");
                return Err(AppError::new(crate::monitor::texto::friendly_error(erro)));
            }
            let saida = status.get("output").cloned().unwrap_or(Value::Null);
            let campo = |nome| saida.get(nome).and_then(Value::as_u64).unwrap_or(0);
            return Ok(FolderSize {
                count: campo("count"),
                bytes: campo("bytes"),
                sizeless: campo("sizeless"),
            });
        }
        if tokio::time::Instant::now() >= limite {
            let _ = state
                .rclone
                .call_na_geracao(
                    geracao,
                    "job/stop",
                    json!({ "jobid": jobid }),
                    Duration::from_secs(10),
                )
                .await;
            return Err(AppError::new(crate::idioma::texto(
                "o cálculo do tamanho demorou demais",
                "calculating the size took too long",
            )));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Lê a resposta de `operations/stat`: `None` se não existe, `Some(is_dir)` se
/// existe. O rclone devolve `{"item": null}` (HTTP 200) para caminho
/// inexistente; isso é "não existe". Já uma falha da consulta (rede caiu, prazo
/// estourou) não diz nada: tratá-la como ausente faria o envio sobrescrever sem
/// perguntar e sem cópia, então vira erro e o usuário tenta de novo.
pub(crate) fn tipo_no_stat(resposta: AppResult<Value>) -> AppResult<Option<bool>> {
    let resposta = resposta.map_err(|_| {
        AppError::new(crate::idioma::texto(
            "não foi possível conferir se já existe na nuvem; tente de novo",
            "couldn't check whether it already exists in the cloud; try again",
        ))
    })?;
    Ok(resposta
        .get("item")
        .filter(|item| !item.is_null())
        .map(|item| item.get("IsDir").and_then(Value::as_bool).unwrap_or(false)))
}

/// Consulta o caminho na nuvem com `operations/stat`; ver `tipo_no_stat`.
pub(super) async fn tipo_na_nuvem(
    state: &AppState,
    fs: &str,
    remote: &str,
) -> AppResult<Option<bool>> {
    let resposta = state
        .rclone
        .call(
            "operations/stat",
            json!({ "fs": fs, "remote": remote }),
            Duration::from_secs(30),
        )
        .await;
    tipo_no_stat(resposta)
}

/// Um arquivo chegando onde há uma pasta de mesmo nome (ou o inverso) não tem
/// como "substituir": o `copyfile` falharia no meio, ou o `sync/copy` criaria
/// uma pasta ao lado de um arquivo homônimo, o que alguns provedores aceitam e
/// o disco local não. `existente` é o tipo do que já está lá (`Some(is_dir)`).
pub(crate) fn colisao_de_tipo(existente: Option<bool>, chegando_pasta: bool) -> AppResult<()> {
    match existente {
        Some(e_pasta) if e_pasta != chegando_pasta => Err(AppError::com_codigo(
            "tipo_diferente",
            if e_pasta {
                crate::idioma::texto(
                    "já existe uma pasta com esse nome no destino; renomeie um dos dois",
                    "a folder with this name already exists at the destination; rename one of them",
                )
            } else {
                crate::idioma::texto(
                    "já existe um arquivo com esse nome no destino; renomeie um dos dois",
                    "a file with this name already exists at the destination; rename one of them",
                )
            },
        )),
        _ => Ok(()),
    }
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

/// O original continua igual à cópia de segurança? Mesmo tamanho e pelo menos
/// um hash do mesmo algoritmo, não vazio, presente nos dois lados — e todos os
/// algoritmos em comum iguais. Os dois stats vêm do mesmo remoto, então os
/// nomes dos hashes coincidem (Drive md5/sha1/sha256, OneDrive quickxor,
/// Dropbox dropbox, WebDAV sha1/md5 quando o servidor expõe). Tamanho e data
/// iguais não provam nada: sem hash comparável, a cópia fica.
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
    let (Some(a), Some(b)) = (
        original.get("Hashes").and_then(Value::as_object),
        copia.get("Hashes").and_then(Value::as_object),
    ) else {
        return false;
    };
    let comuns: Vec<bool> = a
        .iter()
        .filter_map(|(tipo, valor)| {
            let outro = b.get(tipo)?.as_str()?;
            let valor = valor.as_str()?;
            (!valor.is_empty() && !outro.is_empty()).then_some(valor == outro)
        })
        .collect();
    !comuns.is_empty() && comuns.iter().all(|&igual| igual)
}

/// `_config` do envio. Sem nada no destino, `IgnoreExisting` impede que o
/// rclone sobrescreva o que outro programa criar ali durante a transferência;
/// com backup, o que for substituído vai para `BackupDir`.
pub(crate) fn config_do_envio(existia: bool, backup: Option<String>) -> Value {
    match (existia, backup) {
        (_, Some(dir)) => json!({ "BackupDir": dir }),
        (false, None) => json!({ "IgnoreExisting": true }),
        (true, None) => json!({}),
    }
}

/// O que está na nuvem depois do envio é o que enviamos? Com hash comum, vale
/// `original_igual_a_copia`; sem hash comparável (WebDAV sem sha1/md5), só o
/// tamanho: divergindo, outro programa pôs outro arquivo ali.
pub(crate) fn envio_confere(local: Option<&Value>, remoto: Option<&Value>) -> bool {
    let (Some(local), Some(remoto)) = (local, remoto) else {
        return false;
    };
    if original_igual_a_copia(Some(local), Some(remoto)) {
        return true;
    }
    let hashes = |item: &Value| item.get("Hashes").and_then(Value::as_object).cloned();
    let (a, b) = (hashes(local), hashes(remoto));
    let comum = match (&a, &b) {
        (Some(a), Some(b)) => a.iter().any(|(tipo, valor)| {
            let nao_vazio =
                |v: Option<&Value>| v.and_then(Value::as_str).is_some_and(|s| !s.is_empty());
            nao_vazio(Some(valor)) && nao_vazio(b.get(tipo))
        }),
        _ => false,
    };
    let tamanho = |item: &Value| item.get("Size").and_then(Value::as_i64);
    !comum && tamanho(local).is_some() && tamanho(local) == tamanho(remoto)
}

/// Onde fica, dentro da conta, a cópia de segurança de um envio que
/// substituiu algo: na lixeira da nuvem do app (`.brisasync-lixeira/envios`).
/// Fora de qualquer pasta sincronizada — com a raiz da conta sincronizada, a
/// regra `- /.brisasync-lixeira/**` já a exclui. Ao lado do destino, como era
/// antes, o próximo bisync baixava a cópia `.anterior-…` para o computador.
///
/// Fica numa pasta do dia (`envios/AAAA-MM-DD/…`): a poda de 30 dias vai pela
/// data da pasta, nunca pela data do arquivo, porque a cópia no servidor
/// preserva a data de modificação original e um arquivo antigo sobrescrito hoje
/// perderia o backup na poda seguinte.
pub(crate) fn caminho_do_backup(remote_path: &str, agora: u64) -> String {
    format!(
        ".brisasync-lixeira/envios/{}/{}.anterior-{agora}",
        super::sincronia::dia_da_lixeira(agora),
        remote_path.trim_matches('/')
    )
}

/// `BackupDir` do `sync/copy` (nunca dentro do destino: o rclone recusa
/// `BackupDir` sobreposto) e na mesma conta, para que os arquivos substituídos
/// sejam movidos em vez de apagados. Ver `caminho_do_backup`.
pub(crate) fn backup_do_envio(account: &str, remote_path: &str, agora: u64) -> String {
    format!("{account}:{}", caminho_do_backup(remote_path, agora))
}

/// `fs` do rclone para apagar de vez na conta, sem passar pela lixeira do
/// provedor: no Google Drive (`use_trash=false`) e no OneDrive
/// (`hard_delete=true`) a lixeira conta na cota por mais 30 dias ou mais. Os
/// demais ficam com `conta:`: o Dropbox não tem como pular a área de excluídos
/// (que não conta na cota) e no Nextcloud quem decide é o servidor. Uma opção
/// que o backend não conhece seria ignorada ou recusada, por isso só vai para
/// quem a tem.
///
/// No Drive vai junto `skip_shortcuts=true`, como em `fs_da_lixeira`.
pub(crate) fn fs_para_apagar_de_vez(conta: &str, provider: &str) -> String {
    match provider {
        "drive" => format!("{conta},use_trash=false,skip_shortcuts=true:"),
        "onedrive" => format!("{conta},hard_delete=true:"),
        _ => format!("{conta}:"),
    }
}

/// `fs` de toda operação na lixeira da nuvem (medir, listar e, na queda para
/// a lixeira do provedor, apagar). No Drive, `skip_shortcuts=true`: sem ele o
/// rclone segue os atalhos como se fossem o original (opção `skip_shortcuts`
/// do backend drive), e um atalho de pasta lá dentro faria o `delete` e o
/// `size` alcançarem arquivos reais fora da lixeira.
pub(crate) fn fs_da_lixeira(conta: &str, provider: &str) -> String {
    match provider {
        "drive" => format!("{conta},skip_shortcuts=true:"),
        _ => format!("{conta}:"),
    }
}

/// Pastas sincronizadas que um envio para `conta:remoto` atinge: as da mesma
/// conta cujo `remote_path` contém o destino (por componente: `Docs` cobre
/// `Docs/a.pdf`, não `Docs2`; a raiz `""` cobre tudo) e também as que ficam
/// dentro dele (enviar a pasta `Fotos` inteira escreve em `Fotos/2020`).
/// No OneDrive e no Dropbox (e com provedor desconhecido) `docs` e `Docs` são
/// a mesma pasta; ver `nuvem_sem_diferenciar_maiusculas`.
pub(crate) fn perfis_que_cobrem(
    profiles: &[Profile],
    conta: &str,
    provedor: Option<&str>,
    remoto: &str,
) -> Vec<String> {
    let sem_diferenciar = super::perfis::nuvem_sem_diferenciar_maiusculas(provedor);
    profiles
        .iter()
        .filter(|profile| profile.account == conta)
        .filter(|profile| {
            super::perfis::remotos_se_sobrepoem(&profile.remote_path, remoto, sem_diferenciar)
        })
        .map(|profile| profile.id.clone())
        .collect()
}

/// Pastas sincronizadas que contêm (ou são) a pasta local `caminho`. Compara
/// os caminhos canônicos quando dá (resolve `..`, links e, no Windows,
/// maiúsculas); sem isso, o caminho como veio.
pub(crate) fn perfis_que_cobrem_local(profiles: &[Profile], caminho: &Path) -> Vec<String> {
    let normal = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let alvo = normal(caminho);
    profiles
        .iter()
        .filter(|profile| !profile.local_path.trim().is_empty())
        .filter(|profile| alvo.starts_with(normal(Path::new(&profile.local_path))))
        .map(|profile| profile.id.clone())
        .collect()
}

fn pasta_sincronizando() -> AppError {
    AppError::com_codigo(
        "pasta_sincronizando",
        crate::idioma::texto(
            "esta pasta está sincronizando agora; aguarde terminar e tente de novo",
            "this folder is syncing right now; wait for it to finish and try again",
        ),
    )
}

/// Reserva as pastas como se fosse iniciar uma rodada delas (`begin_start`),
/// para nenhum bisync começar enquanto o envio ou o download mexe nelas. Se
/// alguma já está em preparação ou rodando, libera as já reservadas e devolve
/// `pasta_sincronizando`.
pub(super) async fn reservar_pastas(state: &AppState, ids: &[String]) -> AppResult<()> {
    let mut reservadas = Vec::new();
    for id in ids {
        let reservou = state.begin_start(id).await;
        if reservou {
            reservadas.push(id.clone());
        }
        if !reservou || state.perfil_tem_job_pendente(id).await {
            liberar_pastas(state, &reservadas).await;
            return Err(pasta_sincronizando());
        }
    }
    Ok(())
}

async fn liberar_pastas(state: &AppState, ids: &[String]) {
    for id in ids {
        state.end_start(id).await;
    }
}

/// Uma cópia da aba Arquivos, somada ao volume do dia mesmo se falhar no meio.
pub(super) async fn copiar_e_contar(
    state: &AppState,
    conta: &str,
    sentido: Sentido,
    metodo: &str,
    params: Value,
) -> AppResult<Value> {
    let prazo = Duration::from_secs(3600);
    let (resultado, stats) = state.rclone.call_transferencia(metodo, params, prazo).await;
    crate::volume::contar_copia(state, None, conta, sentido, &stats.unwrap_or_default());
    resultado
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
    let envio = enviar(&state, &account, &remote_dir, &local_path, overwrite).await;
    // Uma falha no meio também pode ter deixado arquivos na nuvem.
    state.reler_cota(&account).await;
    let (name, remote_path, cobertos) = envio?;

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
    let _ = app.emit("sync://changed", json!({ "concluidas": 0, "cota": true }));
    // Em segundo plano: a rodada pode esperar outra pasta na fila, e o envio já
    // terminou para quem o pediu.
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        sincronizar_depois_do_envio(&state, &cobertos).await;
        let _ = app.emit("sync://changed", ());
    });
    Ok(remote_path)
}

/// `upload_file` sem o Tauri: o nome, o caminho na nuvem e as pastas que o cobrem.
pub(super) async fn enviar(
    state: &AppState,
    account: &str,
    remote_dir: &str,
    local_path: &str,
    overwrite: Option<bool>,
) -> AppResult<(String, String, Vec<String>)> {
    let _transferencia = crate::state::Transferencia::comecar(state).await?;
    // Pode gravar backup em `.brisasync-lixeira/envios`: não começa enquanto
    // o Esvaziar da lixeira na nuvem apaga essa pasta, e o Esvaziar a pula
    // enquanto este envio estiver em curso.
    let _envio = state.lixeira_nuvem.comecar_envio(account)?;

    let source = PathBuf::from(&local_path);
    let is_dir = source.is_dir();
    if !source.is_file() && !is_dir {
        return Err(AppError::new(crate::idioma::escolhe(
            format!("arquivo ou pasta local não encontrado: {local_path}"),
            format!("local file or folder not found: {local_path}"),
        )));
    }
    let name = source
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .ok_or_else(|| {
            AppError::new(crate::idioma::texto(
                "nome de arquivo inválido",
                "invalid file name",
            ))
        })?;

    let remote_path = if remote_dir.trim_matches('/').is_empty() {
        name.clone()
    } else {
        format!("{}/{}", remote_dir.trim_matches('/'), name)
    };

    // Um bisync da mesma pasta rodando junto brigaria com o envio pelos mesmos
    // arquivos (e poderia apagar o que acabou de chegar, ou levar a metade).
    // O provedor é lido antes de pegar a trava das pastas (pode ser um subprocesso).
    let provedor = super::provedor_da_conta(state, account).await;
    let cobertos = perfis_que_cobrem(
        &state.profiles.lock().await,
        account,
        provedor.as_deref(),
        &remote_path,
    );
    reservar_pastas(state, &cobertos).await?;
    // Sem `Drop` assíncrono: o bloco devolve o resultado e a liberação vem
    // depois, em qualquer caso.
    let resultado: AppResult<()> = async {
        state.rclone.ensure().await?;
        if is_dir {
            let dst_fs = remote_fs(account, &remote_path);
            // Mesmo cuidado do arquivo: o `sync/copy` sobrescreveria em silêncio os
            // arquivos de mesmo nome. Pasta já existente só segue com confirmação, e
            // o que for substituído vai para a lixeira da nuvem (BackupDir, ver
            // `caminho_do_backup`).
            let mut corpo = json!({ "srcFs": local_path, "dstFs": dst_fs });
            let existente = tipo_na_nuvem(state, &format!("{account}:"), &remote_path).await?;
            colisao_de_tipo(existente, true)?;
            if existente.is_some() && !overwrite.unwrap_or(false) {
                return Err(AppError::com_codigo(
                    "pasta_existe",
                    crate::idioma::escolhe(
                        format!("já existe a pasta \"{name}\" na nuvem"),
                        format!("the folder \"{name}\" already exists in the cloud"),
                    ),
                ));
            }
            // Sem destino prévio, `IgnoreExisting`: não há conferência por arquivo;
            // o efeito é só não sobrescrever o que outro programa criar no meio.
            corpo["_config"] = config_do_envio(
                existente.is_some(),
                existente
                    .is_some()
                    .then(|| backup_do_envio(account, &remote_path, now_ms())),
            );
            let envio =
                copiar_e_contar(state, account, Sentido::Envio, "sync/copy", corpo).await;
            // Mesmo com erro, parte pode ter chegado.
            let veio = move |nome: &str| !nome.is_empty() && source.join(nome).is_file();
            super::listas::esquecer_o_que_chegou_na_nuvem(state, &cobertos, &remote_path, false, veio)
                .await;
            envio?;
        } else {
            let parent = source
                .parent()
                .map(|value| value.to_string_lossy().to_string())
                .ok_or_else(|| {
                    AppError::new(crate::idioma::texto(
                        "arquivo sem pasta de origem",
                        "file has no source folder",
                    ))
                })?;
            let destination = remote_fs(account, remote_dir);

            // Já existe um arquivo com esse nome na nuvem? Sem esta checagem o upload
            // sobrescrevia o arquivo remoto em silêncio (o `contrato.pdf` antigo
            // sumia sem cópia). Só sobrescreve quando o usuário confirma, e mesmo
            // assim a versão anterior é preservada na lixeira da nuvem.
            let conta_fs = format!("{account}:");
            let mut anterior = None;
            let existente = tipo_na_nuvem(state, &conta_fs, &remote_path).await?;
            colisao_de_tipo(existente, false)?;
            if existente.is_some() {
                if !overwrite.unwrap_or(false) {
                    return Err(AppError::com_codigo(
                        "arquivo_existe",
                        crate::idioma::escolhe(
                            format!("já existe \"{name}\" nessa pasta da nuvem"),
                            format!("\"{name}\" already exists in that cloud folder"),
                        ),
                    ));
                }
                // A versão atual é *copiada* para a lixeira da nuvem (no
                // servidor, quando o provedor permite) e o original fica no lugar
                // até o envio novo terminar. Antes ela era movida primeiro: se o
                // envio falhasse, o caminho original ficava vazio e uma
                // sincronização bidirecional podia propagar o sumiço.
                let copia = caminho_do_backup(&remote_path, now_ms());
                copiar_e_contar(
                    state,
                    account,
                    Sentido::Nenhum,
                    "operations/copyfile",
                    json!({
                        "srcFs": conta_fs,
                        "srcRemote": remote_path,
                        "dstFs": conta_fs,
                        "dstRemote": copia
                    }),
                )
                .await?;
                anterior = Some(copia);
            }

            let mut corpo = json!({
                "srcFs": parent,
                "srcRemote": name,
                "dstFs": destination,
                "dstRemote": name
            });
            if existente.is_none() {
                corpo["_config"] = config_do_envio(false, None);
            }
            let envio =
                copiar_e_contar(state, account, Sentido::Envio, "operations/copyfile", corpo)
                    .await;
            // A pasta segue reservada: a próxima rodada não pode partir de uma lista que
            // tem o arquivo, ou o apagaria de novo.
            let veio = |nome: &str| nome.is_empty();
            super::listas::esquecer_o_que_chegou_na_nuvem(state, &cobertos, &remote_path, true, veio)
                .await;
            if let Err(erro) = envio {
                let Some(copia) = anterior else {
                    return Err(erro);
                };
                // Uma falha no envio não garante que o original ficou como estava:
                // o rclone pode ter gravado direto no destino e apagado o objeto
                // quando a verificação falhou. A cópia só sai se o original ainda
                // existe e é comprovadamente igual a ela; em qualquer dúvida, fica.
                let original = ler_stat(state, &conta_fs, &remote_path).await;
                let guardada = ler_stat(state, &conta_fs, &copia).await;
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
            if existente.is_none() {
                // Sobra uma janela dentro do provedor (entre o `IgnoreExisting`
                // checar e gravar); aqui só se acusa o que já aconteceu.
                let local = ler_stat(state, &parent, &name).await;
                let remoto = ler_stat(state, &conta_fs, &remote_path).await;
                // Stat ilegível (timeout, erro transitório) é inconclusivo: o envio
                // deu certo, então só acusa quando os dois lados existem e divergem.
                if local.is_some() && remoto.is_some() && !envio_confere(local.as_ref(), remoto.as_ref()) {
                    return Err(AppError::com_codigo(
                        "arquivo_apareceu",
                        crate::idioma::escolhe(
                            format!("outro programa criou \"{name}\" na nuvem durante o envio; nada foi substituído — confira as duas versões"),
                            format!("another program created \"{name}\" in the cloud during the upload; nothing was replaced — check both versions"),
                        ),
                    ));
                }
            }
        }
        Ok(())
    }
    .await;
    liberar_pastas(state, &cobertos).await;
    resultado?;
    Ok((name, remote_path, cobertos))
}

/// O envio caiu numa pasta sincronizada: uma rodada traz a novidade para o
/// computador agora, em vez de esperar o agendador. Pastas desativadas, com
/// exclusões barradas ou com tudo pausado ficam como estão — o agendador
/// também não as rodaria. Falha não desfaz o envio; só fica na atividade.
pub(super) async fn sincronizar_depois_do_envio(state: &AppState, cobertos: &[String]) {
    if cobertos.is_empty() || state.paused.load(Ordering::SeqCst) {
        return;
    }
    let prontas: Vec<String> = state
        .profiles
        .lock()
        .await
        .iter()
        .filter(|p| {
            p.enabled
                && !p.deletes_blocked
                && !p.espera_ressincronizar()
                && cobertos.contains(&p.id)
        })
        .map(|p| p.id.clone())
        .collect();
    for id in prontas {
        if let Err(erro) = start_profile_depois_do_envio(state, &id).await {
            // Pausa ou pasta desativada durante a espera na fila não é falha.
            if !falha_manual_conta(&erro, state.paused.load(Ordering::SeqCst)) {
                continue;
            }
            state
                .push_activity(
                    "info",
                    crate::idioma::texto(
                        "Sincronização após o envio não começou",
                        "Sync after upload didn't start",
                    ),
                    &erro.message,
                    Some(&id),
                )
                .await;
        }
    }
}

/// Pasta de destino do download: tem de ser absoluta, senão `gdrive:x` ou
/// `relativa/x` viram pastas criadas dentro do diretório do app.
pub(crate) fn pasta_de_destino(local_dir: &str) -> AppResult<PathBuf> {
    let pasta = PathBuf::from(local_dir);
    if !pasta.is_absolute() {
        return Err(AppError::new(crate::idioma::escolhe(
            format!("pasta de destino inválida: {local_dir}"),
            format!("invalid destination folder: {local_dir}"),
        )));
    }
    Ok(pasta)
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
    let (name, target) = baixar(&state, &account, &remote_path, &local_dir).await?;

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

/// `download_file` sem o Tauri: o nome e onde ele ficou.
pub(super) async fn baixar(
    state: &AppState,
    account: &str,
    remote_path: &str,
    local_dir: &str,
) -> AppResult<(String, PathBuf)> {
    let _transferencia = crate::state::Transferencia::comecar(state).await?;
    let (parent, name) = split_remote(remote_path)?;

    let target_dir = pasta_de_destino(local_dir)?;
    std::fs::create_dir_all(&target_dir).map_err(|error| {
        AppError::new(crate::idioma::escolhe(
            format!("não foi possível criar a pasta {local_dir}: {error}"),
            format!("could not create the folder {local_dir}: {error}"),
        ))
    })?;
    let target = target_dir.join(&name);
    if target.is_dir() {
        colisao_de_tipo(Some(true), false)?;
    }
    if target.exists() {
        return Err(AppError::new(crate::idioma::escolhe(
            format!("já existe um arquivo em {}", target.display()),
            format!("a file already exists at {}", target.display()),
        )));
    }

    // Baixar para dentro de uma pasta sincronizada com o bisync dela rodando:
    // a rodada podia ver o arquivo pela metade (e enviá-lo assim).
    let cobertos = perfis_que_cobrem_local(&state.profiles.lock().await, &target_dir);
    reservar_pastas(state, &cobertos).await?;
    let origem = (parent.as_str(), name.as_str());
    let baixado = baixar_para(state, account, origem, &target_dir, &target, &cobertos).await;
    liberar_pastas(state, &cobertos).await;
    baixado?;
    Ok((name, target))
}

/// Baixa o arquivo `nome` de `pasta_na_nuvem` para `target`, em `target_dir`, sem
/// substituir nada. Chame com uma `Transferencia` em curso e com as pastas que cobrem
/// `target_dir` reservadas, que são `cobertos`.
pub(super) async fn baixar_para(
    state: &AppState,
    account: &str,
    (pasta_na_nuvem, nome): (&str, &str),
    target_dir: &Path,
    target: &Path,
    cobertos: &[String],
) -> AppResult<()> {
    let resultado: AppResult<()> = async {
        state.rclone.ensure().await?;
        // Baixa para um nome temporário nosso e só no fim põe no lugar sem
        // substituir: outro processo pode criar `target` durante o download, e
        // o rclone (que grava `.partial` e renomeia) o sobrescreveria.
        let (tmp, tmp_nome) = reservar_temporario(target_dir)?;
        let copia = copiar_e_contar(
            state,
            account,
            Sentido::Recebimento,
            "operations/copyfile",
            json!({
                "srcFs": remote_fs(account, pasta_na_nuvem),
                "srcRemote": nome,
                "dstFs": target_dir.to_string_lossy(),
                "dstRemote": tmp_nome
            }),
        )
        .await;
        if let Err(erro) = copia {
            let _ = std::fs::remove_file(&tmp);
            apagar_parciais_do_temporario(target_dir, &tmp_nome);
            return Err(erro);
        }
        // O front não tem fluxo de sobrescrita no download: nunca substitui.
        finalizar_download(&tmp, target, false)
    }
    .await;
    if resultado.is_ok() {
        // Como em `restaurar_item`.
        super::listas::esquecer_caminho(state, cobertos, target).await;
    }
    resultado
}

fn erro_de_disco(caminho: &Path, erro: std::io::Error) -> AppError {
    AppError::new(crate::idioma::escolhe(
        format!("não foi possível gravar {}: {erro}", caminho.display()),
        format!("could not write {}: {erro}", caminho.display()),
    ))
}

/// Cria, vazio e com `create_new` (nunca colide), o arquivo oculto
/// `.brisasync-<aleatório>.tmp` na pasta do destino, que recebe o
/// download. Devolve o caminho e o nome.
fn reservar_temporario(pasta: &Path) -> AppResult<(PathBuf, String)> {
    loop {
        let mut sorteio = [0u8; 8];
        getrandom::fill(&mut sorteio)
            .map_err(|erro| erro_de_disco(pasta, std::io::Error::other(erro.to_string())))?;
        // Não depende do nome original: um nome longo + sufixo passaria de 255 bytes.
        let tmp_nome = format!(".brisasync-{:016x}.tmp", u64::from_le_bytes(sorteio));
        let tmp = pasta.join(&tmp_nome);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(_) => return Ok((tmp, tmp_nome)),
            Err(erro) if erro.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(erro) => return Err(erro_de_disco(&tmp, erro)),
        }
    }
}

/// Põe o download (`tmp`, na mesma pasta) em `dest` e apaga `tmp` em qualquer
/// caso. Sem `substituir`, nunca troca um arquivo que apareceu nesse meio
/// tempo: `hard_link` falha com `AlreadyExists` de forma atômica (Linux, NTFS);
/// onde não há hard link (FAT/exFAT, alguns FS de rede), `create_new` + cópia.
/// Com `substituir`, `rename` (no Windows, MoveFileEx com REPLACE_EXISTING).
/// Destino que não é arquivo comum (pasta, link simbólico) é sempre recusado:
/// trocar um link redirecionaria o que o usuário apontou para outro lugar.
/// Apaga o `.partial` que o rclone deixa ao ser morto no meio da cópia
/// (`<tmp>.<hash>.partial`). Só os do nosso temporário: o nome sorteado
/// (`.brisasync-<16 hex>.tmp`) é único, nunca é de um arquivo do usuário.
fn apagar_parciais_do_temporario(pasta: &Path, tmp_nome: &str) {
    let prefixo = format!("{tmp_nome}.");
    let Ok(entradas) = std::fs::read_dir(pasta) else {
        return;
    };
    for entrada in entradas.flatten() {
        let nome = entrada.file_name();
        let Some(nome) = nome.to_str() else { continue };
        // O que o rclone gera: `<tmp>.<8 caracteres>.partial` (CRC32 em hex
        // desde a 1.68; letras e dígitos aleatórios na 1.65–1.67).
        let hash = nome
            .strip_prefix(prefixo.as_str())
            .and_then(|resto| resto.strip_suffix(".partial"));
        if hash.is_some_and(|h| h.len() == 8 && h.bytes().all(|b| b.is_ascii_alphanumeric())) {
            let _ = std::fs::remove_file(entrada.path());
        }
    }
}

pub(crate) fn finalizar_download(tmp: &Path, dest: &Path, substituir: bool) -> AppResult<()> {
    let resultado = colocar_no_lugar(tmp, dest, substituir);
    // Depois de `rename` o tmp já não existe; nos outros casos sai aqui.
    let _ = std::fs::remove_file(tmp);
    resultado
}

/// `dest` ainda é o arquivo aberto em `arquivo` (mesmo dispositivo e inode)?
#[cfg(unix)]
fn ainda_e_nosso(arquivo: &std::fs::File, dest: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    match (arquivo.metadata(), std::fs::symlink_metadata(dest)) {
        (Ok(nosso), Ok(atual)) => nosso.dev() == atual.dev() && nosso.ino() == atual.ino(),
        _ => false,
    }
}

/// shortcut: fora do Unix não há como conferir a identidade sem API própria
/// (`GetFileInformationByHandle`); não apaga e o erro pede para conferir.
#[cfg(not(unix))]
fn ainda_e_nosso(_arquivo: &std::fs::File, _dest: &Path) -> bool {
    false
}

fn colocar_no_lugar(tmp: &Path, dest: &Path, substituir: bool) -> AppResult<()> {
    let apareceu = || {
        AppError::com_codigo(
            "destino_apareceu",
            crate::idioma::escolhe(
                format!(
                    "o arquivo {} apareceu durante o download; nada foi substituído",
                    dest.display()
                ),
                format!(
                    "the file {} appeared during the download; nothing was replaced",
                    dest.display()
                ),
            ),
        )
    };
    match std::fs::symlink_metadata(dest) {
        Ok(meta) if !meta.file_type().is_file() => {
            return Err(AppError::new(crate::idioma::escolhe(
                format!(
                    "{} não é um arquivo comum (pasta ou atalho); nada foi substituído",
                    dest.display()
                ),
                format!(
                    "{} is not a regular file (folder or link); nothing was replaced",
                    dest.display()
                ),
            )))
        }
        Ok(_) if !substituir => return Err(apareceu()),
        Ok(_) => {}
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => {}
        Err(erro) => return Err(erro_de_disco(dest, erro)),
    }
    if substituir {
        return std::fs::rename(tmp, dest).map_err(|erro| erro_de_disco(dest, erro));
    }
    match std::fs::hard_link(tmp, dest) {
        Ok(()) => return Ok(()),
        Err(erro) if erro.kind() == std::io::ErrorKind::AlreadyExists => return Err(apareceu()),
        Err(_) => {} // sem suporte a hard link: segue pela cópia
    }
    let mut saida = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
    {
        Ok(arquivo) => arquivo,
        Err(erro) if erro.kind() == std::io::ErrorKind::AlreadyExists => return Err(apareceu()),
        Err(erro) => return Err(erro_de_disco(dest, erro)),
    };
    let copia = std::fs::File::open(tmp)
        .and_then(|mut entrada| std::io::copy(&mut entrada, &mut saida))
        .and_then(|_| saida.sync_all());
    if let Err(erro) = copia {
        // `dest` foi criado por nós agora: pela metade não serve a ninguém.
        // shortcut: em FS sem hard link (FAT/exFAT) o nome final aparece antes
        // da cópia terminar; publicação atômica sem substituir exigiria
        // `renameat2`/`MoveFileEx` próprios (dependência nova).
        // Não apaga pelo nome: entre conferir e apagar, outro programa
        // poderia pôr um arquivo dele ali. Esvazia o nosso pelo descritor (que
        // só alcança o arquivo que criamos) e pede para a pessoa apagá-lo.
        // O descritor só alcança o nosso; mas só mandamos apagar o nome se ele
        // ainda é o nosso (fora do Unix não há como saber: pede para conferir).
        let nosso = ainda_e_nosso(&saida, dest);
        let esvaziado = saida.set_len(0).is_ok();
        drop(saida);
        if esvaziado && nosso {
            return Err(AppError::new(crate::idioma::escolhe(
                format!(
                    "o download falhou ({erro}); ficou um arquivo vazio em {}: apague-o antes de tentar de novo",
                    dest.display()
                ),
                format!(
                    "the download failed ({erro}); an empty file was left at {}: delete it before trying again",
                    dest.display()
                ),
            )));
        }
        return Err(AppError::new(crate::idioma::escolhe(
                format!(
                    "o download falhou ({erro}); não foi possível confirmar se {} é o arquivo incompleto do download ou um arquivo de outro programa: confira antes de apagar",
                    dest.display()
                ),
                format!(
                    "the download failed ({erro}); could not confirm whether {} is the incomplete download or another program's file: check it before deleting",
                    dest.display()
                ),
        )));
    }
    // Cópia completa pelo descritor: só vale se o nome ainda aponta para ele
    // (outro programa pode ter trocado o arquivo durante a cópia). O
    // temporário fica para o chamador, que o apaga como em qualquer erro.
    if !ainda_e_nosso(&saida, dest) && cfg!(unix) {
        return Err(AppError::new(crate::idioma::escolhe(
            format!(
                "o arquivo {} foi trocado por outro programa durante o download; nada foi substituído",
                dest.display()
            ),
            format!(
                "the file {} was replaced by another program during the download; nothing was replaced",
                dest.display()
            ),
        )));
    }
    Ok(())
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
        return Err(AppError::new(crate::idioma::texto(
            "ação de resolução inválida",
            "invalid resolution action",
        )));
    }
    // Conta como transferência: a resolução mexe no disco e depois espelha na
    // nuvem pelo daemon, que não pode ser reiniciado por troca de proxy nem
    // trocado por uma atualização no meio.
    let _transferencia = crate::state::Transferencia::comecar(&state).await?;

    let base = Path::new(&base_name);
    if base_name.is_empty()
        || base
            .file_name()
            .map(|name| name != std::ffi::OsStr::new(&base_name))
            .unwrap_or(true)
        || base_name.contains(['/', '\\'])
    {
        return Err(AppError::new(crate::idioma::texto(
            "nome de arquivo inválido",
            "invalid file name",
        )));
    }

    let folder = std::fs::canonicalize(&local_folder).map_err(|_| {
        AppError::new(crate::idioma::texto(
            "a pasta local do conflito não existe mais",
            "the conflict's local folder no longer exists",
        ))
    })?;

    // Raiz canônica e remoto do perfil dono da pasta: o espelho na nuvem
    // precisa saber onde, dentro do remoto, fica a pasta do conflito.
    let (profile_id, raiz, remote) = {
        let profiles = state.profiles.lock().await;
        profiles
            .iter()
            .filter(|profile| !profile.modo.e_backup())
            .find_map(|profile| {
                let raiz = std::fs::canonicalize(&profile.local_path).ok()?;
                folder
                    .starts_with(&raiz)
                    .then(|| (profile.id.clone(), raiz, profile.remote()))
            })
            .ok_or_else(|| {
                AppError::new(crate::idioma::texto(
                    "a pasta não pertence a nenhuma sincronização do BrisaSync",
                    "the folder does not belong to any BrisaSync sync",
                ))
            })?
    };

    // Reserva a pasta como se fosse iniciar uma rodada: enquanto a resolução
    // mexe no disco e na nuvem, nenhum bisync dela começa (e, se já há um, a
    // resolução espera). A reserva é liberada antes da rodada do fim.
    let reserva = state.reservar(&profile_id).await;
    let job_pendente = state.perfil_tem_job_pendente(&profile_id).await;
    conflito_pode_ser_resolvido(reserva.is_some(), job_pendente)?;
    let resultado = resolver_com_a_pasta_reservada(
        &state,
        &action,
        &base_name,
        &folder,
        (&profile_id, &raiz, &remote),
        (path1, path2),
    )
    .await;
    drop(reserva);
    state.reler_cota(&remote).await;
    resultado?;

    // Rodada normal, sem `force`: o `force` só sai do botão "Confirmar
    // exclusões".
    state.reset_attempts(&profile_id).await;
    // Em segundo plano: ela pode esperar outra pasta na fila.
    let app_da_rodada = app.clone();
    tauri::async_runtime::spawn(async move {
        let (app, state) = (&app_da_rodada, app_da_rodada.state::<AppState>());
        // Pasta ocupada não é falha: a rodada que a ocupa já cuida do resto.
        if let Err(erro) = rodar_depois_de_resolver(&state, &profile_id)
            .await
            .or_else(|erro| {
                // Nem pausa ou pasta desativada durante a espera na fila.
                if falha_manual_conta(&erro, state.paused.load(Ordering::SeqCst)) {
                    Err(erro)
                } else {
                    Ok(())
                }
            })
        {
            state
                .push_activity(
                    "info",
                    crate::idioma::texto(
                        "Sincronização após resolver o conflito não começou",
                        "Sync after resolving the conflict didn't start",
                    ),
                    &erro.message,
                    Some(&profile_id),
                )
                .await;
        }
        let _ = app.emit("sync://changed", ());
    });
    let _ = app.emit("sync://changed", json!({ "concluidas": 0, "cota": true }));
    let _ = app.emit("sync://snapshot", snapshot(&state).await);

    Ok(scan_conflicts_inner(&state).await)
}

/// Leva para o outro lado a versão escolhida num conflito. Uma pasta que espera a
/// pessoa confirmar as exclusões continua esperando.
pub(super) async fn rodar_depois_de_resolver(state: &AppState, id: &str) -> AppResult<()> {
    let barrada = {
        let pastas = state.profiles.lock().await;
        pastas.iter().any(|p| p.id == id && p.deletes_blocked)
    };
    if barrada {
        return Ok(());
    }
    start_profile(state, id, false).await.map(|_| ())
}

/// O trabalho de `resolve_conflict` no disco e na nuvem, com a pasta já
/// reservada (sem rodada dela começando no meio).
pub(super) async fn resolver_com_a_pasta_reservada(
    state: &AppState,
    action: &str,
    base_name: &str,
    folder: &Path,
    (profile_id, raiz, remote): (&str, &Path, &str),
    (path1, path2): (Option<String>, Option<String>),
) -> AppResult<()> {
    let target = folder.join(base_name);
    if target.exists() {
        return Err(AppError::new(crate::idioma::escolhe(
            format!("já existe \"{base_name}\" nesta pasta; mova ou renomeie antes de resolver"),
            format!(
                "\"{base_name}\" already exists in this folder; move or rename it before resolving"
            ),
        )));
    }

    // `nuvem` = o arquivo que veio do path1; `local` = o do path2. Os sufixos
    // aceitos são os mesmos que `collect_conflict_files` reconhece, porque o
    // conflito pode ter sido criado por esta versão (`..path1`) ou por uma
    // anterior (`.conflict1`).
    let verify = |candidate: &Option<String>, lado: LadoDoConflito| -> AppResult<PathBuf> {
        let raw = candidate.as_ref().ok_or_else(|| {
            AppError::new(crate::idioma::texto(
                "a versão escolhida não está mais disponível",
                "the chosen version is no longer available",
            ))
        })?;
        let path = std::fs::canonicalize(raw).map_err(|_| {
            AppError::new(crate::idioma::texto(
                "a versão escolhida não está mais disponível",
                "the chosen version is no longer available",
            ))
        })?;
        if path.parent() != Some(folder) {
            return Err(AppError::new(crate::idioma::texto(
                "a versão escolhida não está na pasta esperada",
                "the chosen version is not in the expected folder",
            )));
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
            return Err(AppError::new(crate::idioma::texto(
                "arquivo de conflito inesperado",
                "unexpected conflict file",
            )));
        }
        // Sufixo legado só vale com o par completo: `.conflictN` avulso não é conflito.
        if name.ends_with(".conflict1") || name.ends_with(".conflict2") {
            let outro = |c: &Option<String>| c.as_ref().is_some_and(|r| Path::new(r).exists());
            if !(outro(&path1) && outro(&path2)) {
                return Err(AppError::new(crate::idioma::texto(
                    "a versão escolhida não está mais disponível",
                    "the chosen version is no longer available",
                )));
            }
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
    {
        // O descarte cai em `lixeira/conflitos`: sob a trava da lixeira, para
        // não cruzar com um "esvaziar" no meio, e fora do executor async.
        let _guarda = state.lixeira_trava.lock().await;
        let (pasta, plano) = (folder.to_path_buf(), passos.clone());
        em_segundo_plano(move || aplicar_no_disco(&pasta, &plano, &backup_dir)).await?;
    }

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
    // de cada lado mesmo quando os dois mudaram igual, e cada resolução remove
    // até duas cópias. Elas podem passar da metade de uma pasta de poucos
    // arquivos ou, muitas resolvidas antes da rodada, do limite por quantidade
    // (`exclusoes::porcentagem`). Mesmo assim a resolução já está nos dois
    // lados, e confirmar só acerta as listagens.
    if let Some(pasta_rel) = pasta_relativa(raiz, folder) {
        let conta = remote.split(':').next().unwrap_or(remote);
        let lixeira = super::sincronia::lixeira_da_nuvem_do_dia(conta, profile_id, now_ms());
        let espelhado = espelhar_na_nuvem(state, remote, &pasta_rel, &passos, &lixeira).await;
        // Mesmo numa falha no meio pode ter entrado algo nela.
        state.lixeira_nuvem.invalidar(conta);
        if let Err(erro) = espelhado {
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
    let indisponivel = || {
        AppError::new(crate::idioma::texto(
            "a versão escolhida não está mais disponível",
            "the chosen version is no longer available",
        ))
    };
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
        _ => Err(AppError::new(crate::idioma::texto(
            "ação de resolução inválida",
            "invalid resolution action",
        ))),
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
///
/// Se um `Renomear` falha, os anteriores são desfeitos antes de devolver o
/// erro ("manter as duas" não fica pela metade, com uma cópia já renomeada e a
/// outra ainda com o sufixo de conflito). Uma falha num `Descartar` não desfaz
/// nada: a versão escolhida já está no lugar, que é o que importa.
pub(crate) fn aplicar_no_disco(pasta: &Path, passos: &[Passo], lixeira: &Path) -> AppResult<()> {
    let mut feitos: Vec<(&str, &str)> = Vec::new();
    for passo in passos {
        match passo {
            Passo::Renomear { de, para } => {
                if let Err(error) = std::fs::rename(pasta.join(de), pasta.join(para)) {
                    let mut mensagem = crate::idioma::escolhe(
                        format!("não foi possível renomear \"{de}\": {error}"),
                        format!("could not rename \"{de}\": {error}"),
                    );
                    for nota in desfazer_renomeacoes(pasta, &feitos) {
                        mensagem.push_str(". ");
                        mensagem.push_str(&nota);
                    }
                    return Err(AppError::new(mensagem));
                }
                feitos.push((de, para));
            }
            Passo::Descartar(nome) => move_to_backup(&pasta.join(nome), lixeira)?,
        }
    }
    Ok(())
}

/// Desfaz as renomeações `feitos` (`(de, para)`), da última para a primeira.
/// Devolve uma nota para cada uma que não deu para desfazer, para o erro dizer
/// em que estado a pasta ficou.
fn desfazer_renomeacoes(pasta: &Path, feitos: &[(&str, &str)]) -> Vec<String> {
    feitos
        .iter()
        .rev()
        .filter(|(de, para)| std::fs::rename(pasta.join(para), pasta.join(de)).is_err())
        .map(|(de, para)| {
            crate::idioma::escolhe(
                format!("não foi possível desfazer a renomeação de {de} → {para}"),
                format!("could not undo renaming {de} → {para}"),
            )
        })
        .collect()
}

/// Repete o plano na nuvem (`fs` é o remoto do perfil, `pasta_rel` a pasta do
/// conflito dentro dele, `lixeira` a do dia, na mesma conta).
///
/// Nada é apagado nem substituído lá: alguém pode ter salvado uma versão que este
/// computador ainda não viu. O que sai vai para a lixeira, e vai **antes** das
/// renomeações: com a escolhida já no lugar e a outra ainda com o nome de conflito,
/// uma queda deixaria a rodada seguinte criar outro conflito por cima dela. Para no
/// primeiro erro, com tudo ainda na nuvem, e a rodada seguinte leva a escolha.
pub(crate) async fn espelhar_na_nuvem(
    state: &AppState,
    fs: &str,
    pasta_rel: &str,
    passos: &[Passo],
    lixeira: &str,
) -> AppResult<()> {
    let caminho = |nome: &str| {
        if pasta_rel.is_empty() {
            nome.to_string()
        } else {
            format!("{pasta_rel}/{nome}")
        }
    };
    state.rclone.ensure().await?;
    let descartes = passos.iter().filter_map(|passo| match passo {
        Passo::Descartar(nome) => Some(nome),
        Passo::Renomear { .. } => None,
    });
    for nome in descartes.clone() {
        guardar_na_lixeira_da_nuvem(state, fs, &caminho(nome), lixeira).await?;
    }
    for passo in passos {
        let Passo::Renomear { de, para } = passo else {
            continue;
        };
        let (origem, destino) = (caminho(de), caminho(para));
        // Um arquivo com o nome escolhido na nuvem foi criado depois do conflito, e o
        // disco daqui não sabe dele: fica, e a rodada normal trata como conflito.
        let livre = tipo_na_nuvem(state, fs, &destino).await?.is_none();
        if livre && mover_sem_substituir(state, (fs, &origem), (fs, &destino)).await? {
            continue;
        }
        // Esse conflito novo vai usar o nome da cópia da escolhida, que não pode estar
        // lá. Em "manter as duas" os nomes são outros.
        if descartes.clone().next().is_some() {
            guardar_na_lixeira_da_nuvem(state, fs, &origem, lixeira).await?;
        }
        return Err(AppError::new(crate::idioma::escolhe(
            format!("já existe \"{para}\" na nuvem; a resolução não foi repetida lá"),
            format!(
                "\"{para}\" already exists in the cloud; the resolution was not repeated there"
            ),
        )));
    }
    Ok(())
}

/// Move `caminho` para uma pasta nova dentro da `lixeira` do dia, com o nome que as
/// versões anteriores e a limpeza já leem: nada guardado antes, nem com outra caixa, é
/// trocado. Sem conseguir mover, o arquivo fica onde está. Se ele já não existe, nada.
async fn guardar_na_lixeira_da_nuvem(
    state: &AppState,
    fs: &str,
    caminho: &str,
    lixeira: &str,
) -> AppResult<()> {
    let guardado = format!("{}{}/{caminho}", super::backup::RODADA, super::new_id());
    if mover_sem_substituir(state, (fs, caminho), (lixeira, &guardado)).await? {
        return Ok(());
    }
    Err(erro_sem_nome_livre())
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

/// Há algo no caminho, mesmo um link que não leva a lugar nenhum?
fn ocupado(caminho: &Path) -> bool {
    std::fs::symlink_metadata(caminho).is_ok()
}

/// Devolve um caminho livre em `folder`. Esgotadas as 99 tentativas, recusa:
/// devolver o último candidato (ocupado) faria o chamador sobrescrever um
/// arquivo existente.
pub(super) fn unique_path(folder: &Path, name: &str) -> AppResult<PathBuf> {
    let candidate = folder.join(name);
    if !ocupado(&candidate) {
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
        if !ocupado(&candidate) {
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
    indice_lixeira_em(&state.dir)
}

fn indice_lixeira_em(dir_do_app: &Path) -> PathBuf {
    dir_do_app.join("lixeira-indice.json")
}

/// Uma entrada do índice da lixeira: quando o arquivo entrou nela e, desde a
/// 1.2.0-rc.5, o tamanho e a data de modificação dele naquele momento. Até a 1.2.1
/// a lixeira local guardava um arquivo por caminho (o rclone sobrescrevia a cópia
/// anterior), então só a data por caminho fazia um arquivo apagado de novo herdar a data
/// da primeira exclusão: a cópia nova aparecia com a data errada e podia ser
/// purgada dias depois, e não em 30. Com a marca, um arquivo diferente no mesmo
/// caminho é uma exclusão nova. Índices antigos (só a data) continuam valendo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum EntradaDaLixeira {
    Marcada {
        em: u64,
        tamanho: u64,
        modificado: u64,
    },
    Antiga(u64),
}

#[cfg(test)]
impl EntradaDaLixeira {
    fn em(&self) -> u64 {
        match *self {
            EntradaDaLixeira::Marcada { em, .. } | EntradaDaLixeira::Antiga(em) => em,
        }
    }
}

/// Tamanho e data de modificação (ms) do arquivo na lixeira. O rclone preserva a
/// data de modificação ao mover para a lixeira, então ela identifica a versão.
fn marca_do_arquivo(meta: &std::fs::Metadata) -> (u64, u64) {
    let modificado = meta
        .modified()
        .ok()
        .and_then(|data| data.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |duracao| duracao.as_millis() as u64);
    (meta.len(), modificado)
}

/// Data de exclusão do arquivo em `rel` com a `marca` atual, atualizando o
/// índice. Arquivo novo, ou outra versão no mesmo caminho: agora. Entrada
/// antiga sem marca: mantém a data e passa a guardar a marca.
fn data_de_exclusao(
    indice: &mut HashMap<String, EntradaDaLixeira>,
    rel: &str,
    (tamanho, modificado): (u64, u64),
    agora: u64,
) -> u64 {
    let em = match indice.get(rel) {
        Some(EntradaDaLixeira::Marcada {
            em,
            tamanho: t,
            modificado: m,
        }) if *t == tamanho && *m == modificado => *em,
        Some(EntradaDaLixeira::Antiga(em)) => *em,
        _ => agora,
    };
    indice.insert(
        rel.to_string(),
        EntradaDaLixeira::Marcada {
            em,
            tamanho,
            modificado,
        },
    );
    em
}

fn carregar_indice_lixeira(path: &Path) -> HashMap<String, EntradaDaLixeira> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// A pasta não muda há um minuto? Uma rodada cria a dela e só depois põe o
/// arquivo: tirá-la nesse instante faria a versão não ter para onde ir.
fn parada_ha_tempo(pasta: &std::fs::DirEntry) -> bool {
    pasta
        .metadata()
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|data| data.elapsed().ok())
        .is_some_and(|tempo| tempo >= Duration::from_secs(60))
}

/// O item `id` é o pedaço de uma versão que o motor morreu copiando para a lixeira
/// noutro disco (`nome.1a2b3c4d.partial`)? A versão inteira continua no lugar dela.
/// Ele nasce durante a rodada; um arquivo da pessoa com um nome assim chega com a data
/// que tinha antes dela, e aparece. Não aparecer não muda quando ele sai da lixeira.
fn e_sobra_do_motor(id: &str, modificado: u64) -> bool {
    super::linhas::e_sobra_de_copia(id)
        && super::versoes::rodada(id).is_some_and(|(ms, _)| modificado >= ms)
}

fn collect_trash_items(
    root: &Path,
    dir: &Path,
    cutoff_ms: u64,
    agora: u64,
    pendentes: &[PathBuf],
    indice: &mut HashMap<String, EntradaDaLixeira>,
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
        if dir == root && entry.file_name() == DE_SAIDA {
            continue;
        }
        if tipo.is_dir() {
            // O que ainda vai voltar ao destino de um backup, ou está sendo
            // copiado para fora daqui, não vence.
            let pendente = pendentes.contains(&path);
            let cutoff_ms = if pendente { 0 } else { cutoff_ms };
            let parada = parada_ha_tempo(&entry);
            collect_trash_items(root, &path, cutoff_ms, agora, pendentes, indice, items);
            if parada
                && std::fs::read_dir(&path)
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
        // Fora do Windows `\` é parte do nome: trocada, o item não seria achado para
        // restaurar nem guardaria a data.
        let rel_str = match rel.to_string_lossy() {
            nome if cfg!(windows) => nome.replace('\\', "/"),
            nome => nome.into_owned(),
        };
        // Data de exclusão: quando esta versão do arquivo entrou na lixeira,
        // registrada no índice na primeira vez que a vemos. Não é o mtime do
        // conteúdo — que o rclone preserva ao mover, e faria um arquivo antigo
        // recém-excluído ser purgado na hora.
        let deleted_at = data_de_exclusao(indice, &rel_str, marca_do_arquivo(&meta), agora);
        if deleted_at < cutoff_ms {
            let _ = std::fs::remove_file(&path);
            indice.remove(&rel_str);
            continue;
        }
        if e_sobra_do_motor(&rel_str, marca_do_arquivo(&meta).1) {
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
            relative_path: super::backup::sem_a_rodada(&rel_str),
            size: meta.len(),
            deleted_at,
            profile_id,
        });
    }
}

/// Roda um trabalho de disco síncrono fora do executor async (`spawn_blocking`).
pub(super) async fn em_segundo_plano<T: Send + 'static>(
    trabalho: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(trabalho)
        .await
        .map_err(|erro| AppError::new(erro.to_string()))?
}

/// Lê, muda e grava o índice da lixeira. Pede a guarda de
/// `state.lixeira_trava` (já obtida pelo chamador, que pode precisar dela
/// também para mexer nos arquivos): duas leituras-e-escritas cruzadas perdiam
/// entradas.
async fn atualizar_indice<R: Send + 'static>(
    state: &AppState,
    _guarda: &tokio::sync::MutexGuard<'_, ()>,
    muda: impl FnOnce(&mut HashMap<String, EntradaDaLixeira>) -> R + Send + 'static,
) -> AppResult<R> {
    let caminho = indice_lixeira(state);
    em_segundo_plano(move || {
        let mut indice = carregar_indice_lixeira(&caminho);
        let resultado = muda(&mut indice);
        crate::state::write_json(&caminho, &indice)?;
        Ok(resultado)
    })
    .await
}

/// Quanto o relógio pode ter mudado para `acertar_relogio_atrasado` corrigir.
const ACERTO_DO_RELOGIO_MS: u64 = 24 * 60 * 60 * 1000;

/// Um item visto agora, com versões do mesmo arquivo datadas de depois: o relógio
/// está atrasado, ou estava adiantado. Ele chegou por último, e fica com a data
/// seguinte à da mais nova delas, para não parecer a mais velha quando o relógio
/// for corrigido. Uma diferença de mais de um dia estragaria a data: fica como está.
fn acertar_relogio_atrasado(
    items: &mut [TrashItem],
    indice: &mut HashMap<String, EntradaDaLixeira>,
    agora: u64,
) {
    let faixa = agora + 1..=agora + ACERTO_DO_RELOGIO_MS;
    let mut mais_nova: HashMap<String, u64> = HashMap::new();
    for item in items.iter().filter(|item| faixa.contains(&item.deleted_at)) {
        let data = mais_nova.entry(item.relative_path.clone()).or_default();
        *data = item.deleted_at.max(*data);
    }
    for item in items.iter_mut().filter(|item| item.deleted_at == agora) {
        let Some(data) = mais_nova.get(&item.relative_path) else {
            continue;
        };
        item.deleted_at = data + 1;
        if let Some(EntradaDaLixeira::Marcada { em, .. }) = indice.get_mut(&item.id) {
            *em = item.deleted_at;
        }
    }
}

/// Varre a lixeira local de `dir_do_app`: apaga o que passou de `TRASH_TTL_MS`,
/// registra no índice a data de exclusão do que é novo, tira do índice o que
/// não está mais no disco e devolve os itens que ficaram, do mais recente ao
/// mais antigo. Síncrona; quem chama segura `lixeira_trava`.
#[cfg(test)]
pub(super) fn varrer_lixeira(dir_do_app: &Path, agora: u64) -> Vec<TrashItem> {
    varrer_lixeira_menos(dir_do_app, agora, &[])
}

/// `varrer_lixeira` sem apagar nada das pastas `em_restauracao`.
fn varrer_lixeira_menos(
    dir_do_app: &Path,
    agora: u64,
    em_restauracao: &[String],
) -> Vec<TrashItem> {
    let root = dir_do_app.join("lixeira");
    if !root.exists() {
        return Vec::new();
    }
    let cutoff = agora.saturating_sub(TRASH_TTL_MS);
    let index_path = indice_lixeira_em(dir_do_app);
    let mut indice = carregar_indice_lixeira(&index_path);
    let mut items = Vec::new();
    let mut pendentes = super::devolucao::lixeiras_locais_pendentes(dir_do_app, agora);
    pendentes.extend(em_restauracao.iter().map(|pasta| root.join(pasta)));
    collect_trash_items(
        &root,
        &root,
        cutoff,
        agora,
        &pendentes,
        &mut indice,
        &mut items,
    );
    acertar_relogio_atrasado(&mut items, &mut indice, agora);
    // Tira do índice o que não está mais no disco (purgado, restaurado ou
    // apagado por fora), para o arquivo não crescer sem limite.
    indice.retain(|rel, _| std::fs::symlink_metadata(root.join(rel)).is_ok_and(|m| m.is_file()));
    let _ = crate::state::write_json(&index_path, &indice);
    items.sort_by_key(|a| std::cmp::Reverse(a.deleted_at));
    items
}

/// Purga da lixeira local os itens excluídos há mais de `TRASH_TTL_MS` e limpa
/// o índice — a parte de purga do `list_trash`, para rodar sem a tela aberta.
///
/// Síncrona (E/S de disco): chame dentro de `spawn_blocking`. **O chamador
/// precisa segurar `state.lixeira_trava`** durante a chamada (ver
/// `versoes::limpar_lixeira_local`); a função não trava sozinha. `em_restauracao`:
/// ver `AppState::lixeiras_em_restauracao`.
pub(super) fn purgar_lixeira_vencida(
    dir_do_app: &Path,
    agora: u64,
    em_restauracao: &[String],
) -> Vec<TrashItem> {
    if let Err(erro) = apagar_o_que_saiu(&dir_do_app.join("lixeira")) {
        eprintln!("lixeira local: sobrou o que já tinha sido esvaziado: {erro}");
    }
    varrer_lixeira_menos(dir_do_app, agora, em_restauracao)
}

#[tauri::command]
pub async fn list_trash(state: State<'_, AppState>) -> AppResult<Vec<TrashItem>> {
    let guarda = state.lixeira_trava.lock().await;
    super::versoes::varrer(&state, &guarda, now_ms()).await
}

/// Move o item `id` da lixeira `lixeira` para `destino`, sem sobrescrever nada.
fn restaurar_da_lixeira(lixeira: &Path, id: &str, destino: &Path) -> AppResult<PathBuf> {
    let root = lixeira
        .canonicalize()
        .map_err(|_| AppError::new(crate::idioma::texto("lixeira vazia", "trash is empty")))?;
    let candidate = root.join(id).canonicalize().map_err(|_| {
        AppError::new(crate::idioma::texto(
            "item não encontrado na lixeira",
            "item not found in the trash",
        ))
    })?;
    if !candidate.starts_with(&root) || !candidate.is_file() {
        return Err(AppError::new(crate::idioma::texto(
            "caminho inválido na lixeira",
            "invalid path in the trash",
        )));
    }
    if !destino.is_dir() {
        return Err(AppError::new(crate::idioma::texto(
            "pasta de destino inválida",
            "invalid destination folder",
        )));
    }
    let file_name = candidate
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| {
            AppError::new(crate::idioma::texto(
                "nome de arquivo inválido",
                "invalid file name",
            ))
        })?;
    // Nunca sobrescreve: se outro programa criar o nome entre a escolha e a
    // colocação, tenta o próximo. O item só sai da lixeira depois do `Ok`;
    // qualquer outro erro (cópia entre discos que falhou) o deixa onde está.
    for _ in 0..5 {
        let target = unique_path(destino, &file_name)?;
        match colocar_no_lugar(&candidate, &target, false) {
            Ok(()) => {
                let _ = std::fs::remove_file(&candidate);
                return Ok(target);
            }
            Err(erro) if erro.code.as_deref() == Some("destino_apareceu") => {}
            Err(erro) => return Err(erro),
        }
    }
    Err(erro_sem_nome_livre())
}

/// A data de exclusão do item `id` da lixeira local, que está em `caminho`. Só lê o
/// índice: quem lista é que o grava.
pub(super) fn data_do_item(dir_do_app: &Path, id: &str, caminho: &Path) -> AppResult<u64> {
    let mut indice = carregar_indice_lixeira(&indice_lixeira_em(dir_do_app));
    let marca = marca_do_arquivo(&std::fs::metadata(caminho)?);
    Ok(data_de_exclusao(&mut indice, id, marca, now_ms()))
}

/// Copia `origem` para um arquivo novo em `pasta`, com esse nome ou, se ele já
/// existe, com um número. Copia de verdade, com a data: um hard link deixaria mexer
/// na versão guardada pelo arquivo restaurado.
pub(super) fn copiar_ao_lado(origem: &Path, pasta: &Path, nome: &str) -> AppResult<PathBuf> {
    let (tmp, _) = reservar_temporario(pasta)?;
    let copiar = || -> std::io::Result<()> {
        let mut entrada = std::fs::File::open(origem)?;
        let mut saida = std::fs::OpenOptions::new().write(true).open(&tmp)?;
        std::io::copy(&mut entrada, &mut saida)?;
        let meta = entrada.metadata()?;
        // Nem todo disco guarda a data ou a permissão.
        let _ = meta.modified().and_then(|data| saida.set_modified(data));
        #[cfg(unix)]
        let _ = saida.set_permissions(meta.permissions());
        saida.sync_all()
    };
    let resultado = copiar()
        .map_err(|erro| erro_de_disco(pasta, erro))
        .and_then(|()| {
            for _ in 0..5 {
                let destino = unique_path(pasta, nome)?;
                match colocar_no_lugar(&tmp, &destino, false) {
                    Ok(()) => return Ok(destino),
                    Err(erro) if erro.code.as_deref() == Some("destino_apareceu") => {}
                    Err(erro) => return Err(erro),
                }
            }
            Err(erro_sem_nome_livre())
        });
    let _ = std::fs::remove_file(&tmp);
    resultado
}

pub(super) fn erro_sem_nome_livre() -> AppError {
    AppError::new(crate::idioma::texto(
        "não foi possível achar um nome livre para restaurar",
        "could not find a free name to restore to",
    ))
}

#[tauri::command]
pub async fn restore_trash_item(
    state: State<'_, AppState>,
    id: String,
    destination_dir: String,
) -> AppResult<String> {
    restaurar_item(&state, id, destination_dir).await
}

/// `restore_trash_item` sem o Tauri.
pub(super) async fn restaurar_item(
    state: &AppState,
    id: String,
    destination_dir: String,
) -> AppResult<String> {
    let guarda = state.lixeira_trava.lock().await;
    let lixeira = state.dir.join("lixeira");
    let item = id.clone();
    // Restaurar para dentro de uma pasta sincronizada com o bisync rodando:
    // a rodada podia ver o arquivo pela metade.
    let cobertos =
        perfis_que_cobrem_local(&state.profiles.lock().await, Path::new(&destination_dir));
    let em_copia = state
        .proteger_na_lixeira(&id)
        .ok_or_else(erro_ja_restaurando)?;
    reservar_pastas(state, &cobertos).await?;
    // A cópia de um arquivo enorme para outro disco demora: a lixeira fica livre, e
    // só a pasta deste item não é esvaziada.
    drop(guarda);
    let resultado = em_segundo_plano(move || {
        restaurar_da_lixeira(&lixeira, &item, Path::new(&destination_dir))
    })
    .await;
    drop(em_copia);
    // Com a pasta ainda reservada: a próxima rodada não pode partir de uma lista
    // que tem o arquivo, ou o apagaria de novo.
    if let Ok(alvo) = &resultado {
        super::listas::esquecer_caminho(state, &cobertos, alvo).await;
    }
    liberar_pastas(state, &cobertos).await;
    let target = resultado?;
    // O arquivo já voltou; um índice que não deu para gravar só deixa uma
    // entrada velha, que a próxima listagem limpa.
    let guarda = state.lixeira_trava.lock().await;
    let _ = atualizar_indice(state, &guarda, move |indice| {
        indice.remove(&id);
    })
    .await;
    Ok(target.to_string_lossy().to_string())
}

fn erro_ja_restaurando() -> AppError {
    AppError::new(crate::idioma::texto(
        "este arquivo já está sendo restaurado",
        "this file is already being restored",
    ))
}

/// Pasta, dentro da lixeira local, do que já saiu dela e falta apagar. Fica no
/// mesmo disco, para o renomear valer, e não aparece na lista. O que sobrar de
/// uma queda sai na limpeza seguinte.
const DE_SAIDA: &str = ".brisasync-esvaziando";

/// Renomeia para `DE_SAIDA` o conteúdo da lixeira local `root`, menos a subpasta
/// de cada pasta em `ocupadas` (a rodada dela pode estar guardando arquivos lá
/// agora). O que não dá para renomear (sem espaço nem para a pasta nova) é
/// apagado ali mesmo. Devolve `true` se pulou alguma coisa. Um erro num item não para o
/// resto; o primeiro é devolvido no fim. De um link, sai só o link.
fn separar_lixeira_em(root: &Path, ocupadas: &[String]) -> AppResult<bool> {
    let entradas = match std::fs::read_dir(root) {
        Ok(entradas) => entradas,
        // Sem lixeira ainda: nada a esvaziar.
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(erro) => return Err(erro_esvaziar_lixeira(&erro)),
    };
    let destino = root.join(DE_SAIDA).join(super::new_id());
    let separa = std::fs::create_dir_all(&destino).is_ok();
    let mut pulou = false;
    let mut primeiro_erro = None;
    for entrada in entradas {
        let separada = entrada.and_then(|entrada| {
            let nome = entrada.file_name();
            if nome == DE_SAIDA {
                return Ok(());
            }
            let pasta = entrada.file_type()?.is_dir() && !e_link(&entrada);
            if pasta && ocupadas.iter().any(|id| nome == id.as_str()) {
                pulou = true;
                return Ok(());
            }
            if separa && std::fs::rename(entrada.path(), destino.join(nome)).is_ok() {
                Ok(())
            } else if pasta {
                std::fs::remove_dir_all(entrada.path())
            } else {
                remover_link(&entrada.path())
            }
        });
        if let Err(erro) = separada {
            primeiro_erro.get_or_insert(erro);
        }
    }
    match primeiro_erro {
        Some(erro) => Err(erro_esvaziar_lixeira(&erro)),
        None => Ok(pulou),
    }
}

/// Apaga um arquivo ou um link, sem tocar no que o link aponta. No Windows, o link
/// para pasta sai como pasta.
fn remover_link(caminho: &Path) -> std::io::Result<()> {
    std::fs::remove_file(caminho).or_else(|erro| match cfg!(windows) {
        true => std::fs::remove_dir(caminho).map_err(|_| erro),
        false => Err(erro),
    })
}

/// Apaga o que `separar_lixeira_em` tirou, desta vez ou de uma interrompida.
fn apagar_o_que_saiu(root: &Path) -> std::io::Result<()> {
    let de_saida = root.join(DE_SAIDA);
    let pasta = std::fs::symlink_metadata(&de_saida).is_ok_and(|m| m.is_dir());
    let resultado = if pasta {
        std::fs::remove_dir_all(de_saida)
    } else {
        std::fs::remove_file(de_saida)
    };
    match resultado {
        Err(erro) if erro.kind() != std::io::ErrorKind::NotFound => Err(erro),
        _ => Ok(()),
    }
}

fn erro_esvaziar_lixeira(erro: &std::io::Error) -> AppError {
    AppError::new(crate::idioma::escolhe(
        format!("não foi possível esvaziar a lixeira: {erro}"),
        format!("couldn't empty the trash: {erro}"),
    ))
}

/// Tira da lixeira local `root` os itens `ids`, como `separar_lixeira_em`: o que
/// não dá para renomear é apagado ali mesmo. Tira também as pastas que esvaziou.
/// Devolve os que saíram.
pub(super) fn separar_itens(root: &Path, ids: Vec<String>) -> Vec<String> {
    let destino = root.join(DE_SAIDA).join(super::new_id());
    let separa = std::fs::create_dir_all(&destino).is_ok();
    let mut sairam = Vec::new();
    for (n, id) in ids.into_iter().enumerate() {
        let item = root.join(&id);
        let separado = separa && std::fs::rename(&item, destino.join(n.to_string())).is_ok();
        if !separado && std::fs::remove_file(&item).is_err() {
            continue;
        }
        for pasta in item.ancestors().skip(1) {
            // Até a subpasta da pasta sincronizada; `remove_dir` só tira a vazia.
            if pasta.parent() == Some(root) || std::fs::remove_dir(pasta).is_err() {
                break;
            }
        }
        sairam.push(id);
    }
    sairam
}

/// Apaga o que `separar_itens` tirou, e tira do índice os `ids`.
pub(super) fn esquecer_itens(dir_do_app: &Path, ids: &HashSet<String>) {
    if let Err(erro) = apagar_o_que_saiu(&dir_do_app.join("lixeira")) {
        eprintln!("lixeira local: sobrou o que já tinha saído dela: {erro}");
    }
    let caminho = indice_lixeira_em(dir_do_app);
    let mut indice = carregar_indice_lixeira(&caminho);
    indice.retain(|rel, _| !ids.contains(rel));
    let _ = crate::state::write_json(&caminho, &indice);
}

#[tauri::command]
pub async fn empty_trash(state: State<'_, AppState>) -> AppResult<()> {
    esvaziar_lixeira_local(&state).await
}

/// Tira da lixeira local tudo o que não está em uso, só renomeando. Sob a
/// admissão: uma rodada que comece depois já grava numa pasta nova. Peça a
/// guarda de `lixeira_trava`. Devolve se pulou alguma pasta.
pub(super) async fn separar_lixeira_local(
    state: &AppState,
    _guarda: &tokio::sync::MutexGuard<'_, ()>,
) -> AppResult<bool> {
    let _admissao = state.admissao.lock().await;
    // Quem só espera a vez na fila ainda não usa a lixeira.
    let mut ocupadas = state.pastas_rodando().await;
    // Nem o que ainda vai voltar ao destino de um backup.
    ocupadas.extend(super::devolucao::pastas_com_devolucao(&state.dir));
    // Nem o que está sendo copiado para fora dela.
    ocupadas.extend(state.lixeiras_em_restauracao());
    let root = state.dir.join("lixeira");
    em_segundo_plano(move || separar_lixeira_em(&root, &ocupadas)).await
}

pub(super) async fn esvaziar_lixeira_local(state: &AppState) -> AppResult<()> {
    let Ok(_unico) = state.esvaziando.try_lock() else {
        return Err(AppError::com_codigo(
            "lixeira_esvaziando",
            crate::idioma::texto(
                "a lixeira já está sendo esvaziada. Espere terminar",
                "the trash is already being emptied. Wait for it to finish",
            ),
        ));
    };
    let guarda = state.lixeira_trava.lock().await;
    let separada = separar_lixeira_local(state, &guarda).await;
    let dir = state.dir.clone();
    let apagada = em_segundo_plano(move || {
        let root = dir.join("lixeira");
        let resultado = apagar_o_que_saiu(&root);
        // O índice acompanha o que ficou (nada, ou a lixeira das pastas
        // puladas), mesmo que algum item não tenha saído.
        let index_path = indice_lixeira_em(&dir);
        let mut indice = carregar_indice_lixeira(&index_path);
        indice
            .retain(|rel, _| std::fs::symlink_metadata(root.join(rel)).is_ok_and(|m| m.is_file()));
        if indice.is_empty() {
            let _ = std::fs::remove_file(&index_path);
        } else {
            let _ = crate::state::write_json(&index_path, &indice);
        }
        resultado.map_err(|erro| erro_esvaziar_lixeira(&erro))
    })
    .await;
    let pulou = separada?;
    apagada?;
    if pulou {
        return Err(AppError::com_codigo(
            "pasta_sincronizando",
            crate::idioma::texto(
                "o resto foi apagado, mas a lixeira de pastas que estão sincronizando agora ficou; tente de novo quando terminarem",
                "the rest was deleted, but the trash of folders syncing right now was kept; try again when they finish",
            ),
        ));
    }
    Ok(())
}

/// Pasta da lixeira da nuvem na raiz de cada conta (ver `sincronia::lixeira_da_nuvem`).
pub(super) const LIXEIRA_DA_NUVEM: &str = ".brisasync-lixeira";

/// O erro do rclone *parece* de caminho inexistente. É só uma pista (o texto
/// pode vir de uma subpasta que sumiu no meio): antes de tratar como "não
/// existe", confirme com `caminho_inexistente`.
fn parece_inexistente(erro: &AppError) -> bool {
    erro.to_string().contains("directory not found")
}

/// Confirma com `operations/stat` que `remote` não existe na conta. Uma falha
/// da consulta não confirma nada: devolve `false`.
async fn caminho_inexistente(state: &AppState, fs: &str, remote: &str) -> bool {
    matches!(tipo_na_nuvem(state, fs, remote).await, Ok(None))
}

fn medida_cancelada() -> AppError {
    AppError::com_codigo(
        "tamanho_cancelado",
        crate::idioma::texto("tamanho cancelado", "size canceled"),
    )
}

/// Dispara `metodo` como job assíncrono no daemon da `geracao` e devolve o id.
pub(super) async fn iniciar_job(
    state: &AppState,
    geracao: u64,
    metodo: &str,
    mut params: Value,
) -> AppResult<u64> {
    params["_async"] = json!(true);
    let resposta = state
        .rclone
        .call_na_geracao(geracao, metodo, params, Duration::from_secs(30))
        .await?;
    resposta
        .get("jobid")
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            AppError::new(crate::idioma::texto(
                "a operação não começou; tente de novo",
                "the operation did not start; try again",
            ))
        })
}

pub(super) async fn parar_job(state: &AppState, jobid: u64, geracao: u64) {
    let _ = state
        .rclone
        .call_na_geracao(
            geracao,
            "job/stop",
            json!({ "jobid": jobid }),
            Duration::from_secs(10),
        )
        .await;
}

/// Espera um job assíncrono do rclone terminar (a cada 500 ms, até `limite`)
/// e devolve a saída dele. Fala só com o daemon da `geracao`: os ids de job
/// recomeçam a cada daemon, e consultar ou parar o job N de um daemon novo
/// atingiria outra tarefa (até uma rodada do bisync). Falha do job vira erro
/// com o texto do rclone. Prazo estourado ou `job/status` que falhou: tenta
/// parar o job (na mesma geração) e devolve erro. `cancelado()` verdadeiro:
/// `tamanho_cancelado` (quem cancelou já parou o job).
async fn esperar_job(
    state: &AppState,
    jobid: u64,
    geracao: u64,
    limite: Duration,
    cancelado: &(dyn Fn() -> bool + Send + Sync),
) -> AppResult<Value> {
    let fim = tokio::time::Instant::now() + limite;
    loop {
        if cancelado() {
            return Err(medida_cancelada());
        }
        let status = match state
            .rclone
            .call_na_geracao(
                geracao,
                "job/status",
                json!({ "jobid": jobid }),
                Duration::from_secs(10),
            )
            .await
        {
            Ok(status) => status,
            Err(erro) => {
                parar_job(state, jobid, geracao).await;
                return Err(erro);
            }
        };
        if status.get("finished").and_then(Value::as_bool) == Some(true) {
            if cancelado() {
                return Err(medida_cancelada());
            }
            if status.get("success").and_then(Value::as_bool) != Some(true) {
                let erro = status.get("error").and_then(Value::as_str).unwrap_or("");
                return Err(AppError::new(erro.to_string()));
            }
            return Ok(status.get("output").cloned().unwrap_or(Value::Null));
        }
        if tokio::time::Instant::now() >= fim {
            parar_job(state, jobid, geracao).await;
            return Err(AppError::new(crate::idioma::texto(
                "a operação na nuvem demorou demais",
                "the cloud operation took too long",
            )));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Quanto a lixeira da nuvem (`.brisasync-lixeira`) ocupa numa conta. Pasta que
/// ainda não existe conta como vazia.
///
/// Precisa do daemon (`ensure`), como a cota (`account_usage`), que já o liga
/// ao abrir o app com alguma conta: medir não dá motivo novo para ele subir.
#[tauri::command]
pub async fn cloud_trash_usage(
    state: State<'_, AppState>,
    account: String,
) -> AppResult<FolderSize> {
    require_account(&state, &account).await?;
    let provider = super::provedor_da_conta(&state, &account)
        .await
        .ok_or_else(provedor_desconhecido)?;
    tamanho_da_lixeira_da_nuvem(&state, &account, &provider).await
}

/// Ao sair da tela: para as medidas da lixeira da nuvem em curso.
#[tauri::command]
pub async fn cancel_cloud_trash_usage(state: State<'_, AppState>) -> AppResult<()> {
    for (jobid, geracao) in state.lixeira_nuvem.cancelar_medidas() {
        parar_job(&state, jobid, geracao).await;
    }
    Ok(())
}

/// Contas com a lixeira da nuvem sendo esvaziada agora: a tela reaberta no
/// meio mostra "Esvaziando…" em vez do botão.
#[tauri::command]
pub async fn cloud_trash_emptying(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    Ok(state.lixeira_nuvem.esvaziando())
}

/// Mede a lixeira da nuvem da conta. A medida fica guardada por alguns minutos
/// (`VALIDADE_DA_MEDIDA_DA_LIXEIRA_MS`) e há no máximo uma em curso por conta:
/// quem chega durante uma medida espera por ela e leva o resultado.
pub(crate) async fn tamanho_da_lixeira_da_nuvem(
    state: &AppState,
    account: &str,
    provider: &str,
) -> AppResult<FolderSize> {
    let fs = fs_da_lixeira(account, provider);
    let lixeira = &state.lixeira_nuvem;
    if let Some(guardada) = lixeira.medida_guardada(account, now_ms()) {
        return Ok(guardada);
    }
    let trava = lixeira.trava_da_medida(account);
    let _guarda = trava.lock().await;
    if let Some(guardada) = lixeira.medida_guardada(account, now_ms()) {
        return Ok(guardada);
    }
    state.rclone.ensure().await?;
    let versao = lixeira.versao(account);
    let geracao = state.rclone.geracao();
    // O `operations/size` só lê `fs` (ignora `remote`): o caminho vai nele.
    let jobid = iniciar_job(
        state,
        geracao,
        "operations/size",
        json!({ "fs": format!("{fs}{LIXEIRA_DA_NUVEM}") }),
    )
    .await?;
    let job = (jobid, geracao);
    lixeira.registrar_medida(account, job);
    let resultado = esperar_job(state, jobid, geracao, Duration::from_secs(300), &|| {
        !lixeira.medida_em_curso(account, job)
    })
    .await;
    lixeira.encerrar_medida(account, job);
    let tamanho = match resultado {
        Ok(saida) => {
            let campo = |nome| saida.get(nome).and_then(Value::as_u64).unwrap_or(0);
            FolderSize {
                count: campo("count"),
                bytes: campo("bytes"),
                sizeless: campo("sizeless"),
            }
        }
        Err(erro) if erro.code.as_deref() == Some("tamanho_cancelado") => return Err(erro),
        // Só é "vazia" se a pasta realmente não existe; outro erro aparece.
        Err(erro)
            if parece_inexistente(&erro)
                && caminho_inexistente(state, &fs, LIXEIRA_DA_NUVEM).await =>
        {
            FolderSize {
                count: 0,
                bytes: 0,
                sizeless: 0,
            }
        }
        Err(erro) => {
            return Err(AppError::new(crate::monitor::texto::friendly_error(
                &erro.to_string(),
            )))
        }
    };
    lixeira.guardar_medida(account, versao, now_ms(), &tamanho);
    Ok(tamanho)
}

/// Resultado do esvaziar da lixeira da nuvem. Uma falha parcial também volta
/// aqui (em `erro`), sem perder o que deu certo nem os avisos.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EsvaziamentoDaNuvem {
    /// Algo foi apagado (ou mandado para a lixeira do provedor): a cota muda.
    pub liberou: bool,
    /// Ficou a lixeira de pastas sincronizando agora ou dos envios em curso.
    pub adiado: bool,
    /// Parte foi para a lixeira do provedor: a conta não tem permissão para
    /// apagar de vez (drive compartilhado, por exemplo). O espaço só volta
    /// quando ela for esvaziada lá.
    pub na_lixeira_do_provedor: bool,
    /// Parte não pôde ser apagada: a primeira falha, com texto amigável.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub erro: Option<String>,
}

/// Como uma exclusão na lixeira da nuvem terminou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Apagado {
    /// Pelo `fs` de apagar de vez (ou como o provedor apaga, sem a opção).
    Feito,
    /// Pela lixeira do provedor: apagar de vez foi negado por permissão.
    NaLixeiraDoProvedor,
    /// Já não existia (conferido com `operations/stat`).
    NaoExistia,
}

/// O que apagar num caminho da lixeira da nuvem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exclusao {
    /// A pasta inteira (`operations/purge`).
    Pasta,
    /// Um arquivo (`operations/deletefile`).
    Arquivo,
    /// Só os arquivos, em qualquer nível, mantendo a pasta e as subpastas
    /// (`operations/delete`). Para as pastas de dia em uso: ver
    /// `dias_preservados`.
    SoArquivos,
    /// Pasta compartilhada de outra unidade do OneDrive ("Adicionar ao Meu
    /// OneDrive"): o rclone a segue e o ID dela é o do original, então nem
    /// `purge` nem `delete` são seguros. Fica, com aviso.
    Compartilhada,
}

/// Pedido RC da exclusão. `base` é o `fs` da conta (termina em `:`). O
/// `operations/delete` só lê `fs` (`noRemote` em fs/operations/rc.go), então o
/// caminho vai nele; os outros usam `fs` + `remote`.
fn pedido_de_exclusao(exclusao: Exclusao, base: &str, remote: &str) -> (&'static str, Value) {
    match exclusao {
        Exclusao::Pasta | Exclusao::Compartilhada => {
            ("operations/purge", json!({ "fs": base, "remote": remote }))
        }
        Exclusao::Arquivo => (
            "operations/deletefile",
            json!({ "fs": base, "remote": remote }),
        ),
        Exclusao::SoArquivos => (
            "operations/delete",
            json!({ "fs": format!("{base}{remote}") }),
        ),
    }
}

/// Prazo de uma exclusão. `purge` e `deletefile` são uma chamada à API em
/// todos os provedores do app (o Drive, o OneDrive, o Dropbox e o WebDAV
/// apagam a pasta inteira no servidor), então 10 minutos sobram. O
/// `operations/delete` apaga arquivo por arquivo: uma pasta de hoje cheia pode
/// ter milhares, por isso uma hora.
fn prazo_da_exclusao(exclusao: Exclusao) -> Duration {
    match exclusao {
        Exclusao::SoArquivos => Duration::from_secs(3600),
        _ => Duration::from_secs(600),
    }
}

/// A falha de apagar de vez foi por falta de permissão? Só aí vale cair na
/// lixeira do provedor (`conta:`): um erro passageiro (prazo, rede, 5xx, limite
/// de pedidos) mandaria para lá algo que daria para apagar de vez depois, e a
/// cota ficaria presa mais 30 dias.
///
/// Google Drive: o rclone devolve `googleapi: Error 403: <mensagem>, <motivo>`
/// (googleapi.Error). 403 também é limite de pedidos e de cota, então esses
/// motivos ficam de fora. OneDrive: `<código>[: <código interno>]: <mensagem>`
/// (backend/onedrive/api/types.go); `accessDenied`/`notAllowed` e o
/// `permanentDelete` não suportado.
pub(crate) fn erro_de_permissao(provider: &str, erro: &str) -> bool {
    match provider {
        "drive" => {
            const LIMITES: [&str; 7] = [
                "rateLimitExceeded",
                "userRateLimitExceeded",
                "dailyLimitExceeded",
                "quotaExceeded",
                "storageQuotaExceeded",
                "sharingRateLimitExceeded",
                "downloadQuotaExceeded",
            ];
            const PERMISSAO: [&str; 6] = [
                "insufficientFilePermissions",
                "insufficientPermissions",
                "cannotDelete",
                "teamDrive",
                "sharedDrive",
                "appNotAuthorizedToFile",
            ];
            PERMISSAO.iter().any(|motivo| erro.contains(motivo))
                || (erro.contains("Error 403") && !LIMITES.iter().any(|m| erro.contains(m)))
        }
        "onedrive" => {
            let minusculo = erro.to_lowercase();
            minusculo.contains("accessdenied")
                || minusculo.contains("notallowed")
                || (minusculo.contains("permanentdelete")
                    && (minusculo.contains("notsupported")
                        || minusculo.contains("not supported")
                        || minusculo.contains("denied")
                        || minusculo.contains("not allowed")))
        }
        _ => false,
    }
}

/// Apaga `remote` (ver `Exclusao`) pelo `fs` de apagar de vez. Se a conta tem
/// um `fs` diferente para isso e a falha foi de permissão, repete com o `fs`
/// comum, que manda para a lixeira do provedor. Outros erros voltam como erro.
async fn apagar_na_lixeira_da_nuvem(
    state: &AppState,
    geracao: u64,
    account: &str,
    provider: &str,
    exclusao: Exclusao,
    remote: &str,
) -> AppResult<Apagado> {
    let fs_de_vez = fs_para_apagar_de_vez(account, provider);
    let fs_comum = fs_da_lixeira(account, provider);
    let tentar = |base: String| async move {
        let (metodo, params) = pedido_de_exclusao(exclusao, &base, remote);
        let jobid = iniciar_job(state, geracao, metodo, params).await?;
        esperar_job(state, jobid, geracao, prazo_da_exclusao(exclusao), &|| {
            false
        })
        .await
        .map(|_| ())
    };
    let erro = match tentar(fs_de_vez.clone()).await {
        Ok(()) => return Ok(Apagado::Feito),
        Err(erro) => erro,
    };
    if parece_inexistente(&erro) && caminho_inexistente(state, &fs_comum, remote).await {
        return Ok(Apagado::NaoExistia);
    }
    if fs_de_vez == fs_comum || !erro_de_permissao(provider, &erro.to_string()) {
        return Err(erro);
    }
    eprintln!(
        "lixeira da nuvem: sem permissão para apagar de vez {remote} em {account} ({erro}); indo pela lixeira do provedor"
    );
    match tentar(fs_comum.clone()).await {
        Ok(()) => Ok(Apagado::NaLixeiraDoProvedor),
        Err(erro)
            if parece_inexistente(&erro) && caminho_inexistente(state, &fs_comum, remote).await =>
        {
            Ok(Apagado::NaoExistia)
        }
        Err(erro) => Err(erro),
    }
}

/// Pastas de dia cujas *pastas* não podem sair: a de hoje (UTC), que é o
/// `backupDir1` das rodadas e o destino dos backups de envio de hoje, e as
/// vizinhas, para uma operação que cruze a meia-noite (ou uma rodada que
/// começou ontem) não apagar a pasta em uso. No Drive e no OneDrive o `fs`
/// em cache do rclone guarda o ID dessas pastas e das subpastas: apagá-las
/// faria as próximas gravações darem 404. Delas saem só os arquivos.
fn dias_preservados(agora_ms: u64) -> [String; 3] {
    let dia = 86_400_000;
    [
        super::sincronia::dia_da_lixeira(agora_ms.saturating_sub(dia)),
        super::sincronia::dia_da_lixeira(agora_ms),
        super::sincronia::dia_da_lixeira(agora_ms + dia),
    ]
}

/// Um item listado na lixeira da nuvem.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ItemDaLixeira {
    nome: String,
    pasta: bool,
    /// ID do provedor (`operations/list` o devolve quando o backend tem).
    id: String,
}

/// Unidade de um ID do OneDrive (`<driveId>#<itemId>`, ver `Item.GetID` no
/// backend): itens compartilhados ("Adicionar ao Meu OneDrive") vêm com a
/// unidade do dono.
fn unidade_do_id(id: &str) -> Option<String> {
    id.split_once('#')
        .map(|(unidade, _)| unidade.to_lowercase())
}

/// No OneDrive, o item é de outra unidade que a da lixeira?
fn de_outra_unidade(provider: &str, id: &str, unidade: Option<&str>) -> bool {
    provider == "onedrive"
        && matches!((unidade_do_id(id), unidade), (Some(item), Some(lixeira)) if item != lixeira)
}

/// Lista `remote` na conta (um nível, ou tudo com `recursivo`). `None` se o
/// caminho não existe (conferido com `operations/stat`).
async fn listar_na_lixeira(
    state: &AppState,
    geracao: u64,
    fs: &str,
    remote: &str,
    recursivo: bool,
) -> AppResult<Option<Vec<ItemDaLixeira>>> {
    let listagem = state
        .rclone
        .call_na_geracao(
            geracao,
            "operations/list",
            json!({
                "fs": fs,
                "remote": remote,
                "opt": { "recurse": recursivo, "dirsOnly": recursivo, "noModTime": true }
            }),
            Duration::from_secs(if recursivo { 600 } else { 60 }),
        )
        .await;
    match listagem {
        Ok(resposta) => Ok(Some(
            resposta
                .get("list")
                .and_then(Value::as_array)
                .map(|itens| {
                    itens
                        .iter()
                        .filter_map(|item| {
                            let texto = |campo| item.get(campo).and_then(Value::as_str);
                            Some(ItemDaLixeira {
                                nome: texto("Name")?.to_string(),
                                pasta: item.get("IsDir").and_then(Value::as_bool).unwrap_or(false),
                                id: texto("ID").unwrap_or_default().to_string(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
        )),
        Err(erro) if parece_inexistente(&erro) && caminho_inexistente(state, fs, remote).await => {
            Ok(None)
        }
        Err(erro) => Err(AppError::new(crate::monitor::texto::friendly_error(
            &erro.to_string(),
        ))),
    }
}

/// O que fazer com cada item de uma subpasta (`<pasta>` ou `envios`) da
/// lixeira: arquivo sai com `deletefile`, pasta de dia preservada fica com as
/// pastas (só os arquivos saem), qualquer outra pasta sai inteira, e uma
/// pasta compartilhada de outra unidade do OneDrive fica. A própria subpasta
/// fica: o `conta:` em cache pode guardar o ID dela.
fn exclusoes_da_subpasta(
    itens: &[ItemDaLixeira],
    preservados: &[String],
    provider: &str,
    unidade: Option<&str>,
) -> Vec<(String, Exclusao)> {
    itens
        .iter()
        .filter(|item| !item.nome.is_empty() && item.nome != "." && item.nome != "..")
        .map(|item| {
            let exclusao = if de_outra_unidade(provider, &item.id, unidade) {
                Exclusao::Compartilhada
            } else if !item.pasta {
                Exclusao::Arquivo
            } else if preservados.contains(&item.nome) {
                Exclusao::SoArquivos
            } else {
                Exclusao::Pasta
            };
            (item.nome.clone(), exclusao)
        })
        .collect()
}

fn pasta_compartilhada(remote: &str) -> AppError {
    AppError::new(crate::idioma::escolhe(
        format!("{remote} tem uma pasta compartilhada de outra pessoa; o app não a apaga, remova-a pelo OneDrive"),
        format!("{remote} holds a folder shared by someone else; the app won't delete it, remove it in OneDrive"),
    ))
}

/// Reserva a pasta `id` como se fosse começar uma rodada dela (`begin_start`),
/// sob a admissão, como `reservar_pastas`: nenhuma rodada começa enquanto a
/// lixeira dela é apagada. `false` se há rodada em preparação ou em curso.
/// Enquanto reservada, a pasta não aparece como "sincronizando"
/// (`AppState::pastas_sincronizando`).
async fn reservar_lixeira_da_pasta(state: &AppState, id: &str) -> bool {
    let _admissao = state.admissao.lock().await;
    if !state.begin_start(id).await {
        return false;
    }
    if state.perfil_tem_job_pendente(id).await {
        state.end_start(id).await;
        return false;
    }
    state.lixeira_nuvem.marcar_reservada(id, true);
    true
}

async fn liberar_lixeira_da_pasta(state: &AppState, id: &str) {
    state.lixeira_nuvem.marcar_reservada(id, false);
    state.end_start(id).await;
}

/// Esvazia a lixeira da nuvem (`.brisasync-lixeira`) de uma conta, apagando de
/// vez onde o provedor permite (ver `fs_para_apagar_de_vez`). Como o "Esvaziar"
/// da lixeira local, deixa de fora o que pertence a pastas sincronizando agora
/// e os envios em curso, com `adiado`. A poda automática de 30 dias não muda.
#[tauri::command]
pub async fn empty_cloud_trash(
    state: State<'_, AppState>,
    account: String,
) -> AppResult<EsvaziamentoDaNuvem> {
    require_account(&state, &account).await?;
    let provider = list_accounts_inner(&state)
        .await?
        .into_iter()
        .find(|item| item.name == account)
        .map(|conta| conta.provider)
        .ok_or_else(provedor_desconhecido)?;
    esvaziar_lixeira_da_nuvem(&state, &account, &provider).await
}

fn provedor_desconhecido() -> AppError {
    AppError::new(crate::idioma::texto(
        "não foi possível saber o provedor desta conta; tente de novo",
        "couldn't tell this account's provider; try again",
    ))
}

/// Ver `empty_cloud_trash`. Cada subpasta (`<pasta>` ou `envios`) é reservada
/// durante a exclusão dela e liberada logo depois, mesmo em erro; arquivos
/// soltos na raiz da lixeira (o app não cria nenhum) também saem, para a
/// lixeira chegar a "Vazia". Falha parcial volta em `erro`, junto com o resto.
pub(crate) async fn esvaziar_lixeira_da_nuvem(
    state: &AppState,
    account: &str,
    provider: &str,
) -> AppResult<EsvaziamentoDaNuvem> {
    // Conta como transferência: a atualização espera, e a saída pergunta.
    let _transferencia = crate::state::Transferencia::comecar(state).await?;
    let trava = state.lixeira_nuvem.trava(account);
    let _guarda = trava.lock().await;
    let _esvaziando = state.lixeira_nuvem.marcar_esvaziando(account);
    state.rclone.ensure().await?;
    let geracao = state.rclone.geracao();
    // Atalhos do Drive ignorados em toda listagem (ver `fs_da_lixeira`).
    let fs = fs_da_lixeira(account, provider);

    // "Hoje" uma vez só, no início; ver `dias_preservados`.
    let preservados = dias_preservados(now_ms());
    let Some(itens) = listar_na_lixeira(state, geracao, &fs, LIXEIRA_DA_NUVEM, false).await? else {
        return Ok(EsvaziamentoDaNuvem::default());
    };
    let validos: Vec<String> = super::sincronia::subpastas_da_lixeira_para_podar(
        &itens
            .iter()
            .map(|item| item.nome.clone())
            .collect::<Vec<_>>(),
    );
    let itens: Vec<ItemDaLixeira> = itens
        .into_iter()
        .filter(|item| validos.contains(&item.nome))
        .collect();

    let mut resultado = EsvaziamentoDaNuvem::default();
    let mut anotar = |remote: &str, feito: AppResult<Apagado>| match feito {
        Ok(Apagado::Feito) => resultado.liberou = true,
        Ok(Apagado::NaLixeiraDoProvedor) => {
            resultado.liberou = true;
            resultado.na_lixeira_do_provedor = true;
        }
        Ok(Apagado::NaoExistia) => {}
        Err(erro) => {
            eprintln!("lixeira da nuvem: não foi possível esvaziar {remote} em {account}: {erro}");
            resultado
                .erro
                .get_or_insert_with(|| crate::monitor::texto::friendly_error(&erro.to_string()));
        }
    };

    // Arquivos soltos na raiz: o app não cria nenhum, mas contam no tamanho.
    for item in itens.iter().filter(|item| !item.pasta) {
        let remote = format!("{LIXEIRA_DA_NUVEM}/{}", item.nome);
        let feito = apagar_na_lixeira_da_nuvem(
            state,
            geracao,
            account,
            provider,
            Exclusao::Arquivo,
            &remote,
        )
        .await;
        anotar(&remote, feito);
    }
    for item in itens.iter().filter(|item| item.pasta) {
        let sub = &item.nome;
        let base = format!("{LIXEIRA_DA_NUVEM}/{sub}");
        // Unidade da subpasta: itens de outra unidade dentro dela são pastas
        // compartilhadas (OneDrive).
        let unidade = unidade_do_id(&item.id);
        // `envios` e `entre-nuvens` são da aba Arquivos, gravados pelo `conta:`. As demais
        // são de uma pasta sincronizada (`backupDir1` do bisync dela).
        let da_aba_arquivos = sub == "envios" || sub == super::provisorio::PASTA;
        let bloqueio = if da_aba_arquivos {
            match state.lixeira_nuvem.bloquear_envios(account) {
                Some(bloqueio) => Some(bloqueio),
                None => {
                    resultado.adiado = true;
                    continue;
                }
            }
        } else if reservar_lixeira_da_pasta(state, sub).await {
            // O que ainda vai voltar ao destino de um backup fica.
            if super::devolucao::pastas_com_devolucao(&state.dir).contains(sub) {
                liberar_lixeira_da_pasta(state, sub).await;
                resultado.adiado = true;
                continue;
            }
            None
        } else {
            resultado.adiado = true;
            continue;
        };
        // Sem `?` entre a reserva e a liberação: ela sai em qualquer caso.
        match listar_na_lixeira(state, geracao, &fs, &base, false).await {
            Ok(Some(filhos)) => {
                for (nome, exclusao) in
                    exclusoes_da_subpasta(&filhos, &preservados, provider, unidade.as_deref())
                {
                    let remote = format!("{base}/{nome}");
                    let feito = match exclusao {
                        Exclusao::Compartilhada => Err(pasta_compartilhada(&remote)),
                        Exclusao::SoArquivos if provider == "onedrive" => {
                            // O `delete` desceria numa pasta compartilhada.
                            match listar_na_lixeira(state, geracao, &fs, &remote, true).await {
                                Ok(Some(pastas))
                                    if pastas.iter().any(|p| {
                                        de_outra_unidade(provider, &p.id, unidade.as_deref())
                                    }) =>
                                {
                                    Err(pasta_compartilhada(&remote))
                                }
                                Ok(_) => {
                                    apagar_na_lixeira_da_nuvem(
                                        state, geracao, account, provider, exclusao, &remote,
                                    )
                                    .await
                                }
                                Err(erro) => Err(erro),
                            }
                        }
                        _ => {
                            apagar_na_lixeira_da_nuvem(
                                state, geracao, account, provider, exclusao, &remote,
                            )
                            .await
                        }
                    };
                    anotar(&remote, feito);
                }
            }
            Ok(None) => {}
            Err(erro) => anotar(&base, Err(erro)),
        }
        if sub == super::provisorio::PASTA {
            super::provisorio::esquecer_conta(&state.dir, account);
        }
        drop(bloqueio);
        if !da_aba_arquivos {
            liberar_lixeira_da_pasta(state, sub).await;
        }
    }

    // A lixeira mudou (mesmo numa falha parcial): medida e cota relidas.
    state.lixeira_nuvem.invalidar(account);
    if resultado.liberou {
        state.reler_cota(account).await;
        state
            .push_activity(
                "account",
                if resultado.na_lixeira_do_provedor {
                    crate::idioma::texto(
                        "Lixeira na nuvem esvaziada (parte foi para a lixeira do provedor)",
                        "Cloud trash emptied (some went to the provider's trash)",
                    )
                } else {
                    crate::idioma::texto("Lixeira na nuvem esvaziada", "Cloud trash emptied")
                },
                account,
                None,
            )
            .await;
    }
    if let Some(erro) = resultado.erro.take() {
        resultado.erro = Some(crate::idioma::escolhe(
            format!("não foi possível esvaziar toda a lixeira na nuvem: {erro}"),
            format!("couldn't empty the whole cloud trash: {erro}"),
        ));
    }
    Ok(resultado)
}

#[cfg(test)]
mod tests {

    #[test]
    fn tamanho_da_raiz_ignora_lixeira_e_cofre() {
        assert_eq!(
            filtro_do_tamanho("drive", ""),
            vec!["- /.brisasync-lixeira/**".to_string()]
        );
        assert!(filtro_do_tamanho("onedrive", "/").contains(&"- /Personal Vault/**".to_string()));
        assert!(filtro_do_tamanho("onedrive", "/").contains(&"- /Cofre Pessoal/**".to_string()));
        assert!(filtro_do_tamanho("drive", "Docs").is_empty());
        assert_eq!(fs_do_tamanho("gd", "/Docs/Sub/"), "gd:Docs/Sub");
        assert_eq!(fs_do_tamanho("gd", "/"), "gd:");
        assert_eq!(fs_do_tamanho("gd", ""), "gd:");
    }

    #[test]
    fn envio_sem_destino_nao_sobrescreve() {
        assert_eq!(
            config_do_envio(false, None),
            json!({ "IgnoreExisting": true })
        );
        assert_eq!(
            config_do_envio(true, Some("c:.b/x".into())),
            json!({ "BackupDir": "c:.b/x" })
        );
    }

    #[test]
    fn envio_confere_por_hash_ou_tamanho() {
        let local = json!({"Size": 3, "IsDir": false, "Hashes": {"md5": "aa", "sha1": "s"}});
        let igual = json!({"Size": 3, "IsDir": false, "Hashes": {"md5": "aa"}});
        let outro = json!({"Size": 3, "IsDir": false, "Hashes": {"md5": "bb"}});
        let sem_hash_igual = json!({"Size": 3, "IsDir": false});
        let sem_hash_outro = json!({"Size": 9, "IsDir": false});
        assert!(envio_confere(Some(&local), Some(&igual)));
        assert!(!envio_confere(Some(&local), Some(&outro)));
        assert!(envio_confere(Some(&local), Some(&sem_hash_igual)));
        assert!(!envio_confere(Some(&local), Some(&sem_hash_outro)));
        assert!(!envio_confere(Some(&local), None));
    }
    use super::*;

    #[test]
    fn so_os_parciais_do_nosso_temporario_saem() {
        let dir = std::env::temp_dir().join(format!("brisasync-parciais-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let nosso = ".brisasync-00000000000000ab.tmp";
        for nome in [
            format!("{nosso}.e3b0c442.partial"),
            ".brisasync-00000000000000cd.tmp.e3b0c442.partial".to_string(),
            "foto.jpg.e3b0c442.partial".to_string(),
            format!("{nosso}.copia.partial"),
            format!("{nosso}.Ab3xYz9Q.partial"),
            format!("{nosso}.txt"),
        ] {
            std::fs::write(dir.join(nome), b"x").unwrap();
        }
        apagar_parciais_do_temporario(&dir, nosso);
        assert!(!dir.join(format!("{nosso}.e3b0c442.partial")).exists());
        // Formato da 1.65–1.67 (aleatório), também nosso.
        assert!(!dir.join(format!("{nosso}.Ab3xYz9Q.partial")).exists());
        // O de outro download, o do usuário e o que não é `.partial` ficam.
        assert!(dir
            .join(".brisasync-00000000000000cd.tmp.e3b0c442.partial")
            .exists());
        assert!(dir.join("foto.jpg.e3b0c442.partial").exists());
        // Nome que o rclone não gera (não são 8 letras/dígitos): não é nosso.
        assert!(dir.join(format!("{nosso}.copia.partial")).exists());
        assert!(dir.join(format!("{nosso}.txt")).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn ainda_e_nosso_nao_reconhece_arquivo_posto_no_lugar() {
        let dir = std::env::temp_dir().join(format!("brisasync-nosso-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("a.txt");
        let nosso = std::fs::File::create(&dest).unwrap();
        assert!(ainda_e_nosso(&nosso, &dest));
        // Outro programa move o nosso e salva um arquivo dele no mesmo nome.
        std::fs::rename(&dest, dir.join("movido.txt")).unwrap();
        std::fs::write(&dest, b"do outro").unwrap();
        assert!(!ainda_e_nosso(&nosso, &dest));
        let _ = std::fs::remove_dir_all(&dir);
    }
    use std::collections::HashMap;

    #[test]
    fn stat_que_falhou_nao_vale_como_ausente() {
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");
        // Rede caiu: não dá para saber; o envio para em vez de sobrescrever.
        let erro = tipo_no_stat(Err(AppError::new("connection reset"))).unwrap_err();
        assert!(
            erro.message.contains("não foi possível conferir"),
            "{}",
            erro.message
        );
        crate::idioma::definir("en");
        let erro = tipo_no_stat(Err(AppError::new("timeout"))).unwrap_err();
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
    fn esvaziar_lixeira_da_nuvem_apaga_de_vez_no_drive_e_no_onedrive() {
        assert_eq!(
            fs_para_apagar_de_vez("gd", "drive"),
            "gd,use_trash=false,skip_shortcuts=true:"
        );
        assert_eq!(fs_da_lixeira("gd", "drive"), "gd,skip_shortcuts=true:");
        assert_eq!(fs_da_lixeira("od", "onedrive"), "od:");
        assert_eq!(
            fs_para_apagar_de_vez("od", "onedrive"),
            "od,hard_delete=true:"
        );
        // Sem opção equivalente: o provedor decide (Dropbox, Nextcloud).
        assert_eq!(fs_para_apagar_de_vez("db", "dropbox"), "db:");
        assert_eq!(fs_para_apagar_de_vez("nc", "nextcloud"), "nc:");
    }

    #[test]
    fn lixeira_da_nuvem_inexistente_e_so_pista() {
        assert!(parece_inexistente(&AppError::new(
            "error listing: directory not found".to_string()
        )));
        assert!(!parece_inexistente(&AppError::new(
            "couldn't connect: timeout".to_string()
        )));
    }

    #[test]
    fn esvaziar_mantem_as_pastas_dos_dias_em_uso() {
        // 2026-12-20 12:00 UTC.
        let agora = 1_797_768_000_000;
        let preservados = dias_preservados(agora);
        assert_eq!(
            preservados,
            ["2026-12-19", "2026-12-20", "2026-12-21"].map(String::from)
        );
        let item = |nome: &str, pasta: bool, id: &str| ItemDaLixeira {
            nome: nome.to_string(),
            pasta,
            id: id.to_string(),
        };
        let itens = vec![
            item("2026-12-20", true, "U1#a"),
            item("2026-12-21", true, "u1#b"),
            item("2026-12-10", true, "U1#c"),
            item("solto.txt", false, "U1#d"),
            item("outra", true, "U1#e"),
            item("compartilhada", true, "OUTRA#f"),
        ];
        let esperado = |ultima: Exclusao| {
            vec![
                ("2026-12-20".to_string(), Exclusao::SoArquivos),
                ("2026-12-21".to_string(), Exclusao::SoArquivos),
                ("2026-12-10".to_string(), Exclusao::Pasta),
                ("solto.txt".to_string(), Exclusao::Arquivo),
                ("outra".to_string(), Exclusao::Pasta),
                ("compartilhada".to_string(), ultima),
            ]
        };
        // No OneDrive, a pasta de outra unidade ("Adicionar ao Meu OneDrive") fica.
        assert_eq!(
            exclusoes_da_subpasta(&itens, &preservados, "onedrive", Some("u1")),
            esperado(Exclusao::Compartilhada)
        );
        // Nos outros, o ID não tem unidade: vale o nome.
        assert_eq!(
            exclusoes_da_subpasta(&itens, &preservados, "drive", Some("u1")),
            esperado(Exclusao::Pasta)
        );
        assert_eq!(unidade_do_id("ABC#1"), Some("abc".to_string()));
        assert_eq!(unidade_do_id("semunidade"), None);
        // `operations/delete` ignora `remote`: o caminho vai no `fs`.
        assert_eq!(
            pedido_de_exclusao(
                Exclusao::SoArquivos,
                "gd,use_trash=false:",
                ".brisasync-lixeira/p1/2026-12-20"
            ),
            (
                "operations/delete",
                json!({ "fs": "gd,use_trash=false:.brisasync-lixeira/p1/2026-12-20" })
            )
        );
    }

    #[test]
    fn so_falta_de_permissao_cai_na_lixeira_do_provedor() {
        // Drive: 403 de permissão (googleapi.Error: "Error 403: <msg>, <motivo>").
        assert!(erro_de_permissao(
            "drive",
            "googleapi: Error 403: The user does not have sufficient permissions for this file., insufficientFilePermissions"
        ));
        assert!(erro_de_permissao(
            "drive",
            "googleapi: Error 403: Only organizers can delete items., cannotDeleteSharedDriveItem"
        ));
        // 403 de limite, rede, prazo e 5xx: não.
        assert!(!erro_de_permissao(
            "drive",
            "googleapi: Error 403: User rate limit exceeded., userRateLimitExceeded"
        ));
        assert!(!erro_de_permissao(
            "drive",
            "googleapi: Error 500: Internal Error, internalError"
        ));
        assert!(!erro_de_permissao(
            "drive",
            "a operação na nuvem demorou demais"
        ));
        assert!(!erro_de_permissao("drive", "dial tcp: i/o timeout"));
        // OneDrive: "<código>[: <interno>]: <mensagem>".
        assert!(erro_de_permissao("onedrive", "accessDenied: Access denied"));
        assert!(erro_de_permissao(
            "onedrive",
            "notSupported: permanentDelete is not supported for this drive"
        ));
        assert!(!erro_de_permissao(
            "onedrive",
            "serviceNotAvailable: try later"
        ));
        assert!(!erro_de_permissao(
            "onedrive",
            "generalException: General failure"
        ));
        // Sem `fs` de apagar de vez, não há o que tentar de novo.
        assert!(!erro_de_permissao("dropbox", "insufficientFilePermissions"));
    }

    #[test]
    fn backup_do_envio_fica_na_lixeira_da_nuvem() {
        // Fora de qualquer pasta sincronizada: na raiz da conta, a regra
        // `- /.brisasync-lixeira/**` já exclui o caminho; numa subpasta, ele
        // nem está dentro dela.
        assert_eq!(
            backup_do_envio("D", "Docs/a.pdf", 42),
            "D:.brisasync-lixeira/envios/1970-01-01/Docs/a.pdf.anterior-42"
        );
        assert_eq!(
            caminho_do_backup("Docs/a.pdf", 42),
            ".brisasync-lixeira/envios/1970-01-01/Docs/a.pdf.anterior-42"
        );
    }

    #[test]
    fn split_recusa_barra_invertida() {
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");
        let par = |a: &str, b: &str| (a.to_string(), b.to_string());
        // Windows: `\` e letra de unidade viram caminho no disco; recusa.
        assert!(super::super::separar_remoto("a/..\\x.txt", true).is_err());
        assert!(super::super::separar_remoto("C:\\x", true).is_err());
        assert!(super::super::separar_remoto("C:x", true).is_err());
        assert!(super::super::separar_remoto("Docs/d:x.txt", true).is_err());
        // Fora do Windows `\` é só um caractere do nome.
        assert_eq!(
            super::super::separar_remoto("a/..\\x.txt", false).unwrap(),
            par("a", "..\\x.txt")
        );
        assert_eq!(
            super::super::separar_remoto("C:\\x", false).unwrap(),
            par("", "C:\\x")
        );
        // Em qualquer sistema: `.`, `..` e nome vazio.
        for windows in [false, true] {
            assert!(super::super::separar_remoto("a/../x.txt", windows).is_err());
            assert!(super::super::separar_remoto("a/./x.txt", windows).is_err());
            assert!(super::super::separar_remoto("..", windows).is_err());
            assert!(super::super::separar_remoto("", windows).is_err());
            assert_eq!(
                super::super::separar_remoto("Docs/Sub/a.pdf", windows).unwrap(),
                par("Docs/Sub", "a.pdf")
            );
            assert_eq!(
                super::super::separar_remoto("a.pdf", windows).unwrap(),
                par("", "a.pdf")
            );
        }
        let erro = super::super::separar_remoto("..", false).unwrap_err();
        assert_eq!(erro.message, "caminho na nuvem inválido");
        crate::idioma::definir("en");
        let erro = super::super::separar_remoto("..", false).unwrap_err();
        crate::idioma::definir("pt");
        assert_eq!(erro.message, "invalid cloud path");
    }

    #[test]
    fn desfazer_que_falha_vira_nota_no_erro() {
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");
        let pasta = pasta_temporaria("desfazer-falha");
        std::fs::write(pasta.join("b"), b"x").expect("escrever");
        // `b` volta para `a`; `d` sumiu e não tem como voltar para `c`.
        let notas = desfazer_renomeacoes(&pasta, &[("a", "b"), ("c", "d")]);
        assert_eq!(
            notas,
            vec!["não foi possível desfazer a renomeação de c → d".to_string()]
        );
        assert!(pasta.join("a").is_file());
        crate::idioma::definir("en");
        let notas = desfazer_renomeacoes(&pasta, &[("c", "d")]);
        crate::idioma::definir("pt");
        assert_eq!(notas, vec!["could not undo renaming c → d".to_string()]);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn existe_no_stat_tipo() {
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");
        assert_eq!(
            tipo_no_stat(Ok(json!({"item": {"IsDir": false}}))).unwrap(),
            Some(false)
        );
        assert_eq!(
            tipo_no_stat(Ok(json!({"item": {"IsDir": true}}))).unwrap(),
            Some(true)
        );
        assert_eq!(tipo_no_stat(Ok(json!({"item": null}))).unwrap(), None);
        assert_eq!(tipo_no_stat(Ok(json!({}))).unwrap(), None);
        assert!(tipo_no_stat(Err(AppError::new("timeout"))).is_err());
    }

    #[test]
    fn colisao_de_tipo_vira_tipo_diferente() {
        assert_eq!(
            colisao_de_tipo(Some(true), false)
                .unwrap_err()
                .code
                .as_deref(),
            Some("tipo_diferente")
        );
        assert_eq!(
            colisao_de_tipo(Some(false), true)
                .unwrap_err()
                .code
                .as_deref(),
            Some("tipo_diferente")
        );
        assert!(colisao_de_tipo(Some(true), true).is_ok());
        assert!(colisao_de_tipo(Some(false), false).is_ok());
        assert!(colisao_de_tipo(None, true).is_ok());
    }

    fn perfil(id: &str, conta: &str, remoto: &str, local: &str) -> Profile {
        serde_json::from_value(json!({
            "id": id,
            "account": conta,
            "remotePath": remoto,
            "localPath": local,
            "enabled": true,
            "resyncNeeded": false
        }))
        .expect("perfil de teste")
    }

    #[test]
    fn fs_para_apagar_de_vez_pula_a_lixeira_so_onde_da() {
        use super::fs_para_apagar_de_vez as fs;
        assert_eq!(
            fs("Meu Drive", "drive"),
            "Meu Drive,use_trash=false,skip_shortcuts=true:"
        );
        assert_eq!(fs("od", "onedrive"), "od,hard_delete=true:");
        assert_eq!(fs("db", "dropbox"), "db:");
        assert_eq!(fs("nc", "nextcloud"), "nc:");
        assert_eq!(fs("x", ""), "x:");
    }

    #[test]
    fn perfis_que_cobrem() {
        let perfis = vec![
            perfil("raiz", "A", "", "/x/raiz"),
            perfil("docs", "B", "Docs", "/x/docs"),
            perfil("sub", "B", "Fotos/2020", "/x/sub"),
        ];
        let ids = |v: Vec<String>| {
            let mut v = v;
            v.sort();
            v
        };
        // Raiz cobre tudo da mesma conta, e só dela.
        assert_eq!(
            ids(super::perfis_que_cobrem(
                &perfis,
                "A",
                Some("drive"),
                "qualquer/coisa.txt"
            )),
            vec!["raiz"]
        );
        // Prefixo por componente: "Docs" cobre "Docs/a.pdf", não "Docs2".
        assert_eq!(
            ids(super::perfis_que_cobrem(
                &perfis,
                "B",
                Some("drive"),
                "Docs/a.pdf"
            )),
            vec!["docs"]
        );
        assert_eq!(
            ids(super::perfis_que_cobrem(
                &perfis,
                "B",
                Some("drive"),
                "Docs"
            )),
            vec!["docs"]
        );
        assert!(super::perfis_que_cobrem(&perfis, "B", Some("drive"), "Docs2/a.pdf").is_empty());
        // Enviar a pasta "Fotos" inteira escreve dentro de "Fotos/2020".
        assert_eq!(
            ids(super::perfis_que_cobrem(
                &perfis,
                "B",
                Some("drive"),
                "Fotos"
            )),
            vec!["sub"]
        );
        assert!(super::perfis_que_cobrem(&perfis, "C", Some("drive"), "Docs/a.pdf").is_empty());
        // No Drive e no Nextcloud "docs" é outra pasta.
        for provedor in ["drive", "nextcloud"] {
            assert!(
                super::perfis_que_cobrem(&perfis, "B", Some(provedor), "docs/a.pdf").is_empty()
            );
        }
        // No OneDrive, no Dropbox e com provedor desconhecido, é a mesma.
        for provedor in [Some("onedrive"), Some("dropbox"), None] {
            assert_eq!(
                ids(super::perfis_que_cobrem(
                    &perfis,
                    "B",
                    provedor,
                    "docs/a.pdf"
                )),
                vec!["docs"]
            );
            assert_eq!(
                ids(super::perfis_que_cobrem(&perfis, "B", provedor, "FOTOS")),
                vec!["sub"]
            );
            assert!(super::perfis_que_cobrem(&perfis, "B", provedor, "docs2/a.pdf").is_empty());
        }
    }

    #[test]
    fn perfis_que_cobrem_local() {
        let base = pasta_temporaria("cobre-local");
        let sinc = base.join("Sinc");
        let outra = base.join("Sinc2");
        std::fs::create_dir_all(sinc.join("sub")).expect("criar");
        std::fs::create_dir_all(&outra).expect("criar");
        let perfis = vec![perfil("p", "A", "", &sinc.to_string_lossy())];
        assert_eq!(
            super::perfis_que_cobrem_local(&perfis, &sinc.join("sub")),
            vec!["p"]
        );
        assert_eq!(super::perfis_que_cobrem_local(&perfis, &sinc), vec!["p"]);
        // Caminho com `..` que volta para dentro também conta.
        assert_eq!(
            super::perfis_que_cobrem_local(&perfis, &outra.join("..").join("Sinc")),
            vec!["p"]
        );
        assert!(super::perfis_que_cobrem_local(&perfis, &outra).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn indice_da_lixeira_serializado() {
        let dir = pasta_temporaria("indice-trava");
        let state = std::sync::Arc::new(AppState::load(dir.clone()));
        let mut tarefas = Vec::new();
        for i in 0..16u64 {
            let state = state.clone();
            tarefas.push(tokio::spawn(async move {
                let guarda = state.lixeira_trava.lock().await;
                atualizar_indice(&state, &guarda, move |indice| {
                    indice.insert(format!("item-{i}"), EntradaDaLixeira::Antiga(i));
                })
                .await
                .expect("atualizar índice");
            }));
        }
        for tarefa in tarefas {
            tarefa.await.expect("tarefa");
        }
        let indice = carregar_indice_lixeira(&indice_lixeira(&state));
        assert_eq!(indice.len(), 16, "{indice:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn purgar_lixeira_vencida_apaga_e_limpa_o_indice() {
        let dir = pasta_temporaria("purgar-vencida");
        let state = AppState::load(dir.clone());
        let lixeira = dir.join("lixeira").join("p1");
        std::fs::create_dir_all(&lixeira).expect("criar");
        std::fs::write(lixeira.join("velho.txt"), b"x").expect("escrever");
        std::fs::write(lixeira.join("novo.txt"), b"x").expect("escrever");
        let indice = HashMap::from([
            ("p1/velho.txt".to_string(), 1_u64),
            ("p1/sumiu.txt".to_string(), now_ms()),
        ]);
        crate::state::write_json(&indice_lixeira(&state), &indice).expect("gravar");

        purgar_lixeira_vencida(&state.dir, now_ms(), &[]);

        assert!(!lixeira.join("velho.txt").exists());
        assert!(lixeira.join("novo.txt").is_file());
        let indice = carregar_indice_lixeira(&indice_lixeira(&state));
        assert_eq!(
            indice.keys().cloned().collect::<Vec<_>>(),
            vec!["p1/novo.txt".to_string()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn esvaziar_lixeira_em(root: &Path, ocupadas: &[String]) -> AppResult<bool> {
        let pulou = separar_lixeira_em(root, ocupadas)?;
        apagar_o_que_saiu(root)?;
        Ok(pulou)
    }

    #[test]
    fn esvaziar_pula_a_lixeira_de_pasta_sincronizando() {
        let root = pasta_temporaria("esvaziar");
        std::fs::create_dir_all(root.join("ocupada/2026")).expect("criar");
        std::fs::create_dir_all(root.join("livre")).expect("criar");
        std::fs::create_dir_all(root.join("conflitos/1")).expect("criar");
        std::fs::write(root.join("ocupada/2026/a.txt"), b"x").expect("escrever");
        std::fs::write(root.join("livre/b.txt"), b"x").expect("escrever");
        std::fs::write(root.join("conflitos/1/c.txt"), b"x").expect("escrever");
        std::fs::write(root.join("solto.txt"), b"x").expect("escrever");

        let pulou = esvaziar_lixeira_em(&root, &["ocupada".to_string()]).expect("esvaziar");
        assert!(pulou);
        assert!(root.join("ocupada/2026/a.txt").is_file());
        assert!(!root.join("livre").exists());
        assert!(!root.join("conflitos").exists());
        assert!(!root.join("solto.txt").exists());

        let pulou = esvaziar_lixeira_em(&root, &[]).expect("esvaziar");
        assert!(!pulou);
        assert!(!root.join("ocupada").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn lixeira_ilegivel_e_erro() {
        use std::os::unix::fs::PermissionsExt;
        let root = pasta_temporaria("lixeira-ilegivel");
        std::fs::write(root.join("a.txt"), b"x").expect("escrever");
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o000)).expect("chmod");
        // Como root a leitura passa mesmo com 000: o teste não se aplica.
        let aplica = std::fs::read_dir(&root).is_err();
        let resultado = esvaziar_lixeira_em(&root, &[]);
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).ok();
        if aplica {
            assert!(resultado.is_err());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn lixeira_inexistente_nao_e_erro() {
        let dir = pasta_temporaria("lixeira-inexistente");
        assert!(!esvaziar_lixeira_em(&dir.join("nao-existe"), &[]).expect("esvaziar"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn both_desfaz_o_primeiro_rename_se_o_segundo_falhar() {
        let pasta = pasta_temporaria("both-desfaz");
        std::fs::write(pasta.join("n.txt..path1"), b"nuvem").expect("escrever");
        // A cópia local sumiu: o 2º rename falha.
        let passos = plano_de_resolucao(
            "both",
            "n.txt",
            "n.txt..path1",
            "n.txt..path2",
            ("n (nuvem).txt", "n (local).txt"),
        )
        .unwrap();
        assert!(aplicar_no_disco(&pasta, &passos, &pasta.join("lixeira")).is_err());
        assert!(pasta.join("n.txt..path1").is_file(), "1º rename desfeito");
        assert!(!pasta.join("n (nuvem).txt").exists());
        let _ = std::fs::remove_dir_all(&pasta);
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
        collect_trash_items(&root, &root, cutoff, agora, &[], &mut indice, &mut itens);

        assert_eq!(itens.len(), 1);
        assert_eq!(itens[0].deleted_at, agora);
        assert_eq!(indice.get("doc.txt").map(EntradaDaLixeira::em), Some(agora));
        assert!(
            arquivo.is_file(),
            "arquivo recém-visto não pode ser purgado"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn arquivo_apagado_de_novo_no_mesmo_caminho_tem_data_nova() {
        let root = pasta_temporaria("reexclusao");
        let arquivo = root.join("relatorio.docx");
        std::fs::write(&arquivo, b"versao 1").expect("escrever");

        let dia = 24 * 60 * 60 * 1000_u64;
        let primeira = 3_000_000_000_000_u64;
        let mut indice = HashMap::new();
        let mut itens = Vec::new();
        collect_trash_items(&root, &root, 0, primeira, &[], &mut indice, &mut itens);
        assert_eq!(itens[0].deleted_at, primeira);

        // Mesma versão vista depois: a data não muda.
        itens.clear();
        collect_trash_items(
            &root,
            &root,
            0,
            primeira + dia,
            &[],
            &mut indice,
            &mut itens,
        );
        assert_eq!(itens[0].deleted_at, primeira);

        // 29 dias depois o rclone sobrescreve com outra versão do arquivo.
        std::fs::write(&arquivo, b"versao 2, maior").expect("escrever");
        let segunda = primeira + 29 * dia;
        itens.clear();
        collect_trash_items(&root, &root, 0, segunda, &[], &mut indice, &mut itens);
        assert_eq!(itens[0].deleted_at, segunda);

        // No dia 31 a versão nova continua lá (o prazo conta da exclusão dela).
        let dia_31 = primeira + 31 * dia;
        itens.clear();
        collect_trash_items(
            &root,
            &root,
            dia_31.saturating_sub(TRASH_TTL_MS),
            dia_31,
            &[],
            &mut indice,
            &mut itens,
        );
        assert_eq!(itens.len(), 1);
        assert!(arquivo.is_file());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn indice_antigo_so_com_a_data_continua_valendo() {
        let lido: HashMap<String, EntradaDaLixeira> = serde_json::from_str(
            r#"{"p1/a.txt": 123, "p1/b.txt": {"em": 5, "tamanho": 1, "modificado": 2}}"#,
        )
        .expect("ler índice");
        assert_eq!(lido["p1/a.txt"], EntradaDaLixeira::Antiga(123));
        assert_eq!(lido["p1/b.txt"].em(), 5);
        let mut indice = lido;
        // A entrada antiga mantém a data e ganha a marca.
        assert_eq!(data_de_exclusao(&mut indice, "p1/a.txt", (9, 9), 999), 123);
        assert_eq!(data_de_exclusao(&mut indice, "p1/a.txt", (9, 9), 999), 123);
        assert_eq!(data_de_exclusao(&mut indice, "p1/a.txt", (10, 9), 999), 999);
    }

    #[test]
    fn purga_quando_a_data_de_exclusao_passou_do_ttl() {
        let root = pasta_temporaria("purga");
        let arquivo = root.join("velho.txt");
        std::fs::write(&arquivo, b"x").expect("escrever");

        let agora = 2_000_000_000_000_u64;
        let cutoff = agora.saturating_sub(TRASH_TTL_MS);
        // Registrado como excluído antes do cutoff: deve ser purgado.
        let mut indice = HashMap::from([(
            "velho.txt".to_string(),
            EntradaDaLixeira::Antiga(cutoff - 1),
        )]);
        let mut itens = Vec::new();
        collect_trash_items(&root, &root, cutoff, agora, &[], &mut indice, &mut itens);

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
        let mut indice = HashMap::from([(
            "link/x.txt".to_string(),
            EntradaDaLixeira::Antiga(cutoff - 1),
        )]);
        let mut itens = Vec::new();
        collect_trash_items(&root, &root, cutoff, agora, &[], &mut indice, &mut itens);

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
        collect_conflict_files(&root.to_string_lossy(), 0, &mut found, &mut Vec::new());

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

    fn varrer(pasta: &Path) -> HashMap<String, ConflictSlot> {
        let mut achados = HashMap::new();
        collect_conflict_files(&pasta.to_string_lossy(), 0, &mut achados, &mut Vec::new());
        achados
    }

    #[test]
    fn arquivo_conflict1_sozinho_nao_e_conflito() {
        let root = pasta_temporaria("conflict1-sozinho");
        std::fs::write(root.join("relatorio.conflict1"), b"x").expect("escrever");
        let achados = varrer(&root);
        assert_eq!(achados.values().filter(|s| conflito_valido(s)).count(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn par_legado_completo_continua_conflito() {
        let root = pasta_temporaria("par-legado");
        std::fs::write(root.join("nota.txt.conflict1"), b"x").expect("escrever");
        std::fs::write(root.join("nota.txt.conflict2"), b"y").expect("escrever");
        let achados = varrer(&root);
        assert_eq!(achados.values().filter(|s| conflito_valido(s)).count(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn par_atual_com_um_lado_so_continua_conflito() {
        let root = pasta_temporaria("par-atual-um-lado");
        std::fs::write(root.join("nota.txt..path1"), b"x").expect("escrever");
        let achados = varrer(&root);
        assert_eq!(achados.values().filter(|s| conflito_valido(s)).count(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn varredura_alem_do_limite_fica_incompleta() {
        let root = pasta_temporaria("alem-do-limite");
        let mut fundo = root.clone();
        for _ in 0..66 {
            fundo.push("d");
        }
        std::fs::create_dir_all(&fundo).expect("criar");
        std::fs::write(fundo.join("x..path1"), b"x").expect("escrever");
        std::fs::write(fundo.join("x..path2"), b"y").expect("escrever");

        let mut incompletas = Vec::new();
        collect_conflict_files(
            root.to_str().unwrap(),
            0,
            &mut HashMap::new(),
            &mut incompletas,
        );
        assert_eq!(incompletas.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn pasta_ilegivel_entra_como_incompleta() {
        use std::os::unix::fs::PermissionsExt;
        let root = pasta_temporaria("pasta-ilegivel");
        let sub = root.join("fechada");
        std::fs::create_dir(&sub).expect("criar");
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o000)).expect("chmod");
        // Como root a leitura passa mesmo com 000: o teste não se aplica.
        if std::fs::read_dir(&sub).is_ok() {
            std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755)).ok();
            let _ = std::fs::remove_dir_all(&root);
            return;
        }

        let mut incompletas = Vec::new();
        collect_conflict_files(
            &root.to_string_lossy(),
            0,
            &mut HashMap::new(),
            &mut incompletas,
        );
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755)).ok();
        assert_eq!(incompletas, vec![sub.to_string_lossy().to_string()]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn conflito_a_sete_niveis_aparece() {
        let root = pasta_temporaria("sete-niveis");
        let fundo = root.join("a/b/c/d/e/f/g");
        std::fs::create_dir_all(&fundo).expect("criar");
        std::fs::write(fundo.join("x.txt..path1"), b"x").expect("escrever");

        let mut found = HashMap::new();
        collect_conflict_files(&root.to_string_lossy(), 0, &mut found, &mut Vec::new());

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
        // Tamanho e data iguais não bastam: sem hash do mesmo algoritmo dos
        // dois lados (provedor sem hash, hash vazio, algoritmos diferentes), fica.
        let com = |hashes: serde_json::Value| json!({"IsDir": false, "Size": 10, "ModTime": "t1", "Hashes": hashes});
        assert!(!original_igual_a_copia(
            Some(&com(json!({}))),
            Some(&com(json!({})))
        ));
        let sem_hashes = json!({"IsDir": false, "Size": 10, "ModTime": "t1"});
        assert!(!original_igual_a_copia(
            Some(&sem_hashes),
            Some(&sem_hashes)
        ));
        // Mesmo tamanho e data, hashes diferentes.
        assert!(!original_igual_a_copia(
            Some(&com(json!({"md5": "a"}))),
            Some(&com(json!({"md5": "b"})))
        ));
        // Algoritmos diferentes nunca se comparam.
        assert!(!original_igual_a_copia(
            Some(&com(json!({"md5": "a"}))),
            Some(&com(json!({"sha1": "a"})))
        ));
        // Hash vazio não conta.
        assert!(!original_igual_a_copia(
            Some(&com(json!({"md5": ""}))),
            Some(&com(json!({"md5": ""})))
        ));
        // Um algoritmo em comum igual basta (OneDrive: quickxor).
        assert!(original_igual_a_copia(
            Some(&com(json!({"quickxor": "q", "sha1": ""}))),
            Some(&com(json!({"quickxor": "q"})))
        ));
    }
}

#[cfg(test)]
mod testes_da_finalizacao_do_download {

    use super::{colocar_no_lugar, finalizar_download, restaurar_da_lixeira};
    use std::path::PathBuf;

    fn pasta(nome: &str) -> PathBuf {
        let mut sorteio = [0u8; 8];
        getrandom::fill(&mut sorteio).unwrap();
        let dir = std::env::temp_dir().join(format!(
            "brisasync-finalizar-{nome}-{}",
            u64::from_le_bytes(sorteio)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn caminho_feliz_poe_o_arquivo_no_lugar() {
        let dir = pasta("feliz");
        let (tmp, dest) = (dir.join(".a.tmp"), dir.join("a.txt"));
        std::fs::write(&tmp, b"novo").unwrap();
        finalizar_download(&tmp, &dest, false).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"novo");
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn destino_criado_durante_o_download_nao_e_sobrescrito() {
        let dir = pasta("concorrente");
        let (tmp, dest) = (dir.join(".a.tmp"), dir.join("a.txt"));
        std::fs::write(&tmp, b"baixado").unwrap();
        std::fs::write(&dest, b"do outro processo").unwrap();
        assert!(finalizar_download(&tmp, &dest, false).is_err());
        assert_eq!(std::fs::read(&dest).unwrap(), b"do outro processo");
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restaurar_nao_troca_arquivo_existente_e_mantem_item() {
        let dir = pasta("restaura");
        let (lixeira, destino) = (dir.join("lixeira"), dir.join("destino"));
        std::fs::create_dir_all(&lixeira).unwrap();
        std::fs::create_dir_all(&destino).unwrap();
        std::fs::write(lixeira.join("a.txt"), "velho").unwrap();
        std::fs::write(destino.join("a.txt"), "do usuário").unwrap();
        let alvo = restaurar_da_lixeira(&lixeira, "a.txt", &destino).unwrap();
        assert_eq!(alvo, destino.join("a 2.txt"));
        assert_eq!(
            std::fs::read_to_string(destino.join("a.txt")).unwrap(),
            "do usuário"
        );
        assert_eq!(std::fs::read_to_string(&alvo).unwrap(), "velho");
        assert!(!lixeira.join("a.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn colocar_no_lugar_sem_substituir_da_codigo_destino_apareceu() {
        let dir = pasta("codigo");
        let (origem, destino) = (dir.join("o.txt"), dir.join("d.txt"));
        std::fs::write(&origem, "velho").unwrap();
        std::fs::write(&destino, "do usuário").unwrap();
        let erro = colocar_no_lugar(&origem, &destino, false).unwrap_err();
        assert_eq!(erro.code.as_deref(), Some("destino_apareceu"));
        assert!(origem.exists());
        assert_eq!(std::fs::read_to_string(&destino).unwrap(), "do usuário");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sobrescrita_autorizada_substitui() {
        let dir = pasta("substitui");
        let (tmp, dest) = (dir.join(".a.tmp"), dir.join("a.txt"));
        std::fs::write(&tmp, b"novo").unwrap();
        std::fs::write(&dest, b"velho").unwrap();
        finalizar_download(&tmp, &dest, true).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"novo");
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn destino_link_simbolico_e_recusado() {
        let dir = pasta("link");
        let (tmp, dest, alvo) = (dir.join(".a.tmp"), dir.join("a.txt"), dir.join("alvo"));
        std::fs::write(&tmp, b"novo").unwrap();
        std::fs::write(&alvo, b"alvo").unwrap();
        std::os::unix::fs::symlink(&alvo, &dest).unwrap();
        for substituir in [false, true] {
            assert!(finalizar_download(&tmp, &dest, substituir).is_err());
        }
        assert_eq!(std::fs::read(&alvo).unwrap(), b"alvo");
        assert!(std::fs::symlink_metadata(&dest)
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn destino_pasta_e_recusado() {
        let dir = pasta("pasta");
        let (tmp, dest) = (dir.join(".a.tmp"), dir.join("a"));
        std::fs::write(&tmp, b"novo").unwrap();
        std::fs::create_dir(&dest).unwrap();
        assert!(finalizar_download(&tmp, &dest, true).is_err());
        assert!(dest.is_dir());
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod testes_da_pasta_de_destino {
    use super::pasta_de_destino;

    #[test]
    fn destino_do_download_precisa_ser_absoluto() {
        assert!(pasta_de_destino("gdrive:pasta").is_err());
        assert!(pasta_de_destino("relativa/x").is_err());
        assert!(pasta_de_destino(std::env::temp_dir().to_str().unwrap()).is_ok());
    }
}

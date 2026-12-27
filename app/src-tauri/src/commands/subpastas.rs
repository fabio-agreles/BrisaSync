//! As subpastas do computador, para escolher o que fica fora de um backup antes
//! mesmo da primeira cópia. Só leitura, um nível por vez.
//!
//! Quem lista é o motor, não o app: os nomes saem como as regras da rodada os
//! comparam (há caracteres que ele troca), e ele não segue links.

use super::{AppError, AppResult, AppState, RemoteEntry};
use serde_json::{json, Value};
use std::time::Duration;
use tauri::State;

/// Um disco de rede que parou de responder não prende a janela.
const PRAZO: Duration = Duration::from_secs(20);

/// Caminho relativo à pasta, sem sair dela: `""` é a própria.
fn dentro_da_pasta(sub: &str) -> bool {
    sub.is_empty()
        || sub
            .split('/')
            .all(|parte| !matches!(parte, "" | "." | ".."))
}

pub(super) async fn listar(state: &AppState, id: &str, sub: &str) -> AppResult<Vec<RemoteEntry>> {
    let raiz = {
        let perfis = state.profiles.lock().await;
        perfis
            .iter()
            .find(|perfil| perfil.id == id)
            .map(|perfil| perfil.local_path.clone())
    };
    let Some(raiz) = raiz.filter(|_| dentro_da_pasta(sub)) else {
        return Err(AppError::new(crate::idioma::texto(
            "esta pasta não está mais no BrisaSync",
            "this folder is no longer in BrisaSync",
        )));
    };
    state.rclone.ensure().await?;
    let pedido = json!({
        "fs": raiz,
        "remote": sub,
        "opt": { "recurse": false, "dirsOnly": true, "noModTime": true, "noMimeType": true }
    });
    let resposta = state
        .rclone
        .call("operations/list", pedido, PRAZO)
        .await
        .map_err(|erro| erro_da_lista(&raiz, &erro.message))?;
    let texto = |item: &Value, campo: &str| item[campo].as_str().unwrap_or_default().to_string();
    let mut pastas: Vec<RemoteEntry> = resposta["list"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["IsDir"].as_bool() == Some(true))
        .map(|item| RemoteEntry {
            name: texto(item, "Name"),
            path: texto(item, "Path"),
            size: 0,
            is_dir: true,
            modified: None,
        })
        .collect();
    pastas.sort_by_key(|pasta| pasta.name.to_lowercase());
    Ok(pastas)
}

fn erro_da_lista(raiz: &str, bruto: &str) -> AppError {
    eprintln!("subpastas: não foi possível listar: {bruto}");
    if bruto.contains("directory not found") {
        return AppError::new(crate::idioma::escolhe(
            format!("a pasta {raiz} não existe neste computador (disco desconectado?). Confira e tente de novo."),
            format!("the folder {raiz} does not exist on this computer (disk unplugged?). Check it and try again."),
        ));
    }
    AppError::new(crate::idioma::escolhe(
        format!("não foi possível ler a pasta {raiz}. Confira a permissão e, se for um disco externo ou de rede, se está conectado."),
        format!("could not read the folder {raiz}. Check its permission and, if it is an external or network disk, that it is connected."),
    ))
}

/// As subpastas de `path`, um caminho dentro da pasta do computador.
#[tauri::command]
pub async fn list_local_subfolders(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> AppResult<Vec<RemoteEntry>> {
    listar(&state, &id, &path).await
}

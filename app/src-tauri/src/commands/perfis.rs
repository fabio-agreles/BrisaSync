//! Pastas sincronizadas (perfis): criar, editar e remover.

use super::*;

#[tauri::command]
pub async fn list_profiles(state: State<'_, AppState>) -> AppResult<Vec<Profile>> {
    Ok(state.profiles.lock().await.clone())
}

#[tauri::command]
pub async fn create_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    input: NewProfile,
) -> AppResult<Profile> {
    let accounts = list_accounts_inner(&state).await?;
    if !accounts.iter().any(|account| account.name == input.account) {
        return Err(AppError::new("selecione uma conta conectada"));
    }
    if input.local_path.trim().is_empty() {
        return Err(AppError::new("escolha uma pasta local"));
    }

    std::fs::create_dir_all(&input.local_path).map_err(|error| {
        AppError::new(format!(
            "não foi possível criar a pasta local {}: {error}",
            input.local_path
        ))
    })?;

    let remote_path = input.remote_path.trim().trim_matches('/').to_string();
    let profile = Profile {
        id: new_id(),
        account: input.account,
        remote_path,
        local_path: input.local_path,
        enabled: input.enabled,
        resync_needed: true,
        last_sync: None,
        last_error: None,
        last_bytes: 0,
        excluded_folders: input.excluded_folders,
        sync_interval_min: None,
        filters_applied: None,
        deletes_blocked: false,
    };

    {
        let mut profiles = state.profiles.lock().await;
        profiles.push(profile.clone());
        state.save_profiles(&profiles);
    }

    state
        .push_activity(
            "info",
            crate::idioma::texto("Pasta adicionada", "Folder added"),
            &format!("{} → {}", profile.remote_path, profile.local_path),
            Some(&profile.id),
        )
        .await;
    let _ = app.emit("sync://changed", ());
    Ok(profile)
}

#[tauri::command]
pub async fn update_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    profile: Profile,
) -> AppResult<Profile> {
    let updated = {
        let mut profiles = state.profiles.lock().await;
        let stored = profiles
            .iter_mut()
            .find(|stored| stored.id == profile.id)
            .ok_or_else(|| AppError::new("pasta não encontrada"))?;

        let paths_changed = stored.remote_path != profile.remote_path
            || stored.local_path != profile.local_path
            || stored.account != profile.account
            || stored.excluded_folders != profile.excluded_folders;

        stored.account = profile.account;
        stored.remote_path = profile.remote_path.trim().trim_matches('/').to_string();
        stored.local_path = profile.local_path;
        stored.enabled = profile.enabled;
        stored.excluded_folders = profile.excluded_folders;
        if paths_changed {
            stored.resync_needed = true;
            stored.deletes_blocked = false;
            stored.last_sync = None;
            stored.last_error = None;
        }
        let updated = stored.clone();
        state.save_profiles(&profiles);
        updated
    };

    let _ = app.emit("sync://changed", ());
    Ok(updated)
}

#[tauri::command]
pub async fn delete_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    {
        let mut profiles = state.profiles.lock().await;
        profiles.retain(|profile| profile.id != id);
        state.save_profiles(&profiles);
    }
    let _ = app.emit("sync://changed", ());
    Ok(())
}

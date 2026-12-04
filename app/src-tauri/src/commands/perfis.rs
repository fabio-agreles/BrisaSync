//! Pastas sincronizadas (perfis): criar, editar e remover.

use super::*;

/// Caminho local resolvido (segue symlinks quando a pasta existe). Sem a pasta
/// no disco, cai para o caminho como foi digitado — melhor que recusar.
fn caminho_normalizado(p: &str) -> std::path::PathBuf {
    let pb = std::path::PathBuf::from(p);
    std::fs::canonicalize(&pb).unwrap_or(pb)
}

/// Dois caminhos locais colidem quando são o mesmo ou um está dentro do outro.
/// A comparação é por componente (`/a/bc` não "começa com" `/a/b`).
fn locais_se_sobrepoem(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b || a.starts_with(b) || b.starts_with(a)
}

/// Dois caminhos na nuvem (da mesma conta) colidem quando um é prefixo do
/// outro. A raiz (`""`) contém tudo.
fn remotos_se_sobrepoem(a: &str, b: &str) -> bool {
    let partes = |s: &str| -> Vec<String> {
        s.trim_matches('/')
            .split('/')
            .filter(|parte| !parte.is_empty())
            .map(str::to_string)
            .collect()
    };
    let a = partes(a);
    let b = partes(b);
    let n = a.len().min(b.len());
    a[..n] == b[..n]
}

/// Recusa uma pasta cujo lado local ou remoto se sobreponha ao de outra já
/// cadastrada. Sem isto, a mesma pasta local ligada a duas contas faria os
/// arquivos de uma viajarem para a outra (e as exclusões atravessarem os pares).
async fn validar_sem_sobreposicao(
    state: &AppState,
    id_proprio: Option<&str>,
    account: &str,
    remote_path: &str,
    local_path: &str,
) -> AppResult<()> {
    let local_novo = caminho_normalizado(local_path);
    let profiles = state.profiles.lock().await;
    for outro in profiles.iter() {
        if id_proprio == Some(outro.id.as_str()) {
            continue;
        }
        if locais_se_sobrepoem(&local_novo, &caminho_normalizado(&outro.local_path)) {
            return Err(AppError::new(
                "esta pasta local já está em outra sincronização (ela contém ou está dentro da pasta de outra). Escolha uma pasta que não se sobreponha.",
            ));
        }
        if outro.account == account && remotos_se_sobrepoem(remote_path, &outro.remote_path) {
            return Err(AppError::new(
                "este caminho na nuvem se sobrepõe ao de outra pasta da mesma conta. Escolha outro caminho.",
            ));
        }
    }
    Ok(())
}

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

    validar_pasta_local_permitida(&state, &input.local_path).await?;
    let remote_path = input.remote_path.trim().trim_matches('/').to_string();
    super::sincronia::validar_tamanho_da_sessao(
        &format!("{}:{}", input.account, remote_path),
        &input.local_path,
    )?;
    validar_sem_sobreposicao(
        &state,
        None,
        &input.account,
        &remote_path,
        &input.local_path,
    )
    .await?;

    // Só depois das validações: recusar por sobreposição não pode deixar uma
    // pasta criada para trás.
    std::fs::create_dir_all(&input.local_path).map_err(|error| {
        AppError::new(format!(
            "não foi possível criar a pasta local {}: {error}",
            input.local_path
        ))
    })?;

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
        // Grava primeiro e só então troca a lista em memória: se o disco
        // recusar, o agendador não pode enxergar uma pasta que não existe.
        let mut profiles = state.profiles.lock().await;
        let mut nova = profiles.clone();
        nova.push(profile.clone());
        state.save_profiles(&nova)?;
        *profiles = nova;
    }

    state
        .push_activity(
            "info",
            crate::idioma::texto("Pasta adicionada", "Folder added"),
            &format!("{} → {}", profile.remote_path, profile.local_path),
            Some(profile.id.as_str()),
        )
        .await;
    let _ = app.emit("sync://changed", ());
    Ok(profile)
}

/// Compara os caminhos (remoto já normalizado e local) do cadastro com os
/// recebidos. O remoto guardado também é normalizado, para que barras nas
/// pontas não contem como mudança e forcem uma ressincronização à toa.
pub(crate) fn caminhos_mudaram(guardado: &Profile, novo: &Profile, remote_norm: &str) -> bool {
    guardado.remote_path.trim().trim_matches('/') != remote_norm
        || guardado.local_path != novo.local_path
}

/// Copia para o cadastro os campos editáveis e devolve se conta, caminhos ou
/// pastas excluídas mudaram (o que pede ressincronização).
pub(crate) fn aplicar_edicao(stored: &mut Profile, profile: Profile, remote_norm: &str) -> bool {
    // Mesma comparação do início: `"Docs"` e `"/Docs/"` são o mesmo lugar.
    let paths_changed = caminhos_mudaram(stored, &profile, remote_norm)
        || stored.account != profile.account
        || stored.excluded_folders != profile.excluded_folders;
    // `last_sync` diz se a pasta *local* já sincronizou: é o que impede recriar
    // vazia uma pasta que sumiu (disco desconectado) e o que mantém a conferência
    // dos lados no resync. Só uma pasta local nova volta a "nunca sincronizou";
    // trocar conta, remoto ou excluídas pede resync, mas a local é a mesma.
    let local_mudou = stored.local_path != profile.local_path;

    stored.account = profile.account;
    stored.remote_path = remote_norm.to_string();
    stored.local_path = profile.local_path;
    stored.enabled = profile.enabled;
    stored.excluded_folders = profile.excluded_folders;
    stored.sync_interval_min = profile.sync_interval_min;
    if paths_changed {
        stored.resync_needed = true;
        stored.deletes_blocked = false;
        stored.last_error = None;
        if local_mudou {
            stored.last_sync = None;
        }
    }
    paths_changed
}

#[tauri::command]
pub async fn update_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    profile: Profile,
) -> AppResult<Profile> {
    let remote_norm = profile.remote_path.trim().trim_matches('/').to_string();

    // Só revalida sobreposição quando conta/caminhos mudaram: alternar "ativada"
    // ou ajustar o intervalo de uma pasta que já existe não deve esbarrar numa
    // sobreposição herdada de dados antigos.
    let revalidar = {
        let profiles = state.profiles.lock().await;
        let stored = profiles
            .iter()
            .find(|stored| stored.id == profile.id)
            .ok_or_else(|| AppError::new("pasta não encontrada"))?;
        stored.account != profile.account || caminhos_mudaram(stored, &profile, &remote_norm)
    };
    if revalidar {
        validar_pasta_local_permitida(&state, &profile.local_path).await?;
        super::sincronia::validar_tamanho_da_sessao(
            &format!("{}:{}", profile.account, remote_norm),
            &profile.local_path,
        )?;
        validar_sem_sobreposicao(
            &state,
            Some(profile.id.as_str()),
            &profile.account,
            &remote_norm,
            &profile.local_path,
        )
        .await?;
    }

    let (updated, desativou, mudou) = {
        let mut profiles = state.profiles.lock().await;
        // Edita uma cópia e grava; a memória só muda se o disco aceitar.
        let mut nova = profiles.clone();
        let stored = nova
            .iter_mut()
            .find(|stored| stored.id == profile.id)
            .ok_or_else(|| AppError::new("pasta não encontrada"))?;

        let estava_ativa = stored.enabled;
        let paths_changed = aplicar_edicao(stored, profile, &remote_norm);
        let updated = stored.clone();
        state.save_profiles(&nova)?;
        *profiles = nova;
        let desativou = estava_ativa && !updated.enabled;
        (updated, desativou, paths_changed)
    };

    // Desativar precisa parar o que já está em andamento — mudar `enabled` no
    // cadastro, por si, não interrompe o bisync em curso. O mesmo vale para
    // conta, caminhos e pastas excluídas: a rodada em curso é da configuração
    // antiga.
    if desativou || mudou {
        let falhas = stop_profile_jobs(&state, &updated.id).await;
        super::sincronia::avisar_parada_pendente(&state, falhas, Some(&updated.id)).await;
    }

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
        let mut nova = profiles.clone();
        nova.retain(|profile| profile.id != id);
        state.save_profiles(&nova)?;
        *profiles = nova;
    }
    // O cadastro sumiu; agora interrompe a sincronização que porventura esteja
    // rodando para essa pasta, senão o rclone continuaria enviando arquivos.
    let falhas = stop_profile_jobs(&state, &id).await;
    super::sincronia::avisar_parada_pendente(&state, falhas, None).await;
    let _ = app.emit("sync://changed", ());
    Ok(())
}

#[cfg(test)]
mod testes_caminhos {
    use super::*;

    fn perfil(remote: &str, local: &str) -> Profile {
        Profile {
            id: "p".into(),
            account: "A".into(),
            remote_path: remote.into(),
            local_path: local.into(),
            enabled: true,
            resync_needed: false,
            last_sync: None,
            last_error: None,
            last_bytes: 0,
            excluded_folders: vec![],
            sync_interval_min: None,
            filters_applied: None,
            deletes_blocked: false,
        }
    }

    #[test]
    fn barras_nas_pontas_nao_contam_como_mudanca() {
        let guardado = perfil("Docs", "/home/a");
        let novo = perfil("/Docs/", "/home/a");
        assert!(!caminhos_mudaram(&guardado, &novo, "Docs"));
        let outro = perfil("Fotos", "/home/a");
        assert!(caminhos_mudaram(&guardado, &outro, "Fotos"));
        let local = perfil("Docs", "/home/b");
        assert!(caminhos_mudaram(&guardado, &local, "Docs"));
    }

    #[test]
    fn editar_so_as_excluidas_mantem_a_ultima_sincronizacao() {
        let mut guardado = perfil("Docs", "/home/a");
        guardado.last_sync = Some(123);
        let mut novo = perfil("Docs", "/home/a");
        novo.excluded_folders = vec!["Fotos".into()];
        assert!(aplicar_edicao(&mut guardado, novo, "Docs"));
        assert_eq!(guardado.last_sync, Some(123));
        assert!(guardado.resync_needed);
        assert_eq!(guardado.excluded_folders, vec!["Fotos".to_string()]);
    }

    #[test]
    fn trocar_conta_ou_remoto_mantem_a_ultima_sincronizacao() {
        let mut guardado = perfil("Docs", "/home/a");
        guardado.last_sync = Some(123);
        let mut novo = perfil("Fotos", "/home/a");
        novo.account = "B".into();
        assert!(aplicar_edicao(&mut guardado, novo, "Fotos"));
        assert_eq!(guardado.last_sync, Some(123));
        assert!(guardado.resync_needed);
    }

    #[test]
    fn trocar_a_pasta_local_zera_a_ultima_sincronizacao() {
        let mut guardado = perfil("Docs", "/home/a");
        guardado.last_sync = Some(123);
        assert!(aplicar_edicao(
            &mut guardado,
            perfil("Docs", "/home/b"),
            "Docs"
        ));
        assert_eq!(guardado.last_sync, None);
        assert!(guardado.resync_needed);
    }

    #[test]
    fn so_ativar_nao_muda_nada_da_sincronizacao() {
        let mut guardado = perfil("Docs", "/home/a");
        guardado.last_sync = Some(123);
        let mut novo = perfil("Docs", "/home/a");
        novo.enabled = false;
        assert!(!aplicar_edicao(&mut guardado, novo, "Docs"));
        assert_eq!(guardado.last_sync, Some(123));
        assert!(!guardado.resync_needed);
        assert!(!guardado.enabled);
    }
}

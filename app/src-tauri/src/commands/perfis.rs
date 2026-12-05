//! Pastas sincronizadas (perfis): criar, editar e remover.

use super::*;

/// Tira o prefixo `\\?\` de um caminho de unidade (`\\?\C:\x` vira `C:\x`).
/// Caminhos UNC estendidos (`\\?\UNC\...`) e comuns ficam como estão. Função
/// pura para testar em qualquer plataforma.
fn sem_prefixo_extendido(p: std::path::PathBuf) -> std::path::PathBuf {
    let texto = p.to_string_lossy();
    if let Some(resto) = texto.strip_prefix(r"\\?\") {
        let mut chars = resto.chars();
        if chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.next() == Some(':') {
            return std::path::PathBuf::from(resto);
        }
    }
    p
}

/// Caminho local resolvido: segue symlinks e `..` do ancestral existente mais
/// longo, mesmo que a pasta em si ainda não exista (uma pasta nova dentro de
/// outra já cadastrada tem de colidir). No Windows, o `\\?\C:\` do
/// `canonicalize` é removido para que caminhos existentes e novos comparem
/// na mesma forma.
fn caminho_normalizado(p: &str) -> std::path::PathBuf {
    let resolvido = super::sincronia::canonico_com_ancestral(std::path::Path::new(p));
    if cfg!(windows) {
        sem_prefixo_extendido(resolvido)
    } else {
        resolvido
    }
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
/// Síncrona: quem chama a executa sob o mesmo lock que grava a lista, para que
/// duas criações simultâneas não passem juntas pela validação.
fn validar_sem_sobreposicao_em(
    profiles: &[Profile],
    id_proprio: Option<&str>,
    account: &str,
    remote_path: &str,
    local_path: &str,
) -> AppResult<()> {
    let local_novo = caminho_normalizado(local_path);
    for outro in profiles {
        if id_proprio == Some(outro.id.as_str()) {
            continue;
        }
        if locais_se_sobrepoem(&local_novo, &caminho_normalizado(&outro.local_path)) {
            return Err(AppError::new(
                crate::idioma::texto("esta pasta local já está em outra sincronização (ela contém ou está dentro da pasta de outra). Escolha uma pasta que não se sobreponha.", "this local folder is already in another sync (it contains or is inside another's folder). Choose a folder that does not overlap."),
            ));
        }
        if outro.account == account && remotos_se_sobrepoem(remote_path, &outro.remote_path) {
            return Err(AppError::new(
                crate::idioma::texto("este caminho na nuvem se sobrepõe ao de outra pasta da mesma conta. Escolha outro caminho.", "this cloud path overlaps another folder of the same account. Choose a different path."),
            ));
        }
    }
    Ok(())
}

/// Validações de uma edição que não dependem das outras pastas: caminho local
/// preenchido e, quando `contas` é `Some`, conta ainda conectada.
fn validar_edicao(profile: &Profile, contas: Option<&[String]>) -> AppResult<()> {
    if profile.local_path.trim().is_empty() {
        return Err(AppError::new(crate::idioma::texto(
            "escolha uma pasta local",
            "choose a local folder",
        )));
    }
    if contas.is_some_and(|contas| !contas.contains(&profile.account)) {
        return Err(AppError::new(crate::idioma::texto(
            "selecione uma conta conectada",
            "select a connected account",
        )));
    }
    Ok(())
}

/// A conta só precisa existir quando a edição troca de conta ou liga a pasta.
/// Desativar ou mudar o intervalo tem de funcionar mesmo com a conta sumida do
/// rclone.conf ou com o rclone indisponível.
fn precisa_conferir_conta(guardado: &Profile, novo: &Profile) -> bool {
    guardado.account != novo.account || (!guardado.enabled && novo.enabled)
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
        return Err(AppError::new(crate::idioma::texto(
            "selecione uma conta conectada",
            "select a connected account",
        )));
    }
    if input.local_path.trim().is_empty() {
        return Err(AppError::new(crate::idioma::texto(
            "escolha uma pasta local",
            "choose a local folder",
        )));
    }

    validar_pasta_local_permitida(&state, &input.local_path).await?;
    let remote_path = input.remote_path.trim().trim_matches('/').to_string();
    super::sincronia::validar_tamanho_da_sessao(
        &format!("{}:{}", input.account, remote_path),
        &input.local_path,
    )?;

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
        // Validação e gravação sob o mesmo lock: duas criações simultâneas não
        // passam juntas pela checagem de sobreposição.
        let mut profiles = state.profiles.lock().await;
        validar_sem_sobreposicao_em(
            &profiles,
            None,
            &profile.account,
            &profile.remote_path,
            &profile.local_path,
        )?;
        // Só depois da validação: recusar por sobreposição não pode deixar uma
        // pasta criada para trás.
        std::fs::create_dir_all(&profile.local_path).map_err(|error| {
            AppError::new(crate::idioma::escolhe(
                format!(
                    "não foi possível criar a pasta local {}: {error}",
                    profile.local_path
                ),
                format!(
                    "could not create the local folder {}: {error}",
                    profile.local_path
                ),
            ))
        })?;
        // Grava primeiro e só então troca a lista em memória: se o disco
        // recusar, o agendador não pode enxergar uma pasta que não existe.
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
    let (revalidar, conferir_conta) = {
        let profiles = state.profiles.lock().await;
        let stored = profiles
            .iter()
            .find(|stored| stored.id == profile.id)
            .ok_or_else(|| {
                AppError::new(crate::idioma::texto(
                    "pasta não encontrada",
                    "folder not found",
                ))
            })?;
        (
            stored.account != profile.account || caminhos_mudaram(stored, &profile, &remote_norm),
            precisa_conferir_conta(stored, &profile),
        )
    };
    // Chama o rclone: tem de vir antes de segurar o lock que grava.
    let contas: Option<Vec<String>> = if conferir_conta {
        Some(
            list_accounts_inner(&state)
                .await?
                .into_iter()
                .map(|conta| conta.name)
                .collect(),
        )
    } else {
        None
    };
    validar_edicao(&profile, contas.as_deref())?;
    if revalidar {
        validar_pasta_local_permitida(&state, &profile.local_path).await?;
        super::sincronia::validar_tamanho_da_sessao(
            &format!("{}:{}", profile.account, remote_norm),
            &profile.local_path,
        )?;
    }

    let (updated, desativou, mudou) = {
        let mut profiles = state.profiles.lock().await;
        // A sobreposição é conferida sob o lock que grava, contra a lista atual.
        if revalidar {
            validar_sem_sobreposicao_em(
                &profiles,
                Some(profile.id.as_str()),
                &profile.account,
                &remote_norm,
                &profile.local_path,
            )?;
        }
        // Edita uma cópia e grava; a memória só muda se o disco aceitar.
        let mut nova = profiles.clone();
        let stored = nova
            .iter_mut()
            .find(|stored| stored.id == profile.id)
            .ok_or_else(|| {
                AppError::new(crate::idioma::texto(
                    "pasta não encontrada",
                    "folder not found",
                ))
            })?;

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

/// Tira a pasta `id` da lista e devolve a conta dela (`None` se não existia).
fn tirar_perfil(lista: &mut Vec<Profile>, id: &str) -> Option<String> {
    let conta = lista.iter().find(|p| p.id == id).map(|p| p.account.clone());
    lista.retain(|p| p.id != id);
    conta
}

#[tauri::command]
pub async fn delete_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    let conta = {
        let mut profiles = state.profiles.lock().await;
        let mut nova = profiles.clone();
        let conta = tirar_perfil(&mut nova, &id);
        state.save_profiles(&nova)?;
        *profiles = nova;
        conta
    };
    // O cadastro sumiu; agora interrompe a sincronização que porventura esteja
    // rodando para essa pasta, senão o rclone continuaria enviando arquivos.
    let falhas = stop_profile_jobs(&state, &id).await;
    super::sincronia::avisar_parada_pendente(&state, falhas, None).await;
    // Sem o cadastro nada mais poda a lixeira dela: limpa na nuvem e no disco,
    // só depois de parar os jobs (não disputa com o bisync) e em tarefa própria.
    // Se algum job não parou, ele ainda pode estar escrevendo na lixeira: não
    // a apaga por baixo dele.
    if let (Some(conta), 0) = (conta, falhas) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            use tauri::Manager;
            let state = app.state::<AppState>();
            super::sincronia::podar_lixeira_inteira(&state, &conta, &id).await;
        });
    }
    let _ = app.emit("sync://changed", ());
    Ok(())
}

#[cfg(test)]
mod testes_caminhos {
    use super::*;

    #[test]
    fn tirar_perfil_devolve_a_conta_e_so_remove_o_id() {
        let mut a = perfil("r", "l");
        a.id = "a".into();
        a.account = "Conta1".into();
        let mut b = perfil("r", "l");
        b.id = "b".into();
        let mut lista = vec![a, b];
        assert_eq!(tirar_perfil(&mut lista, "a").as_deref(), Some("Conta1"));
        assert_eq!(lista.len(), 1);
        assert_eq!(tirar_perfil(&mut lista, "zzz"), None);
        assert_eq!(lista.len(), 1);
    }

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

    fn tmp_unico(nome: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "brisasync-perfis-{nome}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // Resolve o próprio /tmp (no macOS é symlink) para as asserções.
        std::fs::canonicalize(&dir).unwrap()
    }

    fn norm(p: &std::path::Path) -> std::path::PathBuf {
        caminho_normalizado(&p.to_string_lossy())
    }

    #[test]
    fn subpasta_inexistente_de_pasta_existente_colide() {
        let tmp = tmp_unico("subinex");
        std::fs::create_dir_all(tmp.join("docs")).unwrap();
        let nova = norm(&tmp.join("docs").join("sub_inexistente"));
        let docs = norm(&tmp.join("docs"));
        assert!(nova.starts_with(&docs));
        assert!(locais_se_sobrepoem(&nova, &docs));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_no_ancestral_colide() {
        let tmp = tmp_unico("symlink");
        std::fs::create_dir_all(tmp.join("docs")).unwrap();
        std::os::unix::fs::symlink(tmp.join("docs"), tmp.join("atalho")).unwrap();
        let via_atalho = norm(&tmp.join("atalho").join("sub"));
        let docs = norm(&tmp.join("docs"));
        assert!(locais_se_sobrepoem(&via_atalho, &docs));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ponto_ponto_colide() {
        let tmp = tmp_unico("pontoponto");
        std::fs::create_dir_all(tmp.join("docs")).unwrap();
        let cru = tmp.join("x").join("..").join("docs").join("sub");
        let docs = norm(&tmp.join("docs"));
        assert!(locais_se_sobrepoem(&norm(&cru), &docs));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn tira_prefixo_extendido_do_windows_so_com_letra_de_unidade() {
        use std::path::PathBuf;
        assert_eq!(
            sem_prefixo_extendido(PathBuf::from(r"\\?\C:\Users\a")),
            PathBuf::from(r"C:\Users\a")
        );
        // UNC e caminhos comuns ficam como estão.
        let unc = PathBuf::from(r"\\?\UNC\srv\share");
        assert_eq!(sem_prefixo_extendido(unc.clone()), unc);
        let comum = PathBuf::from("/home/a");
        assert_eq!(sem_prefixo_extendido(comum.clone()), comum);
    }

    #[test]
    fn update_recusa_caminho_vazio_e_conta_inexistente() {
        let contas = vec!["A".to_string()];
        assert!(validar_edicao(&perfil("Docs", "/home/a"), Some(&contas)).is_ok());
        assert!(validar_edicao(&perfil("Docs", "  "), Some(&contas)).is_err());
        // Sem conferir contas, só o caminho vazio é recusado.
        assert!(validar_edicao(&perfil("Docs", "  "), None).is_err());
        assert!(validar_edicao(&perfil("Docs", "/home/a"), None).is_ok());
        let mut outra = perfil("Docs", "/home/a");
        outra.account = "Fantasma".into();
        assert!(validar_edicao(&outra, Some(&contas)).is_err());
    }

    #[test]
    fn so_confere_conta_ao_trocar_de_conta_ou_ligar_a_pasta() {
        let mut ativa = perfil("Docs", "/home/a");
        ativa.enabled = true;
        let mut desligada = ativa.clone();
        desligada.enabled = false;
        // Desativar: não confere.
        assert!(!precisa_conferir_conta(&ativa, &desligada));
        // Ligar: confere.
        assert!(precisa_conferir_conta(&desligada, &ativa));
        // Trocar de conta: confere.
        let mut outra = ativa.clone();
        outra.account = "B".into();
        assert!(precisa_conferir_conta(&ativa, &outra));
        // Só o intervalo: não confere.
        let mut intervalo = ativa.clone();
        intervalo.sync_interval_min = Some(30);
        assert!(!precisa_conferir_conta(&ativa, &intervalo));
    }
}

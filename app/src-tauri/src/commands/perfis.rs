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
pub(super) fn caminho_normalizado(p: &str) -> std::path::PathBuf {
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
/// outro. A raiz (`""`) contém tudo. Com `sem_diferenciar`, `Docs` e `docs`
/// são a mesma pasta (ver `nuvem_sem_diferenciar_maiusculas`).
pub(crate) fn remotos_se_sobrepoem(a: &str, b: &str, sem_diferenciar: bool) -> bool {
    let partes = |s: &str| -> Vec<String> {
        s.trim_matches('/')
            .split('/')
            .filter(|parte| !parte.is_empty())
            .map(|parte| {
                if sem_diferenciar {
                    parte.to_lowercase()
                } else {
                    parte.to_string()
                }
            })
            .collect()
    };
    let a = partes(a);
    let b = partes(b);
    let n = a.len().min(b.len());
    a[..n] == b[..n]
}

/// OneDrive e Dropbox não diferenciam maiúsculas nos nomes; Drive e Nextcloud
/// diferenciam. Provedor ainda não lido (`None`): na dúvida, não diferencia —
/// recusar à toa é melhor que deixar duas pastas do app na mesma pasta.
pub(crate) fn nuvem_sem_diferenciar_maiusculas(provedor: Option<&str>) -> bool {
    !matches!(provedor, Some("drive" | "nextcloud"))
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
    provedor: Option<&str>,
    remote_path: &str,
    local_path: &str,
) -> AppResult<()> {
    recusar_dentro_da_lixeira(remote_path)?;
    let local_novo = caminho_normalizado(local_path);
    let sem_diferenciar = nuvem_sem_diferenciar_maiusculas(provedor);
    for outro in profiles {
        if id_proprio == Some(outro.id.as_str()) {
            continue;
        }
        recusar_sobreposicao(
            (account, remote_path, &local_novo),
            outro,
            &caminho_normalizado(&outro.local_path),
            sem_diferenciar,
        )?;
    }
    Ok(())
}

/// A pasta nova (conta, caminho na nuvem e local já normalizado) contra uma que
/// já existe. `local_do_outro` vem normalizado de quem chama, que assim lê o
/// disco uma vez por pasta.
pub(super) fn recusar_sobreposicao(
    (account, remote_path, local): (&str, &str, &std::path::Path),
    outro: &Profile,
    local_do_outro: &std::path::Path,
    sem_diferenciar: bool,
) -> AppResult<()> {
    if locais_se_sobrepoem(local, local_do_outro) {
        return Err(AppError::new(
            crate::idioma::texto("esta pasta local já está em outra sincronização (ela contém ou está dentro da pasta de outra). Escolha uma pasta que não se sobreponha.", "this local folder is already in another sync (it contains or is inside another's folder). Choose a folder that does not overlap."),
        ));
    }
    if outro.account == account
        && remotos_se_sobrepoem(remote_path, &outro.remote_path, sem_diferenciar)
    {
        return Err(AppError::new(
            crate::idioma::texto("este caminho na nuvem se sobrepõe ao de outra pasta da mesma conta. Escolha outro caminho.", "this cloud path overlaps another folder of the same account. Choose a different path."),
        ));
    }
    Ok(())
}

/// A lixeira do app na nuvem não serve de pasta: a limpeza de 30 dias apagaria o
/// que estivesse nela.
pub(super) fn recusar_dentro_da_lixeira(remote_path: &str) -> AppResult<()> {
    let raiz = remote_path.trim().trim_start_matches('/').split('/').next();
    if !raiz.is_some_and(|raiz| raiz.eq_ignore_ascii_case(".brisasync-lixeira")) {
        return Ok(());
    }
    Err(AppError::new(crate::idioma::texto(
        "esta pasta é a lixeira na nuvem do BrisaSync, que apaga sozinha o que tem mais de 30 dias. Escolha outra.",
        "this folder is the BrisaSync cloud trash, which deletes anything older than 30 days on its own. Choose another one.",
    )))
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

/// Código da edição que tenta trocar o modo da pasta.
pub(crate) const MODO_FIXO: &str = "modo_fixo";

/// O modo é escolhido na criação e não muda depois.
fn recusar_troca_de_modo(guardado: &Profile, novo: &Profile) -> AppResult<()> {
    if guardado.modo == novo.modo {
        return Ok(());
    }
    Err(AppError::com_codigo(
        MODO_FIXO,
        crate::idioma::texto(
            "o modo da pasta não muda depois de criada; remova a pasta e adicione de novo com o outro modo",
            "a folder's mode can't change after it is created; remove the folder and add it again with the other mode",
        ),
    ))
}

/// Confere uma pasta que está sendo ligada contra as outras ligadas: um backup
/// nunca roda sobreposto a outra pasta. A sobreposição herdada entre duas de
/// dois sentidos continua sem barrar o interruptor (ver `update_profile`).
pub(super) fn validar_ao_ligar(
    perfis: &[Profile],
    profile: &Profile,
    provedor: Option<&str>,
) -> AppResult<()> {
    if matches!(profile.modo, Modo::Desconhecido(_)) {
        return Err(super::sincronia::erro_modo_desconhecido());
    }
    let ligadas: Vec<Profile> = perfis
        .iter()
        .filter(|outro| {
            outro.enabled
                && (outro.modo != Modo::DoisSentidos || profile.modo != Modo::DoisSentidos)
        })
        .cloned()
        .collect();
    validar_sem_sobreposicao_em(
        &ligadas,
        Some(&profile.id),
        &profile.account,
        provedor,
        &profile.remote_path,
        &profile.local_path,
    )
}

/// Ao abrir o app, desativa o que não pode rodar e devolve um aviso para cada
/// pasta desativada: modo desconhecido, e backup sobreposto a outra pasta ligada
/// (criada na 1.2.1, que não vê os backups, ou à mão). O provedor ainda não foi
/// lido: aqui só vale a sobreposição certa em qualquer um. `Docs` e `docs`, que
/// são duas pastas no Drive, são conferidas na rodada (`backup::iniciar`).
pub(crate) fn desativar_ao_abrir(perfis: &mut [Profile]) -> Vec<String> {
    let mut avisos = Vec::new();
    for profile in perfis.iter_mut() {
        if profile.enabled && matches!(profile.modo, Modo::Desconhecido(_)) {
            profile.enabled = false;
            avisos.push(aviso_de_desativada(
                profile,
                &super::sincronia::erro_modo_desconhecido(),
            ));
        }
    }
    for i in 0..perfis.len() {
        if !perfis[i].enabled || perfis[i].modo == Modo::DoisSentidos {
            continue;
        }
        if let Err(erro) = validar_ao_ligar(perfis, &perfis[i], Some("drive")) {
            perfis[i].enabled = false;
            avisos.push(aviso_de_desativada(&perfis[i], &erro));
        }
    }
    avisos
}

fn aviso_de_desativada(profile: &Profile, motivo: &AppError) -> String {
    let (remoto, local) = (profile.remote(), &profile.local_path);
    crate::idioma::escolhe(
        format!("a pasta {remoto} → {local} foi desativada: {motivo}"),
        format!("the folder {remoto} → {local} was turned off: {motivo}"),
    )
}

#[tauri::command]
pub async fn list_profiles(state: State<'_, AppState>) -> AppResult<Vec<Profile>> {
    Ok(state.profiles.lock().await.clone())
}

/// Recusa uma pasta cuja conta não está (mais) conectada.
fn exigir_conta_conectada(contas: &[Account], conta: &str) -> AppResult<()> {
    if contas.iter().any(|account| account.name == conta) {
        return Ok(());
    }
    Err(AppError::new(crate::idioma::texto(
        "selecione uma conta conectada",
        "select a connected account",
    )))
}

fn criar_pasta_local(local: &str) -> AppResult<()> {
    std::fs::create_dir_all(local).map_err(|error| {
        AppError::new(crate::idioma::escolhe(
            format!("não foi possível criar a pasta local {local}: {error}"),
            format!("could not create the local folder {local}: {error}"),
        ))
    })
}

/// Um backup da nuvem que ainda não gravou nada na pasta do computador: nenhuma
/// rodada boa, e nenhuma chegou a pôr o `sinal`.
pub(super) fn nunca_recebeu(state: &AppState, profile: &Profile) -> bool {
    profile.modo == Modo::DaNuvem
        && profile.last_sync.is_none()
        && super::memoria::ler(&state.dir, &profile.id)
            .sinal
            .is_empty()
}

/// A pasta importada de outro computador é cadastrada sem ser criada no disco (ver
/// `portabilidade`), e a rodada de um backup nunca a cria: ausente, ela é um disco
/// desconectado (`backup::conferir_computador`). Quem cria, então, é o primeiro
/// ligar, e só o do backup que grava nela (ver `nunca_recebeu`).
async fn falta_criar_ao_ligar(
    state: &AppState,
    guardada: &Profile,
    nova: &Profile,
) -> AppResult<bool> {
    if guardada.enabled || !nova.enabled || !nunca_recebeu(state, guardada) {
        return Ok(false);
    }
    let local = std::path::PathBuf::from(&nova.local_path);
    super::sincronia::fora_do_executor(move || !local.exists()).await
}

/// Uma pasta que nunca sincronizou, com id próprio.
pub(super) fn pasta_nova(input: NewProfile) -> Profile {
    Profile {
        id: new_id(),
        account: input.account,
        remote_path: input.remote_path,
        local_path: input.local_path,
        enabled: input.enabled,
        resync_needed: !input.modo.e_backup(),
        last_sync: None,
        last_error: None,
        last_error_code: None,
        last_bytes: 0,
        excluded_folders: input.excluded_folders,
        sync_interval_min: None,
        filters_applied: None,
        deletes_blocked: false,
        itens_na_ultima_rodada: None,
        modo: input.modo,
        vazio_aceito: false,
    }
}

#[tauri::command]
pub async fn create_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    input: NewProfile,
) -> AppResult<Profile> {
    let accounts = list_accounts_inner(&state).await?;
    exigir_conta_conectada(&accounts, &input.account)?;
    let provedor = accounts
        .iter()
        .find(|account| account.name == input.account)
        .map(|account| account.provider.clone());
    if matches!(input.modo, Modo::Desconhecido(_)) {
        return Err(super::sincronia::erro_modo_desconhecido());
    }
    if input.local_path.trim().is_empty() {
        return Err(AppError::new(crate::idioma::texto(
            "escolha uma pasta local",
            "choose a local folder",
        )));
    }

    validar_pasta_local_permitida(&state, &input.local_path).await?;
    let remote_path = input.remote_path.trim().trim_matches('/').to_string();
    if !input.modo.e_backup() {
        super::sincronia::validar_tamanho_da_sessao(
            &format!("{}:{}", input.account, remote_path),
            &input.local_path,
        )?;
    }

    let profile = pasta_nova(NewProfile {
        remote_path,
        ..input
    });

    {
        // Validação e gravação sob o mesmo lock: duas criações simultâneas não
        // passam juntas pela checagem de sobreposição.
        let mut profiles = state.profiles.lock().await;
        // `delete_account` confere as pastas e apaga o remote segurando esta
        // mesma trava: relida aqui, a conta ou ainda existe (e a remoção vai
        // ver esta pasta) ou já sumiu (e a pasta é recusada). Sem isso a pasta
        // podia nascer apontando para uma conta apagada.
        let dump = dump_da_configuracao(&state).await?;
        exigir_conta_conectada(&contas_do_dump(dump), &profile.account)?;
        validar_sem_sobreposicao_em(
            &profiles,
            None,
            &profile.account,
            provedor.as_deref(),
            &profile.remote_path,
            &profile.local_path,
        )?;
        // Só depois da validação: recusar por sobreposição não pode deixar uma
        // pasta criada para trás.
        criar_pasta_local(&profile.local_path)?;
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
        // Um backup só roda de novo já no próximo tique (ver
        // `autosync::desde_a_ultima_rodada`).
        if stored.modo.e_backup() {
            stored.filters_applied = None;
        } else {
            stored.resync_needed = true;
        }
        stored.deletes_blocked = false;
        stored.vazio_aceito = false;
        stored.itens_na_ultima_rodada = None;
        stored.last_error = None;
        stored.last_error_code = None;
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
    let updated = editar_pasta(&state, profile, || list_accounts_inner(&state)).await?;
    let _ = app.emit("sync://changed", ());
    Ok(updated)
}

/// `update_profile` sem o Tauri. `ler_contas` só é chamada quando a edição troca
/// de conta ou liga a pasta.
pub(super) async fn editar_pasta<F>(
    state: &AppState,
    profile: Profile,
    ler_contas: impl FnOnce() -> F,
) -> AppResult<Profile>
where
    F: std::future::Future<Output = AppResult<Vec<Account>>>,
{
    let remote_norm = profile.remote_path.trim().trim_matches('/').to_string();

    // Só revalida sobreposição quando conta/caminhos mudaram: alternar "ativada"
    // ou ajustar o intervalo de uma pasta que já existe não deve esbarrar numa
    // sobreposição herdada de dados antigos.
    let (guardada, revalidar, conferir_conta, ligando) = {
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
        recusar_troca_de_modo(stored, &profile)?;
        (
            stored.clone(),
            stored.account != profile.account || caminhos_mudaram(stored, &profile, &remote_norm),
            precisa_conferir_conta(stored, &profile),
            !stored.enabled && profile.enabled,
        )
    };
    // Chama o rclone: tem de vir antes de segurar o lock que grava.
    let contas: Option<Vec<String>> = if conferir_conta {
        Some(
            ler_contas()
                .await?
                .into_iter()
                .map(|conta| conta.name)
                .collect(),
        )
    } else {
        None
    };
    validar_edicao(&profile, contas.as_deref())?;
    let criar = falta_criar_ao_ligar(state, &guardada, &profile).await?;
    // Criar a pasta é cadastrá-la: valem as recusas de `create_profile`.
    let revalidar = revalidar || criar;
    if revalidar {
        validar_pasta_local_permitida(state, &profile.local_path).await?;
        if !profile.modo.e_backup() {
            super::sincronia::validar_tamanho_da_sessao(
                &format!("{}:{}", profile.account, remote_norm),
                &profile.local_path,
            )?;
        }
    }
    // Provedor da conta, para comparar os caminhos na nuvem (ver
    // `nuvem_sem_diferenciar_maiusculas`). Sem a leitura em memória, relê as
    // contas; se nem assim, fica `None` e a comparação não diferencia.
    let provedor = if revalidar || ligando {
        super::provedor_da_conta(state, &profile.account).await
    } else {
        None
    };

    // Grava sob a trava de admissão (ver `AppState::admissao`): uma rodada em
    // admissão termina de registrar a tarefa antes, e a parada abaixo a vê.
    let mut lugar_antigo = String::new();
    let (updated, desativou, mudou) = state
        .editar_perfis(|nova| {
            // A sobreposição é conferida sob o lock que grava, contra a lista atual.
            if revalidar {
                validar_sem_sobreposicao_em(
                    nova,
                    Some(profile.id.as_str()),
                    &profile.account,
                    provedor.as_deref(),
                    &remote_norm,
                    &profile.local_path,
                )?;
            }
            if ligando {
                validar_ao_ligar(nova, &profile, provedor.as_deref())?;
            }
            if criar {
                criar_pasta_local(&profile.local_path)?;
            }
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
            lugar_antigo = stored.local_path.clone();
            let paths_changed = aplicar_edicao(stored, profile, &remote_norm);
            let updated = stored.clone();
            let desativou = estava_ativa && !updated.enabled;
            Ok((updated, desativou, paths_changed))
        })
        .await?;

    // Desativar precisa parar o que já está em andamento — mudar `enabled` no
    // cadastro, por si, não interrompe o bisync em curso. O mesmo vale para
    // conta, caminhos e pastas excluídas: a rodada em curso é da configuração
    // antiga.
    if desativou || mudou {
        let falhas = stop_profile_jobs(state, &updated.id).await;
        if mudou {
            super::listas::esquecer_marca(&state.dir, &updated.id);
            if updated.local_path == lugar_antigo {
                super::memoria::esquecer_rodadas(&state.dir, &updated.id);
            } else {
                super::memoria::esquecer(&state.dir, &updated.id);
            }
        }
        tirar_sinal_antigo(state, &updated, &lugar_antigo).await;
        super::sincronia::avisar_parada_pendente(state, falhas, Some(&updated.id)).await;
    }

    Ok(updated)
}

/// A pasta do computador mudou de lugar: o sinal sai do antigo. Com uma devolução
/// pendente é ela que o tira, no fim, porque ainda vai gravar lá.
pub(super) async fn tirar_sinal_antigo(state: &AppState, atual: &Profile, antigo: &str) {
    let pendentes = super::devolucao::pastas_com_devolucao(&state.dir);
    if atual.local_path != antigo && !pendentes.contains(&atual.id) {
        super::sinal::tirar_de(&atual.modo, antigo, &atual.id).await;
    }
}

#[tauri::command]
pub async fn delete_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    remover_pasta(&state, &id).await?;
    let _ = app.emit("sync://changed", ());
    Ok(())
}

/// `delete_profile` sem o Tauri.
pub(super) async fn remover_pasta(state: &AppState, id: &str) -> AppResult<()> {
    devolver_antes_de_remover(state, id).await?;
    let removida = {
        let perfis = state.profiles.lock().await;
        perfis.iter().find(|perfil| perfil.id == id).cloned()
    };
    state
        .editar_perfis(|nova| {
            nova.retain(|profile| profile.id != id);
            Ok(())
        })
        .await?;
    // O cadastro sumiu; agora interrompe a sincronização que porventura esteja
    // rodando para essa pasta, senão o rclone continuaria enviando arquivos.
    let falhas = stop_profile_jobs(state, id).await;
    // Uma rodada pode ter começado entre a devolução e a remoção.
    super::devolucao::devolver_ou_avisar(state, id).await;
    if let Some(removida) = removida {
        super::sinal::tirar_de(&removida.modo, &removida.local_path, id).await;
    }
    super::descartar_guarda(&state.dir, id);
    super::listas::esquecer_marca(&state.dir, id);
    super::memoria::esquecer(&state.dir, id);
    super::sincronia::avisar_parada_pendente(state, falhas, None).await;
    // A lixeira dela (no disco e na nuvem) não some na hora: expira em 30
    // dias pela faxina diária, como a de qualquer pasta. Remover por engano
    // ainda deixa as versões guardadas recuperáveis.
    Ok(())
}

/// Um backup interrompido pode dever arquivos ao destino: a pasta é desativada,
/// a cópia em curso para e o que falta volta (ou a pessoa é avisada) antes de o
/// cadastro sumir.
async fn devolver_antes_de_remover(state: &AppState, id: &str) -> AppResult<()> {
    if !super::devolucao::pastas_com_devolucao(&state.dir).contains(&id.to_string()) {
        return Ok(());
    }
    // Devolver religaria o motor que a atualização vai trocar.
    if state.em_manutencao.load(Ordering::SeqCst) {
        return Err(AppError::new(crate::idioma::texto(
            "o app está atualizando ou fechando; remova a pasta depois",
            "the app is updating or closing; remove the folder later",
        )));
    }
    state
        .editar_perfis(|nova| {
            if let Some(profile) = nova.iter_mut().find(|profile| profile.id == id) {
                profile.enabled = false;
            }
            Ok(())
        })
        .await?;
    stop_profile_jobs(state, id).await;
    super::devolucao::devolver_ou_avisar(state, id).await;
    Ok(())
}

#[cfg(test)]
mod testes_caminhos {
    use super::*;

    /// A conta é conferida de novo sob a trava de `profiles`, com a lista
    /// relida: uma conta apagada no meio da criação recusa a pasta.
    #[test]
    fn pasta_exige_conta_ainda_conectada() {
        let conta = |nome: &str| crate::models::Account {
            name: nome.into(),
            provider: "drive".into(),
            label: "Google Drive".into(),
            client_origem: "rclone".into(),
        };
        assert!(exigir_conta_conectada(&[conta("A"), conta("B")], "A").is_ok());
        assert!(exigir_conta_conectada(&[conta("B")], "A").is_err());
        assert!(exigir_conta_conectada(&[], "A").is_err());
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
            last_error_code: None,
            last_bytes: 0,
            excluded_folders: vec![],
            sync_interval_min: None,
            filters_applied: None,
            deletes_blocked: false,
            itens_na_ultima_rodada: None,
            modo: Default::default(),
            vazio_aceito: false,
        }
    }

    /// No OneDrive e no Dropbox `Docs` e `docs` são a mesma pasta: duas pastas
    /// do app não podem apontar para ela. No Drive e no Nextcloud são duas.
    #[test]
    fn nuvem_sem_maiusculas_colide_no_onedrive_e_no_dropbox() {
        let existentes = vec![perfil("Docs/Sub", "/tmp/bs-n9-a")];
        for provedor in ["onedrive", "dropbox"] {
            for remoto in ["docs/sub", "DOCS", "docs/sub/mais"] {
                assert!(
                    validar_sem_sobreposicao_em(
                        &existentes,
                        None,
                        "A",
                        Some(provedor),
                        remoto,
                        "/tmp/bs-n9-b"
                    )
                    .is_err(),
                    "{provedor}: {remoto}"
                );
            }
        }
        for provedor in ["drive", "nextcloud"] {
            assert!(validar_sem_sobreposicao_em(
                &existentes,
                None,
                "A",
                Some(provedor),
                "docs/sub",
                "/tmp/bs-n9-b"
            )
            .is_ok());
        }
        // Provedor ainda desconhecido: na dúvida, colide.
        assert!(
            validar_sem_sobreposicao_em(&existentes, None, "A", None, "docs", "/tmp/bs-n9-b")
                .is_err()
        );
        assert!(remotos_se_sobrepoem("Docs", "Docs/x", false));
        assert!(!remotos_se_sobrepoem("Docs", "docs", false));
        assert!(remotos_se_sobrepoem("Ação", "AÇÃO/x", true));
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
    fn contagem_de_itens_vale_so_para_a_mesma_configuracao() {
        let mut guardado = perfil("Docs", "/tmp/a");
        guardado.itens_na_ultima_rodada = Some(900);
        let mut novo = perfil("Docs", "/tmp/a");
        novo.sync_interval_min = Some(15);
        assert!(!aplicar_edicao(&mut guardado, novo, "Docs"));
        assert_eq!(guardado.itens_na_ultima_rodada, Some(900));

        type Mudanca = fn(&mut Profile);
        let mudancas: [Mudanca; 4] = [
            |p| p.account = "outra".into(),
            |p| p.remote_path = "Fotos".into(),
            |p| p.local_path = "/tmp/b".into(),
            |p| p.excluded_folders = vec!["x".into()],
        ];
        for mudar in mudancas {
            guardado = perfil("Docs", "/tmp/a");
            guardado.itens_na_ultima_rodada = Some(900);
            let mut novo = guardado.clone();
            mudar(&mut novo);
            let remoto = novo.remote_path.clone();
            assert!(aplicar_edicao(&mut guardado, novo, &remoto));
            assert_eq!(guardado.itens_na_ultima_rodada, None);
        }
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

    #[test]
    fn modo_nao_muda_na_edicao() {
        let com = |modo: Modo| {
            let mut p = perfil("Docs", "/home/a");
            p.modo = modo;
            p
        };
        let futuro = || Modo::Desconhecido(json!("espelho"));
        let modos = [Modo::DoisSentidos, Modo::ParaNuvem, Modo::DaNuvem, futuro()];
        for guardado in &modos {
            for novo in &modos {
                let r = recusar_troca_de_modo(&com(guardado.clone()), &com(novo.clone()));
                if guardado == novo {
                    assert!(r.is_ok(), "{guardado:?}");
                } else {
                    let erro = r.expect_err("trocou o modo");
                    assert_eq!(erro.code.as_deref(), Some(MODO_FIXO));
                }
            }
            // Mesmo sem a recusa, a edição não copia o modo.
            let mut mantido = com(guardado.clone());
            aplicar_edicao(&mut mantido, com(Modo::DoisSentidos), "Docs");
            assert_eq!(&mantido.modo, guardado);
        }
    }

    /// `Docs` e `docs` são duas pastas no Drive e no Nextcloud: ao abrir, sem o
    /// provedor, só a sobreposição certa desativa o backup.
    #[test]
    fn abrir_nao_desativa_backup_que_so_difere_em_maiusculas() {
        let mut backup = perfil("Docs", "/tmp/bs-abrir-a");
        backup.id = "b".into();
        backup.modo = Modo::ParaNuvem;
        for (remoto, desativa) in [("docs", false), ("Docs/x", true)] {
            let mut outra = perfil(remoto, "/tmp/bs-abrir-b");
            outra.id = "o".into();
            let mut perfis = [backup.clone(), outra];
            assert_eq!(desativar_ao_abrir(&mut perfis).len(), usize::from(desativa));
            assert_eq!(perfis[0].enabled, !desativa, "{remoto}");
        }
    }

    /// Editar um backup não o põe à espera de uma ressincronização; ele só
    /// esquece as regras da última rodada, para rodar já.
    #[test]
    fn editar_backup_nao_pede_ressincronizacao() {
        let mut guardado = perfil("Docs", "/home/a");
        guardado.modo = Modo::DaNuvem;
        guardado.filters_applied = Some(String::new());
        let mut novo = guardado.clone();
        novo.excluded_folders = vec!["Fotos".into()];
        assert!(aplicar_edicao(&mut guardado, novo, "Docs"));
        assert!(!guardado.resync_needed && guardado.filters_applied.is_none());
    }

    #[test]
    fn modo_da_pasta_nova_vem_da_tela_e_o_padrao_e_dois_sentidos() {
        let nova = |modo: Value| {
            let mut v = json!({ "account": "A", "remotePath": "", "localPath": "/x" });
            if !modo.is_null() {
                v["modo"] = modo;
            }
            serde_json::from_value::<NewProfile>(v).unwrap().modo
        };
        assert_eq!(nova(Value::Null), Modo::DoisSentidos);
        assert_eq!(nova(json!("paraNuvem")), Modo::ParaNuvem);
        assert_eq!(nova(json!("daNuvem")), Modo::DaNuvem);
    }

    /// A sobreposição vale entre todos os modos.
    #[test]
    fn sobreposicao_e_proibida_em_todos_os_modos() {
        for modo in [Modo::DoisSentidos, Modo::ParaNuvem, Modo::DaNuvem] {
            let mut existente = perfil("Docs", "/tmp/bs-modo-a");
            existente.modo = modo;
            for (remoto, local) in [("Docs/x", "/tmp/bs-modo-b"), ("Y", "/tmp/bs-modo-a/x")] {
                assert!(validar_sem_sobreposicao_em(
                    std::slice::from_ref(&existente),
                    None,
                    "A",
                    Some("drive"),
                    remoto,
                    local
                )
                .is_err());
            }
        }
    }

    /// Um backup desativado por estar sobreposto (ver `desativar_ao_abrir`) não
    /// volta enquanto a outra pasta estiver ligada, nem o contrário. Entre duas
    /// pastas de dois sentidos, a sobreposição herdada segue como sempre foi.
    #[test]
    fn ligar_nao_deixa_um_backup_rodar_sobreposto() {
        let com = |id: &str, modo: Modo, ligada: bool| {
            let mut p = perfil("Docs", "/tmp/bs-ligar");
            p.id = id.into();
            p.modo = modo;
            p.enabled = ligada;
            p
        };
        let ligar = |alvo: Modo, outra: Modo, outra_ligada: bool| {
            let alvo = com("alvo", alvo, true);
            let perfis = [alvo.clone(), com("outra", outra, outra_ligada)];
            validar_ao_ligar(&perfis, &alvo, Some("drive")).is_ok()
        };
        assert!(!ligar(Modo::ParaNuvem, Modo::DoisSentidos, true));
        assert!(!ligar(Modo::DoisSentidos, Modo::DaNuvem, true));
        assert!(ligar(Modo::ParaNuvem, Modo::DoisSentidos, false));
        assert!(ligar(Modo::DoisSentidos, Modo::DoisSentidos, true));
        // De uma versão futura: nunca liga.
        let futuro = Modo::Desconhecido(json!("espelho"));
        assert!(!ligar(futuro, Modo::DoisSentidos, false));
    }
}

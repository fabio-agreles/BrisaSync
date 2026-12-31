//! Contas: conectar, desconectar, e-mails e cota de cada nuvem.

use super::*;

#[tauri::command]
pub async fn list_accounts(state: State<'_, AppState>) -> AppResult<Vec<Account>> {
    list_accounts_inner(&state).await
}

/// Parâmetros iniciais do `config/create`.
///
/// No Google Drive eles trocam o projeto OAuth usado na autorização: com
/// `client_id`/`client_secret` do usuário, a cota de “consultas por minuto” deixa
/// de ser a do projeto compartilhado do rclone (que vive estourada) e passa a ser
/// a de um projeto que só ele usa. A conta é autorizada de novo no navegador.
///
/// Precedência: credenciais do usuário (Ajustes → Avançado) > projeto do BrisaSync
/// embutido no build > projeto compartilhado do rclone.
pub(super) async fn parametros_do_provedor(state: &AppState, provider: &str) -> AppResult<Value> {
    if provider == "dropbox" {
        return parametros_do_dropbox(state).await;
    }
    if provider != "drive" {
        return Ok(json!({}));
    }

    let (id, secret) = {
        let settings = state.settings.lock().await;
        (
            settings.drive_client_id.trim().to_string(),
            settings.drive_client_secret.trim().to_string(),
        )
    };

    // Par do usuário incompleto é erro (ele começou a preencher e parou no meio);
    // par ausente cai para o projeto do BrisaSync, se o build tiver um.
    match (id.is_empty(), secret.is_empty()) {
        (true, true) => Ok(oauth::efetivas(("", "")).como_json()),
        (false, false) => {
            if !id.ends_with(oauth::SUFIXO_CLIENT_ID) {
                return Err(AppError::new(
                    crate::idioma::texto("o client_id do Google termina em .apps.googleusercontent.com — confira se colou o valor certo.", "the Google client_id ends in .apps.googleusercontent.com — check that you pasted the right value."),
                ));
            }
            Ok(json!({ "client_id": id, "client_secret": secret }))
        }
        _ => Err(AppError::new(
            crate::idioma::texto("preencha o client_id e o client_secret do Google — ou deixe os dois em branco para usar o projeto do BrisaSync.", "fill in the Google client_id and client_secret — or leave both blank to use the BrisaSync project."),
        )),
    }
}

/// App do Dropbox usado para conectar uma conta nova, com a mesma precedência do
/// Google: app do usuário (Ajustes → Avançado) > app do BrisaSync embutido no
/// build > app do rclone (objeto vazio: o rclone faz o login sozinho).
async fn parametros_do_dropbox(state: &AppState) -> AppResult<Value> {
    let (id, secret) = {
        let settings = state.settings.lock().await;
        (
            settings.dropbox_client_id.trim().to_string(),
            settings.dropbox_client_secret.trim().to_string(),
        )
    };

    match (id.is_empty(), secret.is_empty()) {
        (true, true) => Ok(crate::login_dropbox::efetivas(("", "")).como_json()),
        (false, false) => match crate::login_dropbox::par_valido(&id, &secret) {
            Some((id, secret)) => Ok(json!({ "client_id": id, "client_secret": secret })),
            None => Err(AppError::new(
                crate::idioma::texto("o app key e o app secret do Dropbox não podem ter espaços — confira se colou só os valores.", "the Dropbox app key and app secret cannot contain spaces — check that you pasted only the values."),
            )),
        },
        _ => Err(AppError::new(
            crate::idioma::texto("preencha o app key e o app secret do Dropbox — ou deixe os dois em branco para usar o app do BrisaSync.", "fill in the Dropbox app key and app secret — or leave both blank to use the BrisaSync app."),
        )),
    }
}

/// Diz qual projeto OAuth está em vigor, para a interface e para o suporte.
///
/// Nunca devolve o `client_secret`: só a origem e o `client_id` (público).
#[tauri::command]
pub async fn oauth_info(state: State<'_, AppState>) -> AppResult<OAuthInfo> {
    let (id, secret) = {
        let settings = state.settings.lock().await;
        (
            settings.drive_client_id.clone(),
            settings.drive_client_secret.clone(),
        )
    };
    let credenciais = oauth::efetivas((&id, &secret));
    let dropbox = {
        let settings = state.settings.lock().await;
        crate::login_dropbox::efetivas((
            &settings.dropbox_client_id,
            &settings.dropbox_client_secret,
        ))
    };
    Ok(OAuthInfo {
        fonte: credenciais.fonte.id().to_string(),
        client_id: credenciais.client_id,
        dropbox_fonte: dropbox.fonte.id().to_string(),
        dropbox_client_id: dropbox.client_id,
    })
}

pub(super) fn normalizar_url_nextcloud(raw_url: &str, user: &str) -> AppResult<String> {
    let trimmed = raw_url.trim().trim_end_matches('/');
    let eh_https = trimmed.starts_with("https://");
    let eh_http = trimmed.starts_with("http://");
    if !eh_https && !eh_http {
        return Err(AppError::new(crate::idioma::texto(
            "o endereço do Nextcloud precisa começar com https:// ou http://",
            "the Nextcloud address must start with https:// or http://",
        )));
    }
    // Por http:// o usuário e a senha de aplicativo trafegam em texto puro. Só
    // toleramos isso para um servidor na própria máquina (desenvolvimento);
    // qualquer outro endereço precisa de https://.
    if eh_http && !endereco_local(trimmed) {
        return Err(AppError::new(
            crate::idioma::texto("use https:// no endereço do Nextcloud: por http:// o usuário e a senha de aplicativo trafegam sem proteção. http:// só é aceito para um servidor local (localhost).", "use https:// in the Nextcloud address: over http:// the username and app password travel unprotected. http:// is only accepted for a local server (localhost)."),
        ));
    }
    if trimmed.contains("/remote.php/dav") {
        return Ok(trimmed.to_string());
    }
    let mut url = reqwest::Url::parse(trimmed).map_err(|_| {
        AppError::new(crate::idioma::texto(
            "o endereço do Nextcloud não é válido",
            "the Nextcloud address is not valid",
        ))
    })?;
    // O usuário vai como UM segmento do caminho: espaço, `#`, `?` e `/` são
    // codificados em vez de quebrar (ou redirecionar) o endereço.
    url.path_segments_mut()
        .map_err(|_| {
            AppError::new(crate::idioma::texto(
                "o endereço do Nextcloud não é válido",
                "the Nextcloud address is not valid",
            ))
        })?
        .pop_if_empty()
        .extend(["remote.php", "dav", "files", user.trim(), ""]);
    Ok(url.to_string())
}

/// `true` quando o host é a própria máquina — único caso em que http:// é
/// tolerado para o Nextcloud, já que o tráfego não sai do computador. Olha o
/// host de verdade (e recusa `usuario@`): `http://localhost:80@evil.com` aponta
/// para `evil.com`.
fn endereco_local(url: &str) -> bool {
    use reqwest::Url;
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    // `host_str` já vem normalizado pelo parser (`127.1` vira `127.0.0.1`).
    matches!(
        url.host_str().map(str::to_ascii_lowercase).as_deref(),
        Some("localhost" | "127.0.0.1" | "[::1]")
    )
}

/// Nome da conta nova. Nome digitado que já existe (de qualquer tipo) é
/// recusado; sem nome, gera "{base} {n}" pulando os que já estão em uso.
pub(crate) fn escolher_nome_da_conta(
    base: &str,
    pedido: &str,
    do_provedor: usize,
    todos: &[String],
) -> Result<String, AppError> {
    let ocupado = |nome: &str| todos.iter().any(|outro| outro == nome);
    if !pedido.is_empty() {
        if ocupado(pedido) {
            return Err(AppError::new(crate::idioma::escolhe(
                format!("já existe uma conta chamada \"{pedido}\""),
                format!("an account named \"{pedido}\" already exists"),
            )));
        }
        return Ok(pedido.to_string());
    }
    let mut index = do_provedor + 1;
    let mut candidato = format!("{base} {index}");
    while ocupado(&candidato) {
        index += 1;
        candidato = format!("{base} {index}");
    }
    Ok(candidato)
}

/// Pega a trava de conexão sem esperar: outra autorização aberta (que pode
/// durar minutos) não deve deixar este pedido pendurado em silêncio.
fn trava_de_conexao(trava: &tokio::sync::Mutex<()>) -> AppResult<tokio::sync::MutexGuard<'_, ()>> {
    trava.try_lock().map_err(|_| {
        AppError::new(crate::idioma::texto(
            "já existe uma conexão de conta em andamento; conclua ou cancele a autorização aberta",
            "an account connection is already in progress; finish or cancel the open authorization",
        ))
    })
}

/// Nomes de todos os remotes do `rclone.conf` e quantas contas já existem do
/// provedor (base do nome automático).
async fn nomes_e_contagem(state: &AppState, provider: &str) -> AppResult<(Vec<String>, usize)> {
    let dump = dump_da_configuracao(state).await?;
    let todos: Vec<String> = dump.keys().cloned().collect();
    let do_provedor = contas_do_dump(dump)
        .iter()
        .filter(|account| account.provider == provider)
        .count();
    Ok((todos, do_provedor))
}

// Comando do Tauri: os argumentos chegam soltos do `invoke`, um por campo.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn connect_account(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: String,
    name: String,
    url: Option<String>,
    user: Option<String>,
    pass: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
) -> AppResult<Account> {
    if !matches!(
        provider.as_str(),
        "drive" | "onedrive" | "dropbox" | "nextcloud"
    ) {
        return Err(AppError::new(crate::idioma::texto(
            "provedor não suportado nesta versão",
            "provider not supported in this version",
        )));
    }

    // Uma conexão por vez: o nome da conta é escolhido antes da autorização (que
    // pode levar minutos) e a trava impede que duas conexões disputem o mesmo
    // nome ou o mesmo navegador.
    let _conexao = trava_de_conexao(&state.conexao)?;
    // Zera o sinal de Cancelar só agora, com a trava em mãos (antes dela,
    // zeraria o Cancelar da conexão que está aberta). Daqui em diante um
    // Cancelar vale, mesmo antes de o navegador abrir.
    crate::login_comum::limpar_cancelamento();

    state.rclone.ensure().await?;

    // A colisão de nome vale contra TODOS os remotes do rclone.conf (inclusive
    // s3, crypt…): `config/create` com nome repetido sobrescreveria o remote.
    let (todos, do_provedor) = nomes_e_contagem(&state, &provider).await?;
    // Só para recusar cedo um nome digitado que já existe; o nome definitivo sai
    // de novo, com o dump fresco, logo antes do `config/create`.
    escolher_nome_da_conta(provider_label(&provider), name.trim(), do_provedor, &todos)?;

    // Contas Google podem ser autorizadas por um projeto OAuth do próprio
    // usuário: a cota de requisições passa a ser só dele, sem a fila mundial do
    // projeto compartilhado do rclone.
    let mut parametros = parametros_do_provedor(&state, &provider).await?;
    let mut opcoes = json!({});

    // Com um projeto OAuth em mãos (do usuário ou o do próprio BrisaSync), quem
    // autoriza é o app: ele abre o navegador, escuta o retorno em `127.0.0.1` e
    // mostra a página do BrisaSync. Com o token pronto, o remote é criado sem
    // passar pelo fluxo interativo do rclone — que terminava numa página dizendo
    // “All done. Please go back to rclone.”.
    if provider == "drive" {
        // Credenciais passadas pelo wizard tem prioridade sobre as globais de Ajustes.
        // Assim cada conta pode ter seu proprio projeto OAuth (Personal mode).
        if let (Some(id), Some(secret)) = (client_id.as_deref(), client_secret.as_deref()) {
            let id = id.trim();
            let secret = secret.trim();
            if !id.is_empty() && !secret.is_empty() {
                if !id.ends_with(oauth::SUFIXO_CLIENT_ID) {
                    return Err(AppError::new(crate::idioma::texto(
                        "o client_id do Google termina em .apps.googleusercontent.com \
                         — confira se colou o valor certo.",
                        "the Google client_id ends in .apps.googleusercontent.com \
                         — check that you pasted the right value.",
                    )));
                }
                parametros = json!({ "client_id": id, "client_secret": secret });
            }
        }

        let par = (
            parametros
                .get("client_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            parametros
                .get("client_secret")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        );
        if !par.0.is_empty() && !par.1.is_empty() {
            // Só para a janela principal: o endereço leva o `state`.
            let avisar = |url: &str, abriu: bool| {
                let endereco = crate::login_comum::EnderecoDoLogin {
                    provedor: "drive",
                    url: url.to_string(),
                    abriu,
                };
                let _ = app.emit_to("main", crate::login_comum::EVENTO_DO_ENDERECO, endereco);
            };
            let token = crate::login_google::autorizar(&par.0, &par.1, &avisar).await?;
            parametros["token"] = Value::String(token.to_string());
            // Sem isto o rclone pergunta “Token already configured - replace it?”
            // e o remote fica pela metade.
            parametros["config_refresh_token"] = Value::String("false".to_string());
            opcoes = json!({ "nonInteractive": true });
        }
    }

    // OneDrive pelo mesmo caminho: quem abre o navegador e recebe o retorno é o
    // app, então a última página é a do BrisaSync (era a do rclone, “All done.
    // Please go back to rclone.”). Com o token pronto, o remote é criado sem o
    // fluxo interativo.
    if provider == "onedrive" {
        let token = crate::login_microsoft::autorizar().await?;
        parametros = crate::login_microsoft::parametros_do_onedrive(&token);
        opcoes = json!({ "nonInteractive": true });
    }

    // Dropbox: com um app em mãos (o do usuário ou o do BrisaSync, já escolhido
    // em `parametros_do_provedor`), quem autoriza é o app; sem nenhum, segue o
    // fluxo interativo do rclone com o app dele.
    if provider == "dropbox" {
        // App passado pelo assistente (app próprio desta conta) tem prioridade
        // sobre o de Ajustes → Avançado. Fica gravado no remote e a renovação do
        // token lê de lá (`remote_changes`), então cada conta mantém o seu.
        if let (Some(id), Some(secret)) = (client_id.as_deref(), client_secret.as_deref()) {
            if !id.trim().is_empty() || !secret.trim().is_empty() {
                let (id, secret) = crate::login_dropbox::par_valido(id, secret).ok_or_else(|| {
                    AppError::new(crate::idioma::texto(
                        "preencha o App key e o App secret do Dropbox, sem espaços — confira se colou só os valores.",
                        "fill in the Dropbox App key and App secret, without spaces — check that you pasted only the values.",
                    ))
                })?;
                parametros = json!({ "client_id": id, "client_secret": secret });
            }
        }
        let par = (
            parametros
                .get("client_id")
                .and_then(Value::as_str)
                .map(str::to_string),
            parametros
                .get("client_secret")
                .and_then(Value::as_str)
                .map(str::to_string),
        );
        if let (Some(client_id), Some(client_secret)) = par {
            let token = crate::login_dropbox::autorizar(&client_id, &client_secret).await?;
            parametros["token"] = Value::String(token.to_string());
            parametros["config_refresh_token"] = Value::String("false".to_string());
            opcoes = json!({ "nonInteractive": true });
        }
    }

    let mut rclone_type = provider.clone();
    if provider == "nextcloud" {
        let nc_user = user.unwrap_or_default().trim().to_string();
        let nc_pass = pass.unwrap_or_default();
        let nc_url = url.unwrap_or_default();
        if nc_url.trim().is_empty() || nc_user.is_empty() || nc_pass.is_empty() {
            return Err(AppError::new(crate::idioma::texto(
                "informe o endereço do servidor, usuário e senha de aplicativo do Nextcloud",
                "enter the Nextcloud server address, username and app password",
            )));
        }
        let endpoint = normalizar_url_nextcloud(&nc_url, &nc_user)?;
        rclone_type = "webdav".to_string();
        parametros = json!({
            "url": endpoint,
            "vendor": "nextcloud",
            "user": nc_user,
            "pass": nc_pass
        });
        opcoes = json!({ "nonInteractive": true, "obscure": true });
    }

    // A autorização demora: o `rclone.conf` pode ter mudado desde a primeira
    // leitura. Relê e refaz a escolha — `config/create` com nome em uso
    // sobrescreveria o remote de outra conta.
    let (todos, do_provedor) = nomes_e_contagem(&state, &provider).await?;
    let account_name =
        escolher_nome_da_conta(provider_label(&provider), name.trim(), do_provedor, &todos)?;

    // Cancelado depois do navegador (na troca do código ou na releitura acima):
    // não cria o remote.
    crate::login_comum::desistir_se_cancelada()?;

    state
        .rclone
        .call(
            "config/create",
            json!({
                "name": account_name,
                "type": rclone_type,
                "parameters": parametros,
                "opt": opcoes
            }),
            Duration::from_secs(600),
        )
        .await
        .map_err(|error| {
            AppError::new(crate::idioma::escolhe(format!(
                "não foi possível conectar a conta. Autorize no navegador e tente novamente. ({error})"
            ), format!(
                "could not connect the account. Authorize in the browser and try again. ({error})"
            )))
        })?;

    if provider == "onedrive" {
        // Sem `drive_id`, listar arquivos e sincronizar falham sempre. Um remote
        // pela metade não pode ficar no `rclone.conf`: o próximo nome "OneDrive N"
        // o pularia e a conta apareceria quebrada na lista.
        if let Err(error) = completar_onedrive(&state, &account_name).await {
            eprintln!("onedrive: não foi possível concluir a configuração: {error}");
            if let Err(erro) = state
                .rclone
                .call(
                    "config/delete",
                    json!({ "name": account_name }),
                    Duration::from_secs(20),
                )
                .await
            {
                eprintln!("onedrive: não foi possível remover o remote incompleto: {erro}");
            }
            return Err(AppError::new(crate::idioma::texto(
                "a conta foi autorizada, mas não foi possível descobrir qual drive usar. Tente conectar de novo.",
                "the account was authorized, but the drive to use could not be determined. Try connecting again.",
            )));
        }
    }

    let accounts = list_accounts_inner(&state).await?;
    let account = accounts
        .into_iter()
        .find(|account| account.name == account_name)
        .ok_or_else(|| {
            AppError::new(crate::idioma::texto(
                "a conta não apareceu na configuração deste computador",
                "the account did not show up in this computer's configuration",
            ))
        })?;

    state
        .push_activity(
            "account",
            crate::idioma::texto("Conta conectada", "Account connected"),
            &format!("{} · {}", account.label, account.name),
            None,
        )
        .await;
    let _ = app.emit("sync://changed", ());
    Ok(account)
}

/// Desconecta uma conta: apaga o remote do rclone e o cache do bisync dela.
///
/// Pastas que usam a conta precisam sair antes — apagar o remote com uma pasta
/// ativa deixaria o perfil apontando para um caminho inexistente.
#[tauri::command]
pub async fn delete_account(
    app: AppHandle,
    state: State<'_, AppState>,
    account: String,
) -> AppResult<()> {
    // Pode ser o primeiro comando depois de abrir o app: garante o daemon.
    state.rclone.ensure().await?;
    // Da conferência das pastas até o `config/delete`, a trava de `profiles`
    // fica presa: `create_profile` reconfere a conta sob ela, então uma pasta
    // nova ou entra antes (e a remoção a vê) ou é recusada depois. Ordem das
    // travas (state.rs): aqui não se toma `admissao`.
    let profiles = state.profiles.lock().await;
    // Com a trava nas mãos: ver `entre_nuvens::conferir_contas`.
    if state.entre_nuvens.usa(&account) {
        return Err(AppError::new(crate::idioma::texto(
            "esta conta está numa cópia entre nuvens; espere terminar ou cancele-a",
            "this account is in a copy between clouds; wait for it to finish or cancel it",
        )));
    }
    // O rclone.conf é compartilhado: remotes de outros tipos (s3, crypt…) não
    // são do app e não podem ser apagados por aqui.
    let dump = dump_da_configuracao(&state).await?;
    let todas: Vec<String> = dump.keys().cloned().collect();
    if !contas_do_dump(dump).iter().any(|item| item.name == account) {
        return Err(AppError::new(crate::idioma::texto(
            "esta conexão não é de um provedor do BrisaSync e não pode ser removida por aqui.",
            "this remote is not a BrisaSync provider and can't be removed here.",
        )));
    }

    let usando: Vec<String> = profiles
        .iter()
        .filter(|profile| profile.account == account)
        .map(|profile| profile.remote_path.clone())
        .collect();

    if !usando.is_empty() {
        let lista = usando
            .iter()
            .map(|path| nome_da_pasta_na_nuvem(path))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(AppError::new(crate::idioma::escolhe(
            format!("remova antes a pasta {lista} — ela ainda usa esta conta."),
            format!("first remove the folder {lista} — it still uses this account."),
        )));
    }

    state
        .rclone
        .call(
            "config/delete",
            json!({ "name": account }),
            Duration::from_secs(20),
        )
        .await?;
    drop(profiles);

    limpar_cache_da_conta(&state, &account, &todas).await;
    esquecer_cota_da_conta(&state, &account).await;

    state
        .push_activity(
            "account",
            crate::idioma::texto("Conta removida", "Account removed"),
            &account,
            None,
        )
        .await;
    let _ = app.emit("sync://changed", ());
    Ok(())
}

/// A cota guardada (e quando foi lida) é indexada pelo nome da conta: sem
/// isto, uma conta nova com o mesmo nome mostraria os números da removida por
/// até 10 minutos. O token e o cursor do monitor da nuvem (`RemoteWatcher`)
/// já são esquecidos na rodada seguinte, por `esquecer_contas_ausentes`.
async fn esquecer_cota_da_conta(state: &AppState, account: &str) {
    state.usage.lock().await.remove(account);
    state.usage_lido_em.lock().await.remove(account);
    state.esquecer_mudanca_da_cota(account);
    state.esquecer_nivel_de_cota(account).await;
}

/// O bisync guarda as listas em `<cache>/bisync/<remote>_<caminho>..<pasta>`. Sem
/// isso, reconectar a mesma conta herdaria listas antigas e pediria resync.
pub(super) async fn limpar_cache_da_conta(state: &AppState, account: &str, todas: &[String]) {
    let Ok(paths) = state
        .rclone
        .call("config/paths", json!({}), Duration::from_secs(5))
        .await
    else {
        return;
    };
    let Some(cache) = paths.get("cache").and_then(Value::as_str) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(Path::new(cache).join("bisync")) else {
        return;
    };
    // `todas` vem do dump já lido (inclui remotes não suportados): um remote
    // `Drive_2` não pode perder o cache por causa da conta `Drive`.
    let arquivos: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let pasta = Path::new(cache).join("bisync");
    for nome in listagens_da_conta(&arquivos, account, todas) {
        let _ = std::fs::remove_file(pasta.join(nome));
    }
}

/// Listagens do bisync que pertencem exatamente a `conta`. O prefixo `conta_`
/// também casa com `conta_2_…`; esses ficam de fora quando `todas` tem um
/// remote cujo nome começa com `conta_` e cujo prefixo próprio casa o arquivo.
pub(crate) fn listagens_da_conta(
    arquivos: &[String],
    conta: &str,
    todas: &[String],
) -> Vec<String> {
    // O bisync troca espaço e `/ \ : ? *` por `_` nos nomes dos arquivos.
    let prefixo = format!("{}_", super::sincronia::canonico_do_bisync(conta));
    let outros: Vec<String> = todas
        .iter()
        .filter(|outra| outra.as_str() != conta)
        .map(|outra| format!("{}_", super::sincronia::canonico_do_bisync(outra)))
        .filter(|outro| outro.starts_with(&prefixo))
        .collect();
    arquivos
        .iter()
        .filter(|nome| nome.starts_with(&prefixo))
        .filter(|nome| !outros.iter().any(|outro| nome.starts_with(outro.as_str())))
        .cloned()
        .collect()
}

/// E-mail de cada conta, para a janela poder mostrar *qual* conta está
/// conectada (`Google Drive 1` não diz nada a quem tem duas contas).
///
/// Silencioso por natureza: conta sem token, sem rede ou de provedor que não
/// seja o Google simplesmente não entra no mapa. O cache evita uma ida ao
/// Google a cada leitura de cota (30 s): só refaz quando o `access_token` muda.
#[tauri::command]
pub async fn account_emails(state: State<'_, AppState>) -> AppResult<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (String, String)>>> = OnceLock::new();
    let dump = dump_da_configuracao(&state).await?;
    let mut emails = HashMap::new();
    for (nome, config) in dump {
        let provider = config
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if provider != "drive" && provider != "onedrive" {
            continue;
        }
        let Some(bruto) = config.get("token").and_then(Value::as_str) else {
            continue;
        };
        let Ok(token) = serde_json::from_str::<Value>(bruto) else {
            continue;
        };
        let acesso = token
            .get("access_token")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if acesso.is_empty() {
            continue;
        }

        let anterior = {
            let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
            let guarda = cache.lock().unwrap_or_else(|erro| erro.into_inner());
            guarda.get(&nome).cloned()
        };
        if let Some((guardado, mesmo_token)) = anterior {
            if mesmo_token == acesso {
                emails.insert(nome, guardado);
                continue;
            }
        }

        let achado = if provider == "onedrive" {
            // Só leitura: o token renovado não é gravado (quem grava é o rclone).
            match email_do_onedrive(&token).await {
                Some(email) => Some(email),
                None => {
                    let client_id = config
                        .get("client_id")
                        .and_then(Value::as_str)
                        .filter(|valor| !valor.is_empty())
                        .unwrap_or(crate::login_microsoft::CLIENTE);
                    match crate::login_microsoft::renovar_token_json(&token, client_id).await {
                        Some(novo) => email_do_onedrive(&novo).await,
                        None => None,
                    }
                }
            }
        } else {
            // Mesma regra de `remote_changes::client_para_renovar`: sem
            // `client_id` próprio gravado, o projeto embutido não é o que
            // autorizou a conta e o Google recusaria a renovação.
            let (client_id, client_secret) =
                crate::remote_changes::client_para_renovar(&config).unwrap_or_default();
            crate::login_google::email_da_conta(&token, &client_id, &client_secret).await
        };

        if let Some(email) = achado {
            let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
            let mut guarda = cache.lock().unwrap_or_else(|erro| erro.into_inner());
            guarda.insert(nome.clone(), (email.clone(), acesso));
            drop(guarda);
            emails.insert(nome, email);
        }
    }
    Ok(emails)
}

/// E-mail de uma conta OneDrive.
///
/// O `about` do rclone não traz nada disso. O caminho direto é o `/me` do
/// Graph (`User.Read`); se a permissão não estiver lá, o plano B é o dono do
/// drive (`Files.ReadWrite.All`, que o rclone já pede). Conta de empresa pode
/// vir sem `mail` — por isso o `userPrincipalName` também serve.
pub(super) async fn email_do_onedrive(token: &Value) -> Option<String> {
    let acesso = token.get("access_token").and_then(Value::as_str)?;
    let cliente = crate::rede::cliente();

    // (endereço, campos do `$select`, o e-mail está no dono do drive?)
    let pedidos = [
        (
            "https://graph.microsoft.com/v1.0/me",
            "mail,userPrincipalName",
            false,
        ),
        ("https://graph.microsoft.com/v1.0/me/drive", "owner", true),
    ];

    for (endereco, campos, dono) in pedidos {
        let resposta = cliente
            .get(endereco)
            .query(&[("$select", campos)])
            .bearer_auth(acesso)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .ok()?;
        if !resposta.status().is_success() {
            continue;
        }
        let Ok(corpo) = resposta.json::<Value>().await else {
            continue;
        };
        let achado = if dono {
            email_do_dono(&corpo)
        } else {
            email_do_usuario(&corpo)
        };
        if achado.is_some() {
            return achado;
        }
    }
    None
}

/// `{"mail":"ana@outlook.com"}` (conta pessoal) ou
/// `{"userPrincipalName":"ana@contoso.com"}` (conta de empresa).
pub(super) fn email_do_usuario(corpo: &Value) -> Option<String> {
    ["mail", "userPrincipalName"].iter().find_map(|chave| {
        corpo
            .get(*chave)
            .and_then(Value::as_str)
            .and_then(email_valido)
    })
}

/// `{"owner":{"user":{"email":"ana@outlook.com"}}}` → `Some("ana@outlook.com")`.
pub(super) fn email_do_dono(corpo: &Value) -> Option<String> {
    let dono = corpo.get("owner")?.get("user")?;
    ["email", "userPrincipalName"].iter().find_map(|chave| {
        dono.get(*chave)
            .and_then(Value::as_str)
            .and_then(email_valido)
    })
}

/// Sem `@` não é e-mail: melhor nada do que lixo no cartão.
pub(super) fn email_valido(valor: &str) -> Option<String> {
    let valor = valor.trim();
    if valor.contains('@') && !valor.chars().any(char::is_whitespace) {
        Some(valor.to_string())
    } else {
        None
    }
}

/// Botão Cancelar da janela "aguardando autorização": o laço local desiste na
/// hora, em vez de deixar a janela presa até o fim do prazo.
#[tauri::command]
pub fn cancel_authorization() {
    crate::login_comum::cancelar();
}

/// Por quanto tempo uma cota lida com sucesso vale sem nova consulta à API.
/// A cota muda devagar; consultar a cada atualização da tela gastava a cota da
/// API do provedor e dividia o limite de pedidos com a sincronização.
const VALIDADE_DA_COTA_MS: u64 = 10 * 60 * 1000;

/// Validade de uma leitura feita antes de a nuvem mudar, ou pouco depois. Curta para o
/// número não ficar velho na tela, e não zero: numa pasta em uso constante cada rodada
/// pediria uma consulta.
const VALIDADE_COM_MUDANCA_MS: u64 = 60 * 1000;

/// O provedor pode levar alguns minutos para recalcular o espaço depois de uma mudança.
const ACOMODACAO_DA_COTA_MS: u64 = 5 * 60 * 1000;

pub(crate) fn cota_ainda_vale(lido_em: Option<u64>, mudou_em: Option<u64>, agora_ms: u64) -> bool {
    let Some(lido) = lido_em else {
        return false;
    };
    let assentada = mudou_em.is_none_or(|mudou| lido >= mudou + ACOMODACAO_DA_COTA_MS);
    let validade = if assentada {
        VALIDADE_DA_COTA_MS
    } else {
        VALIDADE_COM_MUDANCA_MS
    };
    agora_ms.saturating_sub(lido) < validade
}

#[tauri::command]
pub async fn account_usage(
    state: State<'_, AppState>,
    forcar: Option<bool>,
) -> AppResult<Vec<AccountUsage>> {
    let accounts = list_accounts_inner(&state).await?;
    if accounts.is_empty() {
        return Ok(Vec::new());
    }

    let forcar = forcar.unwrap_or(false);
    let mut usages = Vec::new();
    for account in accounts {
        if !forcar {
            if let Some(guardada) = cota_guardada_valida(&state, &account.name).await {
                usages.push(guardada);
                continue;
            }
        }
        state.rclone.ensure().await?;
        usages.push(consultar_cota(&state, &account, true).await);
    }

    Ok(usages)
}

/// A leitura boa guardada há pouco, se ainda vale.
async fn cota_guardada_valida(state: &AppState, account: &str) -> Option<AccountUsage> {
    let lido_em = state.usage_lido_em.lock().await.get(account).copied();
    if !cota_ainda_vale(lido_em, state.cota_mudou_em(account), now_ms()) {
        return None;
    }
    state.usage.lock().await.get(account).cloned()
}

/// Consulta a cota no provedor e guarda o resultado. Na falha, devolve o último
/// número lido (marcado como desatualizado) ou só o erro.
async fn consultar_cota(state: &AppState, account: &Account, pode_religar: bool) -> AccountUsage {
    match ler_cota(state, &account.name, pode_religar).await {
        Ok((total, used, free)) => {
            let usage = AccountUsage {
                account: account.name.clone(),
                label: account.label.clone(),
                provider: account.provider.clone(),
                total,
                used,
                free,
                error: None,
                stale: false,
                nivel: crate::cota::nivel(used, total),
            };
            state
                .usage
                .lock()
                .await
                .insert(account.name.clone(), usage.clone());
            state
                .usage_lido_em
                .lock()
                .await
                .insert(account.name.clone(), now_ms());
            usage
        }
        Err(error) => {
            // O Google responde 403 de cota em rajada; o OneDrive some por
            // alguns segundos quando o token é renovado. Em vez de trocar a
            // cota por “indisponível”, segue mostrando o último número lido
            // e sinaliza que está desatualizado.
            let anterior = state.usage.lock().await.get(&account.name).cloned();
            match anterior {
                Some(mut usage) => {
                    usage.error = Some(error.message);
                    usage.stale = true;
                    usage
                }
                None => AccountUsage {
                    account: account.name.clone(),
                    label: account.label.clone(),
                    provider: account.provider.clone(),
                    total: None,
                    used: None,
                    free: None,
                    error: Some(error.message),
                    stale: false,
                    nivel: crate::cota::Nivel::Normal,
                },
            }
        }
    }
}

/// Cota para o aviso do monitor: a guardada, se recente; senão, uma consulta.
/// Nunca liga o motor: parado (atualização, troca de proxy), vira erro na leitura.
pub(crate) async fn cota_para_aviso(state: &AppState, account: &Account) -> AccountUsage {
    match cota_guardada_valida(state, &account.name).await {
        Some(guardada) => guardada,
        None => consultar_cota(state, account, false).await,
    }
}

/// Lê `operations/about` com uma segunda chance.
///
/// A primeira tentativa pode falhar porque o daemon acabou de subir ou porque o
/// provedor respondeu 403/limite — em ambos os casos repetir resolve.
/// `pode_religar` deixa a segunda chance subir o motor que caiu no meio; o que
/// roda em segundo plano passa `false`.
pub(super) async fn ler_cota(
    state: &AppState,
    account: &str,
    pode_religar: bool,
) -> AppResult<(Option<u64>, Option<u64>, Option<u64>)> {
    let parametros = json!({ "fs": format!("{account}:") });
    let mut ultimo = None;
    for tentativa in 0..2 {
        match state
            .rclone
            .call(
                "operations/about",
                parametros.clone(),
                Duration::from_secs(25),
            )
            .await
        {
            Ok(value) => {
                return Ok((
                    value.get("total").and_then(Value::as_u64),
                    value.get("used").and_then(Value::as_u64),
                    value.get("free").and_then(Value::as_u64),
                ))
            }
            Err(error) => {
                ultimo = Some(error);
                if tentativa == 0 {
                    // Daemon caído no meio do caminho: sobe de novo antes de repetir.
                    if pode_religar {
                        let _ = state.rclone.ensure().await;
                    }
                    sleep(Duration::from_millis(700)).await;
                }
            }
        }
    }
    Err(ultimo.unwrap_or_else(|| {
        AppError::new(crate::idioma::texto(
            "não foi possível ler a cota",
            "could not read the quota",
        ))
    }))
}

/// Conta OneDrive criada pelo fluxo antigo: sem `client_id` no `rclone.conf`, o
/// rclone renova o token com o cliente dele, mas o token foi emitido ao do app.
pub(crate) fn precisa_reparo(config: &Value) -> bool {
    let sem_client_id = config
        .get("client_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .is_empty();
    let com_refresh = config
        .get("token")
        .and_then(Value::as_str)
        .and_then(|texto| serde_json::from_str::<Value>(texto).ok())
        .and_then(|token| {
            token
                .get("refresh_token")
                .and_then(Value::as_str)
                .map(|r| !r.is_empty())
        })
        .unwrap_or(false);
    config.get("type").and_then(Value::as_str) == Some("onedrive") && sem_client_id && com_refresh
}

/// Grava o `client_id` do app nas contas OneDrive antigas. Só vale para quem foi
/// autorizado pelo app: se a Microsoft recusar o token com o cliente do app, a
/// conta veio do fluxo do rclone e fica como está. Devolve quantas reparou.
pub(crate) async fn reparar_contas_onedrive(state: &AppState) -> usize {
    if state.rclone.ensure().await.is_err() {
        return 0;
    }
    let Ok(dump) = dump_da_configuracao(state).await else {
        return 0;
    };
    let mut reparadas = 0;
    for (nome, config) in dump.iter().filter(|(_, config)| precisa_reparo(config)) {
        let Some(token) = config
            .get("token")
            .and_then(Value::as_str)
            .and_then(|texto| serde_json::from_str::<Value>(texto).ok())
        else {
            continue;
        };
        let Some(novo) =
            crate::login_microsoft::renovar_token_json(&token, crate::login_microsoft::CLIENTE)
                .await
        else {
            continue;
        };
        let resultado = state
            .rclone
            .call(
                "config/update",
                json!({
                    "name": nome,
                    "parameters": crate::login_microsoft::parametros_do_onedrive(&novo),
                    "opt": { "nonInteractive": true }
                }),
                Duration::from_secs(120),
            )
            .await;
        if let Err(erro) = resultado {
            eprintln!("onedrive: não foi possível reparar a conta {nome}: {erro}");
            continue;
        }
        reparadas += 1;
        state
            .push_activity(
                "info",
                crate::idioma::texto("Conta OneDrive reparada", "OneDrive account repaired"),
                &crate::idioma::escolhe(
                    format!(
                        "{nome}: o aplicativo agora renova a conexão com a própria identificação."
                    ),
                    format!("{nome}: the app now renews the connection with its own identity."),
                ),
                None,
            )
            .await;
    }
    reparadas
}

/// O `config/create` guarda o token, mas o OneDrive só ganha `drive_id` e
/// `drive_type` depois de escolher o drive — é uma “máquina de estados” de
/// perguntas (`config/update` com `nonInteractive`). Sem essas duas chaves, toda
/// listagem e toda sincronização falham com
/// “unable to get drive_id and drive_type”.
pub(crate) async fn completar_onedrive(state: &AppState, name: &str) -> AppResult<()> {
    const LIMITE: usize = 8;
    let mut resposta = state
        .rclone
        .call(
            "config/update",
            json!({
                "name": name,
                "parameters": {},
                "opt": { "nonInteractive": true }
            }),
            Duration::from_secs(120),
        )
        .await?;

    for _ in 0..LIMITE {
        let estado = resposta
            .get("State")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if estado.is_empty() {
            break;
        }
        let Some(opcao) = resposta.get("Option").filter(|opcao| !opcao.is_null()) else {
            break;
        };
        let Some(escolha) = resposta_para(opcao) else {
            break;
        };
        resposta = state
            .rclone
            .call(
                "config/update",
                json!({
                    "name": name,
                    "parameters": {},
                    "opt": {
                        "nonInteractive": true,
                        "continue": true,
                        "state": estado,
                        "result": escolha
                    }
                }),
                Duration::from_secs(120),
            )
            .await?;
    }

    // Qualquer que tenha sido a saída do laço, o que vale é o resultado.
    let pronto = dump_da_configuracao(state)
        .await?
        .get(name)
        .and_then(|config| config.get("drive_id"))
        .and_then(Value::as_str)
        .is_some_and(|id| !id.is_empty());
    if pronto {
        Ok(())
    } else {
        Err(AppError::new(crate::idioma::texto(
            "onedrive sem drive_id",
            "OneDrive has no drive_id",
        )))
    }
}

/// Que resposta dar a cada pergunta da configuração do OneDrive.
pub(super) fn resposta_para(opcao: &Value) -> Option<String> {
    let nome = opcao
        .get("Name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let exemplos: Vec<&Value> = opcao
        .get("Examples")
        .and_then(Value::as_array)
        .map(|lista| lista.iter().collect())
        .unwrap_or_default();

    // Token já existe: não vale refazer a autorização no navegador.
    if nome == "config_refresh_token" {
        return Some("false".to_string());
    }

    // O padrão do rclone é o primeiro drive da lista, que na conta pessoal pode ser
    // o "ODCMetadataArchive" — um arquivo de metadados, não o OneDrive do usuário.
    if nome == "config_driveid" {
        let principal = exemplos.iter().find(|exemplo| {
            exemplo
                .get("Help")
                .and_then(Value::as_str)
                .map(|ajuda| ajuda.to_lowercase().starts_with("onedrive"))
                .unwrap_or(false)
        });
        if let Some(valor) = principal
            .and_then(|exemplo| exemplo.get("Value"))
            .and_then(Value::as_str)
        {
            return Some(valor.to_string());
        }
    }

    if let Some(padrao) = opcao
        .get("DefaultStr")
        .and_then(Value::as_str)
        .filter(|valor| !valor.is_empty())
    {
        return Some(padrao.to_string());
    }

    exemplos
        .first()
        .and_then(|exemplo| exemplo.get("Value"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Nome de uma pasta sincronizada para mensagens: `remote_path` vazio é a raiz
/// da conta, que de outro modo apareceria como `“”`.
fn nome_da_pasta_na_nuvem(remote_path: &str) -> String {
    let caminho = remote_path.trim_matches('/');
    if caminho.is_empty() {
        format!("“{}”", crate::idioma::texto("raiz da nuvem", "cloud root"))
    } else {
        format!("“{caminho}”")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        endereco_local, escolher_nome_da_conta, listagens_da_conta, nome_da_pasta_na_nuvem,
        normalizar_url_nextcloud, precisa_reparo, trava_de_conexao,
    };
    use serde_json::json;

    #[test]
    fn pasta_na_raiz_da_conta_tem_nome_legivel() {
        let raiz = crate::idioma::texto("raiz da nuvem", "cloud root");
        assert_eq!(nome_da_pasta_na_nuvem(""), format!("“{raiz}”"));
        assert_eq!(nome_da_pasta_na_nuvem("/"), format!("“{raiz}”"));
        assert_eq!(nome_da_pasta_na_nuvem("Docs/2026"), "“Docs/2026”");
    }

    #[test]
    fn nome_digitado_igual_a_remote_de_outro_tipo_e_recusado() {
        let todos = vec!["Nuvem".to_string(), "Drive".to_string()];
        assert!(escolher_nome_da_conta("Google Drive", "Nuvem", 1, &todos).is_err());
        assert_eq!(
            escolher_nome_da_conta("Google Drive", "Novo", 1, &todos).unwrap(),
            "Novo"
        );
    }

    #[test]
    fn nome_automatico_pula_remote_de_outro_tipo() {
        let todos = vec!["Google Drive 1".to_string(), "Google Drive 2".to_string()];
        assert_eq!(
            escolher_nome_da_conta("Google Drive", "", 0, &todos).unwrap(),
            "Google Drive 3"
        );
    }

    #[test]
    fn limpeza_nao_apaga_conta_de_nome_parecido() {
        let arquivos = vec![
            "Drive_Docs..x.lst".to_string(),
            "Drive_2_Docs..y.lst".to_string(),
        ];
        let todas = vec!["Drive".to_string(), "Drive_2".to_string()];
        assert_eq!(
            listagens_da_conta(&arquivos, "Drive", &todas),
            vec!["Drive_Docs..x.lst".to_string()]
        );
    }

    #[test]
    fn reparo_so_para_onedrive_sem_client_id() {
        let token = json!({"refresh_token": "r"}).to_string();
        let antigo = json!({"type": "onedrive", "token": token});
        assert!(precisa_reparo(&antigo));
        let com_id = json!({"type": "onedrive", "token": token, "client_id": "abc"});
        assert!(!precisa_reparo(&com_id));
        let sem_refresh =
            json!({"type": "onedrive", "token": json!({"access_token": "a"}).to_string()});
        assert!(!precisa_reparo(&sem_refresh));
        let outro = json!({"type": "drive", "token": token});
        assert!(!precisa_reparo(&outro));
    }

    #[test]
    fn https_e_aceito_e_vira_webdav() {
        let url = normalizar_url_nextcloud("https://nuvem.exemplo.com", "ana").expect("https");
        assert_eq!(url, "https://nuvem.exemplo.com/remote.php/dav/files/ana/");
    }

    #[test]
    fn http_remoto_e_recusado() {
        assert!(normalizar_url_nextcloud("http://nuvem.exemplo.com", "ana").is_err());
    }

    #[test]
    fn http_local_e_aceito() {
        assert!(normalizar_url_nextcloud("http://localhost:8080", "ana").is_ok());
        assert!(normalizar_url_nextcloud("http://127.0.0.1", "ana").is_ok());
        assert!(endereco_local("http://[::1]:8080"));
    }

    #[test]
    fn userinfo_nao_e_local() {
        for url in [
            "http://localhost:8080@evil.com",
            "http://127.0.0.1:1@evil.com",
            "http://[::1].evil.com",
            "http://[::1]@evil.com",
        ] {
            assert!(normalizar_url_nextcloud(url, "ana").is_err(), "{url}");
        }
        assert!(normalizar_url_nextcloud("http://localhost:8080", "ana").is_ok());
        assert!(normalizar_url_nextcloud("http://[::1]:8080/nc", "ana").is_ok());
    }

    #[test]
    fn segunda_conexao_e_recusada_sem_esperar() {
        let trava = tokio::sync::Mutex::new(());
        let primeira = trava_de_conexao(&trava).expect("livre");
        assert!(trava_de_conexao(&trava).is_err());
        drop(primeira);
        assert!(trava_de_conexao(&trava).is_ok());
    }

    #[test]
    fn usuario_codificado() {
        assert_eq!(
            normalizar_url_nextcloud("https://nc.ex", "Ana Souza#1").unwrap(),
            "https://nc.ex/remote.php/dav/files/Ana%20Souza%231/"
        );
    }

    #[test]
    fn listagens_com_espaco() {
        let arquivos = vec!["Google_Drive_1_Docs..home_u_Docs.path1.lst".to_string()];
        let todas = vec!["Google Drive 1".to_string()];
        assert_eq!(
            listagens_da_conta(&arquivos, "Google Drive 1", &todas),
            arquivos
        );
        let arquivos = vec![
            "Google_Drive_1_Docs..y.lst".to_string(),
            "Google_Drive_10_X..y.lst".to_string(),
        ];
        let todas = vec!["Google Drive 1".to_string(), "Google Drive 10".to_string()];
        assert_eq!(
            listagens_da_conta(&arquivos, "Google Drive 1", &todas),
            vec!["Google_Drive_1_Docs..y.lst".to_string()]
        );
    }

    #[test]
    fn caminho_dav_existente_e_preservado() {
        let url =
            normalizar_url_nextcloud("https://nuvem.exemplo.com/remote.php/dav/files/ana", "ana")
                .expect("dav");
        assert_eq!(url, "https://nuvem.exemplo.com/remote.php/dav/files/ana");
    }
}

#[cfg(test)]
mod testes_da_cota {
    use super::{cota_ainda_vale, esquecer_cota_da_conta};
    use crate::models::now_ms;

    /// A cota guardada é indexada pelo nome: uma conta nova com o nome da
    /// removida não pode herdar os números dela.
    #[tokio::test]
    async fn conta_removida_esquece_a_cota_guardada() {
        let dir = std::env::temp_dir().join(format!("brisasync-cota-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("pasta temporária");
        let state = crate::state::AppState::load(dir.clone());
        for nome in ["Google Drive", "Dropbox"] {
            state.usage.lock().await.insert(
                nome.to_string(),
                crate::models::AccountUsage {
                    account: nome.to_string(),
                    label: nome.to_string(),
                    provider: "drive".to_string(),
                    total: Some(10),
                    used: Some(5),
                    free: Some(5),
                    error: None,
                    stale: false,
                    nivel: crate::cota::Nivel::Normal,
                },
            );
            state.usage_lido_em.lock().await.insert(nome.to_string(), 1);
            state
                .niveis_de_cota
                .lock()
                .await
                .insert(nome.to_string(), crate::cota::Nivel::Alta);
        }

        esquecer_cota_da_conta(&state, "Google Drive").await;

        assert!(!state.usage.lock().await.contains_key("Google Drive"));
        assert!(!state
            .usage_lido_em
            .lock()
            .await
            .contains_key("Google Drive"));
        assert!(state.usage.lock().await.contains_key("Dropbox"));
        assert!(state.usage_lido_em.lock().await.contains_key("Dropbox"));
        assert!(!state
            .niveis_de_cota
            .lock()
            .await
            .contains_key("Google Drive"));
        assert!(state.niveis_de_cota.lock().await.contains_key("Dropbox"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cota_lida_ha_pouco_nao_e_consultada_de_novo() {
        let agora = 100_000_000;
        assert!(!cota_ainda_vale(None, None, agora));
        assert!(cota_ainda_vale(Some(agora - 60_000), None, agora));
        assert!(cota_ainda_vale(Some(agora - 9 * 60_000), None, agora));
        assert!(!cota_ainda_vale(Some(agora - 10 * 60_000), None, agora));
    }

    /// Apagar arquivos deixava o número antigo na tela por até 10 minutos.
    #[test]
    fn mudanca_na_nuvem_encurta_a_validade_da_cota() {
        let agora = 100_000_000;
        let ha = |segundos: u64| Some(agora - segundos * 1000);
        // Lida antes da mudança: relê, mas no máximo uma vez por minuto.
        assert!(!cota_ainda_vale(ha(120), ha(5), agora));
        assert!(!cota_ainda_vale(ha(60), ha(5), agora));
        assert!(cota_ainda_vale(ha(59), ha(5), agora));
        // Lida logo depois: o provedor ainda pode estar recalculando.
        assert!(!cota_ainda_vale(ha(61), ha(90), agora));
        // Lida com a mudança já assentada: vale o prazo normal.
        assert!(cota_ainda_vale(ha(61), ha(61 + 5 * 60), agora));
        assert!(!cota_ainda_vale(None, ha(5), agora));
    }

    #[tokio::test]
    async fn so_a_conta_que_mudou_perde_a_cota_guardada() {
        let dir = std::env::temp_dir().join(format!("brisasync-cota-mudou-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("pasta temporária");
        let state = crate::state::AppState::load(dir.clone());
        let lida = now_ms() - 2 * 60_000;
        for conta in ["OneDrive", "Dropbox"] {
            let usage = crate::models::AccountUsage {
                account: conta.to_string(),
                label: conta.to_string(),
                provider: "onedrive".to_string(),
                total: Some(10),
                used: Some(5),
                free: Some(5),
                error: None,
                stale: false,
                nivel: crate::cota::Nivel::Normal,
            };
            state.usage.lock().await.insert(conta.to_string(), usage);
            state
                .usage_lido_em
                .lock()
                .await
                .insert(conta.to_string(), lida);
        }
        assert!(super::cota_guardada_valida(&state, "OneDrive")
            .await
            .is_some());

        state.cota_mudou("OneDrive:Fotos/2026");

        assert!(super::cota_guardada_valida(&state, "OneDrive")
            .await
            .is_none());
        assert!(super::cota_guardada_valida(&state, "Dropbox")
            .await
            .is_some());
        // Uma conta nova com o mesmo nome não herda a marca.
        esquecer_cota_da_conta(&state, "OneDrive").await;
        assert_eq!(state.cota_mudou_em("OneDrive"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! Rodadas de sincronização: travas de segurança, parâmetros do bisync,
//! início, pausa e parada.

use super::*;
use std::path::PathBuf;

/// Qual lado está vazio quando o outro não está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LadoVazio {
    Nuvem,
    Local,
}

impl LadoVazio {
    pub(crate) fn mensagem(self) -> &'static str {
        match self {
            // O caso que já aconteceu de verdade: a pasta na nuvem foi esvaziada
            // (para a lixeira do Drive) e o bisync, sem esta trava, propagaria a
            // exclusão para os arquivos locais.
            Self::Nuvem => {
                "a pasta na nuvem está vazia e a local tem arquivos: sincronizar agora apagaria tudo o \
                 que está no computador. Nada foi apagado. Confira a pasta na nuvem (a lixeira do Drive \
                 guarda o que saiu de lá); se o vazio for intencional, clique neste erro e escolha \
                 Ressincronizar."
            }
            Self::Local => {
                "a pasta local está vazia e a na nuvem tem arquivos: sincronizar agora apagaria tudo o \
                 que está na nuvem. Nada foi apagado. Recrie a pasta local se ela sumiu sem querer; se \
                 o vazio for intencional, clique neste erro e escolha Ressincronizar."
            }
        }
    }
}

/// Decide se a rodada precisa ser barrada.
///
/// O bisync propaga exclusões **nos dois sentidos**: se um lado ficou vazio por
/// acidente, a próxima rodada transforma o outro lado em vazio também — e o
/// rclone só reclamaria depois, com um "bisync aborted" incompreensível. Com
/// `resync` o usuário está pedindo explicitamente para aceitar o estado atual,
/// então a trava não se aplica.
pub(crate) fn risco_de_apagar_tudo(
    resync: bool,
    nuvem_vazia: bool,
    local_vazio: bool,
) -> Option<LadoVazio> {
    if resync {
        return None;
    }
    match (nuvem_vazia, local_vazio) {
        // Os dois vazios é uma pasta nova: nada a perder.
        (true, true) => None,
        (true, false) => Some(LadoVazio::Nuvem),
        (false, true) => Some(LadoVazio::Local),
        (false, false) => None,
    }
}

/// Detecta diferença acentuada (>50%) entre os itens de topo dos dois lados
/// quando nenhum está totalmente vazio, para registrar aviso antes do bisync.
pub(crate) fn risco_parcial_de_apagar(
    resync: bool,
    remotos: usize,
    locais: usize,
) -> Option<LadoVazio> {
    if resync || remotos == 0 || locais == 0 {
        return None;
    }
    if locais >= 4 && remotos * 2 < locais {
        return Some(LadoVazio::Nuvem);
    }
    if remotos >= 4 && locais * 2 < remotos {
        return Some(LadoVazio::Local);
    }
    None
}

/// Conta quantos itens existem no topo da pasta local.
pub(super) fn contar_itens_locais(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|entradas| {
            entradas
                .filter_map(Result::ok)
                .filter(|entrada| !e_lixo_do_sistema(&entrada.file_name().to_string_lossy()))
                .count()
        })
        .unwrap_or(1)
}

/// Arquivos que o sistema ou o editor criam sozinhos: não são conteúdo do
/// usuário, então uma pasta só com eles continua “vazia” para a trava de segurança.
fn e_lixo_do_sistema(nome: &str) -> bool {
    // Sem diferenciar maiúsculas: no Windows aparece `Desktop.ini`, `THUMBS.DB` etc.
    [".DS_Store", "desktop.ini", "Thumbs.db", ".brisasync_check"]
        .iter()
        .any(|lixo| nome.eq_ignore_ascii_case(lixo))
        || nome.starts_with(".~")
        || nome.starts_with("~$")
}

/// Conta quantos itens existem no topo da pasta remota. `None` quando não deu
/// para saber (sem rede, por exemplo) — nesse caso a trava não opina.
pub(super) async fn contar_itens_remotos(
    state: &AppState,
    account: &str,
    remote: &str,
) -> Option<usize> {
    let resposta = state
        .rclone
        .call(
            "operations/list",
            json!({ "fs": format!("{account}:"), "remote": remote }),
            Duration::from_secs(30),
        )
        .await
        .ok()?;
    Some(
        resposta
            .get("list")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(1),
    )
}

/// Remove travas (`*.lck`) que sobraram de uma execução interrompida.
///
/// O bisync recusa começar com "prior lock file found" quando o app foi fechado
/// no meio de uma sincronização. Como só chamamos isto quando o app **não** tem
/// tarefa rodando, qualquer trava encontrada é resto — e travas com menos de um
/// minuto são respeitadas por via das dúvidas.
pub(crate) async fn limpar_travas_do_bisync(state: &AppState) -> usize {
    let Ok(paths) = state
        .rclone
        .call("config/paths", json!({}), Duration::from_secs(15))
        .await
    else {
        return 0;
    };
    let Some(cache) = paths.get("cache").and_then(Value::as_str) else {
        return 0;
    };
    remover_travas_antigas(&Path::new(cache).join("bisync"), Duration::from_secs(60))
}

/// Remove `*.lck` mais velhos que `idade_minima` em `dir`.
pub(super) fn remover_travas_antigas(dir: &Path, idade_minima: Duration) -> usize {
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return 0;
    };

    let agora = std::time::SystemTime::now();
    let mut removidas = 0;
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        if caminho.extension().and_then(|ext| ext.to_str()) != Some("lck") {
            continue;
        }
        let velha = entrada
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(|modificado| agora.duration_since(modificado).ok())
            .map(|idade| idade >= idade_minima)
            .unwrap_or(true);
        if velha && std::fs::remove_file(&caminho).is_ok() {
            removidas += 1;
        }
    }
    removidas
}

pub(super) async fn stop_running_jobs(state: &AppState) {
    // Só as tarefas
    // Só as tarefas que o app disparou: o `job/list` do rclone inclui as próprias
    // chamadas RC (inclusive esta), então parar tudo por ele derrubava o daemon.
    let ids = state.running_job_ids().await;

    for id in ids {
        // Interrompida pelo usuário não é falha: sai da fila sem atividade falsa.
        state.mark_job_done(id).await;
        let _ = state
            .rclone
            .call("job/stop", json!({ "jobid": id }), Duration::from_secs(5))
            .await;
    }
}

/// Para as tarefas de **uma** pasta, sem tocar nas das outras. Usada quando a
/// pasta é desativada ou removida: sem isto o rclone seguiria enviando arquivos
/// mesmo depois de o cartão sumir da tela.
pub async fn stop_profile_jobs(state: &AppState, profile_id: &str) {
    let ids: Vec<u64> = {
        let jobs = state.jobs.lock().await;
        jobs.iter()
            .filter(|(_, record)| !record.done && record.profile_id == profile_id)
            .map(|(id, _)| *id)
            .collect()
    };
    for id in ids {
        state.mark_job_done(id).await;
        if let Err(erro) = state
            .rclone
            .call("job/stop", json!({ "jobid": id }), Duration::from_secs(5))
            .await
        {
            eprintln!("não foi possível parar a tarefa {id}: {erro}");
        }
    }
}

pub async fn start_profile(state: &AppState, id: &str, force_resync: bool) -> AppResult<Snapshot> {
    start_profile_with(state, id, force_resync, false, true).await
}

/// Pedido vindo do agendador: sem aviso de conclusão quando nada mudou.
pub async fn start_profile_auto(state: &AppState, id: &str) -> AppResult<Snapshot> {
    start_profile_with(state, id, false, false, false).await
}

/// O usuário confirmou as exclusões que a trava `maxDelete` barrou: uma rodada
/// com `force`, que aceita apagar mais da metade dos arquivos de um lado.
pub async fn start_profile_confirmando_exclusoes(
    state: &AppState,
    id: &str,
) -> AppResult<Snapshot> {
    start_profile_with(state, id, false, true, true).await
}

pub(super) async fn start_profile_with(
    state: &AppState,
    id: &str,
    force_resync: bool,
    confirmar_exclusoes: bool,
    manual: bool,
) -> AppResult<Snapshot> {
    // Um segundo pedido para a mesma pasta (bandeja + janela, dois cliques
    // rápidos) devolveria duas tarefas bisync concorrentes brigando pelo mesmo
    // arquivo de trava. Se já existe um pedido em preparação, devolvemos o
    // estado atual, que é exatamente o que o usuário pediu.
    if !state.begin_start(id).await {
        return Ok(snapshot(state).await);
    }
    // A trava `starting` só cobre a preparação e é liberada assim que o job é
    // registrado. Sem esta checagem, um novo pedido depois disso (clique
    // repetido, tentativa agendada) dispararia um segundo bisync para a mesma
    // pasta — que brigaria pela trava do rclone e marcaria erro no perfil.
    // Se já há uma rodada em andamento, devolvemos o estado atual.
    if state.perfil_tem_job_pendente(id).await {
        state.end_start(id).await;
        return Ok(snapshot(state).await);
    }
    let result = start_profile_inner(state, id, force_resync, confirmar_exclusoes, manual).await;
    state.end_start(id).await;
    result
}

/// Registra a tarefa recém-criada e reconfere a pausa: ela pode ter chegado
/// entre a checagem antes do `sync/bisync` e o retorno do daemon. Sem isto o
/// job nasceria depois de "Todas as tarefas foram paradas" e rodaria escondido.
/// Registra primeiro e confere depois, para que quem pausar em seguida já
/// enxergue a tarefa; se a pausa está ligada, marca como concluída ANTES de
/// pedir `job/stop` (mesma ordem de `stop_profile_jobs`, para o monitor não
/// tratar a parada como resultado da rodada).
pub(crate) async fn registrar_ou_parar(
    state: &AppState,
    job_id: u64,
    record: JobRecord,
) -> AppResult<()> {
    state.jobs.lock().await.insert(job_id, record);
    if state.paused.load(Ordering::SeqCst) {
        state.mark_job_done(job_id).await;
        // Melhor esforço: se o daemon não responder, o erro abaixo já impede a
        // rodada de aparecer como ativa.
        if let Err(erro) = state
            .rclone
            .call(
                "job/stop",
                json!({ "jobid": job_id }),
                Duration::from_secs(5),
            )
            .await
        {
            eprintln!("não foi possível parar a tarefa {job_id}: {erro}");
        }
        return Err(AppError::new(crate::idioma::texto(
            "a sincronização está pausada",
            "sync is paused",
        )));
    }
    Ok(())
}

pub(super) async fn start_profile_inner(
    state: &AppState,
    id: &str,
    force_resync: bool,
    confirmar_exclusoes: bool,
    manual: bool,
) -> AppResult<Snapshot> {
    let profile = perfil_pronto_para_rodar(state, id).await?;

    // O proxy mudou enquanto havia tarefa rodando: o daemon ficou com o antigo
    // (ele vai por variável de ambiente). Com tudo parado, reinicia.
    if state.pending_jobs().await.is_empty() && state.rclone.proxy_desatualizado().await {
        state.rclone.stop().await;
    }
    state.rclone.ensure().await?;

    let remote = preparar_pastas(state, &profile).await?;
    let filters = regras_de_filtro(state, &profile).await;
    let filtros = filters.join("\n");
    let resync = precisa_ressincronizar(
        force_resync,
        profile.resync_needed,
        profile.filters_applied.as_deref(),
        &filtros,
    );

    if deve_conferir_lados(force_resync, resync, profile.last_sync.is_some()) {
        conferir_lados(state, &profile).await?;
    }
    let (bandwidth, conflict_resolve) = opcoes_da_rodada(state).await;
    // O limite de banda vai pelo daemon (`core/bwlimit`): o `sync/bisync` ignora
    // em silêncio um campo `bwlimit`, então antes ele não valia nada.
    aplicar_bwlimit(state, &bandwidth).await;
    limpar_travas_se_nada_roda(state, &profile.id).await;

    let trash_dir = state.dir.join("lixeira").join(&profile.id);
    let _ = std::fs::create_dir_all(&trash_dir);

    let params = parametros_do_bisync(
        &remote,
        &profile.local_path,
        resync,
        filters,
        &trash_dir,
        &lixeira_da_nuvem(&profile.account, &profile.id),
        conflict_resolve,
        confirmar_exclusoes && !resync,
    );

    // A pausa pode ter chegado durante a preparação (listagem remota lenta,
    // criação de pastas, limpeza de travas). Sem reconferir aqui, uma rodada
    // começaria logo depois de "Todas as tarefas foram paradas". Como ainda não
    // registramos nenhuma tarefa, basta desistir antes de disparar o bisync.
    if state.paused.load(Ordering::SeqCst) {
        return Err(AppError::new(crate::idioma::texto(
            "a sincronização está pausada",
            "sync is paused",
        )));
    }

    let response = state
        .rclone
        .call("sync/bisync", params, Duration::from_secs(60))
        .await?;

    let job_id = response
        .get("jobid")
        .and_then(Value::as_u64)
        .ok_or_else(|| AppError::new("o rclone não retornou um identificador de tarefa"))?;

    registrar_ou_parar(
        state,
        job_id,
        JobRecord {
            profile_id: profile.id.clone(),
            profile_name: if profile.remote_path.is_empty() {
                profile.account.clone()
            } else {
                profile.remote()
            },
            started_at: now_ms(),
            resync,
            done: false,
            misses: 0,
            manual,
            filtros,
            escritas_locais: None,
            alvo: (profile.remote(), profile.local_path.clone()),
        },
    )
    .await?;

    // Só o que o usuário pediu (ou uma ressincronização, que muda o estado das
    // listas) entra na atividade: verificações automáticas de minuto a minuto
    // poluiriam a linha do tempo.
    if manual || resync {
        state
            .push_activity(
                "sync",
                if resync {
                    crate::idioma::texto("Ressincronização iniciada", "Resync started")
                } else if confirmar_exclusoes {
                    crate::idioma::texto("Exclusões confirmadas", "Deletions confirmed")
                } else {
                    crate::idioma::texto("Sincronização iniciada", "Sync started")
                },
                &format!("{} ↔ {}", remote, profile.local_path),
                Some(&profile.id),
            )
            .await;
    }

    Ok(snapshot(state).await)
}

/// A pasta existe, está ativa e o app não está pausado.
async fn perfil_pronto_para_rodar(state: &AppState, id: &str) -> AppResult<Profile> {
    if state.paused.load(Ordering::SeqCst) {
        return Err(AppError::new(crate::idioma::texto(
            "a sincronização está pausada",
            "sync is paused",
        )));
    }

    let profile = state
        .profiles
        .lock()
        .await
        .iter()
        .find(|profile| profile.id == id)
        .cloned()
        .ok_or_else(|| AppError::new("pasta não encontrada"))?;

    if !profile.enabled {
        return Err(AppError::new("esta pasta está desativada"));
    }
    Ok(profile)
}

/// Decide se a rodada confere os dois lados antes do bisync. Com `--force-resync`
/// explícito do usuário não há o que conferir; já um resync pendente só dispensa
/// a conferência se a pasta nunca sincronizou (não há o que perder). Uma pasta
/// que já sincronizou e está marcada para resync (disco desmontado, por
/// exemplo) continua sendo conferida.
pub(crate) fn deve_conferir_lados(force_resync: bool, resync: bool, ja_sincronizou: bool) -> bool {
    !force_resync && (!resync || ja_sincronizou)
}

/// A pasta local precisa existir. Se já sincronizou e sumiu (disco externo
/// desconectado), recriá-la vazia faria a nuvem ser baixada para o lugar errado
/// ou as exclusões atravessarem para a nuvem; então só criamos na primeira vez.
pub(crate) fn pasta_local_disponivel(caminho: &Path, ja_sincronizou: bool) -> AppResult<()> {
    if caminho.is_dir() {
        return Ok(());
    }
    if ja_sincronizou {
        return Err(AppError::new(crate::idioma::escolhe(
            format!(
                "a pasta local {} não existe (disco desconectado?). Nada foi baixado.",
                caminho.display()
            ),
            format!(
                "the local folder {} does not exist (disk unplugged?). Nothing was downloaded.",
                caminho.display()
            ),
        )));
    }
    std::fs::create_dir_all(caminho).map_err(|error| {
        AppError::new(format!(
            "não foi possível preparar a pasta local {}: {error}",
            caminho.display()
        ))
    })
}

/// Pastas que o app não aceita como local: a raiz, a home inteira e qualquer
/// uma que contenha ou esteja dentro dos dados do próprio app/rclone (a
/// sincronização misturaria configuração, tokens e lixeira com os arquivos).
pub(crate) fn pasta_local_proibida(
    candidata: &Path,
    protegidas: &[PathBuf],
    home: Option<&Path>,
) -> bool {
    if candidata.parent().is_none() || home.is_some_and(|h| candidata == h) {
        return true;
    }
    protegidas
        .iter()
        .any(|p| candidata.starts_with(p) || p.starts_with(candidata))
}

/// Caminho canônico mesmo quando o final ainda não existe: resolve (symlinks,
/// prefixo `\\?\` do Windows) o ancestral existente mais longo e reanexa o
/// resto. Sem isso, uma pasta ainda inexistente seria comparada pelo texto cru
/// contra caminhos canonizados e escaparia da proteção.
pub(crate) fn canonico_com_ancestral(caminho: &Path) -> PathBuf {
    use std::path::Component;
    // Relativo vira absoluto: senão, sem ancestral existente, ficaria relativo.
    let absoluto = if caminho.is_relative() {
        std::env::current_dir()
            .map(|cwd| cwd.join(caminho))
            .unwrap_or_else(|_| caminho.to_path_buf())
    } else {
        caminho.to_path_buf()
    };
    let partes: Vec<Component> = absoluto.components().collect();
    // Maior prefixo que existe no disco; o resto é a cauda ainda inexistente.
    for n in (1..=partes.len()).rev() {
        let prefixo: PathBuf = partes[..n].iter().collect();
        let Ok(mut real) = std::fs::canonicalize(&prefixo) else {
            continue;
        };
        // `..` e `.` da cauda são resolvidos na escrita: `<home>/novo/..` é a
        // própria home, e comparar o texto cru deixaria passar.
        for parte in &partes[n..] {
            match parte {
                Component::ParentDir => {
                    real.pop();
                }
                Component::CurDir => {}
                outra => real.push(outra.as_os_str()),
            }
        }
        return real;
    }
    absoluto
}

/// Pastas protegidas em disco: a do app e a `config`/`cache` do rclone.
pub(crate) async fn pastas_protegidas(state: &AppState) -> Vec<PathBuf> {
    let mut lista = vec![canonico_com_ancestral(&state.dir)];
    if let Ok(paths) = state
        .rclone
        .call("config/paths", json!({}), Duration::from_secs(15))
        .await
    {
        for campo in ["config", "cache"] {
            let Some(valor) = paths.get(campo).and_then(Value::as_str) else {
                continue;
            };
            let mut caminho = PathBuf::from(valor);
            // `config` é o arquivo rclone.conf: o que se protege é a pasta dele.
            if campo == "config" {
                if let Some(pai) = caminho.parent() {
                    caminho = pai.to_path_buf();
                }
            }
            lista.push(canonico_com_ancestral(&caminho));
        }
    }
    lista
}

/// Recusa (com mensagem bilíngue) uma pasta local proibida.
pub(crate) async fn validar_pasta_local_permitida(
    state: &AppState,
    local_path: &str,
) -> AppResult<()> {
    let candidata = canonico_com_ancestral(Path::new(local_path));
    // No Windows `HOME` quase nunca existe; a pasta pessoal vem de `USERPROFILE`.
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|h| canonico_com_ancestral(Path::new(&h)));
    if pasta_local_proibida(&candidata, &pastas_protegidas(state).await, home.as_deref()) {
        return Err(AppError::new(crate::idioma::texto(
            "esta pasta não pode ser sincronizada: é a raiz do disco, a sua pasta pessoal inteira ou contém os dados do próprio BrisaSync/rclone. Escolha outra pasta.",
            "this folder cannot be synced: it is the disk root, your whole home folder or it holds BrisaSync/rclone's own data. Choose another folder.",
        )));
    }
    Ok(())
}

/// Garante as duas pastas (local e na nuvem) e devolve o caminho do rclone
/// para a da nuvem.
async fn preparar_pastas(state: &AppState, profile: &Profile) -> AppResult<String> {
    pasta_local_disponivel(Path::new(&profile.local_path), profile.last_sync.is_some())?;

    if profile.remote_path.is_empty() {
        return Ok(format!("{}:", profile.account));
    }
    state
        .rclone
        .call(
            "operations/mkdir",
            json!({ "fs": format!("{}:", profile.account), "remote": profile.remote_path }),
            Duration::from_secs(30),
        )
        .await?;
    Ok(profile.remote())
}

/// Faz o nome de uma pasta valer como texto no filtro do rclone: `*`, `?`, `[`,
/// `]`, `{`, `}` e `\` têm sentido de padrão, então ganham uma `\` na frente.
/// Sem isso, "Fotos [2020]" viraria uma classe de caracteres, não casaria com a
/// pasta e ela seria sincronizada mesmo excluída.
pub(crate) fn escapar_glob(nome: &str) -> String {
    let mut saida = String::with_capacity(nome.len());
    for c in nome.chars() {
        if matches!(c, '\\' | '*' | '?' | '[' | ']' | '{' | '}') {
            saida.push('\\');
        }
        saida.push(c);
    }
    saida
}

/// Regras de filtro da rodada: as de ignorar dos Ajustes, as subpastas
/// excluídas da pasta e, na raiz de um OneDrive, o Cofre Pessoal.
async fn regras_de_filtro(state: &AppState, profile: &Profile) -> Vec<String> {
    let mut filters: Vec<String> = state
        .settings
        .lock()
        .await
        .ignore_rules
        .iter()
        .map(|rule| format!("- {rule}"))
        .collect();
    for folder in &profile.excluded_folders {
        let clean = folder.trim().trim_matches('/');
        if !clean.is_empty() {
            filters.push(format!("- /{}/**", escapar_glob(clean)));
        }
    }
    filters.extend(filtro_da_lixeira_da_nuvem(&profile.remote_path));
    // O "Cofre Pessoal" / "Personal Vault" do OneDrive Pessoal é bloqueado pela
    // API do Microsoft Graph e faz o bisync abortar com `ObjectHandle is Invalid`
    // ao sincronizar a raiz da conta.
    if profile.remote_path.is_empty() {
        let is_onedrive = list_accounts_inner(state)
            .await
            .map(|accs| {
                accs.iter()
                    .any(|a| a.name == profile.account && a.provider == "onedrive")
            })
            .unwrap_or(false);
        if is_onedrive {
            filters.push("- /Cofre Pessoal/**".to_string());
            filters.push("- /Cofre Pessoal".to_string());
            filters.push("- /Personal Vault/**".to_string());
            filters.push("- /Personal Vault".to_string());
        }
    }
    filters
}

/// Trava de segurança. Uma rodada de bisync propaga exclusões nos dois
/// sentidos: com a pasta na nuvem vazia (foi para a lixeira do Drive, por
/// exemplo) e a local cheia, a rodada apagaria os arquivos do computador e só
/// depois reclamaria com um "bisync aborted" incompreensível. Melhor barrar
/// antes de começar e dizer o que fazer. Diferença grande, mas sem lado vazio,
/// só vira aviso na atividade (o `maxDelete` do bisync cuida do resto).
async fn conferir_lados(state: &AppState, profile: &Profile) -> AppResult<()> {
    let Some(remotos) = contar_itens_remotos(state, &profile.account, &profile.remote_path).await
    else {
        return Ok(());
    };
    let locais = contar_itens_locais(Path::new(&profile.local_path));
    if let Some(lado) = risco_de_apagar_tudo(false, remotos == 0, locais == 0) {
        return Err(AppError::new(lado.mensagem()));
    }
    if let Some(lado) = risco_parcial_de_apagar(false, remotos, locais) {
        let detalhe = match lado {
            LadoVazio::Nuvem => crate::idioma::escolhe(
                format!(
                    "A nuvem tem bem menos itens ({remotos}) que a pasta local ({locais}); o limite de segurança (50%) protege contra exclusões em massa."
                ),
                format!(
                    "Cloud has far fewer items ({remotos}) than local folder ({locais}); the 50% safety limit protects against mass deletions."
                ),
            ),
            LadoVazio::Local => crate::idioma::escolhe(
                format!(
                    "A pasta local tem bem menos itens ({locais}) que a nuvem ({remotos}); o limite de segurança (50%) protege contra exclusões em massa."
                ),
                format!(
                    "Local folder has far fewer items ({locais}) than cloud ({remotos}); the 50% safety limit protects against mass deletions."
                ),
            ),
        };
        state
            .push_activity(
                "info",
                crate::idioma::texto(
                    "Diferença grande entre nuvem e computador",
                    "Large difference between cloud and computer",
                ),
                &detalhe,
                Some(&profile.id),
            )
            .await;
    }
    Ok(())
}

/// Monta o `--bwlimit` do rclone (`subida:descida`). Um sentido sem limite vira
/// `off`: passar só um número aplicaria o mesmo limite aos dois sentidos.
pub(crate) fn formato_bwlimit(up: &str, down: &str) -> Option<String> {
    match (up.trim(), down.trim()) {
        ("", "") => None,
        ("", down) => Some(format!("off:{down}")),
        (up, "") => Some(format!("{up}:off")),
        (up, down) => Some(format!("{up}:{down}")),
    }
}

/// Aceita vazio (sem limite) ou número com decimal opcional e no máximo um
/// sufixo de unidade (`B K M G T P`). Sem regex, para não pesar o binário.
pub(crate) fn bwlimit_valido(valor: &str) -> bool {
    let v = valor.trim();
    if v.is_empty() {
        return true;
    }
    let numero = match v.chars().last() {
        Some(c) if "BKMGTPbkmgtp".contains(c) => &v[..v.len() - 1],
        _ => v,
    };
    let mut partes = numero.splitn(2, '.');
    let inteira = partes.next().unwrap_or("");
    let fracao = partes.next();
    let so_digitos = |x: &str| x.chars().all(|c| c.is_ascii_digit());
    so_digitos(inteira)
        && fracao.is_none_or(so_digitos)
        && (!inteira.is_empty() || fracao.is_some_and(|f| !f.is_empty()))
}

/// Limite de banda (`subida:descida`) e política de conflito dos Ajustes, no
/// formato do bisync.
async fn opcoes_da_rodada(state: &AppState) -> (Option<String>, &'static str) {
    let settings = state.settings.lock().await;
    let bw = formato_bwlimit(&settings.bandwidth_up, &settings.bandwidth_down);
    let resolve = match settings.conflict_policy.as_str() {
        "newer" => "newer",
        "remote" => "path1",
        "local" => "path2",
        _ => "none",
    };
    (bw, resolve)
}

/// Aplica o limite de banda no daemon via `core/bwlimit`. `None` desliga o
/// limite — senão uma configuração antiga continuaria valendo depois de o
/// usuário limpar os campos. O formato `subida:descida` é o mesmo do `--bwlimit`
/// (Tx = subida, Rx = descida). É melhor-esforço: uma falha é registrada, mas
/// não aborta a sincronização.
async fn aplicar_bwlimit(state: &AppState, bandwidth: &Option<String>) {
    let rate = bandwidth.as_deref().unwrap_or("off").to_string();
    if let Err(erro) = state
        .rclone
        .call(
            "core/bwlimit",
            json!({ "rate": rate }),
            Duration::from_secs(10),
        )
        .await
    {
        eprintln!("não foi possível aplicar o limite de banda ({rate}): {erro}");
    }
}

/// Trava de execução interrompida (app fechado no meio de um bisync) faria a
/// pasta falhar para sempre. Só limpa quando nada está rodando.
async fn limpar_travas_se_nada_roda(state: &AppState, profile_id: &str) {
    if !state.pending_jobs().await.is_empty() {
        return;
    }
    let removidas = limpar_travas_do_bisync(state).await;
    if removidas > 0 {
        state
            .push_activity(
                "info",
                crate::idioma::texto("Trava antiga do bisync removida", "Old bisync lock removed"),
                &crate::idioma::escolhe(
                    format!("{removidas} arquivo(s) .lck de uma execução interrompida"),
                    format!("{removidas} .lck file(s) from an interrupted run"),
                ),
                Some(profile_id),
            )
            .await;
    }
}

/// Decide se a rodada precisa de `--resync`: pedido explícito, estado marcado
/// pelo monitor, ou regras de filtro diferentes das que montaram as listas
/// atuais (perfil sem registro conta como "sem regras", que era o que o rclone
/// recebia antes de `_filter`).
pub(crate) fn precisa_ressincronizar(
    forcado: bool,
    marcado: bool,
    filtros_aplicados: Option<&str>,
    filtros_atuais: &str,
) -> bool {
    forcado || marcado || filtros_aplicados.unwrap_or("") != filtros_atuais
}

/// Pasta da nuvem onde o bisync guarda a versão que perdeu na ressincronização.
/// Fica na raiz da conta, e não dentro da pasta sincronizada, porque o rclone
/// exige o `backupDir1` no mesmo remoto do `path1`.
pub(crate) fn lixeira_da_nuvem(account: &str, profile_id: &str) -> String {
    format!("{account}:.brisasync-lixeira/{profile_id}")
}

/// Só quando a pasta sincronizada é a raiz da conta o `backupDir1` cai dentro do
/// `path1`, e o rclone recusa essa sobreposição a menos que o filtro a exclua
/// (de quebra, a lixeira não é sincronizada de volta para o computador). Com
/// uma subpasta, a lixeira já fica fora do `path1` e nenhum filtro é preciso.
pub(crate) fn filtro_da_lixeira_da_nuvem(remote_path: &str) -> Option<String> {
    remote_path
        .trim_matches('/')
        .is_empty()
        .then(|| "- /.brisasync-lixeira/**".to_string())
}

/// Parâmetros de `sync/bisync` de uma rodada. Fica separado de
/// `start_profile_inner` para que o teste de integração (`teste_bisync.rs`) rode
/// o rclone de verdade com exatamente o que o app manda.
// Um argumento por campo do pedido: um struct só repetiria os mesmos nomes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn parametros_do_bisync(
    remote: &str,
    local: &str,
    resync: bool,
    filters: Vec<String>,
    trash_dir: &Path,
    trash_nuvem: &str,
    conflict_resolve: &str,
    confirmar_exclusoes: bool,
) -> Value {
    let mut params = json!({
        "path1": remote,
        "path2": local,
        "resync": resync,
        // O `sync/bisync` não tem parâmetro de filtros próprio: as regras vão no
        // `_filter` genérico da API RC (as mesmas do `--filter` do CLI). Um campo
        // `filters` seria ignorado em silêncio — e as regras de ignorar, as pastas
        // excluídas e o Cofre Pessoal do OneDrive passariam direto.
        "_filter": { "FilterRule": filters },
        // Sem este, um resync `newer` sobrescreveria a versão mais velha da
        // nuvem sem guardar nada: só o lado do computador tinha cópia.
        "backupDir1": trash_nuvem,
        "backupDir2": trash_dir.to_string_lossy().to_string(),
        // Pela API RC o bisync *não* herda o padrão de 50% do CLI: sem este campo
        // `maxDelete` vale 0 e qualquer exclusão aborta com "too many deletes"
        // (o usuário apaga um arquivo e a pasta fica presa em erro).
        "maxDelete": 50,
        // Como o bisync guarda as duas versões de um arquivo que mudou dos dois
        // lados. O padrão do rclone (`--conflict-loser num`) gera
        // `nota.txt.conflict1` / `.conflict2`, que a aba Conflitos não reconhece;
        // com `pathname` + este sufixo saem `nota.txt..path1` (a da nuvem, que é
        // o path1) e `nota.txt..path2` (a deste computador) — os nomes que
        // `collect_conflict_files` procura e que `resolve_conflict` valida.
        "conflictResolve": conflict_resolve,
        "conflictLoser": "pathname",
        "conflictSuffix": ".path1,.path2",
        "_async": true
    });
    if resync {
        // Numa ressincronização, o arquivo que difere dos dois lados fica com a
        // versão mais nova. O padrão do rclone (`path1`) faz a nuvem ganhar
        // sempre: uma edição feita neste computador desde a última rodada seria
        // trocada pela versão antiga da nuvem — e o resync roda sozinho quando
        // o rclone pede ou quando as regras de ignorar mudam.
        // Só com `resync`: no rclone, `resyncMode` implica `--resync`, e numa
        // rodada normal as exclusões deixariam de ser aplicadas.
        params["resyncMode"] = Value::String("newer".to_string());
    }
    // Só quando o usuário confirmou: `force` desliga a trava do `maxDelete`
    // nesta rodada, e só nela.
    if confirmar_exclusoes {
        params["force"] = Value::Bool(true);
    }
    params
}

#[tauri::command]
pub async fn start_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    resync: Option<bool>,
    force: Option<bool>,
) -> AppResult<Snapshot> {
    // Um pedido manual recomeça a contagem de novas tentativas.
    state.reset_attempts(&id).await;
    let result = if force.unwrap_or(false) {
        start_profile_confirmando_exclusoes(&state, &id).await?
    } else {
        start_profile(&state, &id, resync.unwrap_or(false)).await?
    };
    let _ = app.emit("sync://changed", ());
    Ok(result)
}

#[tauri::command]
pub async fn set_paused(
    app: AppHandle,
    state: State<'_, AppState>,
    paused: bool,
    duration_min: Option<u64>,
) -> AppResult<Snapshot> {
    state.paused.store(paused, Ordering::SeqCst);
    let until = if paused {
        duration_min
            .filter(|&m| m > 0)
            .map(|m| now_ms().saturating_add(m.saturating_mul(60_000)))
            .unwrap_or(0)
    } else {
        0
    };
    state.pause_until.store(until, Ordering::SeqCst);

    if paused {
        stop_running_jobs(&state).await;
        state
            .push_activity(
                "info",
                crate::idioma::texto("Sincronização pausada", "Sync paused"),
                crate::idioma::texto("Todas as tarefas foram paradas.", "All jobs were stopped."),
                None,
            )
            .await;
    } else {
        let profiles = state.profiles.lock().await.clone();
        for profile in profiles.into_iter().filter(|profile| profile.enabled) {
            if let Err(error) = start_profile(&state, &profile.id, false).await {
                state
                    .push_activity(
                        "error",
                        crate::idioma::texto("Falha ao retomar", "Could not resume"),
                        &error.message,
                        Some(&profile.id),
                    )
                    .await;
            }
        }
    }

    let snapshot = snapshot(&state).await;
    let _ = app.emit("sync://snapshot", snapshot.clone());
    Ok(snapshot)
}

#[tauri::command]
pub async fn stop_all(app: AppHandle, state: State<'_, AppState>) -> AppResult<Snapshot> {
    stop_running_jobs(&state).await;
    let snapshot = snapshot(&state).await;
    let _ = app.emit("sync://snapshot", snapshot.clone());
    Ok(snapshot)
}

#[tauri::command]
pub async fn sync_status(state: State<'_, AppState>) -> AppResult<Snapshot> {
    Ok(snapshot(&state).await)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pasta_so_com_lixo_do_sistema_conta_como_vazia() {
        let pasta = std::env::temp_dir().join(format!("brisa-lixo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        for nome in [
            ".DS_Store",
            "desktop.ini",
            "Thumbs.db",
            "Desktop.ini",
            "THUMBS.DB",
            ".brisasync_check",
            ".~lock.a#",
            "~$doc.docx",
        ] {
            std::fs::write(pasta.join(nome), b"").unwrap();
        }
        assert_eq!(super::contar_itens_locais(&pasta), 0);
        std::fs::write(pasta.join("a.txt"), b"x").unwrap();
        assert_eq!(super::contar_itens_locais(&pasta), 1);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn formato_bwlimit_por_sentido() {
        use super::formato_bwlimit;
        assert_eq!(formato_bwlimit("", ""), None);
        assert_eq!(formato_bwlimit("", "500k"), Some("off:500k".into()));
        assert_eq!(formato_bwlimit("1M", ""), Some("1M:off".into()));
        assert_eq!(formato_bwlimit("1M", "500k"), Some("1M:500k".into()));
    }

    #[test]
    fn bwlimit_valido_aceita_so_numero_com_unidade() {
        use super::bwlimit_valido;
        assert!(bwlimit_valido("") && bwlimit_valido("1.5M") && bwlimit_valido("800k"));
        assert!(bwlimit_valido("100") && bwlimit_valido(".5k"));
        assert!(!bwlimit_valido("abc") && !bwlimit_valido("5MM") && !bwlimit_valido("-1M"));
        assert!(!bwlimit_valido("M") && !bwlimit_valido(".") && !bwlimit_valido("1.2.3"));
    }

    #[tokio::test]
    async fn pausa_durante_a_preparacao_para_o_job() {
        use crate::state::{AppState, JobRecord};
        use std::sync::atomic::Ordering;
        let dir =
            std::env::temp_dir().join(format!("brisasync-teste-pausa-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::load(dir.clone());
        let registro = || JobRecord {
            profile_id: "p".to_string(),
            profile_name: "p".to_string(),
            started_at: 0,
            resync: false,
            done: false,
            misses: 0,
            manual: false,
            filtros: String::new(),
            escritas_locais: None,
            alvo: ("c:".to_string(), "/x".to_string()),
        };
        state.paused.store(true, Ordering::SeqCst);
        assert!(super::registrar_ou_parar(&state, 7, registro())
            .await
            .is_err());
        assert!(state.running_job_ids().await.is_empty());
        state.paused.store(false, Ordering::SeqCst);
        assert!(super::registrar_ou_parar(&state, 8, registro())
            .await
            .is_ok());
        assert_eq!(state.running_job_ids().await, vec![8]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn escapar_glob_trata_o_nome_como_texto() {
        use super::escapar_glob;
        assert_eq!(escapar_glob("Fotos [2020]"), r"Fotos \[2020\]");
        assert_eq!(escapar_glob("a{b}*?"), r"a\{b\}\*\?");
        assert_eq!(escapar_glob("Relatórios 2026"), "Relatórios 2026");
        assert_eq!(escapar_glob(r"a\b"), r"a\\b");
    }

    use super::{
        canonico_com_ancestral, deve_conferir_lados, filtro_da_lixeira_da_nuvem, lixeira_da_nuvem,
        parametros_do_bisync, pasta_local_disponivel, pasta_local_proibida,
    };
    use std::path::{Path, PathBuf};

    #[test]
    fn conferencia_dos_lados_segue_a_tabela() {
        assert!(deve_conferir_lados(false, true, true));
        assert!(!deve_conferir_lados(true, true, true));
        assert!(!deve_conferir_lados(false, true, false));
        assert!(deve_conferir_lados(false, false, false));
    }

    #[test]
    fn pasta_sumida_nao_e_recriada_se_ja_sincronizou() {
        let sumida = std::env::temp_dir().join("brisasync-sumida-xyz");
        assert!(pasta_local_disponivel(&sumida, true).is_err());
        assert!(!sumida.exists());
    }

    #[test]
    fn pasta_nova_e_criada_quando_nunca_sincronizou() {
        let nova = std::env::temp_dir().join(format!("brisasync-nova-{}", std::process::id()));
        assert!(pasta_local_disponivel(&nova, false).is_ok());
        assert!(nova.is_dir());
        let _ = std::fs::remove_dir(&nova);
        // Existente passa nos dois casos.
        let existente = std::env::temp_dir();
        assert!(pasta_local_disponivel(&existente, true).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn inexistente_atras_de_symlink_continua_dentro_da_protegida() {
        let base = std::env::temp_dir().join(format!("brisasync-sym-{}", std::process::id()));
        let real = base.join("real");
        std::fs::create_dir_all(&real).unwrap();
        let elo = base.join("elo");
        std::os::unix::fs::symlink(&real, &elo).unwrap();
        let protegida = canonico_com_ancestral(&real);
        // `elo/dados/x` ainda não existe e passa por um symlink.
        let candidata = canonico_com_ancestral(&elo.join("dados").join("x"));
        assert_eq!(candidata, protegida.join("dados").join("x"));
        assert!(pasta_local_proibida(&candidata, &[protegida], None));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ponto_ponto_na_cauda_inexistente_e_normalizado() {
        let base = std::env::temp_dir().join(format!("brisasync-pp-{}", std::process::id()));
        let home = base.join("home");
        let prot = base.join("dados").join("app");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&prot).unwrap();
        let home = canonico_com_ancestral(&home);
        let prot = canonico_com_ancestral(&prot);

        // `<home>/novo/..` é a própria home.
        let c = canonico_com_ancestral(&home.join("novo").join(".."));
        assert_eq!(c, home);
        assert!(pasta_local_proibida(&c, &[], Some(&home)));

        // `<prot>/novo/../..` é o pai da pasta protegida (a contém).
        let c = canonico_com_ancestral(&prot.join("novo").join("..").join(".."));
        assert_eq!(c, prot.parent().unwrap());
        assert!(pasta_local_proibida(&c, std::slice::from_ref(&prot), None));

        // Filha inexistente e comum da home segue permitida.
        let c = canonico_com_ancestral(&home.join("novo").join("a"));
        assert!(!pasta_local_proibida(&c, &[], Some(&home)));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn caminho_relativo_sem_ancestral_vira_absoluto() {
        assert!(canonico_com_ancestral(Path::new("brisasync-rel-inexistente/x")).is_absolute());
    }

    #[test]
    fn pastas_proibidas() {
        let app = PathBuf::from("/home/u/.config/app.brisasync.BrisaSync");
        let home = Some(Path::new("/home/u"));
        assert!(pasta_local_proibida(
            Path::new("/home/u"),
            std::slice::from_ref(&app),
            home
        ));
        assert!(pasta_local_proibida(
            Path::new("/home/u/.config"),
            std::slice::from_ref(&app),
            None
        ));
        assert!(pasta_local_proibida(Path::new("/"), &[], None));
        assert!(pasta_local_proibida(
            &app.join("lixeira"),
            std::slice::from_ref(&app),
            None
        ));
        assert!(!pasta_local_proibida(
            Path::new("/home/u/Docs"),
            &[app],
            home
        ));
    }

    fn params(resync: bool, confirmar: bool) -> serde_json::Value {
        parametros_do_bisync(
            "conta:Docs",
            "/home/alguem/Docs",
            resync,
            vec![],
            Path::new("/tmp/lixeira"),
            "conta:.brisasync-lixeira/p1",
            "none",
            confirmar,
        )
    }

    #[test]
    fn resync_mode_so_acompanha_a_ressincronizacao() {
        // No rclone, `resyncMode` implica `--resync`: numa rodada normal ele
        // faria toda sincronização juntar os dois lados e ignorar exclusões.
        assert!(params(false, false).get("resyncMode").is_none());
        assert_eq!(params(true, false)["resyncMode"], "newer");
    }

    #[test]
    fn force_so_quando_o_usuario_confirma() {
        assert!(params(false, false).get("force").is_none());
        assert_eq!(params(false, true)["force"], true);
        assert_eq!(params(false, false)["maxDelete"], 50);
    }

    #[test]
    fn a_nuvem_tambem_tem_copia_de_seguranca() {
        assert_eq!(
            params(false, false)["backupDir1"],
            "conta:.brisasync-lixeira/p1"
        );
        assert_eq!(
            lixeira_da_nuvem("conta", "p1"),
            "conta:.brisasync-lixeira/p1"
        );
    }

    #[test]
    fn filtro_da_lixeira_so_na_raiz_da_conta() {
        assert_eq!(
            filtro_da_lixeira_da_nuvem(""),
            Some("- /.brisasync-lixeira/**".into())
        );
        assert_eq!(filtro_da_lixeira_da_nuvem("Docs"), None);
    }
}

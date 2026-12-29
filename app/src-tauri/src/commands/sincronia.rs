//! Rodadas de sincronização: travas de segurança, parâmetros do bisync,
//! início, pausa e parada.

use super::links::SemLinks;
use super::*;
use crate::condicoes::FORA_DAS_CONDICOES;
use crate::filtro::Filtro;
use std::collections::HashSet;
use std::path::PathBuf;
use tauri::Manager;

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

    pub(crate) fn mensagem_en(self) -> &'static str {
        match self {
            Self::Nuvem => {
                "the cloud folder is empty and the local one has files: syncing now would delete \
                 everything on the computer. Nothing was deleted. Check the cloud folder (the \
                 Drive trash keeps what left it); if the empty folder is intentional, click this \
                 error and choose Resync."
            }
            Self::Local => {
                "the local folder is empty and the cloud one has files: syncing now would delete \
                 everything in the cloud. Nothing was deleted. Recreate the local folder if it \
                 vanished by accident; if the empty folder is intentional, click this error and \
                 choose Resync."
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

/// Conta os itens do topo da pasta local que têm conteúdo que a sincronização
/// leva: arquivos, e subpastas com ao menos um arquivo em algum nível. O bisync
/// não cria pastas vazias do outro lado, então contá-las faria a trava ver uma
/// diferença que nunca some. O que as regras de filtro da rodada deixam de fora
/// (ignorar, pastas excluídas, Cofre Pessoal), em qualquer nível, não conta.
pub(super) fn contar_itens_locais(dir: &Path, filtro: &Filtro) -> usize {
    contar_itens_locais_ate(usize::MAX, dir, filtro)
}

/// `contar_itens_locais` que para ao chegar em `limite` itens.
pub(super) fn contar_itens_locais_ate(limite: usize, dir: &Path, filtro: &Filtro) -> usize {
    std::fs::read_dir(dir)
        .map(|entradas| {
            entradas
                .filter_map(Result::ok)
                .filter(|entrada| {
                    let nome = entrada.file_name().to_string_lossy().into_owned();
                    if e_lixo_do_sistema(&nome) {
                        return false;
                    }
                    match entrada.file_type() {
                        Ok(tipo) if tipo.is_dir() => {
                            !filtro.exclui_pasta(&nome)
                                && pasta_local_tem_arquivo(&entrada.path(), &nome, filtro)
                        }
                        _ => !filtro.exclui(&nome, false),
                    }
                })
                .take(limite)
                .count()
        })
        .unwrap_or(1)
}

/// Há algum arquivo que a rodada leva (nem lixo do sistema, nem filtrado)
/// nesta pasta ou abaixo dela? Para no primeiro que achar. Pasta que não deu
/// para ler conta como cheia: na dúvida a trava vê conteúdo, como antes.
/// `relativo` é o caminho da pasta a partir da raiz da sincronização.
fn pasta_local_tem_arquivo(dir: &Path, relativo: &str, filtro: &Filtro) -> bool {
    let mut fila = vec![(dir.to_path_buf(), relativo.to_string())];
    while let Some((atual, rel)) = fila.pop() {
        let Ok(entradas) = std::fs::read_dir(&atual) else {
            return true;
        };
        for entrada in entradas.filter_map(Result::ok) {
            let nome = entrada.file_name().to_string_lossy().into_owned();
            if e_lixo_do_sistema(&nome) {
                continue;
            }
            let caminho = format!("{rel}/{nome}");
            match entrada.file_type() {
                Ok(tipo) if tipo.is_dir() => {
                    if !filtro.exclui_pasta(&caminho) {
                        fila.push((entrada.path(), caminho));
                    }
                }
                _ => {
                    if !filtro.exclui(&caminho, false) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Arquivos que o sistema ou o editor criam sozinhos: não são conteúdo do
/// usuário, então uma pasta só com eles continua “vazia” para a trava de segurança.
pub(super) fn e_lixo_do_sistema(nome: &str) -> bool {
    // Sem diferenciar maiúsculas: no Windows aparece `Desktop.ini`, `THUMBS.DB` etc.
    [
        ".DS_Store",
        "desktop.ini",
        "Thumbs.db",
        ".brisasync_check",
        super::sinal::NOME,
    ]
    .iter()
    .any(|lixo| nome.eq_ignore_ascii_case(lixo))
        || nome.starts_with(".~")
        || nome.starts_with("~$")
}

/// Um item de uma listagem da nuvem, com o caminho a partir da raiz da conta.
#[derive(Debug, Clone)]
pub(super) struct ItemRemoto {
    pub nome: String,
    pub caminho: String,
    pub pasta: bool,
}

/// Quantas listagens a trava pode pedir à nuvem numa conferência para saber se
/// as subpastas têm arquivos. Passado o limite, as que faltam contam como
/// cheias (como antes): uma conta enorme não atrasa a rodada.
const LISTAGENS_DA_TRAVA: usize = 40;

/// Tempo total que a trava pode gastar descendo nas subpastas. Esgotado, as
/// que faltam contam como cheias (o lado seguro), como no orçamento acima.
const PRAZO_DA_TRAVA: Duration = Duration::from_secs(45);

/// Conta, pela listagem da nuvem, os itens do topo de `raiz` com conteúdo que
/// a sincronização leva — a mesma regra de `contar_itens_locais`. `None` quando
/// o topo não deu para listar. Para ao chegar em `limite` itens.
pub(super) async fn contar_itens_por_listagem<F, Fut>(
    limite: usize,
    raiz: &str,
    filtro: &Filtro,
    mut listar: F,
) -> Option<usize>
where
    F: FnMut(String) -> Fut,
    Fut: std::future::Future<Output = Option<Vec<ItemRemoto>>>,
{
    let mut topo = listar(raiz.to_string()).await?;
    // Arquivos antes: com limite, um deles pode dispensar a descida nas pastas.
    topo.sort_by_key(|item| item.pasta);
    let mut orcamento = Orcamento {
        listagens: LISTAGENS_DA_TRAVA,
        prazo: std::time::Instant::now() + PRAZO_DA_TRAVA,
    };
    let mut total = 0;
    for item in topo {
        if e_lixo_do_sistema(&item.nome) {
            continue;
        }
        let rel = relativo_a(raiz, &item.caminho);
        let conta = if item.pasta {
            !filtro.exclui_pasta(&rel)
                && pasta_remota_tem_arquivo(item.caminho, raiz, filtro, &mut listar, &mut orcamento)
                    .await
        } else {
            !filtro.exclui(&rel, false)
        };
        if conta {
            total += 1;
            if total >= limite {
                break;
            }
        }
    }
    Some(total)
}

/// Caminho de um item da listagem (a partir da raiz da conta) relativo à raiz
/// da sincronização, que é o que as regras de filtro enxergam.
pub(crate) fn relativo_a(raiz: &str, caminho: &str) -> String {
    let raiz = raiz.trim_matches('/');
    let caminho = caminho.trim_matches('/');
    if raiz.is_empty() {
        return caminho.to_string();
    }
    caminho
        .strip_prefix(raiz)
        .and_then(|resto| resto.strip_prefix('/'))
        .unwrap_or(caminho)
        .to_string()
}

/// Quanto a trava ainda pode listar: número de listagens e prazo total.
pub(super) struct Orcamento {
    pub listagens: usize,
    pub prazo: std::time::Instant,
}

/// Há algum arquivo nesta pasta da nuvem ou abaixo dela? Para no primeiro que
/// achar. Listagem que falhou, orçamento ou prazo esgotados contam como cheia.
async fn pasta_remota_tem_arquivo<F, Fut>(
    pasta: String,
    raiz: &str,
    filtro: &Filtro,
    listar: &mut F,
    orcamento: &mut Orcamento,
) -> bool
where
    F: FnMut(String) -> Fut,
    Fut: std::future::Future<Output = Option<Vec<ItemRemoto>>>,
{
    let mut fila = vec![pasta];
    while let Some(atual) = fila.pop() {
        if orcamento.listagens == 0 || std::time::Instant::now() >= orcamento.prazo {
            return true;
        }
        orcamento.listagens -= 1;
        let Some(itens) = listar(atual).await else {
            return true;
        };
        for item in itens {
            if e_lixo_do_sistema(&item.nome) {
                continue;
            }
            let rel = relativo_a(raiz, &item.caminho);
            if !item.pasta {
                if !filtro.exclui(&rel, false) {
                    return true;
                }
                continue;
            }
            if !filtro.exclui_pasta(&rel) {
                fila.push(item.caminho);
            }
        }
    }
    false
}

/// Prazo da listagem do topo da pasta na conferência. Maior que o das
/// subpastas: sem o topo a rodada é adiada, então uma pasta grande e lenta não
/// pode cair nisso por pouco.
const PRAZO_DA_LISTAGEM_DO_TOPO: Duration = Duration::from_secs(120);

/// Código do erro de uma rodada adiada porque a pasta na nuvem não pôde ser
/// listada (rede, token, permissão, prazo): sem saber se ela está vazia, a
/// trava de lado vazio não tem como opinar, e o bisync não começa.
pub(crate) const LISTAGEM_ADIADA: &str = "listagem_adiada";

/// A saída da pasta de dois sentidos que não se deixa conferir. Num backup não vale.
pub(super) const DICA_DE_RESSINCRONIZAR: [&str; 2] = [
    ". Se persistir numa pasta muito grande, \"Ressincronizar\" dispensa a conferência e nunca apaga",
    ". If it persists on a very large folder, \"Resync\" skips the check and never deletes",
];

/// Erro da rodada adiada. Leva o texto bruto do rclone: `invalid_grant` segue
/// pedindo nova autorização e erros de rede seguem transitórios (`retry`).
pub(crate) fn erro_listagem_adiada(bruto: Option<&AppError>) -> AppError {
    // Token recusado (OneDrive `invalid_grant`, `couldn't fetch token`): o que
    // resolve é reautorizar, não "Ressincronizar". Volta o erro bruto, que o
    // resto do app já reconhece (`falha_de_token`, `friendly_error`).
    if let Some(erro) = bruto.filter(|e| crate::monitor::texto::falha_de_token(&e.message)) {
        return erro.clone();
    }
    let bruto = bruto
        .map(|erro| erro.message.as_str())
        .unwrap_or(crate::idioma::texto(
            "resposta inesperada da nuvem",
            "unexpected response from the cloud",
        ));
    AppError::com_codigo(
        LISTAGEM_ADIADA,
        crate::idioma::escolhe(
            format!("não foi possível conferir a pasta na nuvem; a rodada foi adiada e nada foi apagado{}: {bruto}", DICA_DE_RESSINCRONIZAR[0]),
            format!("could not check the cloud folder; the run was postponed and nothing was deleted{}: {bruto}", DICA_DE_RESSINCRONIZAR[1]),
        ),
    )
}

/// Conta os itens do topo da pasta remota que têm conteúdo (ver
/// `contar_itens_por_listagem`). Se o topo não pôde ser listado, o estado é
/// incerto (pasta vazia ou inacessível?) e devolve `erro_listagem_adiada`.
pub(super) async fn contar_itens_remotos(
    state: &AppState,
    limite: usize,
    account: &str,
    remote: &str,
    filtro: &Filtro,
) -> AppResult<usize> {
    let fs = format!("{account}:");
    // O topo é a primeira listagem: o primeiro erro guardado é o dele.
    let primeiro_erro: std::sync::Mutex<Option<AppError>> = std::sync::Mutex::new(None);
    let primeiro_erro_ref = &primeiro_erro;
    let total = contar_itens_por_listagem(limite, remote, filtro, |caminho| {
        let fs = fs.clone();
        let prazo = if caminho == remote {
            PRAZO_DA_LISTAGEM_DO_TOPO
        } else {
            Duration::from_secs(30)
        };
        async move {
            let resposta = match state
                .rclone
                .call(
                    "operations/list",
                    json!({ "fs": fs, "remote": caminho }),
                    prazo,
                )
                .await
            {
                Ok(resposta) => resposta,
                Err(erro) => {
                    if let Ok(mut guardado) = primeiro_erro_ref.lock() {
                        guardado.get_or_insert(erro);
                    }
                    return None;
                }
            };
            let lista = resposta.get("list").and_then(Value::as_array)?;
            Some(
                lista
                    .iter()
                    .map(|item| ItemRemoto {
                        nome: item
                            .get("Name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        caminho: item
                            .get("Path")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        pasta: item.get("IsDir").and_then(Value::as_bool).unwrap_or(false),
                    })
                    .collect(),
            )
        }
    })
    .await;
    total.ok_or_else(|| {
        let guardado = primeiro_erro.lock().ok().and_then(|mut g| g.take());
        erro_listagem_adiada(guardado.as_ref())
    })
}

/// Remove travas (`*.lck`) que sobraram de uma execução interrompida.
///
/// O bisync recusa começar com "prior lock file found" quando o app foi fechado
/// no meio de uma sincronização. Só é chamada quando o app **não** tem tarefa
/// rodando, e mesmo assim só leva a trava que é dele e está morta:
///
/// * o nome é o de um par cadastrado no app (o cache do rclone é o padrão do
///   sistema e pode ser usado por um `rclone bisync` de fora, com outros pares);
/// * o processo dono (o `PID` gravado na trava) é o daemon do próprio app, que
///   não tem tarefa (nem do app nem nenhuma que o `job/list` mostre rodando),
///   ou já não existe. Um processo vivo qualquer — outro rclone rodando o
///   mesmo par — mantém a trava;
/// * tem mais de um minuto, por via das dúvidas.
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
    let nossas: HashSet<String> = state
        .profiles
        .lock()
        .await
        .iter()
        .flat_map(|profile| nomes_possiveis_da_sessao(&profile.remote(), &profile.local_path))
        .collect();
    let com_tarefa = daemon_tem_job(state).await;
    let daemon = pid_do_daemon_ocioso(state.rclone.pid().await, com_tarefa);
    remover_travas_antigas(
        &Path::new(cache).join("bisync"),
        Duration::from_secs(60),
        &nossas,
        daemon,
        com_tarefa,
        processo_vivo,
    )
}

/// PID do daemon para `trava_pode_sair` decidir. Com job rodando nele (um que
/// o app não registrou: pedido que sobreviveu a um erro, por exemplo) o daemon
/// não vale como dono ocioso: sem o PID, a trava dele cai na regra do processo
/// vivo e fica.
pub(crate) fn pid_do_daemon_ocioso(pid: Option<u32>, job_rodando: bool) -> Option<u32> {
    if job_rodando {
        None
    } else {
        pid
    }
}

/// O daemon tem algum job rodando? Na dúvida (falha ao perguntar), sim: a
/// trava fica para a próxima.
pub(super) async fn daemon_tem_job(state: &AppState) -> bool {
    let listar = || async {
        state
            .rclone
            .call("job/list", json!({}), Duration::from_secs(10))
            .await
    };
    let (Ok(primeira), Ok(segunda)) = (listar().await, listar().await) else {
        return true;
    };
    if let Some(rodando) = ha_job_rodando(&primeira, &segunda) {
        return rodando;
    }
    // rclone sem `runningIds`: confere um a um os jobs das duas listas.
    for id in ids_nas_duas(&primeira, &segunda, "jobids") {
        let Ok(status) = state
            .rclone
            .call(
                "job/status",
                json!({ "jobid": id }),
                Duration::from_secs(10),
            )
            .await
        else {
            return true;
        };
        if status.get("finished").and_then(Value::as_bool) != Some(true) {
            return true;
        }
    }
    false
}

/// Ids de `campo` presentes nas duas respostas do `job/list`.
fn ids_nas_duas(primeira: &Value, segunda: &Value, campo: &str) -> Vec<u64> {
    let ids = |valor: &Value| -> Vec<u64> {
        valor
            .get(campo)
            .and_then(Value::as_array)
            .map(|lista| lista.iter().filter_map(Value::as_u64).collect())
            .unwrap_or_default()
    };
    let segunda = ids(segunda);
    ids(primeira)
        .into_iter()
        .filter(|id| segunda.contains(id))
        .collect()
}

/// Lê duas respostas seguidas do `job/list`. Toda chamada ao daemon é um job,
/// e o próprio `job/list` aparece em `runningIds` da sua resposta (conferido
/// no rclone 1.75). Um job de verdade aparece rodando nas duas; o de cada
/// listagem, só na sua. `None` quando o rclone não informa `runningIds`.
pub(crate) fn ha_job_rodando(primeira: &Value, segunda: &Value) -> Option<bool> {
    if primeira.get("runningIds").is_none() || segunda.get("runningIds").is_none() {
        return None;
    }
    Some(!ids_nas_duas(primeira, segunda, "runningIds").is_empty())
}

/// PID gravado na trava. O rclone escreve
/// `{"Session":…,"PID":"1234","TimeRenewed":…,"TimeExpires":…}`.
pub(crate) fn pid_da_trava(conteudo: &str) -> Option<u32> {
    let valor: Value = serde_json::from_str(conteudo).ok()?;
    match valor.get("PID")? {
        Value::String(texto) => texto.trim().parse().ok(),
        Value::Number(numero) => numero.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    }
}

/// A trava pode ser removida? Ver `limpar_travas_do_bisync`.
pub(crate) fn trava_pode_sair(
    sessao: &str,
    conteudo: &str,
    nossas: &HashSet<String>,
    pid_do_daemon: Option<u32>,
    vivo: impl Fn(u32) -> bool,
) -> bool {
    if !nossas.contains(sessao) {
        return false;
    }
    match pid_da_trava(conteudo) {
        Some(pid) if Some(pid) == pid_do_daemon => true,
        Some(pid) => !vivo(pid),
        // Sem PID legível: trava de um par nosso escrita pela metade (o app
        // fechou no meio). Nenhum rclone a está renovando.
        None => true,
    }
}

/// O processo ainda existe? Na dúvida (sistema sem como saber), sim.
pub(super) fn processo_vivo(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        Path::new("/proc").join(pid.to_string()).exists()
    }
    #[cfg(windows)]
    {
        use crate::rclone::SemConsole as _;
        let saida = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .sem_console()
            .output();
        match saida {
            Ok(saida) => String::from_utf8_lossy(&saida.stdout).contains(&format!("\"{pid}\"")),
            Err(_) => true,
        }
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = pid;
        true
    }
}

/// Remove de `dir` as travas `*.lck` mais velhas que `idade_minima` que
/// `trava_pode_sair` libera.
pub(super) fn remover_travas_antigas(
    dir: &Path,
    idade_minima: Duration,
    nossas: &HashSet<String>,
    pid_do_daemon: Option<u32>,
    com_tarefa: bool,
    vivo: impl Fn(u32) -> bool,
) -> usize {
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
        let Some(sessao) = caminho.file_stem().and_then(|nome| nome.to_str()) else {
            continue;
        };
        let velha = entrada
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(|modificado| agora.duration_since(modificado).ok())
            .map(|idade| idade >= idade_minima)
            .unwrap_or(true);
        if !velha {
            continue;
        }
        // Ilegível agora (permissão, sendo reescrita): na dúvida, fica.
        let Ok(conteudo) = std::fs::read_to_string(&caminho) else {
            continue;
        };
        // Sem PID legível com o daemon trabalhando: pode ser a trava que uma
        // tarefa dele (talvez uma rodada ainda sem registro) está escrevendo.
        if com_tarefa && pid_da_trava(&conteudo).is_none() {
            continue;
        }
        if trava_pode_sair(sessao, &conteudo, nossas, pid_do_daemon, &vivo)
            && std::fs::remove_file(&caminho).is_ok()
        {
            removidas += 1;
        }
    }
    removidas
}

/// Quanto `parar_tarefa_em` espera o rclone informar o fim depois do `job/stop`.
pub(crate) const PRAZO_DA_PARADA: Duration = Duration::from_secs(4);
const PASSO_DA_PARADA: Duration = Duration::from_millis(200);

/// Consulta `terminou` (ao menos uma vez) até ela confirmar ou o prazo passar.
pub(crate) async fn aguardar_fim<F, Fut>(mut terminou: F, prazo: Duration, passo: Duration) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let limite = tokio::time::Instant::now() + prazo;
    loop {
        if terminou().await {
            return true;
        }
        if tokio::time::Instant::now() >= limite {
            return false;
        }
        tokio::time::sleep(passo).await;
    }
}

/// Pede ao rclone que pare a tarefa e só a dá por encerrada quando ele
/// informa que ela terminou. `true` = o `job/status` disse `finished` (ou a
/// tarefa já tinha terminado, ver `tarefa_ja_terminou`). O `job/stop` sozinho
/// não basta: o rclone só cancela o contexto da tarefa e responde, e o bisync
/// ainda pode estar gravando. `false` = sem confirmação no prazo: a tarefa
/// continua pendente e visível como ativa, marcada com `parada_pedida`, e o
/// monitor segue insistindo a cada tique. Em qualquer caso o resultado dela é
/// descartado (ver `AppState::concluir_job`). Pedidos concorrentes da mesma
/// tarefa (pausa + monitor) são inócuos: `mark_job_done` só conclui uma vez.
/// Para a tarefa `(id, geração)`, com prazo próprio para a
/// confirmação. A geração acompanha a operação inteira: marcar, pedir, consultar
/// e concluir valem só para a tarefa daquele daemon (os ids recomeçam a cada
/// daemon). O monitor, que insiste a cada tique, usa prazo zero.
pub(crate) async fn parar_tarefa_em(
    state: &AppState,
    (job_id, geracao): (u64, u64),
    prazo: Duration,
) -> bool {
    // Já tinha terminado: nada a parar, e o resultado dela vale.
    if crate::monitor::aplicar_se_terminou(state, job_id, geracao).await {
        return true;
    }
    // Marca antes de pedir: se o monitor ler o fim da tarefa no meio do
    // caminho, já sabe que não deve tratá-lo como resultado da rodada.
    state.pedir_parada(job_id, geracao).await;
    // Tarefa de um daemon que já morreu: ela morreu com ele.
    if geracao != state.rclone.geracao() {
        concluir_parada(state, job_id, geracao, None).await;
        return true;
    }
    let parou = match state
        .rclone
        .call_na_geracao(
            geracao,
            "job/stop",
            json!({ "jobid": job_id }),
            Duration::from_secs(5),
        )
        .await
    {
        Ok(_) => {
            aguardar_fim(
                || tarefa_ja_terminou(state, job_id, geracao),
                prazo,
                PASSO_DA_PARADA,
            )
            .await
        }
        Err(erro) => {
            eprintln!("não foi possível parar a tarefa {job_id}: {erro}");
            tarefa_ja_terminou(state, job_id, geracao).await
        }
    };
    if parou {
        // A tarefa terminou: o `job/status` dela ainda guarda o log por um
        // minuto, e é por ele que se sabe o que ela chegou a mover.
        let log = log_da_tarefa(state, job_id, geracao).await;
        concluir_parada(state, job_id, geracao, log).await;
    }
    parou
}

/// Dá por encerrada a tarefa parada e, se foi esta chamada que a encerrou,
/// guarda o que ela tinha na fila para a próxima rodada da pasta registrar
/// (ver `monitor::registrar_rodada_descartada`).
async fn concluir_parada(state: &AppState, job_id: u64, geracao: u64, log: Option<String>) {
    let record = state.registro_do_job(job_id, geracao).await;
    if state.mark_job_done(job_id, geracao).await == crate::state::Conclusao::Descartada {
        if let Some(record) = record {
            crate::monitor::registrar_rodada_descartada(state, &record, log.as_deref()).await;
        }
    }
}

/// O log (`output.output`) de uma tarefa já terminada do daemon atual. De
/// passagem completa a cópia das listas (`listas::completar_guarda`), soma o
/// volume do dia (`crate::volume`) e descarta o grupo de estatísticas dela, como
/// `monitor::ler_tarefa` faz com as que terminam sozinhas.
async fn log_da_tarefa(state: &AppState, job_id: u64, geracao: u64) -> Option<String> {
    if geracao != state.rclone.geracao() || !state.rclone.is_running().await {
        return None;
    }
    let status = state
        .rclone
        .call_na_geracao(
            geracao,
            "job/status",
            json!({ "jobid": job_id }),
            Duration::from_secs(5),
        )
        .await
        .ok()?;
    if super::anotar_tarefa(state, (job_id, geracao), &status)
        .await
        .is_none()
    {
        super::completar_guarda(state, (job_id, geracao), &status).await;
        crate::volume::contar_rodada(state, (job_id, geracao), &status).await;
    }
    if let Some(grupo) = status.get("group").and_then(Value::as_str) {
        state
            .rclone
            .descartar_estatisticas(Some(geracao), grupo)
            .await;
    }
    status
        .get("output")
        .and_then(|output| output.get("output"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// A tarefa já terminou? Só conta o que prova o fim: o daemon dela não existe
/// mais, ou o daemon dela diz `finished` / `job not found`.
pub(super) async fn tarefa_ja_terminou(state: &AppState, job_id: u64, geracao: u64) -> bool {
    // `is_running` só diz que *algum* processo filho do rclone está vivo; a
    // geração diz se é o mesmo daemon que recebeu a tarefa.
    if !state.rclone.is_running().await || geracao != state.rclone.geracao() {
        return true;
    }
    fim_pelo_status(
        &state
            .rclone
            .call_na_geracao(
                geracao,
                "job/status",
                json!({ "jobid": job_id }),
                Duration::from_secs(5),
            )
            .await,
    )
}

/// Lê a resposta do `job/status` do mesmo daemon. `job not found` prova o fim:
/// no rclone uma tarefa em execução nunca expira; só as terminadas somem da
/// lista, depois de `--rc-job-expire-duration` (60 s por padrão). Falha de
/// comunicação (prazo, conexão, outro erro) não prova nada.
fn fim_pelo_status(resposta: &AppResult<Value>) -> bool {
    match resposta {
        Ok(status) => status
            .get("finished")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        // O daemon foi trocado: a tarefa morreu com o dela.
        Err(erro) if erro.code.as_deref() == Some(crate::rclone::OUTRA_GERACAO) => true,
        Err(erro) => erro.message.to_ascii_lowercase().contains("job not found"),
    }
}

/// Espera todas as paradas ao mesmo tempo (cada uma pode levar até
/// `PRAZO_DA_PARADA`; em série, várias estourariam o prazo da saída) e devolve
/// quantas não confirmaram.
pub(crate) async fn contar_falhas<F>(paradas: Vec<F>) -> usize
where
    F: std::future::Future<Output = bool>,
{
    use std::task::Poll;
    let mut pendentes: Vec<_> = paradas.into_iter().map(Box::pin).collect();
    let mut falhas = 0;
    std::future::poll_fn(|cx| {
        pendentes.retain_mut(|parada| match parada.as_mut().poll(cx) {
            Poll::Ready(parou) => {
                falhas += usize::from(!parou);
                false
            }
            Poll::Pending => true,
        });
        if pendentes.is_empty() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    falhas
}

/// Para as tarefas dadas, ao mesmo tempo. Devolve quantas não confirmaram.
pub(crate) async fn parar_tarefas(state: &AppState, tarefas: Vec<(u64, u64)>) -> usize {
    parar_tarefas_em(state, tarefas, PRAZO_DA_PARADA).await
}

/// `parar_tarefas` com o prazo de confirmação de `parar_tarefa_em`.
pub(crate) async fn parar_tarefas_em(
    state: &AppState,
    tarefas: Vec<(u64, u64)>,
    prazo: Duration,
) -> usize {
    contar_falhas(
        tarefas
            .into_iter()
            .map(|tarefa| parar_tarefa_em(state, tarefa, prazo))
            .collect(),
    )
    .await
}

/// Para as tarefas que o app disparou, inclusive as prévias. Devolve quantas o
/// rclone não confirmou.
pub(super) async fn stop_running_jobs(state: &AppState) -> usize {
    // Só as tarefas que o app disparou: o `job/list` do rclone inclui as próprias
    // chamadas RC (inclusive esta), então parar tudo por ele derrubava o daemon.
    let tarefas = state.tarefas_ativas().await;
    // A devolução de um backup não é uma tarefa registrada: vê o pedido sozinha.
    super::devolucao::interromper(state);
    let (falhas, previas) = tokio::join!(
        parar_tarefas(state, tarefas),
        super::previa::parar_previas(state, None)
    );
    falhas + previas
}

/// Para as tarefas de **uma** pasta, sem tocar nas das outras. Usada quando a
/// pasta é desativada, editada ou removida: sem isto o rclone seguiria enviando
/// arquivos mesmo depois de o cartão sumir da tela. Devolve quantas o rclone
/// não confirmou (o monitor continua tentando).
pub async fn stop_profile_jobs(state: &AppState, profile_id: &str) -> usize {
    let tarefas: Vec<(u64, u64)> = {
        let jobs = state.jobs.lock().await;
        jobs.iter()
            .filter(|(_, record)| !record.done && record.profile_id == profile_id)
            .map(|(id, record)| (*id, record.geracao))
            .collect()
    };
    let (falhas, previas) = tokio::join!(
        parar_tarefas(state, tarefas),
        super::previa::parar_previas(state, Some(profile_id))
    );
    falhas + previas
}

/// Registra na atividade que algumas tarefas não confirmaram a parada.
pub(crate) async fn avisar_parada_pendente(state: &AppState, falhas: usize, pasta: Option<&str>) {
    if falhas == 0 {
        return;
    }
    state
        .push_activity(
            "error",
            crate::idioma::texto("Parada não confirmada", "Stop not confirmed"),
            &crate::idioma::escolhe(
                format!("O motor não confirmou a parada de {falhas} tarefa(s). Elas continuam aparecendo como ativas e o app segue tentando parar."),
                format!("The engine did not confirm stopping {falhas} job(s). They still show as active and the app keeps trying to stop them."),
            ),
            pasta,
        )
        .await;
}

/// Quanto uma parada pedida pode ficar sem confirmação antes de o motor ser reiniciado.
pub(crate) const PRAZO_DO_MOTOR_PRESO: Duration =
    Duration::from_secs(if cfg!(test) { 2 } else { 60 });

/// Reinicia o motor quando uma tarefa que o app mandou parar não confirma a parada em
/// `PRAZO_DO_MOTOR_PRESO`: num disco de rede que parou de responder ela não termina
/// nunca, e a fila inteira a esperaria. As listas guardadas e a marca do backup cobrem
/// a interrupção. Uma tarefa sem parada pedida nunca passa por aqui.
///
/// Com outra tarefa ou transferência em curso, que o reinício cortaria, avisa uma vez
/// e espera por ela. Uma prévia não precisa entrar na conta: ela só simula com a vez e
/// sem tarefa pendente, então agora no máximo espera por esta.
///
/// `true` = mudou algo para a tela.
pub(crate) async fn soltar_motor_preso(state: &AppState) -> bool {
    // Sob a admissão, nenhuma rodada ou transferência começa entre a conferência e o
    // reinício. Ocupada, fica para o próximo tique.
    let Ok(admissao) = state.admissao.try_lock() else {
        return false;
    };
    let ativas = state.tarefas_ativas().await;
    let presas = state.paradas_vencidas(&ativas, PRAZO_DO_MOTOR_PRESO);
    if presas.is_empty() {
        return false;
    }
    let pasta = match state.registro_do_job(presas[0].0, presas[0].1).await {
        Some(record) => record.profile_id,
        None => return false,
    };
    let ha_outra = presas.len() < ativas.len()
        || state.transferencias.load(Ordering::SeqCst) > 0
        || state.conexao.try_lock().is_err();
    if ha_outra {
        drop(admissao);
        if !state.avisar_da_parada_vencida(&presas) {
            return false;
        }
        state
            .push_activity(
                "error",
                crate::idioma::texto("Parada não confirmada", "Stop not confirmed"),
                crate::idioma::texto(
                    "Uma tarefa não parou quando foi pedido, talvez por um disco de rede que não responde. O motor será reiniciado quando o que ainda está em andamento terminar.",
                    "A job did not stop when asked, maybe because of a network disk that is not responding. The engine will restart when what is still in progress finishes.",
                ),
                Some(&pasta),
            )
            .await;
        return true;
    }
    state.rclone.stop_na_geracao(state.rclone.geracao()).await;
    for (job_id, geracao) in presas {
        concluir_parada(state, job_id, geracao, None).await;
    }
    drop(admissao);
    state
        .push_activity(
            "info",
            crate::idioma::texto("Motor reiniciado", "Engine restarted"),
            crate::idioma::texto(
                "Uma tarefa não parou quando foi pedido, talvez por um disco de rede que não responde. O motor foi reiniciado para as outras pastas poderem seguir.",
                "A job did not stop when asked, maybe because of a network disk that is not responding. The engine was restarted so the other folders can go on.",
            ),
            Some(&pasta),
        )
        .await;
    true
}

/// Código do erro de uma rodada recusada ou abandonada porque o app está pausado.
pub(crate) const PAUSADA: &str = "pausada";

/// Nenhuma rodada pode começar: pausa ou atualização/saída em curso. As duas
/// respondem com o mesmo código `PAUSADA`, que o agendador já trata sem
/// registrar falha.
pub(crate) fn rodadas_suspensas(state: &AppState) -> bool {
    state.paused.load(Ordering::SeqCst) || state.em_manutencao.load(Ordering::SeqCst)
}

pub(crate) fn erro_pausada() -> AppError {
    AppError::com_codigo(
        PAUSADA,
        crate::idioma::texto("a sincronização está pausada", "sync is paused"),
    )
}

/// Código do erro de uma preparação abandonada porque a pasta mudou no meio.
pub(crate) const PASTA_ALTERADA: &str = "pasta_alterada";

/// A pasta continua com a mesma configuração que a rodada leu no início, sem
/// ter sido desativada desde então (uma prévia pode já ter começado com ela
/// desativada)? Mudar só o intervalo não conta; conta, caminhos, excluídas
/// e modo sim.
pub(crate) fn mesma_configuracao(antes: &Profile, agora: &Profile) -> bool {
    (agora.enabled || !antes.enabled)
        && antes.account == agora.account
        && antes.remote_path == agora.remote_path
        && antes.local_path == agora.local_path
        && antes.excluded_folders == agora.excluded_folders
        && antes.modo == agora.modo
}

/// Grupo de estatísticas da rodada (`_group`): o `job/status` o devolve, e é
/// como uma rodada cuja resposta ao `sync/bisync` se perdeu é reencontrada.
/// Conferido no rclone 1.75.2. O progresso exibido vem do `core/stats` sem
/// grupo, que soma todos os grupos guardados no daemon — inclusive os de
/// tarefas terminadas, que o rclone não apaga. Por isso o grupo é descartado
/// (`core/stats-delete`) quando a rodada termina (`monitor::ler_tarefa`) ou é
/// parada (`log_da_tarefa`).
pub(crate) fn grupo_da_rodada(profile_id: &str, agora: u64) -> String {
    format!("brisasync/{profile_id}/{agora}")
}

/// Id da tarefa do `grupo` entre os `job/status` lidos, se houver.
pub(crate) fn id_do_grupo(respostas: &[(u64, Value)], grupo: &str) -> Option<u64> {
    respostas
        .iter()
        .find(|(_, status)| status.get("group").and_then(Value::as_str) == Some(grupo))
        .map(|(id, _)| *id)
}

/// O que fazer quando o `sync/bisync` não devolveu id, dado se o rclone
/// respondeu ao pedido e o resultado da busca pelo grupo.
#[derive(Debug, PartialEq)]
enum SemId {
    /// A rodada existe: registra.
    Registrar(u64),
    /// Provado que não há rodada viva (ou ela morreu com o daemon): só o erro.
    Desistir,
    /// Não dá para saber: reinicia o daemon que recebeu o pedido.
    Reiniciar,
    /// Não dá para saber, mas há outras tarefas no mesmo daemon: não reinicia.
    Incerta,
}

/// Código do erro de uma rodada que talvez tenha começado (motor não reiniciado).
pub(crate) const RODADA_INCERTA: &str = "rodada_incerta";

fn desfecho_sem_id(
    respondeu: bool,
    busca: &AppResult<Option<u64>>,
    outros_trabalhando: bool,
) -> SemId {
    match busca {
        Ok(Some(id)) => SemId::Registrar(*id),
        // Vazia só prova algo se o pedido já terminou lá dentro; sem resposta,
        // ele pode criar a tarefa depois da busca.
        Ok(None) if respondeu => SemId::Desistir,
        // O daemon que recebeu o pedido já não existe: a rodada morreu com ele.
        Err(e) if e.code.as_deref() == Some(crate::rclone::OUTRA_GERACAO) => SemId::Desistir,
        _ if outros_trabalhando => SemId::Incerta,
        _ => SemId::Reiniciar,
    }
}

/// Prazo do pedido do `sync/bisync`. Com `_async` o rclone responde assim
/// que cria a tarefa; sem resposta, a rodada é procurada pelo grupo e, se a
/// busca falhar, o daemon é reiniciado, então um prazo curto não deixa rodada
/// escondida. Curto porque a admissão (pausa, ajustes, envios) espera.
pub(super) const PRAZO_DO_PEDIDO_DA_RODADA: Duration = Duration::from_secs(15);
/// Prazo de cada consulta da busca pelo grupo (`job/list`, `job/status`).
const PRAZO_DA_CONSULTA_DO_GRUPO: Duration = Duration::from_secs(5);
/// Teto da busca inteira (as duas tentativas e todas as consultas).
const PRAZO_DA_BUSCA_DO_GRUPO: Duration = Duration::from_secs(10);

/// Procura, entre as tarefas do daemon que o app não registrou, a do `grupo`, também
/// a que já terminou: quem acabou de pedir uma rodada e não recebeu o id precisa
/// saber que ela houve. `Ok(None)` = não começou; `Err` = não deu para saber.
pub(super) async fn procurar_rodada_do_grupo(
    state: &AppState,
    grupo: &str,
    geracao: u64,
) -> AppResult<Option<u64>> {
    procurar_no_motor(state, grupo, geracao, "jobids").await
}

/// Só entre as que ainda rodam: basta a quem vai pará-la. Cada consulta é uma tarefa
/// nova no motor, e consultar as terminadas fica mais caro a cada busca.
pub(super) async fn procurar_rodada_viva(
    state: &AppState,
    grupo: &str,
    geracao: u64,
) -> AppResult<Option<u64>> {
    procurar_no_motor(state, grupo, geracao, "runningIds").await
}

/// `campo` = a lista do `job/list` a consultar.
async fn procurar_no_motor(
    state: &AppState,
    grupo: &str,
    geracao: u64,
    campo: &str,
) -> AppResult<Option<u64>> {
    // No daemon que recebeu o pedido: num daemon novo a rodada não existe.
    let lista = state
        .rclone
        .call_na_geracao(geracao, "job/list", json!({}), PRAZO_DA_CONSULTA_DO_GRUPO)
        .await?;
    // Só os registros dessa geração: as ids recomeçam a cada daemon, e um
    // registro antigo com a mesma id esconderia a rodada que se quer achar.
    let conhecidas: HashSet<u64> = state
        .jobs
        .lock()
        .await
        .iter()
        .filter(|(_, registro)| registro.geracao == geracao)
        .map(|(id, _)| *id)
        .collect();
    let ids: Vec<u64> = lista
        .get(campo)
        // Um rclone que não informa quais rodam.
        .or_else(|| lista.get("jobids"))
        .and_then(Value::as_array)
        .map(|ids| ids.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    let mut respostas = Vec::new();
    for id in ids.into_iter().filter(|id| !conhecidas.contains(id)) {
        match state
            .rclone
            .call_na_geracao(
                geracao,
                "job/status",
                json!({ "jobid": id }),
                PRAZO_DA_CONSULTA_DO_GRUPO,
            )
            .await
        {
            Ok(status) => {
                respostas.push((id, status));
                // Achada: não consulta mais nada (uma falha ou o teto numa
                // consulta seguinte a perderia e reiniciaria o daemon à toa).
                if let Some(achada) = id_do_grupo(&respostas, grupo) {
                    return Ok(Some(achada));
                }
            }
            // Expirou entre a lista e a consulta: terminou, não é a rodada viva.
            Err(erro) if erro.message.to_ascii_lowercase().contains("job not found") => {}
            Err(erro) => return Err(erro),
        }
    }
    Ok(id_do_grupo(&respostas, grupo))
}

/// Última conferência antes do `sync/bisync`, feita sob `AppState::admissao`.
pub(super) async fn conferir_admissao(
    state: &AppState,
    profile: &Profile,
    regras_da_preparacao: &[String],
) -> AppResult<()> {
    // A pausa pode ter chegado durante a preparação (listagem remota lenta,
    // criação de pastas, limpeza de travas). Sem reconferir aqui, uma rodada
    // começaria logo depois de "Todas as tarefas foram paradas".
    if rodadas_suspensas(state) {
        return Err(erro_pausada());
    }
    // A preparação usa uma cópia da pasta e pode esperar várias chamadas de
    // rede. Se nesse tempo ela foi desativada, removida ou trocou de conta,
    // caminho ou excluídas, a rodada é da configuração antiga: desiste.
    if !perfil_continua_igual(state, profile).await {
        return Err(erro_pasta_alterada());
    }
    // As regras de ignorar dos Ajustes entram no filtro da rodada: mudaram na
    // preparação, o filtro montado é o antigo (incluiria o recém-excluído).
    if state.settings.lock().await.ignore_rules != regras_da_preparacao {
        return Err(erro_pasta_alterada());
    }
    Ok(())
}

pub(super) async fn perfil_continua_igual(state: &AppState, profile: &Profile) -> bool {
    state
        .profiles
        .lock()
        .await
        .iter()
        .find(|agora| agora.id == profile.id)
        .is_some_and(|agora| mesma_configuracao(profile, agora))
}

pub(super) fn erro_pasta_alterada() -> AppError {
    AppError::com_codigo(
        PASTA_ALTERADA,
        crate::idioma::texto(
            "a pasta foi alterada, desativada ou removida durante a preparação",
            "the folder was changed, disabled or removed while preparing",
        ),
    )
}

pub async fn start_profile(state: &AppState, id: &str, force_resync: bool) -> AppResult<Snapshot> {
    start_profile_with(state, id, force_resync, false, true).await
}

/// Quem pediu a rodada.
#[derive(Clone, Copy, PartialEq)]
enum Origem {
    Pessoa,
    /// Um envio da aba Arquivos, que a pessoa acabou de pedir: sem os avisos de um
    /// pedido, mas também sem esperar horário, bateria ou rede.
    Envio,
    Automatico,
}

/// Pedido vindo do agendador: sem aviso de conclusão quando nada mudou. Fora das
/// condições dos Ajustes (`condicoes`) não começa, e a pasta fica guardada para o
/// agendador pedi-la ao liberar.
pub async fn start_profile_auto(state: &AppState, id: &str) -> AppResult<Snapshot> {
    start_profile_with(state, id, false, false, false).await
}

pub(super) async fn start_profile_depois_do_envio(
    state: &AppState,
    id: &str,
) -> AppResult<Snapshot> {
    pedir_rodada(state, id, false, false, Origem::Envio).await
}

/// O usuário confirmou as exclusões que a trava `maxDelete` barrou (ou as
/// alterações de "all files were changed"): uma rodada com `force`, que aceita
/// apagar além do limite de exclusões ou copiar todos os mudados.
pub async fn start_profile_confirmando_exclusoes(
    state: &AppState,
    id: &str,
) -> AppResult<Snapshot> {
    start_profile_with(state, id, false, true, true).await
}

/// Código do erro de um pedido manual para uma pasta que já está sincronizando
/// (ou sendo usada por envio, download ou resolução de conflito).
pub(crate) const PASTA_SINCRONIZANDO: &str = "pasta_sincronizando";

/// Código do pedido de rodada comum numa pasta que espera o usuário confirmar o
/// resync (`Profile::espera_ressincronizar`). Não é falha da pasta: quem chama
/// automaticamente desiste em silêncio, sem trocar o erro que ela já mostra.
pub(crate) const RESSINCRONIZAR_PENDENTE: &str = "ressincronizar_pendente";

pub(super) fn erro_ressincronizar_pendente() -> AppError {
    AppError::com_codigo(
        RESSINCRONIZAR_PENDENTE,
        crate::idioma::texto(
            "esta pasta precisa ser ressincronizada; confirme em Pastas",
            "this folder needs a resync; confirm it in Folders",
        ),
    )
}

/// Código da confirmação de exclusões recusada porque outra pasta está na vez.
/// Ela vale para o que o usuário viu: esperando na fila, valeria também para
/// tudo o que sumisse até lá. A pasta continua barrada, com o aviso à vista.
pub(crate) const CONFIRMAR_DEPOIS: &str = "confirmar_depois";

fn erro_confirmar_depois() -> AppError {
    AppError::com_codigo(
        CONFIRMAR_DEPOIS,
        crate::idioma::texto(
            "Outra pasta está sincronizando. Confirme quando ela terminar.",
            "Another folder is syncing. Confirm when it finishes.",
        ),
    )
}

/// Código do pedido comum numa pasta barrada cujas regras mudaram: a rodada
/// viraria ressincronização e traria de volta o que foi apagado sem o usuário
/// ter escolhido isso. A pasta continua barrada, com o aviso à vista.
pub(crate) const ESCOLHA_PENDENTE: &str = "escolha_pendente";

fn erro_escolha_pendente(profile: &Profile) -> AppError {
    let mensagem = if profile.last_error_code.as_deref() == Some("todos_mudaram") {
        crate::idioma::texto(
            "Esta pasta espera a sua escolha em Pastas: confirmar as alterações ou ressincronizar.",
            "This folder is waiting for your choice in Folders: confirm the changes or resync.",
        )
    } else {
        crate::idioma::texto(
            "Esta pasta espera a sua escolha em Pastas: confirmar as exclusões ou restaurar os arquivos.",
            "This folder is waiting for your choice in Folders: confirm the deletions or restore the files.",
        )
    };
    AppError::com_codigo(ESCOLHA_PENDENTE, mensagem)
}

/// Código da rodada automática que saiu da fila porque a sincronização
/// automática foi desligada durante a espera. Não é falha da pasta.
pub(crate) const AUTOMATICO_DESLIGADO: &str = "automatico_desligado";

/// Resposta a um pedido que não pôde começar porque a pasta está ocupada. O
/// agendador e as retentativas (`manual == false`) seguem em silêncio: o
/// estado atual é o que elas queriam. Um clique do usuário recebe um erro, para
/// a interface não dizer "Sincronização iniciada" quando nada iniciou.
pub(super) fn resposta_de_pasta_ocupada(manual: bool) -> Result<(), AppError> {
    if manual {
        Err(AppError::com_codigo(
            PASTA_SINCRONIZANDO,
            crate::idioma::texto(
                "Essa pasta já está sincronizando ou em uso agora.",
                "That folder is already syncing or in use right now.",
            ),
        ))
    } else {
        Ok(())
    }
}

async fn pasta_ocupada(state: &AppState, manual: bool) -> AppResult<Snapshot> {
    resposta_de_pasta_ocupada(manual)?;
    Ok(snapshot(state).await)
}

/// De quanto em quanto tempo quem está na vez confere se a rodada anterior acabou.
pub(super) const PASSO_DA_FILA: Duration = Duration::from_millis(300);

/// Por quanto tempo a preparação de uma rodada (contagem dos dois lados) vale à
/// espera da vez. Passou disso, `reconferir_na_vez` olha os dois lados de novo:
/// a nuvem pode ter esvaziado enquanto outra pasta sincronizava.
const VALIDADE_DO_PREPARO: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 60 });

/// Teto de `reconferir_na_vez`, somados os dois lados: disco de rede ou nuvem
/// que parou de responder não pode prender a fila.
pub(super) const PRAZO_DA_RECONFERENCIA: Duration =
    Duration::from_secs(if cfg!(test) { 4 } else { 20 });

/// O que foi pedido ao iniciar uma rodada.
#[derive(Clone, Copy)]
pub(super) struct Pedido {
    pub force_resync: bool,
    pub confirmar_exclusoes: bool,
    pub manual: bool,
    /// Rodada automática pedida com a sincronização automática ligada: desiste
    /// se ela for desligada antes de começar.
    pub segue_o_automatico: bool,
    /// Só começa quando o horário, a bateria e a rede deixam (`condicoes`).
    pub espera_condicoes: bool,
    /// Só uma prévia (`previa.rs`): vale também para pasta desativada, não cria
    /// nada e desiste quando pedem a parada dela.
    pub previa: bool,
}

/// Código da rodada pedida para uma pasta de backup pelo caminho dos dois sentidos.
pub(crate) const MODO_DE_BACKUP: &str = "modo_de_backup";

/// Código da pasta cujo modo esta versão não conhece.
pub(crate) const MODO_DESCONHECIDO: &str = "modo_desconhecido";

/// A última defesa contra tratar um backup como dois sentidos, o que apagaria
/// arquivos: toda rodada, prévia, ressincronização ou confirmação de exclusões
/// passa por aqui (`preparar_rodada`) antes de mexer em qualquer coisa. Quem
/// roda backups desvia antes; esta recusa fica.
pub(super) fn exigir_dois_sentidos(profile: &Profile) -> AppResult<()> {
    match profile.modo {
        Modo::DoisSentidos => Ok(()),
        Modo::ParaNuvem | Modo::DaNuvem => Err(AppError::com_codigo(
            MODO_DE_BACKUP,
            crate::idioma::texto(
                "esta pasta é um backup e não pode ser sincronizada nos dois sentidos; nada foi alterado",
                "this folder is a backup and can't be synced both ways; nothing was changed",
            ),
        )),
        Modo::Desconhecido(_) => Err(erro_modo_desconhecido()),
    }
}

pub(super) fn erro_modo_desconhecido() -> AppError {
    AppError::com_codigo(
        MODO_DESCONHECIDO,
        crate::idioma::texto(
            "esta pasta usa um modo que esta versão do BrisaSync não conhece; atualize o aplicativo para usá-la",
            "this folder uses a mode this version of BrisaSync doesn't know; update the app to use it",
        ),
    )
}

/// O que uma rodada precisa e pode demorar a obter, lido antes da vez. Só vale
/// na vez depois de `preparo_corresponde` e `reconferir_na_vez`.
pub(super) struct Preparada {
    pub profile: Profile,
    pub remote: String,
    /// Pastas que ainda não existem (só numa prévia: a rodada as cria).
    pub faltam: super::previa::Faltam,
    /// Regras de ignorar dos Ajustes com que `filters` foi montado.
    pub regras: Vec<String>,
    pub resync: bool,
    pub filters: Vec<String>,
    /// Itens na nuvem e no computador, se a rodada os conferiu.
    lados: Option<(usize, usize)>,
    /// Um lado parecia ter esvaziado, mas só há links (`links::so_ha_links`). Se na vez
    /// já houver o que sincronizar, os lados têm de ser conferidos de novo.
    pub so_links: bool,
    /// Relógio do sistema, e não `Instant`: este pode não andar com o
    /// computador suspenso.
    pronta_em: u64,
    /// Geração do motor que fez a listagem.
    pub geracao: u64,
}

/// O preparo ainda descreve a pasta? As mesmas regras, a mesma configuração e o
/// mesmo estado que decidiram o tipo da rodada.
pub(super) fn preparo_corresponde(
    preparada: &Preparada,
    agora: &Profile,
    regras: &[String],
) -> bool {
    let antes = &preparada.profile;
    mesma_configuracao(antes, agora)
        && antes.resync_needed == agora.resync_needed
        && antes.deletes_blocked == agora.deletes_blocked
        && antes.filters_applied == agora.filters_applied
        && preparada.regras == regras
}

/// A contagem dos lados é velha demais? `abs_diff`: relógio atrasado no meio da
/// espera também não prova nada.
fn preparo_venceu(pronta_em: u64, agora_ms: u64) -> bool {
    u128::from(agora_ms.abs_diff(pronta_em)) > VALIDADE_DO_PREPARO.as_millis()
}

/// A vez, se ninguém a tem e nenhuma rodada está em curso. Não espera.
pub(super) async fn vez_livre(state: &AppState) -> Option<tokio::sync::MutexGuard<'_, ()>> {
    let vez = state.vez_da_rodada.try_lock().ok()?;
    state.pending_jobs().await.is_empty().then_some(vez)
}

/// O pedido ainda vale? Pausa, pasta desativada ou removida, automático desligado
/// e condições dos Ajustes desistem com códigos que os chamadores tratam em
/// silêncio. Só antes de a rodada começar: uma em andamento não é parada por isso.
pub(super) async fn conferir_espera(state: &AppState, id: &str, pedido: Pedido) -> AppResult<()> {
    if rodadas_suspensas(state) {
        return Err(erro_pausada());
    }
    if pedido.previa && state.previa_deve_parar(id) {
        return Err(super::previa::erro_previa_cancelada());
    }
    let ativa = state
        .profiles
        .lock()
        .await
        .iter()
        .any(|profile| profile.id == id && (profile.enabled || pedido.previa));
    if !ativa {
        return Err(erro_pasta_alterada());
    }
    if pedido.segue_o_automatico && !state.settings.lock().await.auto_sync {
        return Err(AppError::com_codigo(
            AUTOMATICO_DESLIGADO,
            crate::idioma::texto(
                "a sincronização automática foi desligada",
                "automatic sync was turned off",
            ),
        ));
    }
    conferir_condicoes(state, id, pedido).await
}

/// Recusa a rodada automática fora do horário, da bateria ou da rede escolhidos nos
/// Ajustes, e guarda a pasta para o agendador pedi-la ao liberar.
async fn conferir_condicoes(state: &AppState, id: &str, pedido: Pedido) -> AppResult<()> {
    if !pedido.espera_condicoes || state.condicoes.pedida(id) {
        return Ok(());
    }
    let ajustes = state.settings.lock().await.clone();
    // A pessoa pode ter pedido a pasta durante a leitura.
    if state.condicoes.avaliar(&ajustes).await.is_none() || state.condicoes.pedida(id) {
        return Ok(());
    }
    state.condicoes.adiar(id, pedido.segue_o_automatico);
    Err(AppError::com_codigo(
        FORA_DAS_CONDICOES,
        crate::idioma::texto(
            "a sincronização automática está esperando o horário, a tomada ou outra rede",
            "automatic sync is waiting for the scheduled time, for power or for another network",
        ),
    ))
}

/// Espera `trabalho` conferindo a cada `PASSO_DA_FILA` se o pedido ainda vale;
/// se não, larga o trabalho no meio.
pub(super) async fn enquanto_o_pedido_vale<T>(
    state: &AppState,
    id: &str,
    pedido: Pedido,
    trabalho: impl std::future::Future<Output = T>,
) -> AppResult<T> {
    enquanto_vale(|| conferir_espera(state, id, pedido), trabalho).await
}

/// Espera `trabalho` enquanto `conferir`, chamada antes e a cada `PASSO_DA_FILA`,
/// não der erro.
///
/// Os dois andam juntos: com o trabalho parado durante a conferência, ele podia ser o
/// próximo da fila de uma trava que ela também pede, e nenhum dos dois andaria mais.
pub(super) async fn enquanto_vale<T, F>(
    conferir: impl Fn() -> F,
    trabalho: impl std::future::Future<Output = T>,
) -> AppResult<T>
where
    F: std::future::Future<Output = AppResult<()>>,
{
    conferir().await?;
    let deixou_de_valer = async {
        loop {
            tokio::time::sleep(PASSO_DA_FILA).await;
            if let Err(erro) = conferir().await {
                return erro;
            }
        }
    };
    tokio::select! {
        biased;
        pronto = trabalho => Ok(pronto),
        erro = deixou_de_valer => Err(erro),
    }
}

/// Espera a vez: nenhuma outra rodada em curso (ver `AppState::vez_da_rodada`).
/// Desiste como `conferir_espera`, também com a vez nas mãos de outra.
pub(super) async fn tomar_a_vez<'a>(
    state: &'a AppState,
    id: &str,
    pedido: Pedido,
) -> AppResult<tokio::sync::MutexGuard<'a, ()>> {
    let vez = enquanto_o_pedido_vale(state, id, pedido, state.vez_da_rodada.lock()).await?;
    loop {
        conferir_espera(state, id, pedido).await?;
        if state.pending_jobs().await.is_empty() {
            return Ok(vez);
        }
        tokio::time::sleep(PASSO_DA_FILA).await;
    }
}

/// `tomar_a_vez` com a pasta também livre. Devolve com ela já reservada
/// (`begin_start`) e a vez segurada: quem chama a solta só depois de registrar a
/// rodada.
async fn esperar_a_vez<'a>(
    state: &'a AppState,
    id: &str,
    pedido: Pedido,
) -> AppResult<tokio::sync::MutexGuard<'a, ()>> {
    loop {
        let vez = tomar_a_vez(state, id, pedido).await?;
        if state.begin_start(id).await {
            return Ok(vez);
        }
        // Um envio, download ou conflito ocupou a pasta durante a espera: cede
        // a vez às outras enquanto ele não termina.
        drop(vez);
        tokio::time::sleep(PASSO_DA_FILA).await;
    }
}

/// Prepara a rodada (`preparar`) e só depois toma a vez, para uma conferência
/// demorada não segurar as outras pastas. Recebe a pasta reservada (`begin_start`) e a
/// devolve assim com a vez; no erro, já a liberou. Com outra na frente, a pasta
/// passa para a fila, livre para envios. A confirmação de exclusões nunca vai
/// para a fila: sem a vez na hora, é recusada.
pub(super) async fn preparar_e_tomar_a_vez<'a, T, F>(
    state: &'a AppState,
    id: &str,
    pedido: Pedido,
    preparar: impl Fn() -> F,
) -> AppResult<(T, tokio::sync::MutexGuard<'a, ()>)>
where
    F: std::future::Future<Output = AppResult<T>>,
{
    let mut pronta = None;
    if vez_livre(state).await.is_some() {
        match preparar().await {
            Ok(preparada) => match vez_livre(state).await {
                Some(vez) => return Ok((preparada, vez)),
                None => pronta = Some(preparada),
            },
            Err(erro) => {
                state.end_start(id).await;
                return Err(erro);
            }
        }
    }
    if pedido.confirmar_exclusoes {
        state.end_start(id).await;
        return Err(erro_confirmar_depois());
    }
    // Entra na fila antes de soltar a reserva: um segundo pedido da mesma pasta
    // sempre encontra uma das duas.
    let _lugar = state.entrar_na_fila(id);
    state.end_start(id).await;
    let preparada = match pronta {
        Some(preparada) => preparada,
        None => preparar().await?,
    };
    let vez = esperar_a_vez(state, id, pedido).await?;
    Ok((preparada, vez))
}

pub(super) async fn start_profile_with(
    state: &AppState,
    id: &str,
    force_resync: bool,
    confirmar_exclusoes: bool,
    manual: bool,
) -> AppResult<Snapshot> {
    let origem = if manual {
        Origem::Pessoa
    } else {
        Origem::Automatico
    };
    pedir_rodada(state, id, force_resync, confirmar_exclusoes, origem).await
}

async fn pedir_rodada(
    state: &AppState,
    id: &str,
    force_resync: bool,
    confirmar_exclusoes: bool,
    origem: Origem,
) -> AppResult<Snapshot> {
    let manual = origem == Origem::Pessoa;
    // Um segundo pedido para a mesma pasta (bandeja + janela, dois cliques
    // rápidos) devolveria duas tarefas bisync concorrentes brigando pelo mesmo
    // arquivo de trava. Se já existe um pedido em preparação ou na fila,
    // devolvemos o estado atual, que é exatamente o que o usuário pediu.
    let ja_a_caminho = || {
        if origem != Origem::Automatico {
            state.condicoes.pedir(id);
        }
    };
    if !state.begin_start(id).await {
        ja_a_caminho();
        return pasta_ocupada(state, manual).await;
    }
    // A trava `starting` só cobre a preparação e é liberada assim que o job é
    // registrado. Sem esta checagem, um novo pedido depois disso (clique
    // repetido, tentativa agendada) dispararia um segundo bisync para a mesma
    // pasta — que brigaria pela trava do rclone e marcaria erro no perfil.
    // Se já há uma rodada em andamento, devolvemos o estado atual.
    if state.esperando_na_fila(id) || state.perfil_tem_job_pendente(id).await {
        state.end_start(id).await;
        ja_a_caminho();
        return pasta_ocupada(state, manual).await;
    }
    let _a_caminho = (origem == Origem::Automatico).then(|| state.condicoes.a_caminho(id));
    // Erro próprio de pausa, pasta inexistente ou desativada já no pedido; as
    // mudanças durante a espera são tratadas em `conferir_espera`.
    let e_backup = match perfil_pronto_para_rodar(state, id).await {
        Ok(profile) => profile.modo.e_backup(),
        Err(erro) => {
            state.end_start(id).await;
            return Err(erro);
        }
    };
    let pedido = Pedido {
        force_resync,
        confirmar_exclusoes,
        manual,
        segue_o_automatico: origem != Origem::Pessoa && state.settings.lock().await.auto_sync,
        espera_condicoes: origem == Origem::Automatico,
        previa: false,
    };
    // Antes de preparar: a conferência dos dois lados já gastaria bateria e rede.
    if let Err(erro) = conferir_condicoes(state, id, pedido).await {
        state.end_start(id).await;
        return Err(erro);
    }
    if e_backup {
        return super::backup::iniciar(state, id, pedido).await;
    }
    // Refazer o preparo custa a vez: uma vez só, senão uma pasta de listagem
    // lenta poderia nunca começar. A confirmação de exclusões não refaz nada:
    // valia para a pasta como estava, não para a mudada.
    let mut pode_refazer = !pedido.confirmar_exclusoes;
    loop {
        let (preparada, vez) =
            preparar_e_tomar_a_vez(state, id, pedido, || preparar_rodada(state, id, pedido))
                .await?;
        let resultado = start_profile_inner(state, id, pedido, preparada, pode_refazer).await;
        if pode_refazer && matches!(resultado, Ok(None)) {
            pode_refazer = false;
            drop(vez);
            continue;
        }
        state.end_start(id).await;
        drop(vez);
        return resultado?.ok_or_else(erro_pasta_alterada);
    }
}

/// Registra a tarefa recém-criada e reconfere a pausa: ela pode ter chegado
/// entre a checagem antes do `sync/bisync` e o retorno do daemon. Sem isto o
/// job nasceria depois de "Todas as tarefas foram paradas" e rodaria escondido.
/// Registra primeiro e confere depois, para que quem pausar em seguida já
/// enxergue a tarefa; se a pausa está ligada, pede a parada por
/// `parar_tarefa_em`, que marca a tarefa antes do `job/stop` para o monitor não
/// tratar a parada como resultado da rodada.
#[cfg(test)]
pub(crate) async fn registrar_ou_parar(
    state: &AppState,
    job_id: u64,
    record: JobRecord,
) -> AppResult<()> {
    // Id reaproveitado por um daemon novo antes de o monitor reconciliar o
    // registro antigo: dá o desfecho dele agora, em vez de perdê-lo.
    let geracao = record.geracao;
    let orfao = state.registrar_job(job_id, record).await;
    depois_do_registro(state, (job_id, geracao), orfao).await
}

/// Segunda metade de `registrar_ou_parar`, fora da trava de admissão: a
/// tarefa já está registrada (pausa e edição a enxergam), então a espera da
/// parada (até ~14 s) não prende quem espera a admissão.
pub(super) async fn depois_do_registro(
    state: &AppState,
    tarefa: (u64, u64),
    orfao: Option<JobRecord>,
) -> AppResult<()> {
    if let Some(orfao) = orfao {
        crate::monitor::desfecho_de_orfao(state, &orfao).await;
    }
    if rodadas_suspensas(state) {
        // Sem confirmação do daemon a tarefa segue pendente (e visível); o
        // monitor insiste na parada.
        parar_tarefa_em(state, tarefa, PRAZO_DA_PARADA).await;
        return Err(erro_pausada());
    }
    Ok(())
}

/// O proxy mudou enquanto havia tarefa rodando: o daemon ficou com o antigo
/// (ele vai por variável de ambiente). Com tudo parado, reinicia.
/// Sob a admissão (nenhuma outra rodada entre conferência e registro) e sem
/// envio/download em curso: o reinício não corta nada ainda sem registro. Só
/// chame com a vez em mãos.
pub(super) async fn reiniciar_se_o_proxy_mudou(state: &AppState) {
    let _admissao = state.admissao.lock().await;
    if state.pending_jobs().await.is_empty()
        && state.transferencias.load(Ordering::SeqCst) == 0
        && state.rclone.proxy_desatualizado().await
    {
        state.rclone.stop().await;
    }
}

/// A parte demorada de uma rodada, feita sem a vez: motor de pé, pastas
/// criadas, regras montadas e os dois lados conferidos.
pub(super) async fn preparar_rodada(
    state: &AppState,
    id: &str,
    pedido: Pedido,
) -> AppResult<Preparada> {
    let mut repetida = false;
    loop {
        conferir_espera(state, id, pedido).await?;
        let profile = if pedido.previa {
            perfil_sem_pausa(state, id).await?
        } else {
            perfil_pronto_para_rodar(state, id).await?
        };
        // Antes de ligar o motor e de criar pastas.
        exigir_dois_sentidos(&profile)?;
        // Só o resync confirmado (`force_resync`) destrava a pasta: uma rodada
        // comum viraria resync sozinha (`precisa_ressincronizar`) sem a
        // confirmação.
        if profile.espera_ressincronizar() && !pedido.force_resync {
            return Err(erro_ressincronizar_pendente());
        }
        if state.rclone.proxy_desatualizado().await {
            if let Some(_vez) = vez_livre(state).await {
                reiniciar_se_o_proxy_mudou(state).await;
            }
        }
        state.rclone.ensure().await?;
        let geracao = state.rclone.geracao();
        let resultado = enquanto_o_pedido_vale(
            state,
            id,
            pedido,
            preparar_com_o_motor(state, &profile, pedido, geracao),
        )
        .await?;
        let Err(erro) = resultado else {
            return resultado;
        };
        // A pasta mudou, ou outra reiniciou o motor (proxy novo) no meio da
        // listagem: a falha não é da pasta como está agora. Tenta mais uma vez.
        conferir_espera(state, id, pedido).await?;
        let mudou = !perfil_continua_igual(state, &profile).await;
        if mudou && pedido.confirmar_exclusoes {
            return Err(erro_pasta_alterada());
        }
        if repetida || !(mudou || state.rclone.geracao() != geracao) {
            return Err(erro);
        }
        repetida = true;
    }
}

async fn preparar_com_o_motor(
    state: &AppState,
    profile: &Profile,
    pedido: Pedido,
    geracao: u64,
) -> AppResult<Preparada> {
    validar_tamanho_da_sessao(&profile.remote(), &profile.local_path)?;
    let (remote, faltam) = if pedido.previa {
        super::previa::conferir_pastas(state, profile).await?
    } else {
        (preparar_pastas(state, profile).await?, Default::default())
    };
    // Antes de montar o filtro: se mudarem daqui até a vez, o preparo é refeito.
    let regras = state.settings.lock().await.ignore_rules.clone();
    let filters = regras_de_filtro_com(state, profile, &regras).await?;
    let (resync, filters) = tipo_e_filtros_da_rodada(profile, pedido, filters)?;
    let mut so_links = false;
    let lados = if !deve_conferir_lados(pedido.force_resync, resync, profile.last_sync.is_some()) {
        None
    } else if faltam.nuvem {
        // A rodada criaria a pasta vazia, e pararia aqui se não ressincronizasse.
        barrar_lado_vazio(resync, true, false)?;
        None
    } else {
        match conferir_lados(state, profile, resync, &filters).await {
            Ok(lados) => Some(lados),
            Err(erro) => {
                so_links = super::links::so_ha_links(state, profile, &filters).await;
                if !so_links {
                    return Err(erro);
                }
                None
            }
        }
    };
    Ok(Preparada {
        profile: profile.clone(),
        remote,
        faltam,
        regras,
        resync,
        filters,
        lados,
        so_links,
        pronta_em: now_ms(),
        geracao,
    })
}

/// A rodada ressincroniza? E com que regras de filtro.
///
/// Exclusões confirmadas depois de as regras mudarem: a ressincronização traria
/// de volta o que o usuário mandou apagar. A rodada confirmada vai com as regras
/// com que foi barrada; como são elas que ficam em `filters_applied`, a rodada
/// seguinte ainda vê a diferença e ressincroniza com as novas. Um pedido comum
/// nessa situação é recusado: a escolha é do usuário (`ESCOLHA_PENDENTE`).
fn tipo_e_filtros_da_rodada(
    profile: &Profile,
    pedido: Pedido,
    filters: Vec<String>,
) -> AppResult<(bool, Vec<String>)> {
    let aplicados = profile.filters_applied.as_deref();
    let resync = precisa_ressincronizar(
        pedido.force_resync,
        profile.resync_needed,
        aplicados,
        &texto_das_regras(&filters),
    );
    let so_pelas_regras = resync && !pedido.force_resync && !profile.resync_needed;
    if so_pelas_regras && profile.deletes_blocked {
        if !pedido.confirmar_exclusoes {
            return Err(erro_escolha_pendente(profile));
        }
        // Sem registro vale "sem regras", como em `precisa_ressincronizar`.
        let antigas = aplicados.unwrap_or_default().split('\n');
        let antigas = std::iter::once(REGRA_DAS_SOBRAS)
            .chain(antigas.filter(|regra| !regra.is_empty()))
            .map(str::to_string)
            .collect();
        return Ok((false, antigas));
    }
    Ok((resync, filters))
}

/// O que envelhece no preparo, olhado de novo já com a vez e com prazo: a pasta
/// local existe e cada lado ainda tem ao menos um item (para no primeiro).
///
/// O computador é sempre conferido: é barato, e um disco desmontado faria a
/// ressincronização baixar tudo para o lugar errado. A nuvem, só quando muda a
/// decisão: preparo vencido numa rodada comum, ou computador vazio (os dois
/// vazios não barram). Numa ressincronização, nuvem vazia nunca barra.
pub(super) async fn reconferir_na_vez(
    state: &AppState,
    preparada: &Preparada,
    profile: &Profile,
) -> AppResult<()> {
    let prazo = tokio::time::Instant::now() + PRAZO_DA_RECONFERENCIA;
    let venceu = preparo_venceu(preparada.pronta_em, now_ms());
    let conferiu_lados = preparada.lados.is_some();
    let filtro = Filtro::novo(&preparada.filters);

    // Só o disco: se não responder, a culpa é dele, não da nuvem nem do motor.
    let (pasta, filtro_local) = (PathBuf::from(&profile.local_path), filtro.clone());
    let no_computador = fora_do_executor(move || {
        pasta_local_disponivel(&pasta, true)?;
        AppResult::Ok(conferiu_lados && contar_itens_locais_ate(1, &pasta, &filtro_local) == 0)
    });
    let local_vazio = match tokio::time::timeout_at(prazo, no_computador).await {
        Ok(resultado) => resultado??,
        Err(_) => return Err(erro_pasta_local_sem_resposta(&profile.local_path)),
    };

    let pelo_motor = async {
        if venceu {
            // Um link no caminho pode ter passado a apontar para outro lugar.
            validar_pasta_local_permitida(state, &profile.local_path).await?;
        }
        // Sem conferência no preparo (primeira rodada, ressincronização pedida
        // pelo usuário), um lado vazio é legítimo.
        if !conferiu_lados || !(local_vazio || (venceu && !preparada.resync)) {
            return Ok(false);
        }
        let itens =
            contar_itens_remotos(state, 1, &profile.account, &profile.remote_path, &filtro).await?;
        AppResult::Ok(itens == 0)
    };
    let nuvem_vazia = match tokio::time::timeout_at(prazo, pelo_motor).await {
        Ok(resultado) => resultado?,
        Err(_) => {
            return Err(erro_listagem_adiada(Some(&AppError::new(
                crate::idioma::texto(
                    "a nuvem não respondeu no prazo (operation timed out)",
                    "the cloud did not respond in time (operation timed out)",
                ),
            ))))
        }
    };
    barrar_lado_vazio(preparada.resync, nuvem_vazia, local_vazio)
}

/// A rodada adiada porque o disco não respondeu: como `erro_listagem_adiada`,
/// passageira e sem nada apagado.
pub(super) fn erro_pasta_local_sem_resposta(caminho: &str) -> AppError {
    AppError::com_codigo(
        LISTAGEM_ADIADA,
        crate::idioma::escolhe(
            format!("a pasta local {caminho} não respondeu (disco de rede desconectado?); a rodada foi adiada e nada foi apagado"),
            format!("the local folder {caminho} did not respond (network disk disconnected?); the run was postponed and nothing was deleted"),
        ),
    )
}

/// Por que uma tarefa pedida ao rclone ficou sem id.
pub(super) struct SemTarefa {
    pub erro: AppError,
    /// O rclone recusou o pedido.
    pub recusada: bool,
    /// Provado que a tarefa não chegou a existir.
    pub nada_rodou: bool,
}

/// Pede ao rclone a tarefa `metodo` (com `_async` e o `grupo` em `params`) e
/// devolve o id dela. Chame sob `AppState::admissao`, na mesma `geracao` que o
/// registro da tarefa vai levar.
pub(super) async fn iniciar_tarefa(
    state: &AppState,
    metodo: &str,
    params: Value,
    grupo: &str,
    geracao: u64,
) -> Result<u64, SemTarefa> {
    let resposta = state
        .rclone
        .call_na_geracao(geracao, metodo, params, PRAZO_DO_PEDIDO_DA_RODADA)
        .await;
    let jobid = resposta
        .as_ref()
        .ok()
        .and_then(|r| r.get("jobid"))
        .and_then(Value::as_u64);
    match jobid {
        Some(id) => Ok(id),
        // Sem id (resposta perdida, prazo, ou 2xx sem `jobid`): a rodada pode
        // ter começado sem registro — invisível para pausa e atualização.
        // Procura pelo grupo.
        None => {
            // O rclone respondeu (2xx sem id, ou recusa)? Então o pedido terminou
            // lá dentro e uma busca vazia prova que não há rodada. Sem resposta
            // (prazo, conexão), o pedido pode criar a tarefa DEPOIS da busca:
            // aí só achar a tarefa basta, e o resto reinicia o daemon.
            let respondeu = match &resposta {
                Ok(_) => true,
                Err(e) => e.code.as_deref() == Some(crate::rclone::RECUSADO_PELO_RC),
            };
            let recusada = respondeu && resposta.is_err();
            let erro = resposta.err().unwrap_or_else(|| {
                AppError::new(crate::idioma::texto(
                    "a sincronização não começou; tente de novo",
                    "the sync did not start; try again",
                ))
            });
            // Uma falha passageira não basta para reiniciar o motor (o que
            // interrompe as outras pastas): consulta de novo antes. Teto para
            // as duas juntas: a admissão (pausa, ajustes, envios) espera isto.
            let outros_trabalhando = !state.pending_jobs().await.is_empty()
                || state
                    .transferencias
                    .load(std::sync::atomic::Ordering::SeqCst)
                    > 0;
            let busca = async {
                match procurar_rodada_do_grupo(state, grupo, geracao).await {
                    Err(_) => procurar_rodada_do_grupo(state, grupo, geracao).await,
                    achada => achada,
                }
            };
            let busca = tokio::time::timeout(PRAZO_DA_BUSCA_DO_GRUPO, busca)
                .await
                .unwrap_or_else(|_| {
                    Err(AppError::new(crate::idioma::texto(
                        "o motor não respondeu à busca da rodada",
                        "the engine did not answer the run lookup",
                    )))
                });
            let sem = |erro, nada_rodou| SemTarefa {
                erro,
                recusada: recusada && nada_rodou,
                nada_rodou,
            };
            match desfecho_sem_id(respondeu, &busca, outros_trabalhando) {
                SemId::Registrar(id) => Ok(id),
                SemId::Desistir => Err(sem(erro, respondeu)),
                SemId::Incerta => {
                    // Reiniciar interromperia as outras tarefas; a trava `.lck` do
                    // bisync (ou a marca do backup) protege a pasta e a próxima
                    // rodada a confere.
                    Err(sem(AppError::com_codigo(
                        RODADA_INCERTA,
                        crate::idioma::escolhe(
                            format!("o motor não confirmou se a rodada começou; para não interromper outras tarefas ele não foi reiniciado — a pasta será conferida na próxima rodada: {erro}"),
                            format!("the engine did not confirm whether the run started; to avoid interrupting other tasks it was not restarted — the folder will be checked on the next run: {erro}"),
                        ),
                    ), false))
                }
                SemId::Reiniciar => {
                    // Não dá para saber se a rodada começou: reiniciar o daemon
                    // (o mesmo que recebeu o pedido) a encerra, se existir. Sem
                    // rodada escondida, ao custo de interromper as tarefas e as
                    // transferências das outras pastas, que o monitor dá como
                    // interrompidas (geração trocada) e a próxima rodada retoma.
                    state.rclone.stop_na_geracao(geracao).await;
                    Err(sem(AppError::new(crate::idioma::escolhe(
                        format!("o motor não respondeu ao iniciar a rodada e foi reiniciado: {erro}"),
                        format!("the engine did not respond when starting the run and was restarted: {erro}"),
                    )), false))
                }
            }
        }
    }
}

/// Como a pasta é chamada na atividade e nos avisos.
pub(super) fn nome_na_atividade(profile: &Profile) -> String {
    if profile.remote_path.is_empty() {
        profile.account.clone()
    } else {
        profile.remote()
    }
}

/// Começa a rodada preparada. Quem chama tem a vez e a pasta reservada; aqui só
/// há checagens rápidas até registrar a tarefa. `None` = a pasta ou as regras
/// mudaram desde o preparo (ou o motor, se `pode_refazer`): refaça-o fora da vez.
async fn start_profile_inner(
    state: &AppState,
    id: &str,
    pedido: Pedido,
    preparada: Preparada,
    pode_refazer: bool,
) -> AppResult<Option<Snapshot>> {
    let Pedido {
        confirmar_exclusoes,
        manual,
        ..
    } = pedido;
    conferir_espera(state, id, pedido).await?;
    let profile = perfil_pronto_para_rodar(state, id).await?;
    let regras_vigentes = state.settings.lock().await.ignore_rules.clone();
    if !preparo_corresponde(&preparada, &profile, &regras_vigentes)
        || (pode_refazer && preparada.geracao != state.rclone.geracao())
    {
        return Ok(None);
    }
    reiniciar_se_o_proxy_mudou(state).await;
    state.rclone.ensure().await?;
    enquanto_o_pedido_vale(
        state,
        id,
        pedido,
        reconferir_na_vez(state, &preparada, &profile),
    )
    .await??;
    let Preparada {
        remote,
        regras: regras_da_preparacao,
        resync,
        filters,
        lados,
        so_links,
        ..
    } = preparada;
    let filtros = texto_das_regras(&filters);
    if let Some((remotos, locais)) = lados {
        avisar_diferenca_entre_lados(state, &profile, resync, remotos, locais).await;
    }
    let (bandwidth, conflict_resolve) = opcoes_da_rodada(state).await;
    // O limite de banda vai pelo daemon (`core/bwlimit`): o `sync/bisync` ignora
    // em silêncio um campo `bwlimit`, então antes ele não valia nada.
    aplicar_bwlimit(state, &bandwidth).await;
    limpar_travas_se_nada_roda(state, &profile.id).await;
    // Antes de ler a lista vigente (limite de exclusões, abaixo).
    if !super::listas::retomar_listas(state, &profile, resync, confirmar_exclusoes).await? {
        return Ok(None);
    }
    // `filtros`, que fica na pasta, segue sem estas regras: um link a mais ou a
    // menos não pede ressincronização.
    let sem_links =
        super::links::tirar_dos_dois_sentidos(state, &profile, &filters, resync, pedido).await?;
    let filters = match sem_links {
        SemLinks::Regras(filters) if !so_links => filters,
        SemLinks::Regras(_) | SemLinks::Refazer => return Ok(None),
        SemLinks::Nada => {
            if !terminar_sem_nada(state, &profile, filtros).await? {
                return Ok(None);
            }
            return Ok(Some(snapshot(state).await));
        }
    };

    // Uma pasta por rodada, que o rclone só cria se houver o que guardar.
    let lixeira = super::backup::lixeira_da_rodada(&state.dir, &profile);

    let mut params = parametros_do_bisync(
        &remote,
        &profile.local_path,
        resync,
        filters,
        Path::new(&lixeira),
        &lixeira_da_nuvem_do_dia(&profile.account, &profile.id, now_ms()),
        conflict_resolve,
        confirmar_exclusoes && !resync,
    );
    // Também por quantidade, sobre a lista que o rclone vai usar como base; a
    // contagem salva na pasta é só a reserva de quando ela não se deixa ler.
    // Num resync nada é apagado: fica a metade.
    let limite = state.settings.lock().await.max_exclusoes;
    let itens = if resync {
        None
    } else {
        itens_da_lista_vigente(state, &remote, &profile.local_path)
            .await
            .or(profile.itens_na_ultima_rodada)
    };
    params["maxDelete"] = json!(crate::exclusoes::porcentagem(limite, itens));

    let iniciada_em = super::listas::guardar_listas(state, &profile, resync).await?;

    // Admissão: da última conferência até registrar a tarefa, ninguém grava
    // a pasta nem coleta as tarefas para pausar (ver `AppState::admissao`).
    // Dura pouco: com `_async` o rclone devolve o `jobid` sem esperar a rodada.
    let admissao = state.admissao.lock().await;
    if let Err(erro) = conferir_admissao(state, &profile, &regras_da_preparacao).await {
        super::descartar_guarda(&state.dir, &profile.id);
        return Err(erro);
    }

    let grupo = grupo_da_rodada(&profile.id, now_ms());
    params["_group"] = json!(grupo);
    // A geração do daemon que recebe o pedido acompanha a tarefa: registro,
    // busca pelo grupo e parada valem só para ele.
    let geracao = state.rclone.geracao();
    let registro = JobRecord {
        profile_id: profile.id.clone(),
        profile_name: nome_na_atividade(&profile),
        started_at: iniciada_em,
        resync,
        done: false,
        misses: 0,
        manual,
        filtros,
        escritas_locais: None,
        parada_pedida: false,
        geracao,
        alvo: (profile.remote(), profile.local_path.clone()),
        modo: Default::default(),
        lixeira: Some(lixeira),
    };
    let job_id = match iniciar_tarefa(state, "sync/bisync", params, &grupo, geracao).await {
        Ok(job_id) => job_id,
        Err(sem) => {
            // Recusado: nenhuma rodada mexeu nas listas.
            if sem.recusada {
                super::descartar_guarda(&state.dir, &profile.id);
            }
            return Err(sem.erro);
        }
    };

    let orfao = state.registrar_job(job_id, registro).await;
    drop(admissao);
    depois_do_registro(state, (job_id, geracao), orfao).await?;
    // Defesa em profundidade: com a admissão a edição não passa no meio, mas
    // se passar, ou a edição encontra a tarefa registrada, ou esta
    // reconferência a encontra.
    if !perfil_continua_igual(state, &profile).await {
        parar_tarefa_em(state, (job_id, geracao), PRAZO_DA_PARADA).await;
        return Err(erro_pasta_alterada());
    }

    // Só o que o usuário pediu (ou uma ressincronização, que muda o estado das
    // listas) entra na atividade: verificações automáticas de minuto a minuto
    // poluiriam a linha do tempo.
    if manual || resync {
        state
            .push_activity(
                "sync",
                if resync {
                    crate::idioma::texto("Ressincronização iniciada", "Resync started")
                } else if confirmar_exclusoes
                    && profile.last_error_code.as_deref() == Some("todos_mudaram")
                {
                    crate::idioma::texto("Alterações confirmadas", "Changes confirmed")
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

    Ok(Some(snapshot(state).await))
}

/// Não havia o que sincronizar, e o rclone nem foi chamado: a pasta fica em dia. As
/// listas que houver são de antes, e a próxima rodada com algo a levar junta os dois
/// lados. `false` = a pasta foi editada desde `antes`, e nada nela mudou.
pub(super) async fn terminar_sem_nada(
    state: &AppState,
    antes: &Profile,
    filtros: String,
) -> AppResult<bool> {
    let (dados, id) = (state.dir.clone(), antes.id.clone());
    fora_do_executor(move || {
        super::memoria::mudar(&dados, &id, |memoria| {
            memoria.ressincronizar_ao_voltar = true;
        });
    })
    .await?;
    let mut valeu = false;
    state
        .editar_perfis(|perfis| {
            let igual = |agora: &&mut Profile| {
                agora.id == antes.id
                    && mesma_configuracao(antes, agora)
                    && agora.resync_needed == antes.resync_needed
            };
            if let Some(profile) = perfis.iter_mut().find(igual) {
                valeu = true;
                profile.last_sync = Some(now_ms());
                profile.last_error = None;
                profile.last_error_code = None;
                profile.resync_needed = false;
                profile.deletes_blocked = false;
                profile.filters_applied = Some(filtros);
            }
            Ok(())
        })
        .await?;
    Ok(valeu)
}

/// A pasta existe, está ativa e o app não está pausado.
async fn perfil_pronto_para_rodar(state: &AppState, id: &str) -> AppResult<Profile> {
    let profile = perfil_sem_pausa(state, id).await?;
    if !profile.enabled {
        return Err(AppError::new(crate::idioma::texto(
            "esta pasta está desativada",
            "this folder is turned off",
        )));
    }
    Ok(profile)
}

/// A pasta existe (ativa ou não) e o app não está pausado.
pub(super) async fn perfil_sem_pausa(state: &AppState, id: &str) -> AppResult<Profile> {
    if rodadas_suspensas(state) {
        return Err(erro_pausada());
    }

    state
        .profiles
        .lock()
        .await
        .iter()
        .find(|profile| profile.id == id)
        .cloned()
        .ok_or_else(|| {
            AppError::new(crate::idioma::texto(
                "pasta não encontrada",
                "folder not found",
            ))
        })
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
        if let Some(erro) = erro_do_lugar_da_pasta(caminho, error.kind()) {
            return erro;
        }
        AppError::new(crate::idioma::escolhe(
            format!(
                "não foi possível preparar a pasta local {}: {error}",
                caminho.display()
            ),
            format!(
                "could not prepare the local folder {}: {error}",
                caminho.display()
            ),
        ))
    })
}

/// Por que uma pasta que ainda não existe não pode nascer em `caminho`, quando o
/// motivo tem conserto. `None` = outro erro.
pub(super) fn erro_do_lugar_da_pasta(
    caminho: &Path,
    motivo: std::io::ErrorKind,
) -> Option<AppError> {
    let pasta = caminho.display();
    let (codigo, mensagem) = match motivo {
        std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::NotADirectory => (
            None,
            crate::idioma::escolhe(
                format!("não dá para usar {pasta} como pasta: há um arquivo no lugar dela. Renomeie o arquivo ou escolha outra pasta"),
                format!("{pasta} can't be used as a folder: there is a file in its place. Rename the file or choose another folder"),
            ),
        ),
        std::io::ErrorKind::PermissionDenied => (
            Some("permissao"),
            crate::idioma::escolhe(
                format!("sem permissão para usar a pasta {pasta}. Confira a permissão dela e da pasta onde ela fica"),
                format!("no permission to use the folder {pasta}. Check its permission and that of the folder it is in"),
            ),
        ),
        _ => return None,
    };
    Some(match codigo {
        Some(codigo) => AppError::com_codigo(codigo, mensagem),
        None => AppError::new(mensagem),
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
/// Sobe o daemon se preciso (cadastrar uma pasta pode vir antes de qualquer
/// rodada); se mesmo assim ele não responde, valem as pastas padrão do rclone
/// — a proteção nunca some só porque o daemon não está de pé.
pub(crate) async fn pastas_protegidas(state: &AppState) -> Vec<PathBuf> {
    let paths = match state.rclone.ensure().await {
        Ok(_) => state
            .rclone
            .call("config/paths", json!({}), Duration::from_secs(15))
            .await
            .ok(),
        Err(_) => None,
    };
    pastas_protegidas_de(paths.as_ref(), &state.dir)
}

/// `pastas_protegidas` a partir da resposta do `config/paths` (`None` sem
/// daemon: usa as pastas padrão do rclone).
pub(crate) fn pastas_protegidas_de(paths: Option<&Value>, dir: &Path) -> Vec<PathBuf> {
    let mut lista = vec![canonico_com_ancestral(dir)];
    let Some(paths) = paths else {
        lista.extend(
            [rclone_conf_padrao(), cache_padrao()]
                .into_iter()
                .flatten()
                .map(|caminho| canonico_com_ancestral(&caminho)),
        );
        return lista;
    };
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
    lista
}

/// Pasta do `rclone.conf` que o daemon usa (ele roda sem `--config`).
pub(crate) fn rclone_conf_padrao() -> Option<PathBuf> {
    conf_padrao_de(|nome: &str| std::env::var_os(nome))
}

/// Pasta de cache padrão do rclone (onde ficam as travas do bisync).
pub(crate) fn cache_padrao() -> Option<PathBuf> {
    cache_padrao_de(|nome: &str| std::env::var_os(nome))
}

/// Variável de ambiente preenchida, como caminho.
fn variavel(var: &impl Fn(&str) -> Option<std::ffi::OsString>, nome: &str) -> Option<PathBuf> {
    var(nome)
        .filter(|valor| !valor.is_empty())
        .map(PathBuf::from)
}

/// Regra do rclone: `RCLONE_CONFIG` manda; senão `%APPDATA%\rclone` no
/// Windows e `$XDG_CONFIG_HOME/rclone` ou `~/.config/rclone` nos outros.
pub(crate) fn conf_padrao_de(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    if let Some(arquivo) = variavel(&var, "RCLONE_CONFIG") {
        return arquivo.parent().map(Path::to_path_buf);
    }
    let base = if cfg!(windows) {
        variavel(&var, "APPDATA")
    } else {
        variavel(&var, "XDG_CONFIG_HOME")
            .or_else(|| variavel(&var, "HOME").map(|home| home.join(".config")))
    };
    base.map(|pasta| pasta.join("rclone"))
}

/// O `os.UserCacheDir` do Go, que o rclone usa: `%LOCALAPPDATA%\rclone` no
/// Windows, `~/Library/Caches/rclone` no macOS e `$XDG_CACHE_HOME/rclone` ou
/// `~/.cache/rclone` nos outros.
pub(crate) fn cache_padrao_de(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    let base = if cfg!(windows) {
        variavel(&var, "LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        variavel(&var, "HOME").map(|home| home.join("Library").join("Caches"))
    } else {
        variavel(&var, "XDG_CACHE_HOME")
            .or_else(|| variavel(&var, "HOME").map(|home| home.join(".cache")))
    };
    base.map(|pasta| pasta.join("rclone"))
}

/// Consulta ao disco fora do executor assíncrono: num disco de rede que parou de
/// responder ela não volta, e travaria junto quem confere pausa e desistência.
pub(super) async fn fora_do_executor<T: Send + 'static>(
    consulta: impl FnOnce() -> T + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(consulta)
        .await
        .map_err(|erro| AppError::new(erro.to_string()))
}

/// Recusa (com mensagem bilíngue) uma pasta local proibida.
pub(crate) async fn validar_pasta_local_permitida(
    state: &AppState,
    local_path: &str,
) -> AppResult<()> {
    let caminho = PathBuf::from(local_path);
    let candidata = fora_do_executor(move || canonico_com_ancestral(&caminho)).await?;
    let home = pasta_pessoal().map(|h| canonico_com_ancestral(&h));
    recusar_pasta_proibida(&candidata, &pastas_protegidas(state).await, home.as_deref())
}

/// A pasta pessoal como o sistema a informa. No Windows `HOME` quase nunca
/// existe; ela vem de `USERPROFILE`.
pub(super) fn pasta_pessoal() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// `pasta_local_proibida` como erro para a tela.
pub(super) fn recusar_pasta_proibida(
    candidata: &Path,
    protegidas: &[PathBuf],
    home: Option<&Path>,
) -> AppResult<()> {
    if pasta_local_proibida(candidata, protegidas, home) {
        return Err(AppError::new(crate::idioma::texto(
            "esta pasta não pode ser sincronizada: é a raiz do disco, a sua pasta pessoal inteira ou contém os dados do próprio BrisaSync. Escolha outra pasta.",
            "this folder cannot be synced: it is the disk root, your whole home folder or it holds BrisaSync's own data. Choose another folder.",
        )));
    }
    Ok(())
}

/// Garante as duas pastas (local e na nuvem) e devolve o caminho do rclone
/// para a da nuvem.
async fn preparar_pastas(state: &AppState, profile: &Profile) -> AppResult<String> {
    // A proteção de pastas sensíveis vale a cada rodada, não só no cadastro: um
    // link simbólico no caminho pode ter passado a apontar para a pasta pessoal
    // inteira ou para os dados do app/rclone depois que a pasta foi criada.
    validar_pasta_local_permitida(state, &profile.local_path).await?;
    let (caminho, ja_sincronizou) = (
        PathBuf::from(&profile.local_path),
        profile.last_sync.is_some(),
    );
    fora_do_executor(move || pasta_local_disponivel(&caminho, ja_sincronizou)).await??;
    // `pasta_local_disponivel` pode ter criado a pasta (primeira rodada): confere
    // de novo o destino real agora que ela existe.
    validar_pasta_local_permitida(state, &profile.local_path).await?;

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
pub(crate) async fn regras_de_filtro(
    state: &AppState,
    profile: &Profile,
) -> AppResult<Vec<String>> {
    let ignorar = state.settings.lock().await.ignore_rules.clone();
    regras_de_filtro_com(state, profile, &ignorar).await
}

/// `regras_de_filtro` com as regras de ignorar dadas: a rodada usa a mesma
/// cópia que a admissão confere com os Ajustes vigentes.
pub(super) async fn regras_de_filtro_com(
    state: &AppState,
    profile: &Profile,
    ignorar: &[String],
) -> AppResult<Vec<String>> {
    let mut filters = Vec::new();
    if profile.modo.e_backup() {
        filters.extend(super::sinal::regras());
    }
    filters.push(REGRA_DAS_SOBRAS.to_string());
    filters.extend(ignorar.iter().map(|rule| format!("- {rule}")));
    for folder in &profile.excluded_folders {
        // Só as barras: um nome pode começar ou terminar com espaço, e sem ele a regra
        // não alcançaria a pasta.
        let clean = folder.trim_matches('/');
        if !clean.trim().is_empty() {
            filters.push(format!("- /{}/**", escapar_glob(clean)));
        }
    }
    filters.extend(filtro_da_lixeira_da_nuvem(&profile.remote_path));
    // O "Cofre Pessoal" / "Personal Vault" do OneDrive Pessoal é bloqueado pela
    // API do Microsoft Graph e faz o bisync abortar com `ObjectHandle is Invalid`
    // ao sincronizar a raiz da conta.
    if profile.remote_path.is_empty() {
        let lido = list_accounts_inner(state).await.map(|contas| {
            contas
                .into_iter()
                .find(|conta| conta.name == profile.account)
                .map(|conta| conta.provider)
        });
        let memoria = state.provedores.lock().await.get(&profile.account).cloned();
        let provedor = provedor_para_as_regras(lido, memoria, profile.filters_applied.as_deref())?;
        if provedor.as_deref() == Some("onedrive") {
            filters.extend(REGRAS_DO_COFRE.iter().map(|regra| regra.to_string()));
        }
    }
    Ok(filters)
}

/// Tira da rodada as sobras de uma cópia interrompida (`linhas::e_sobra_de_copia`), dos
/// dois lados. Sincronizada como um arquivo da pessoa, a sobra voltava da nuvem com o
/// mesmo nome em que o rclone grava o próprio arquivo, e um estragava o outro.
const REGRA_DAS_SOBRAS: &str =
    "- ?*.[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f].partial";

/// As regras como ficam gravadas na pasta (`Profile::filters_applied`) e são
/// comparadas. A das sobras não entra: mudá-las pede ressincronização, e ela não
/// precisa, porque as linhas saem das listas (`listas::esquecer_o_que_fica_de_fora`).
pub(super) fn texto_das_regras(filters: &[String]) -> String {
    let da_pasta = filters.iter().filter(|regra| *regra != REGRA_DAS_SOBRAS);
    da_pasta.cloned().collect::<Vec<_>>().join("\n")
}

/// Regras que tiram o Cofre Pessoal do OneDrive da rodada.
const REGRAS_DO_COFRE: [&str; 4] = [
    "- /Cofre Pessoal/**",
    "- /Cofre Pessoal",
    "- /Personal Vault/**",
    "- /Personal Vault",
];

/// Provedor da conta para montar as regras. A leitura do `rclone config dump`
/// é um subprocesso e pode falhar por um instante (arquivo bloqueado): aí vale
/// a última leitura boa e, sem ela, o que a última rodada boa aplicou. Sem
/// nenhuma das três, a rodada não começa — seguir com as regras erradas faria
/// o bisync abortar no Cofre ou forçaria um resync completo.
pub(crate) fn provedor_para_as_regras(
    lido: AppResult<Option<String>>,
    memoria: Option<String>,
    filtros_aplicados: Option<&str>,
) -> AppResult<Option<String>> {
    match lido {
        Ok(provedor) => Ok(provedor),
        Err(erro) => {
            if memoria.is_some() {
                return Ok(memoria);
            }
            if let Some(aplicados) = filtros_aplicados {
                let tinha_cofre = aplicados
                    .lines()
                    .any(|linha| linha.trim() == REGRAS_DO_COFRE[2]);
                return Ok(tinha_cofre.then(|| "onedrive".to_string()));
            }
            Err(AppError::new(crate::idioma::escolhe(
                format!("não foi possível ler a configuração das contas: {erro}"),
                format!("could not read the account configuration: {erro}"),
            )))
        }
    }
}

/// Maior nome de sessão do bisync que cabe no limite de 255 bytes por nome de
/// arquivo: os arquivos de trabalho somam até 14 bytes de sufixo
/// (`.path1.lst-new`), e a margem cobre as variantes `-dry`/`-err`. Medido com
/// o rclone 1.75: 238 funciona, 242 falha.
const MAIOR_SESSAO_DO_BISYNC: usize = 236;

/// Um caminho como o rclone o põe no nome da sessão: sem barras nas pontas, e
/// com espaço, `/`, `\`, `:`, `?` e `*` trocados por `_`.
pub(crate) fn canonico_do_bisync(caminho: &str) -> String {
    caminho
        .trim_matches(|c| c == '/' || c == '\\')
        .chars()
        .map(|c| {
            if c.is_whitespace() || matches!(c, '/' | '\\' | ':' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// O `StripHexString` do rclone: tira o primeiro trecho `{…}` (o sufixo que o
/// rclone põe no nome de um remote com opções na linha de comando). Como no
/// rclone, vale o primeiro `{` e o primeiro `}`, e só se o `}` vier depois.
fn sem_trecho_entre_chaves(nome: &str) -> String {
    match (nome.find('{'), nome.find('}')) {
        (Some(abre), Some(fecha)) if fecha > abre => {
            format!("{}{}", &nome[..abre], &nome[fecha + 1..])
        }
        _ => nome.to_string(),
    }
}

/// Junta `partes` sem `.` nem vazios e resolvendo `..` no próprio texto, como
/// o `filepath.Clean` do Go (num caminho absoluto, `..` na raiz some).
fn partes_limpas<'a>(partes: impl Iterator<Item = &'a str>, absoluto: bool) -> Vec<&'a str> {
    let mut limpas: Vec<&str> = Vec::new();
    for parte in partes {
        match parte {
            "" | "." => {}
            ".." if limpas.last().is_some_and(|ultima| *ultima != "..") => {
                limpas.pop();
            }
            ".." if absoluto => {}
            outra => limpas.push(outra),
        }
    }
    limpas
}

/// O caminho local como o rclone o põe no nome da sessão (`FsPath` do backend
/// local): limpo de `.`/`..`/barras repetidas e, no Windows, com as barras
/// invertidas e o prefixo `\\?\` tirado — um caminho de rede `\\srv\share`
/// vira `UNC\srv\share`, porque o rclone o converte em `\\?\UNC\srv\share`.
pub(crate) fn caminho_local_como_o_rclone(caminho: &str, windows: bool) -> String {
    if !windows {
        let absoluto = caminho.starts_with('/');
        let limpo = partes_limpas(caminho.split('/'), absoluto).join("/");
        return match (absoluto, limpo.is_empty()) {
            (true, _) => format!("/{limpo}"),
            (false, true) => ".".to_string(),
            (false, false) => limpo,
        };
    }
    let invertido = caminho.replace('/', "\\");
    let sem_longo = invertido.strip_prefix(r"\\?\").unwrap_or(&invertido);
    let (prefixo, resto) = if let Some(rede) = sem_longo
        .strip_prefix(r"UNC\")
        .filter(|_| sem_longo.len() < invertido.len())
        .or_else(|| sem_longo.strip_prefix(r"\\"))
    {
        // Servidor e compartilhamento fazem parte do volume.
        let mut partes = rede.splitn(3, '\\');
        let servidor = partes.next().unwrap_or_default();
        let compartilhamento = partes.next().unwrap_or_default();
        (
            format!(r"UNC\{servidor}\{compartilhamento}"),
            partes.next().unwrap_or_default().to_string(),
        )
    } else if sem_longo.len() >= 2 && sem_longo.as_bytes()[1] == b':' {
        (sem_longo[..2].to_string(), sem_longo[2..].to_string())
    } else {
        (String::new(), sem_longo.to_string())
    };
    let limpo = partes_limpas(resto.split('\\'), true).join("\\");
    format!("{prefixo}\\{limpo}")
}

/// Nome que o bisync dá aos arquivos de trabalho do par (listas e trava
/// `.lck`): o `SessionName` do rclone 1.76, para um remote sem sufixo.
#[cfg(test)]
pub(crate) fn nome_da_sessao_do_bisync(remoto: &str, local: &str) -> String {
    nomes_possiveis_da_sessao(remoto, local)[0].clone()
}

/// Os dois nomes que a sessão do par pode ter. O rclone tira o primeiro
/// `{…}` de cada lado, mas um remote com opção sobrescrita (o Google Drive,
/// pelas opções `--drive-*` do daemon) ganha o sufixo `{xxxxx}`, e é esse
/// sufixo que sai: o `{…}` do caminho do usuário fica no nome. Como o app não
/// sabe ao certo quais remotes ganham sufixo, aceita os dois.
pub(crate) fn nomes_possiveis_da_sessao(remoto: &str, local: &str) -> [String; 2] {
    let local = sem_trecho_entre_chaves(&canonico_do_bisync(&caminho_local_como_o_rclone(
        local,
        cfg!(windows),
    )));
    let remoto = canonico_do_bisync(remoto);
    [
        format!("{}..{local}", sem_trecho_entre_chaves(&remoto)),
        format!("{remoto}..{local}"),
    ]
}

/// Recusa o par cujos caminhos, juntos, passam do limite do nome de arquivo.
/// Sem isto o rclone não consegue criar a trava e responde "prior lock file
/// found" — mensagem que manda limpar uma trava que nem existe.
pub(crate) fn validar_tamanho_da_sessao(remoto: &str, local: &str) -> AppResult<()> {
    let tamanho = nomes_possiveis_da_sessao(remoto, local)
        .iter()
        .map(String::len)
        .max()
        .unwrap_or_default();
    if tamanho <= MAIOR_SESSAO_DO_BISYNC {
        return Ok(());
    }
    Err(AppError::com_codigo(
        "caminhos_longos",
        crate::idioma::escolhe(
            format!(
                "os caminhos da pasta na nuvem e da pasta local são longos demais juntos ({tamanho} de no máximo {MAIOR_SESSAO_DO_BISYNC} caracteres): o motor de sincronização não consegue criar os arquivos de controle. Escolha uma pasta local ou na nuvem com caminho mais curto."
            ),
            format!(
                "the cloud and local folder paths are too long together ({tamanho} of at most {MAIOR_SESSAO_DO_BISYNC} characters): the sync engine cannot create its control files. Choose a local or cloud folder with a shorter path."
            ),
        ),
    ))
}

/// Decide se a rodada é barrada por um lado vazio. Sem resync vale a trava de
/// `risco_de_apagar_tudo`; num resync só o lado local vazio barra (disco
/// desmontado ou pasta vazia sendo preenchida pela nuvem), nunca a nuvem vazia.
pub(crate) fn bloqueio_por_lado_vazio(
    resync: bool,
    nuvem_vazia: bool,
    local_vazio: bool,
) -> Option<LadoVazio> {
    match risco_de_apagar_tudo(false, nuvem_vazia, local_vazio) {
        Some(LadoVazio::Nuvem) if resync => None,
        outro => outro,
    }
}

/// Trava de segurança. Uma rodada de bisync propaga exclusões nos dois
/// sentidos: com a pasta na nuvem vazia (foi para a lixeira do Drive, por
/// exemplo) e a local cheia, a rodada apagaria os arquivos do computador e só
/// depois reclamaria com um "bisync aborted" incompreensível. Melhor barrar
/// antes de começar e dizer o que fazer. Diferença grande, mas sem lado vazio,
/// só vira aviso na atividade (o `maxDelete` do bisync cuida do resto).
///
/// Num resync a nuvem vazia não barra: o `bisync --resync` nunca apaga, só monta
/// a união dos dois lados, então um destino novo e vazio apenas recebe os
/// arquivos locais (trocar o caminho ou a conta de uma pasta que já sincronizou).
/// Devolve os itens contados na nuvem e no computador.
async fn conferir_lados(
    state: &AppState,
    profile: &Profile,
    resync: bool,
    filters: &[String],
) -> AppResult<(usize, usize)> {
    let filtro = Filtro::novo(filters);
    // Listagem que falhou não prova pasta vazia nem cheia: a rodada é adiada
    // (decisão de 2026-12-05) em vez de seguir só com o `maxDelete`.
    let remotos = contar_itens_remotos(
        state,
        usize::MAX,
        &profile.account,
        &profile.remote_path,
        &filtro,
    )
    .await?;
    // Percorrer a árvore local é I/O que bloqueia (pode levar segundos numa
    // pasta grande ou num disco de rede): fora do executor assíncrono, para não
    // travar o monitor, a bandeja e as outras pastas.
    let locais = {
        let local = PathBuf::from(&profile.local_path);
        let filtro = filtro.clone();
        tokio::task::spawn_blocking(move || contar_itens_locais(&local, &filtro))
            .await
            .map_err(|erro| {
                AppError::new(crate::idioma::escolhe(
                    format!("falha ao contar a pasta local: {erro}"),
                    format!("could not count the local folder: {erro}"),
                ))
            })?
    };
    barrar_lado_vazio(resync, remotos == 0, locais == 0)?;
    Ok((remotos, locais))
}

/// `bloqueio_por_lado_vazio` como erro da rodada.
fn barrar_lado_vazio(resync: bool, nuvem_vazia: bool, local_vazio: bool) -> AppResult<()> {
    match bloqueio_por_lado_vazio(resync, nuvem_vazia, local_vazio) {
        Some(lado) => Err(AppError::new(crate::idioma::texto(
            lado.mensagem(),
            lado.mensagem_en(),
        ))),
        None => Ok(()),
    }
}

/// Registra na atividade a diferença entre os lados que não barra a rodada. Só
/// quando ela vai começar: o preparo pode ser refeito várias vezes na fila.
async fn avisar_diferenca_entre_lados(
    state: &AppState,
    profile: &Profile,
    resync: bool,
    remotos: usize,
    locais: usize,
) {
    if resync && remotos == 0 && locais > 0 {
        state
            .push_activity(
                "info",
                crate::idioma::texto(
                    "Pasta vazia na nuvem",
                    "Cloud folder is empty",
                ),
                &crate::idioma::escolhe(
                    format!("A pasta na nuvem está vazia; os {locais} itens do computador serão enviados."),
                    format!("The cloud folder is empty; the {locais} items on the computer will be uploaded."),
                ),
                Some(&profile.id),
            )
            .await;
    }
    if let Some(lado) = risco_parcial_de_apagar(false, remotos, locais) {
        let detalhe = match lado {
            LadoVazio::Nuvem => crate::idioma::escolhe(
                format!(
                    "A nuvem tem bem menos itens ({remotos}) que a pasta local ({locais}); o limite de segurança de exclusões protege contra exclusões em massa."
                ),
                format!(
                    "Cloud has far fewer items ({remotos}) than local folder ({locais}); the deletion safety limit protects against mass deletions."
                ),
            ),
            LadoVazio::Local => crate::idioma::escolhe(
                format!(
                    "A pasta local tem bem menos itens ({locais}) que a nuvem ({remotos}); o limite de segurança de exclusões protege contra exclusões em massa."
                ),
                format!(
                    "Local folder has far fewer items ({locais}) than cloud ({remotos}); the deletion safety limit protects against mass deletions."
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
pub(super) async fn opcoes_da_rodada(state: &AppState) -> (Option<String>, &'static str) {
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
pub(super) async fn aplicar_bwlimit(state: &AppState, bandwidth: &Option<String>) {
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

/// Onde o bisync guarda as listas e travas (cache do rclone).
pub(super) async fn pasta_das_listas(state: &AppState) -> Option<PathBuf> {
    let caminhos = state
        .rclone
        .call("config/paths", json!({}), Duration::from_secs(15))
        .await
        .ok()?;
    let dir = Path::new(caminhos.get("cache")?.as_str()?).join("bisync");
    *state.listas_em.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.clone());
    Some(dir)
}

/// `pasta_das_listas` sem ligar o motor nem depender dele: a última que ele
/// informou ou, se nenhuma nesta execução, a padrão do rclone.
pub(super) fn pasta_das_listas_sem_o_motor(state: &AppState) -> Option<PathBuf> {
    let vista = state.listas_em.lock().unwrap_or_else(|e| e.into_inner());
    vista
        .clone()
        .or_else(|| cache_padrao().map(|cache| cache.join("bisync")))
}

/// Arquivos na lista atual do bisync para este par (`<sessão>.path1.lst`, no
/// cache do rclone). `None` = não há lista ou não deu para ler.
pub(super) async fn itens_da_lista_vigente(
    state: &AppState,
    remoto: &str,
    local: &str,
) -> Option<u64> {
    let dir = pasta_das_listas(state).await?;
    let sessoes = nomes_possiveis_da_sessao(remoto, local);
    // Com os dois nomes presentes, vale a lista maior (limite mais apertado).
    tokio::task::spawn_blocking(move || {
        sessoes
            .iter()
            .filter_map(|sessao| {
                crate::exclusoes::contar_itens_da_lista(&dir.join(format!("{sessao}.path1.lst")))
            })
            .max()
    })
    .await
    .ok()
    .flatten()
}

/// Trava de execução interrompida (app fechado no meio de um bisync) faria a
/// pasta falhar para sempre. Só limpa quando nada está rodando.
async fn limpar_travas_se_nada_roda(state: &AppState, profile_id: &str) {
    if !state.pending_jobs().await.is_empty() {
        return;
    }
    let removidas = limpar_travas_do_bisync(state).await;
    if removidas > 0 {
        // A rodada interrompida pode ter copiado arquivos que a próxima vai
        // encontrar prontos: ela entra na atividade mesmo sem mudanças.
        state.guardar_rodada_perdida(profile_id, crate::state::RodadaPerdida::default());
        state
            .push_activity(
                "info",
                crate::idioma::texto("Trava antiga removida", "Old lock removed"),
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
    if forcado || marcado {
        return true;
    }
    match filtros_aplicados {
        Some(aplicados) => !filtros_equivalentes(aplicados, filtros_atuais),
        None => !filtros_atuais.is_empty(),
    }
}

/// Migração de uma vez só: as pastas da raiz da conta salvas antes da lixeira
/// da nuvem não tinham a regra `- /.brisasync-lixeira/**`. Só essa linha a mais
/// não muda o que as listagens do bisync viram (a pasta não existia), então não
/// vale um resync de todas elas. A rodada boa seguinte grava o texto novo.
/// Qualquer outra diferença (inclusive o escape das excluídas) continua valendo.
fn filtros_equivalentes(aplicados: &str, atuais: &str) -> bool {
    if aplicados == atuais {
        return true;
    }
    let Some(regra) = filtro_da_lixeira_da_nuvem("") else {
        return false;
    };
    let linhas: Vec<&str> = atuais.split('\n').collect();
    let Some(posicao) = linhas.iter().position(|linha| *linha == regra) else {
        return false;
    };
    let mut sem_a_regra = linhas;
    sem_a_regra.remove(posicao);
    sem_a_regra.join("\n") == aplicados
}

/// Pasta da nuvem onde o bisync guarda a versão que perdeu na ressincronização.
/// Fica na raiz da conta, e não dentro da pasta sincronizada, porque o rclone
/// exige o `backupDir1` no mesmo remoto do `path1`.
pub(crate) fn lixeira_da_nuvem(account: &str, profile_id: &str) -> String {
    format!("{account}:.brisasync-lixeira/{profile_id}")
}

/// Subpasta do dia (UTC) dentro da lixeira da nuvem, `AAAA-MM-DD`.
pub(crate) fn dia_da_lixeira(agora_ms: u64) -> String {
    let (ano, mes, dia) = crate::login_comum::data_civil((agora_ms / 86_400_000) as i64);
    format!("{ano:04}-{mes:02}-{dia:02}")
}

/// `backupDir1` de uma rodada: a lixeira da nuvem separada pelo dia em que o
/// arquivo entrou nela. A poda de 30 dias não pode usar a data do arquivo (o
/// filtro `MinAge` do rclone): o rclone preserva a data de modificação ao
/// mover, e um arquivo antigo apagado hoje sumiria da lixeira na poda seguinte.
/// O nome da pasta guarda a data de exclusão, como o índice da lixeira local.
pub(crate) fn lixeira_da_nuvem_do_dia(account: &str, profile_id: &str, agora_ms: u64) -> String {
    format!(
        "{}/{}",
        lixeira_da_nuvem(account, profile_id),
        dia_da_lixeira(agora_ms)
    )
}

/// Dias que a lixeira da nuvem guarda, como a local.
const DIAS_NA_LIXEIRA_DA_NUVEM: u64 = 30;

/// Pastas de dia da lixeira da nuvem com mais de 30 dias. Só nomes no formato
/// `AAAA-MM-DD` contam: o que o app não criou fica onde está. Datas ISO com
/// zeros à esquerda comparam certo como texto.
pub(crate) fn pastas_vencidas_da_lixeira(nomes: &[String], agora_ms: u64) -> Vec<String> {
    let limite = dia_da_lixeira(agora_ms.saturating_sub(DIAS_NA_LIXEIRA_DA_NUVEM * 86_400_000));
    nomes
        .iter()
        .filter(|nome| {
            let b = nome.as_bytes();
            b.len() == 10
                && b[4] == b'-'
                && b[7] == b'-'
                && b.iter()
                    .enumerate()
                    .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        })
        .filter(|nome| nome.as_str() < limite.as_str())
        .cloned()
        .collect()
}

/// A poda custa chamadas à nuvem: no máximo uma por dia por pasta.
pub(crate) fn deve_podar_lixeira_da_nuvem(ultima_ms: Option<u64>, agora_ms: u64) -> bool {
    ultima_ms.is_none_or(|ultima| agora_ms.saturating_sub(ultima) >= 86_400_000)
}

/// Pedido de `operations/purge` para uma pasta de dia vencida de `base`. `fs`
/// é a conta já com as opções de apagar de vez (ver `fs_para_apagar_de_vez`).
pub(crate) fn parametros_da_poda_de_dia(fs: &str, base: &str, dia: &str) -> Value {
    json!({
        "fs": fs,
        "remote": format!("{base}/{dia}")
    })
}

/// Quando cada pasta teve a lixeira da nuvem podada pela última vez. Só em
/// memória: depois de reabrir o app a primeira rodada boa poda de novo.
static ULTIMA_PODA_DA_NUVEM: std::sync::LazyLock<std::sync::Mutex<HashMap<String, u64>>> =
    std::sync::LazyLock::new(Default::default);

/// Apaga da lixeira da nuvem as pastas de dia com mais de 30 dias, para ela não
/// crescer até estourar a cota da conta. Melhor-esforço: falha só vira log e
/// nunca atrapalha uma rodada.
pub(crate) async fn podar_lixeira_da_nuvem(state: &AppState, account: &str, profile_id: &str) {
    let agora = now_ms();
    {
        let Ok(mut ultimas) = ULTIMA_PODA_DA_NUVEM.lock() else {
            return;
        };
        if !deve_podar_lixeira_da_nuvem(ultimas.get(profile_id).copied(), agora) {
            return;
        }
        // As vencidas não dizem mais nada (e a pasta delas pode nem existir).
        ultimas.retain(|_, ultima| !deve_podar_lixeira_da_nuvem(Some(*ultima), agora));
        // Marca antes de tentar: uma falha também espera o dia seguinte.
        ultimas.insert(profile_id.to_string(), agora);
    }
    let provedor = super::provedor_da_conta(state, account).await;
    let base = format!(".brisasync-lixeira/{profile_id}");
    podar_dias_vencidos(state, account, provedor.as_deref(), &base).await;
}

/// Lista as pastas de dia de `base` (na raiz da conta) e apaga as vencidas com
/// `operations/purge`. Pasta inexistente: nada a podar. No Drive e no OneDrive
/// apaga de vez (ver `fs_para_apagar_de_vez`): os arquivos já passaram 30 dias
/// na lixeira do app, e a do provedor gastaria cota por mais um mês.
async fn podar_dias_vencidos(
    state: &AppState,
    account: &str,
    provedor: Option<&str>,
    base: &str,
) -> Option<PodaDeDias> {
    let agora = now_ms();
    let provedor_ou_vazio = provedor.unwrap_or_default();
    // Atalhos do Drive ignorados (ver `fs_da_lixeira`).
    let fs_comum = super::fs_da_lixeira(account, provedor_ou_vazio);
    let listagem = state
        .rclone
        .call(
            "operations/list",
            json!({
                "fs": fs_comum,
                "remote": base,
                "opt": { "recurse": false, "dirsOnly": true }
            }),
            Duration::from_secs(60),
        )
        .await;
    let nomes: Vec<String> = match listagem {
        Ok(resposta) => resposta
            .get("list")
            .and_then(Value::as_array)
            .map(|itens| {
                itens
                    .iter()
                    .filter_map(|item| item.get("Name").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        // Lixeira que ainda não existe: nada a podar.
        Err(erro) if erro.to_string().contains("directory not found") => return None,
        Err(erro) => {
            eprintln!("lixeira da nuvem: não foi possível listar {base} em {account}: {erro}");
            return None;
        }
    };
    let mut vencidas = pastas_vencidas_da_lixeira(&nomes, agora);
    // O que uma rodada de backup interrompida ainda deve ao destino não vence.
    vencidas.retain(|dia| !super::devolucao::dia_pendente(&state.dir, account, base, dia, agora));
    let mut poda = PodaDeDias {
        pastas: nomes.len(),
        apagadas: 0,
    };
    let fs_de_vez = super::fs_para_apagar_de_vez(account, provedor_ou_vazio);
    for dia in vencidas {
        let mut resultado = state
            .rclone
            .call(
                "operations/purge",
                parametros_da_poda_de_dia(&fs_de_vez, base, &dia),
                Duration::from_secs(300),
            )
            .await;
        // Sem permissão para apagar de vez (ex.: drive compartilhado em que a
        // conta só pode mover para a lixeira): fica como antes, na lixeira do
        // provedor, em vez de a pasta vencida nunca sair. Só por permissão
        // (`erro_de_permissao`): um erro passageiro espera a próxima poda.
        let sem_permissao = matches!(&resultado, Err(erro)
            if super::erro_de_permissao(provedor_ou_vazio, &erro.to_string()));
        if sem_permissao && fs_de_vez != fs_comum {
            if let Err(erro) = &resultado {
                eprintln!(
                    "lixeira da nuvem: não deu para apagar de vez {base}/{dia} em {account} ({erro}); indo pela lixeira do provedor"
                );
            }
            resultado = state
                .rclone
                .call(
                    "operations/purge",
                    parametros_da_poda_de_dia(&fs_comum, base, &dia),
                    Duration::from_secs(300),
                )
                .await;
        }
        if let Err(erro) = resultado {
            eprintln!(
                "lixeira da nuvem: não foi possível apagar {base}/{dia} em {account}: {erro}"
            );
        } else {
            poda.apagadas += 1;
        }
    }
    Some(poda)
}

/// Resultado de `podar_dias_vencidos`: quantas pastas havia em `base` e quantas
/// foram apagadas por estarem vencidas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PodaDeDias {
    pub pastas: usize,
    pub apagadas: usize,
}

/// Nome de uma subpasta de `.brisasync-lixeira` que pode ser podada: vazio,
/// `.`/`..` ou com barra apontaria para fora dela.
fn id_de_lixeira_valido(profile_id: &str) -> bool {
    !profile_id.is_empty()
        && profile_id != "."
        && profile_id != ".."
        && !profile_id.contains(['/', '\\'])
}

/// O que fazer com cada subpasta de `.brisasync-lixeira` na faxina diária:
/// podar os dias vencidos de todas (pastas ativas, removidas e os backups de
/// envio) e, numa pasta que já não está cadastrada e ficou sem nenhum dia,
/// tirar o diretório vazio que sobrou.
pub(crate) fn subpastas_da_lixeira_para_podar(nomes: &[String]) -> Vec<String> {
    nomes
        .iter()
        .filter(|nome| id_de_lixeira_valido(nome))
        .cloned()
        .collect()
}

/// A subpasta de uma pasta removida ficou vazia depois da poda?
pub(crate) fn lixeira_orfa_esvaziou(poda: PodaDeDias, cadastrada: bool) -> bool {
    !cadastrada && poda.apagadas == poda.pastas
}

/// Faxina diária da lixeira da nuvem de uma conta: os dias com mais de 30 dias
/// saem de toda subpasta de `.brisasync-lixeira` — inclusive as de pastas já
/// removidas do app, que assim expiram sozinhas em vez de sumir na hora, e os
/// backups de envio (`envios/`). Vai pela data da pasta, não do arquivo.
/// Melhor-esforço: falhas só viram log.
pub(crate) async fn podar_lixeiras_da_conta(state: &AppState, conta: &str, provedor: &str) {
    let listagem = state
        .rclone
        .call(
            "operations/list",
            json!({
                "fs": super::fs_da_lixeira(conta, provedor),
                "remote": ".brisasync-lixeira",
                "opt": { "recurse": false, "dirsOnly": true }
            }),
            Duration::from_secs(60),
        )
        .await;
    let nomes: Vec<String> = match listagem {
        Ok(resposta) => resposta
            .get("list")
            .and_then(Value::as_array)
            .map(|itens| {
                itens
                    .iter()
                    .filter_map(|item| item.get("Name").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        Err(erro) if erro.to_string().contains("directory not found") => return,
        Err(erro) => {
            eprintln!("lixeira da nuvem: não foi possível listar a lixeira de {conta}: {erro}");
            return;
        }
    };
    let cadastradas: HashSet<String> = state
        .profiles
        .lock()
        .await
        .iter()
        .filter(|perfil| perfil.account == conta)
        .map(|perfil| perfil.id.clone())
        .collect();
    for sub in subpastas_da_lixeira_para_podar(&nomes) {
        let base = format!(".brisasync-lixeira/{sub}");
        let Some(poda) = podar_dias_vencidos(state, conta, Some(provedor), &base).await else {
            continue;
        };
        // `envios` e `entre-nuvens` não são pastas cadastradas, mas também não
        // devem sumir.
        let cadastrada =
            sub == "envios" || sub == super::provisorio::PASTA || cadastradas.contains(&sub);
        if lixeira_orfa_esvaziou(poda, cadastrada) {
            // `rmdirs` só tira diretórios vazios: nada com conteúdo se perde.
            // Pela mesma via da poda, para a pasta vazia não ir parar na
            // lixeira do provedor.
            // Sem permissão de apagar de vez (drive compartilhado), repete com
            // o `fs` comum, como na poda: a pasta vazia vai para a lixeira do
            // provedor em vez de ficar para sempre. Outro erro espera a
            // próxima poda.
            let de_vez = super::fs_para_apagar_de_vez(conta, provedor);
            let comum = super::fs_da_lixeira(conta, provedor);
            let rmdirs = |fs: String| {
                let base = base.clone();
                async move {
                    state
                        .rclone
                        .call(
                            "operations/rmdirs",
                            json!({ "fs": fs, "remote": base, "leaveRoot": false }),
                            Duration::from_secs(60),
                        )
                        .await
                }
            };
            if let Err(erro) = rmdirs(de_vez.clone()).await {
                eprintln!("lixeira da nuvem: não foi possível tirar {base} vazia em {conta} (de vez): {erro}");
                if de_vez != comum && super::erro_de_permissao(provedor, &erro.to_string()) {
                    if let Err(erro) = rmdirs(comum).await {
                        eprintln!(
                            "lixeira da nuvem: não foi possível tirar {base} vazia em {conta} (pela lixeira do provedor): {erro}"
                        );
                    }
                }
            }
        }
    }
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
        "maxDelete": crate::exclusoes::METADE,
        // Como o bisync guarda as duas versões de um arquivo que mudou dos dois
        // lados. O padrão do rclone (`--conflict-loser num`) gera
        // `nota.txt.conflict1` / `.conflict2`, que a aba Conflitos não reconhece;
        // com `pathname` + este sufixo saem `nota.txt..path1` (a da nuvem, que é
        // o path1) e `nota.txt..path2` (a deste computador) — os nomes que
        // `collect_conflict_files` procura e que `resolve_conflict` valida.
        "conflictResolve": conflict_resolve,
        "conflictLoser": "pathname",
        "conflictSuffix": ".path1,.path2",
        // Sem estes dois, quase toda falha ou interrupção (arquivo preso por
        // outro programa, rodada cortada por pausa, saída ou atualização) faz o
        // rclone exigir `--resync` — e o resync junta os dois lados, trazendo de
        // volta o que o usuário apagou. `resilient` deixa a próxima rodada
        // tentar de novo depois de erros leves; `recover` retoma uma rodada
        // interrompida a partir das listas de reserva do próprio bisync.
        "resilient": true,
        "recover": true,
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
    // Em tarefa própria: atrás de outra pasta, a rodada pode esperar muito, e a
    // tela não pode ficar presa até lá.
    let (app_da_tarefa, id_da_tarefa) = (app.clone(), id.clone());
    let mut tarefa = tauri::async_runtime::spawn(async move {
        let state = app_da_tarefa.state::<AppState>();
        iniciar_manual(
            &app_da_tarefa,
            &state,
            &id_da_tarefa,
            resync.unwrap_or(false),
            force.unwrap_or(false),
        )
        .await
    });
    loop {
        match tokio::time::timeout(PASSO_DA_FILA, &mut tarefa).await {
            Ok(Ok(resultado)) => return resultado,
            Ok(Err(erro)) => return Err(AppError::new(erro.to_string())),
            // Na fila: responde já (com a pasta em `queued_profiles`); a
            // tarefa segue e registra a falha, se houver.
            Err(_) if state.esperando_na_fila(&id) => {
                let snapshot = snapshot(&state).await;
                let _ = app.emit("sync://snapshot", snapshot.clone());
                return Ok(snapshot);
            }
            Err(_) => {}
        }
    }
}

/// O pedido manual de `start_sync`, do começo ao registro da falha.
async fn iniciar_manual(
    app: &AppHandle,
    state: &AppState,
    id: &str,
    resync: bool,
    force: bool,
) -> AppResult<Snapshot> {
    // Um pedido manual recomeça a contagem de novas tentativas.
    state.reset_attempts(id).await;
    let tentativa = if force {
        start_profile_confirmando_exclusoes(state, id).await
    } else {
        start_profile(state, id, resync).await
    };
    let result = match tentativa {
        Ok(result) => result,
        Err(erro) => {
            // A rodada nem começou (nuvem recusou o acesso, lado vazio…): além
            // do aviso na tela, o cartão da pasta precisa mostrar o erro, senão
            // continua "em dia". Pasta já sincronizando, pausa e afins não contam.
            if falha_manual_conta(&erro, state.paused.load(Ordering::SeqCst)) {
                registrar_falha_de_inicio(
                    state,
                    id,
                    "Falha ao sincronizar",
                    "Sync failed",
                    &erro,
                    &erro.message,
                )
                .await;
            }
            // Também no erro que não vai para o cartão: a tela pode estar
            // mostrando a pasta na fila.
            let _ = app.emit("sync://changed", ());
            return Err(erro);
        }
    };
    let _ = app.emit("sync://changed", ());
    Ok(result)
}

/// Falha de um pedido manual que vai para o cartão da pasta: as mesmas da
/// retomada, menos "a pasta já está sincronizando" e a confirmação que tem de
/// ser repetida (o cartão continua mostrando as exclusões barradas).
pub(crate) fn falha_manual_conta(erro: &AppError, pausado_agora: bool) -> bool {
    falha_de_retomada(erro, pausado_agora)
        && !matches!(
            erro.code.as_deref(),
            Some(PASTA_SINCRONIZANDO | CONFIRMAR_DEPOIS)
        )
}

/// A verificação da nuvem levou 401 numa conta. Confirma com o rclone, que
/// renova o token sozinho quando pode: se a listagem da raiz também for
/// recusada, a autorização acabou e as pastas da conta passam a mostrar
/// "Autorização expirada" na hora, sem esperar a próxima rodada. Devolve
/// `true` se alguma pasta mudou.
pub(crate) async fn confirmar_autorizacao_recusada(state: &AppState, conta: &str) -> bool {
    let erro = match state
        .rclone
        .call(
            "operations/list",
            json!({ "fs": format!("{conta}:"), "remote": "" }),
            Duration::from_secs(30),
        )
        .await
    {
        Ok(_) => return false,
        Err(erro) => erro,
    };
    if !crate::monitor::texto::falha_de_token(&erro.message) {
        return false;
    }
    marcar_autorizacao_recusada(state, conta, &erro.message).await
}

/// Marca as pastas ativas da `conta` com a falha de autorização (uma vez:
/// pasta já marcada fica como está) e registra na atividade.
pub(crate) async fn marcar_autorizacao_recusada(
    state: &AppState,
    conta: &str,
    bruto: &str,
) -> bool {
    let texto = crate::monitor::texto::friendly_error(bruto);
    let marcou = {
        let mut profiles = state.profiles.lock().await;
        let marcou = marcar_pastas_da_conta(&mut profiles, conta, &texto);
        if marcou {
            if let Err(erro) = state.save_profiles(&profiles) {
                eprintln!("não foi possível salvar as pastas: {erro}");
            }
        }
        marcou
    };
    if marcou {
        state
            .push_activity(
                "error",
                crate::idioma::texto(
                    "Autorização da conta recusada",
                    "Account authorization refused",
                ),
                &format!("{conta}: {texto}"),
                None,
            )
            .await;
    }
    marcou
}

fn marcar_pastas_da_conta(perfis: &mut [Profile], conta: &str, texto: &str) -> bool {
    let mut marcou = false;
    for perfil in perfis.iter_mut().filter(|perfil| {
        perfil.enabled
            && perfil.account == conta
            && perfil.last_error_code.as_deref() != Some("autorizacao")
    }) {
        perfil.last_error = Some(texto.to_string());
        perfil.last_error_code = Some("autorizacao".to_string());
        marcou = true;
    }
    marcou
}

#[tauri::command]
pub async fn set_paused(
    app: AppHandle,
    state: State<'_, AppState>,
    paused: bool,
    duration_min: Option<u64>,
    retomar_pastas: Option<bool>,
) -> AppResult<Snapshot> {
    // Sob a admissão: a checagem da manutenção e a gravação da pausa não podem
    // se intercalar com `parar_tudo_para_atualizar`, e uma rodada em admissão
    // termina de registrar a tarefa antes (para ser parada abaixo).
    let admissao = state.admissao.lock().await;
    pausa_pode_mudar(state.em_manutencao.load(Ordering::SeqCst))?;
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
    drop(admissao);

    if paused {
        let falhas = stop_running_jobs(&state).await;
        state
            .push_activity(
                "info",
                crate::idioma::texto("Sincronização pausada", "Sync paused"),
                if falhas == 0 {
                    crate::idioma::texto(
                        "Todas as tarefas foram paradas.",
                        "All jobs were stopped.",
                    )
                } else {
                    crate::idioma::texto(
                        "Nenhuma rodada nova vai começar, mas há tarefa que ainda não parou.",
                        "No new run will start, but a job has not stopped yet.",
                    )
                },
                None,
            )
            .await;
        avisar_parada_pendente(&state, falhas, None).await;
    } else {
        // A janela recebe o estado já sem pausa; as rodadas (com a conferência
        // de segurança de cada pasta) começam em segundo plano. `false`: a janela
        // vai pedir as pastas ela mesma ("Sincronizar agora" em pausa).
        if retomar_pastas.unwrap_or(true) {
            disparar_retomada(&app, &state);
        }
    }

    // Uma rodada que já tinha terminado foi aplicada ao ser parada.
    let _ = app.emit("sync://changed", ());
    let snapshot = snapshot(&state).await;
    let _ = app.emit("sync://snapshot", snapshot.clone());
    Ok(snapshot)
}

/// Durante a atualização a pausa é dela: retomar furaria a parada, e pausar
/// de novo trocaria o estado que a falha da atualização vai devolver. As duas
/// são recusadas sem mexer em nada.
fn pausa_pode_mudar(em_manutencao: bool) -> AppResult<()> {
    if em_manutencao {
        return Err(AppError::new(crate::idioma::texto(
            "o app está se atualizando; a pausa não pode ser mudada agora",
            "the app is updating; the pause can't be changed now",
        )));
    }
    Ok(())
}

/// Pastas que voltam a rodar quando a pausa acaba: as ativas que não estão
/// esperando o usuário confirmar exclusões barradas ou um resync.
pub(crate) fn perfis_para_retomar(perfis: &[Profile]) -> Vec<String> {
    perfis
        .iter()
        .filter(|perfil| {
            perfil.enabled && !perfil.deletes_blocked && !perfil.espera_ressincronizar()
        })
        .map(|perfil| perfil.id.clone())
        .collect()
}

/// Fim da pausa (pelo usuário ou pelo prazo): dispara, em segundo plano, uma
/// rodada automática para cada pasta de `perfis_para_retomar`. Cada pasta roda
/// em tarefa própria, como no agendador: uma conferência lenta não atrasa as
/// outras. Falha vira aviso na atividade.
pub(crate) fn disparar_retomada(app: &AppHandle, state: &AppState) {
    if state.paused.load(Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let ids = perfis_para_retomar(&state.profiles.lock().await);
        for id in ids {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>();
                retomar_perfil(&state, &id).await;
                let _ = app.emit("sync://changed", ());
            });
        }
    });
}

/// O erro de uma rodada da retomada vira "Falha ao retomar"? Não quando a
/// pausa voltou (agora ou durante a preparação: retomar, pausar e retomar de
/// novo) nem quando a pasta mudou ou sumiu no meio.
pub(crate) fn falha_de_retomada(error: &AppError, pausado_agora: bool) -> bool {
    !pausado_agora
        && !matches!(
            error.code.as_deref(),
            Some(
                PAUSADA
                    | PASTA_ALTERADA
                    | RESSINCRONIZAR_PENDENTE
                    | ESCOLHA_PENDENTE
                    | AUTOMATICO_DESLIGADO
                    | super::espera::EM_ESPERA
                    | FORA_DAS_CONDICOES
            )
        )
}

/// Grava `erro` como último erro da pasta `id`. `None` se ela não existe; senão,
/// se é novidade que valha contar: um backup não repete o mesmo aviso.
pub(crate) fn definir_ultimo_erro(
    perfis: &mut [Profile],
    id: &str,
    erro: &AppError,
) -> Option<bool> {
    let perfil = perfis.iter_mut().find(|item| item.id == id)?;
    let antes = perfil.last_error.replace(erro.message.clone());
    // Nos dois sentidos o texto já é o amigável, sem causa estável: a tela cai no
    // reconhecimento por ele (`src/lib/erros.ts`). Num backup o código vai junto.
    let e_backup = perfil.modo.e_backup();
    perfil.last_error_code = erro.code.clone().filter(|_| e_backup);
    Some(!e_backup || antes.as_ref() != Some(&erro.message))
}

/// Uma rodada que nem chegou a começar (retomada, retentativa, agendador) precisa
/// aparecer na pasta: sem `last_error` o cartão continua "em dia" enquanto a
/// atividade diz o contrário. Grava o erro na pasta e registra na atividade;
/// quem chama decide antes se o erro conta (pausa e pasta alterada não contam)
/// e emite `sync://changed` depois.
pub(crate) async fn registrar_falha_de_inicio(
    state: &AppState,
    profile_id: &str,
    titulo_pt: &'static str,
    titulo_en: &'static str,
    ultimo_erro: &AppError,
    detalhe: &str,
) {
    let novidade = {
        let mut profiles = state.profiles.lock().await;
        let novidade = definir_ultimo_erro(&mut profiles, profile_id, ultimo_erro);
        if novidade.is_some() {
            if let Err(erro) = state.save_profiles(&profiles) {
                eprintln!("não foi possível salvar as pastas: {erro}");
            }
        }
        novidade
    };
    if novidade == Some(false) {
        return;
    }
    state
        .push_activity(
            "error",
            crate::idioma::texto(titulo_pt, titulo_en),
            detalhe,
            Some(profile_id),
        )
        .await;
}

async fn retomar_perfil(state: &AppState, id: &str) {
    let Err(error) = start_profile_auto(state, id).await else {
        return;
    };
    if !falha_de_retomada(&error, state.paused.load(Ordering::SeqCst)) {
        return;
    }
    registrar_falha_de_inicio(
        state,
        id,
        "Falha ao retomar",
        "Could not resume",
        &error,
        &error.message,
    )
    .await;
}

#[tauri::command]
pub async fn stop_all(app: AppHandle, state: State<'_, AppState>) -> AppResult<Snapshot> {
    let falhas = stop_running_jobs(&state).await;
    avisar_parada_pendente(&state, falhas, None).await;
    // Uma rodada que já tinha terminado foi aplicada ao ser parada.
    let _ = app.emit("sync://changed", ());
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
    use super::{contar_itens_por_listagem, ItemRemoto};
    use crate::filtro::Filtro;
    use std::collections::HashMap;

    #[test]
    fn rodada_sem_resposta_e_reencontrada_pelo_grupo() {
        use serde_json::json;
        let grupo = super::grupo_da_rodada("p1", 42);
        let outro = super::grupo_da_rodada("p2", 42);
        assert_ne!(grupo, outro);
        let respostas = vec![
            (3, json!({ "group": "job/3", "finished": false })),
            (4, json!({ "group": outro, "finished": false })),
            (5, json!({ "group": grupo, "finished": false })),
        ];
        assert_eq!(super::id_do_grupo(&respostas, &grupo), Some(5));
        assert_eq!(super::id_do_grupo(&respostas[..2], &grupo), None);
        assert_eq!(super::id_do_grupo(&[], &grupo), None);
    }

    #[test]
    fn listagem_que_falha_adia_a_rodada_e_guarda_o_erro_bruto() {
        let bruto = crate::error::AppError::new("couldn't fetch token: invalid_grant");
        let erro = super::erro_listagem_adiada(Some(&bruto));
        // Token vencido: volta o erro bruto (pede reautorização, não resync),
        // ainda definitivo, e a rodada continua sem começar.
        assert_eq!(erro.code, None);
        assert_eq!(erro.message, bruto.message);
        assert!(!crate::retry::is_transient(&erro.message));
        let rede = super::erro_listagem_adiada(Some(&crate::error::AppError::new(
            "dial tcp: lookup graph.microsoft.com: no such host",
        )));
        assert_eq!(rede.code.as_deref(), Some(super::LISTAGEM_ADIADA));
        let prazo = super::erro_listagem_adiada(Some(&crate::error::AppError::new(
            "error sending request: operation timed out",
        )));
        assert!(crate::retry::is_transient(&prazo.message));
        assert_eq!(
            super::erro_listagem_adiada(None).code.as_deref(),
            Some(super::LISTAGEM_ADIADA)
        );
    }

    fn nuvem_falsa(
        arvore: &[(&str, &[(&str, bool)])],
    ) -> impl FnMut(String) -> std::future::Ready<Option<Vec<ItemRemoto>>> {
        let mapa: HashMap<String, Vec<ItemRemoto>> = arvore
            .iter()
            .map(|(pasta, itens)| {
                let itens = itens
                    .iter()
                    .map(|(nome, e_pasta)| ItemRemoto {
                        nome: nome.to_string(),
                        caminho: if pasta.is_empty() {
                            nome.to_string()
                        } else {
                            format!("{pasta}/{nome}")
                        },
                        pasta: *e_pasta,
                    })
                    .collect();
                (pasta.to_string(), itens)
            })
            .collect();
        move |caminho| std::future::ready(mapa.get(&caminho).cloned())
    }

    #[tokio::test]
    async fn pastas_vazias_e_cofre_da_nuvem_nao_contam_na_trava() {
        // O caso real de 02/12: na raiz do OneDrive, só `teste` tem arquivos;
        // o resto são pastas vazias (que o bisync não cria no computador) e o
        // Cofre Pessoal (que os filtros tiram da sincronização).
        let listar = nuvem_falsa(&[
            (
                "",
                &[
                    ("Anexos", true),
                    ("Arquivos de Microsoft Copilot Chat", true),
                    ("Cofre Pessoal", true),
                    ("Documentos", true),
                    ("keystores", true),
                    ("teste", true),
                ],
            ),
            ("Anexos", &[]),
            ("Arquivos de Microsoft Copilot Chat", &[]),
            ("Documentos", &[("Sub", true)]),
            ("Documentos/Sub", &[("desktop.ini", false)]),
            ("keystores", &[]),
            ("teste", &[("a.txt", false), ("b.txt", false)]),
        ]);
        let filtro = Filtro::novo(&["- /Cofre Pessoal/**".to_string()]);
        let remotos = contar_itens_por_listagem(usize::MAX, "", &filtro, listar).await;
        assert_eq!(remotos, Some(1));
        assert_eq!(super::risco_parcial_de_apagar(false, 1, 1), None);
    }

    #[tokio::test]
    async fn arquivo_fundo_conta_e_duvida_conta_como_cheia() {
        let listar = nuvem_falsa(&[
            (
                "",
                &[("Fundo", true), ("solto.txt", false), ("Quebrada", true)],
            ),
            ("Fundo", &[("a", true)]),
            ("Fundo/a", &[("b", true)]),
            ("Fundo/a/b", &[("x.pdf", false)]),
            // `Quebrada` não tem listagem: a consulta falhou.
        ]);
        assert_eq!(
            contar_itens_por_listagem(usize::MAX, "", &Filtro::default(), listar).await,
            Some(3)
        );

        // Topo que não deu para listar: a trava não opina.
        let listar = nuvem_falsa(&[]);
        assert_eq!(
            contar_itens_por_listagem(usize::MAX, "", &Filtro::default(), listar).await,
            None
        );
    }

    /// A reconferência na vez só quer saber se há algum item: arquivo do topo
    /// dispensa listar as pastas, e a primeira pasta com arquivo encerra.
    #[tokio::test]
    async fn contagem_com_limite_para_no_primeiro_item() {
        let contar = |arvore: &[(&str, &[(&str, bool)])]| {
            let listagens = std::cell::Cell::new(0);
            let mut falsa = nuvem_falsa(arvore);
            async move {
                let total = contar_itens_por_listagem(1, "", &Filtro::default(), |caminho| {
                    listagens.set(listagens.get() + 1);
                    falsa(caminho)
                })
                .await;
                (total, listagens.get())
            }
        };
        let cheia: &[(&str, bool)] = &[("x.txt", false)];
        let com_arquivo = [
            ("", &[("a", true), ("b", true), ("solto.txt", false)][..]),
            ("a", cheia),
            ("b", cheia),
        ];
        assert_eq!(contar(&com_arquivo).await, (Some(1), 1));
        let so_pastas = [
            ("", &[("vazia", true), ("a", true), ("b", true)][..]),
            ("vazia", &[][..]),
            ("a", cheia),
            ("b", cheia),
        ];
        assert_eq!(contar(&so_pastas).await, (Some(1), 3));
        assert_eq!(contar(&[("", &[][..])]).await, (Some(0), 1));
    }

    #[tokio::test]
    async fn orcamento_de_listagens_esgotado_conta_como_cheia() {
        let nomes: Vec<String> = (0..super::LISTAGENS_DA_TRAVA + 5)
            .map(|i| format!("p{i}"))
            .collect();
        let topo: Vec<(&str, bool)> = nomes.iter().map(|n| (n.as_str(), true)).collect();
        let mut arvore: Vec<(&str, &[(&str, bool)])> = vec![("", topo.as_slice())];
        for nome in &nomes {
            arvore.push((nome.as_str(), &[]));
        }
        let listar = nuvem_falsa(&arvore);
        // As primeiras 40 são vistas vazias; as 5 que passam do limite contam.
        assert_eq!(
            contar_itens_por_listagem(usize::MAX, "", &Filtro::default(), listar).await,
            Some(5)
        );
    }

    #[test]
    fn pasta_local_so_com_subpastas_vazias_nao_conta() {
        let raiz = std::env::temp_dir().join(format!("brisa-vazias-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(raiz.join("Anexos")).unwrap();
        std::fs::create_dir_all(raiz.join("Documentos/Sub")).unwrap();
        std::fs::write(raiz.join("Documentos/Sub/desktop.ini"), b"").unwrap();
        std::fs::create_dir_all(raiz.join("Cofre Pessoal")).unwrap();
        std::fs::write(raiz.join("Cofre Pessoal/x.txt"), b"x").unwrap();
        assert_eq!(
            super::contar_itens_locais(&raiz, &Filtro::novo(&["- /Cofre Pessoal/**".into()])),
            0
        );

        std::fs::create_dir_all(raiz.join("teste/a/b")).unwrap();
        std::fs::write(raiz.join("teste/a/b/c.txt"), b"x").unwrap();
        assert_eq!(
            super::contar_itens_locais(&raiz, &Filtro::novo(&["- /Cofre Pessoal/**".into()])),
            1
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    /// O caso do relatório: um lado só com arquivos que as regras descartam —
    /// por curinga ou por exclusão funda — conta como vazio, dos dois lados.
    #[tokio::test]
    async fn trava_desconta_curingas_e_exclusoes_fundas() {
        let regras: Vec<String> = [
            "- *.tmp",
            "- /Docs/Antigos/**",
            "- node_modules/",
            r"- /Fotos \[2020\]/**",
        ]
        .iter()
        .map(|r| r.to_string())
        .collect();
        let filtro = Filtro::novo(&regras);

        let raiz = std::env::temp_dir().join(format!("brisa-curingas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(raiz.join("Docs/Antigos/2019")).unwrap();
        std::fs::write(raiz.join("Docs/Antigos/2019/a.pdf"), b"x").unwrap();
        std::fs::write(raiz.join("rascunho.tmp"), b"x").unwrap();
        std::fs::create_dir_all(raiz.join("proj/node_modules/x")).unwrap();
        std::fs::write(raiz.join("proj/node_modules/x/i.js"), b"x").unwrap();
        std::fs::create_dir_all(raiz.join("Fotos [2020]")).unwrap();
        std::fs::write(raiz.join("Fotos [2020]/f.jpg"), b"x").unwrap();
        std::fs::write(raiz.join("Docs/b.tmp"), b"x").unwrap();
        assert_eq!(super::contar_itens_locais(&raiz, &filtro), 0);
        std::fs::write(raiz.join("Docs/nota.txt"), b"x").unwrap();
        assert_eq!(super::contar_itens_locais(&raiz, &filtro), 1);
        let _ = std::fs::remove_dir_all(&raiz);

        // Nuvem com a pasta sincronizada em "Pasta" (caminhos a partir da conta).
        let listar = nuvem_falsa(&[
            ("Pasta", &[("Docs", true), ("x.tmp", false), ("proj", true)]),
            ("Pasta/Docs", &[("Antigos", true), ("b.tmp", false)]),
            ("Pasta/proj", &[("node_modules", true)]),
        ]);
        assert_eq!(
            contar_itens_por_listagem(usize::MAX, "Pasta", &filtro, listar).await,
            Some(0)
        );
        let listar = nuvem_falsa(&[
            ("Pasta", &[("Docs", true)]),
            ("Pasta/Docs", &[("Antigos", true), ("nota.txt", false)]),
        ]);
        assert_eq!(
            contar_itens_por_listagem(usize::MAX, "Pasta", &filtro, listar).await,
            Some(1)
        );
    }

    #[test]
    fn relativo_a_raiz_da_sincronizacao() {
        assert_eq!(super::relativo_a("", "Docs/a.txt"), "Docs/a.txt");
        assert_eq!(super::relativo_a("Pasta", "Pasta/Docs/a.txt"), "Docs/a.txt");
        assert_eq!(super::relativo_a("/Pasta/", "Pasta/a"), "a");
    }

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
        assert_eq!(super::contar_itens_locais(&pasta, &Filtro::default()), 0);
        std::fs::write(pasta.join("a.txt"), b"x").unwrap();
        assert_eq!(super::contar_itens_locais(&pasta, &Filtro::default()), 1);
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

    #[test]
    fn poda_de_envios_vai_pela_pasta_do_dia() {
        use super::{dia_da_lixeira, pastas_vencidas_da_lixeira};
        assert_eq!(
            super::parametros_da_poda_de_dia("conta:", ".brisasync-lixeira/envios", "2026-10-01"),
            serde_json::json!({
                "fs": "conta:",
                "remote": ".brisasync-lixeira/envios/2026-10-01"
            })
        );
        // Independe da data de modificação do arquivo: só vale o dia do backup.
        let agora = 1_796_000_000_000u64;
        let antigo = dia_da_lixeira(agora - 31 * 86_400_000);
        let hoje = dia_da_lixeira(agora);
        let nomes = vec![antigo.clone(), hoje];
        assert_eq!(pastas_vencidas_da_lixeira(&nomes, agora), vec![antigo]);
    }

    #[test]
    fn pedido_manual_em_pasta_ocupada_vira_erro_e_o_automatico_segue_em_silencio() {
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let erro = super::resposta_de_pasta_ocupada(true).unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(super::PASTA_SINCRONIZANDO));
        assert!(super::resposta_de_pasta_ocupada(false).is_ok());
    }

    #[test]
    fn ultimo_erro_so_vai_para_a_pasta_certa() {
        let perfil = |id: &str| crate::models::Profile {
            id: id.to_string(),
            account: String::new(),
            remote_path: String::new(),
            local_path: String::new(),
            enabled: true,
            resync_needed: false,
            last_sync: None,
            last_error: None,
            last_error_code: None,
            last_bytes: 0,
            excluded_folders: Vec::new(),
            sync_interval_min: None,
            filters_applied: None,
            deletes_blocked: false,
            itens_na_ultima_rodada: None,
            modo: Default::default(),
            vazio_aceito: false,
        };
        let mut perfis = vec![perfil("a"), perfil("b")];
        let falhou = crate::error::AppError::com_codigo("x", "falhou");
        assert_eq!(
            super::definir_ultimo_erro(&mut perfis, "b", &falhou),
            Some(true)
        );
        // Nos dois sentidos, sem código e contando sempre.
        assert_eq!(perfis[1].last_error_code, None);
        assert_eq!(
            super::definir_ultimo_erro(&mut perfis, "b", &falhou),
            Some(true)
        );
        assert_eq!(perfis[0].last_error, None);
        assert_eq!(perfis[1].last_error.as_deref(), Some("falhou"));
        assert_eq!(super::definir_ultimo_erro(&mut perfis, "x", &falhou), None);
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
            parada_pedida: false,
            geracao: 0,
            alvo: ("c:".to_string(), "/x".to_string()),
            modo: Default::default(),
            lixeira: None,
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
        bloqueio_por_lado_vazio, canonico_com_ancestral, deve_conferir_lados,
        deve_podar_lixeira_da_nuvem, dia_da_lixeira, filtro_da_lixeira_da_nuvem, lixeira_da_nuvem,
        lixeira_da_nuvem_do_dia, parametros_da_poda_de_dia, parametros_do_bisync,
        pasta_local_disponivel, pasta_local_proibida, pastas_vencidas_da_lixeira,
    };
    use std::path::{Path, PathBuf};

    #[test]
    fn resync_com_nuvem_vazia_nao_bloqueia() {
        assert_eq!(bloqueio_por_lado_vazio(true, true, false), None);
    }

    #[test]
    fn resync_com_local_vazio_continua_bloqueado() {
        assert_eq!(
            bloqueio_por_lado_vazio(true, false, true),
            Some(super::LadoVazio::Local)
        );
    }

    #[test]
    fn sem_resync_nuvem_vazia_continua_bloqueada() {
        assert_eq!(
            bloqueio_por_lado_vazio(false, true, false),
            Some(super::LadoVazio::Nuvem)
        );
    }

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
    fn lugar_da_pasta_ocupado_ou_fechado_tem_texto_proprio() {
        use std::io::ErrorKind::*;
        let erro = |motivo| super::erro_do_lugar_da_pasta(std::path::Path::new("/x/a"), motivo);
        for motivo in [AlreadyExists, NotADirectory] {
            assert!(erro(motivo).unwrap().message.contains("há um arquivo"));
        }
        let fechado = erro(PermissionDenied).unwrap();
        assert!(fechado.message.contains("sem permissão"), "{fechado}");
        assert_eq!(fechado.code.as_deref(), Some("permissao"));
        assert!(erro(StorageFull).is_none());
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
    fn falha_manual_vai_para_o_cartao_menos_pasta_ocupada() {
        use super::{falha_manual_conta, PASTA_SINCRONIZANDO, RESSINCRONIZAR_PENDENTE};
        use crate::error::AppError;
        assert!(falha_manual_conta(
            &AppError::new("googleapi: Error 401"),
            false
        ));
        assert!(!falha_manual_conta(
            &AppError::com_codigo(PASTA_SINCRONIZANDO, "x"),
            false
        ));
        assert!(!falha_manual_conta(
            &AppError::com_codigo(RESSINCRONIZAR_PENDENTE, "x"),
            false
        ));
        for codigo in [super::CONFIRMAR_DEPOIS, super::AUTOMATICO_DESLIGADO] {
            assert!(!falha_manual_conta(
                &AppError::com_codigo(codigo, "x"),
                false
            ));
        }
    }

    #[test]
    fn autorizacao_recusada_marca_so_as_pastas_ativas_da_conta_uma_vez() {
        use super::marcar_pastas_da_conta;
        let mut base = perfil_de_teste("p1");
        base.account = "agnete".into();
        let mut outra = perfil_de_teste("outra");
        outra.account = "trabalho".into();
        let mut desligada = perfil_de_teste("desligada");
        desligada.account = "agnete".into();
        desligada.enabled = false;
        let mut perfis = vec![base, outra, desligada];
        assert!(marcar_pastas_da_conta(
            &mut perfis,
            "agnete",
            "autorização recusada"
        ));
        assert_eq!(perfis[0].last_error_code.as_deref(), Some("autorizacao"));
        assert_eq!(
            perfis[0].last_error.as_deref(),
            Some("autorização recusada")
        );
        assert_eq!(perfis[1].last_error_code, None);
        assert_eq!(perfis[2].last_error_code, None);
        // Já marcada: nada muda (sem atividade repetida).
        assert!(!marcar_pastas_da_conta(
            &mut perfis,
            "agnete",
            "autorização recusada"
        ));
    }

    #[test]
    fn rodada_interrompida_nao_exige_resync() {
        for resync in [false, true] {
            assert_eq!(params(resync, false)["resilient"], true);
            assert_eq!(params(resync, false)["recover"], true);
        }
    }

    #[test]
    fn pasta_esperando_resync_nao_roda_sozinha() {
        use super::{falha_de_retomada, RESSINCRONIZAR_PENDENTE};
        use crate::error::AppError;
        assert!(!falha_de_retomada(
            &AppError::com_codigo(RESSINCRONIZAR_PENDENTE, "x"),
            false
        ));
    }

    #[test]
    fn force_so_quando_o_usuario_confirma() {
        assert!(params(false, false).get("force").is_none());
        assert_eq!(params(false, true)["force"], true);
        assert_eq!(params(false, false)["maxDelete"], crate::exclusoes::METADE);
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

    /// 2026-11-30 00:00 UTC em milissegundos.
    const DIA_30_NOV: u64 = 20_787 * 86_400_000;

    #[test]
    fn lixeira_da_nuvem_separa_por_dia_de_exclusao() {
        assert_eq!(dia_da_lixeira(DIA_30_NOV + 3_600_000), "2026-11-30");
        assert_eq!(
            lixeira_da_nuvem_do_dia("conta", "p1", DIA_30_NOV),
            "conta:.brisasync-lixeira/p1/2026-11-30"
        );
    }

    #[test]
    fn poda_so_leva_pastas_de_dia_com_mais_de_30_dias() {
        let nomes = [
            "2026-10-30", // 31 dias: vai
            "2026-10-31", // 30 dias: fica
            "2026-11-29",
            "2025-01-01",
            "fotos", // nada que o app não criou
            "2026-1-01",
        ]
        .map(String::from);
        assert_eq!(
            pastas_vencidas_da_lixeira(&nomes, DIA_30_NOV),
            vec!["2026-10-30".to_string(), "2025-01-01".to_string()]
        );
    }

    #[test]
    fn poda_da_lixeira_da_nuvem_no_maximo_uma_vez_por_dia() {
        let agora = DIA_30_NOV;
        assert!(deve_podar_lixeira_da_nuvem(None, agora));
        assert!(!deve_podar_lixeira_da_nuvem(Some(agora - 3_600_000), agora));
        assert!(deve_podar_lixeira_da_nuvem(Some(agora - 86_400_000), agora));
    }

    #[test]
    fn parametros_da_poda_apagam_so_a_pasta_do_dia() {
        assert_eq!(
            parametros_da_poda_de_dia(
                &super::super::fs_para_apagar_de_vez("conta", "drive"),
                ".brisasync-lixeira/p1",
                "2026-10-01"
            ),
            serde_json::json!({
                "fs": "conta,use_trash=false,skip_shortcuts=true:",
                "remote": ".brisasync-lixeira/p1/2026-10-01"
            })
        );
    }

    #[test]
    fn mudar_conta_caminho_excluidas_ou_desativar_invalida_a_preparacao() {
        use super::mesma_configuracao;
        let base = crate::models::Profile {
            id: "p".into(),
            account: "A".into(),
            remote_path: "Docs".into(),
            local_path: "/home/a".into(),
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
        };
        let mut so_intervalo = base.clone();
        so_intervalo.sync_interval_min = Some(5);
        assert!(mesma_configuracao(&base, &so_intervalo));

        let mut desativada = base.clone();
        desativada.enabled = false;
        assert!(!mesma_configuracao(&base, &desativada));
        let mut outra_conta = base.clone();
        outra_conta.account = "B".into();
        assert!(!mesma_configuracao(&base, &outra_conta));
        let mut outro_destino = base.clone();
        outro_destino.remote_path = "Fotos".into();
        assert!(!mesma_configuracao(&base, &outro_destino));
        let mut outra_local = base.clone();
        outra_local.local_path = "/home/b".into();
        assert!(!mesma_configuracao(&base, &outra_local));
        let mut excluidas = base.clone();
        excluidas.excluded_folders = vec!["X".into()];
        assert!(!mesma_configuracao(&base, &excluidas));
    }

    #[tokio::test]
    async fn parada_sem_confirmacao_mantem_a_tarefa_e_descarta_o_resultado() {
        use crate::state::{AppState, JobRecord};
        let dir =
            std::env::temp_dir().join(format!("brisasync-teste-parada-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::load(dir.clone());
        state.jobs.lock().await.insert(
            3,
            JobRecord {
                profile_id: "p".to_string(),
                profile_name: "p".to_string(),
                started_at: 0,
                resync: false,
                done: false,
                misses: 0,
                manual: false,
                filtros: String::new(),
                escritas_locais: None,
                parada_pedida: false,
                geracao: 0,
                alvo: ("c:".to_string(), "/x".to_string()),
                modo: Default::default(),
                lixeira: None,
            },
        );
        // O app pediu a parada, mas o daemon não confirmou: segue ativa.
        state.pedir_parada(3, 0).await;
        assert_eq!(state.running_job_ids().await, vec![3]);
        assert_eq!(state.paradas_pendentes().await, vec![(3, 0)]);
        // Quando o monitor vê o fim, o resultado não vale para a pasta.
        assert_ne!(
            state.concluir_job_detalhado(3, 0, None).await,
            crate::state::Conclusao::Aplicar
        );
        assert!(state.running_job_ids().await.is_empty());
        assert!(state.paradas_pendentes().await.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn prazo_esgotado_conta_a_subpasta_como_cheia() {
        let arvore: Vec<(&str, &[(&str, bool)])> = vec![("Vazia", &[])];
        let mut listar = nuvem_falsa(&arvore);
        let mut vencido = super::Orcamento {
            listagens: 40,
            prazo: std::time::Instant::now(),
        };
        assert!(
            super::pasta_remota_tem_arquivo(
                "Vazia".into(),
                "",
                &Filtro::default(),
                &mut listar,
                &mut vencido
            )
            .await
        );
        let mut folgado = super::Orcamento {
            listagens: 40,
            prazo: std::time::Instant::now() + std::time::Duration::from_secs(60),
        };
        assert!(
            !super::pasta_remota_tem_arquivo(
                "Vazia".into(),
                "",
                &Filtro::default(),
                &mut listar,
                &mut folgado
            )
            .await
        );
    }

    #[test]
    fn falha_ao_ler_as_contas_nao_muda_as_regras_do_cofre() {
        use super::provedor_para_as_regras;
        let falha = || Err(crate::error::AppError::new("config dump falhou"));
        let onedrive = Some("onedrive".to_string());
        // Leitura boa manda.
        assert_eq!(
            provedor_para_as_regras(Ok(onedrive.clone()), None, None).unwrap(),
            onedrive
        );
        // Falha: vale a última leitura boa…
        assert_eq!(
            provedor_para_as_regras(falha(), onedrive.clone(), None).unwrap(),
            onedrive
        );
        // …ou o que a última rodada boa aplicou.
        let com_cofre = "- /.brisasync-lixeira/**\n- /Cofre Pessoal/**\n- /Cofre Pessoal\n- /Personal Vault/**\n- /Personal Vault";
        assert_eq!(
            provedor_para_as_regras(falha(), None, Some(com_cofre)).unwrap(),
            onedrive
        );
        assert_eq!(
            provedor_para_as_regras(falha(), None, Some("- /.brisasync-lixeira/**")).unwrap(),
            None
        );
        // Sem nenhuma referência, a rodada não começa com regras inventadas.
        assert!(provedor_para_as_regras(falha(), None, None).is_err());
    }

    #[test]
    fn nome_da_sessao_segue_o_do_rclone() {
        use super::nome_da_sessao_do_bisync;
        // Nomes conferidos nos arquivos que o rclone 1.75 cria no workdir.
        assert_eq!(
            nome_da_sessao_do_bisync("/tmp/r1", "/tmp/Ação x[1]:é?*/l"),
            "tmp_r1..tmp_Ação_x[1]_é___l"
        );
        assert_eq!(
            nome_da_sessao_do_bisync("gd:Docs/Sub", "/home/ana/Docs"),
            "gd_Docs_Sub..home_ana_Docs"
        );
        assert_eq!(nome_da_sessao_do_bisync("gd:", "/home/a"), "gd_..home_a");
        // Conferidos no rclone 1.76.1: o primeiro trecho `{…}` de cada lado
        // some, e o caminho local é limpo de `..` e barras sobrando.
        assert_eq!(
            nome_da_sessao_do_bisync("/tmp/nu {2020} vem", "/tmp/l {a}b{c} ç é"),
            "tmp_nu__vem..tmp_l_b{c}_ç_é"
        );
        assert_eq!(
            nome_da_sessao_do_bisync("/tmp/x}y{z}", "/tmp//sp  dois/../sp  dois/"),
            "tmp_x}y{z}..tmp_sp__dois"
        );
        assert_eq!(
            nome_da_sessao_do_bisync("gd:Fotos {2020}", "/home/a"),
            "gd_Fotos_..home_a"
        );
        // Remote com sufixo de opção sobrescrita (`nu{AW2gU}:Fotos {2020}`):
        // conferido no rclone 1.76.1, o `{2020}` fica no nome.
        assert_eq!(
            super::nomes_possiveis_da_sessao("gd:Fotos {2020}", "/home/a {b}"),
            ["gd_Fotos_..home_a_", "gd_Fotos_{2020}..home_a_"]
        );
    }

    #[test]
    fn caminho_local_segue_o_fspath_do_rclone() {
        use super::caminho_local_como_o_rclone as como;
        assert_eq!(como("/a/./b//c/../d/", false), "/a/b/d");
        assert_eq!(como("/../a", false), "/a");
        assert_eq!(como("/", false), "/");
        // Windows: `\\?\` sai, caminho de rede vira `UNC\…` (o rclone o
        // converte em `\\?\UNC\…` e tira só o `\\?\`).
        assert_eq!(como(r"C:\Users\a\..\b\", true), r"C:\Users\b");
        assert_eq!(como("C:/Users/a", true), r"C:\Users\a");
        assert_eq!(como(r"\\?\C:\x", true), r"C:\x");
        assert_eq!(como(r"\\srv\share\p\.\q", true), r"UNC\srv\share\p\q");
        assert_eq!(como(r"\\?\UNC\srv\share\p", true), r"UNC\srv\share\p");
        assert_eq!(
            super::canonico_do_bisync(&como(r"\\srv\share\p", true)),
            "UNC_srv_share_p"
        );
    }

    #[test]
    fn caminhos_longos_demais_sao_recusados_com_mensagem_clara() {
        use super::{nome_da_sessao_do_bisync, validar_tamanho_da_sessao, MAIOR_SESSAO_DO_BISYNC};
        let curto = format!("/home/{}", "a".repeat(10));
        assert!(validar_tamanho_da_sessao("gd:Docs", &curto).is_ok());
        // Exatamente no limite passa; um byte a mais não.
        let base = nome_da_sessao_do_bisync("gd:Docs", "/x").len();
        let no_limite = format!("/x{}", "b".repeat(MAIOR_SESSAO_DO_BISYNC - base));
        assert_eq!(
            nome_da_sessao_do_bisync("gd:Docs", &no_limite).len(),
            MAIOR_SESSAO_DO_BISYNC
        );
        assert!(validar_tamanho_da_sessao("gd:Docs", &no_limite).is_ok());
        let erro = validar_tamanho_da_sessao("gd:Docs", &format!("{no_limite}b")).unwrap_err();
        assert_eq!(erro.code.as_deref(), Some("caminhos_longos"));
        assert!(!erro.message.contains("lock"));
    }

    #[test]
    fn trava_do_daemon_com_job_vivo_fica() {
        use super::{pid_do_daemon_ocioso, trava_pode_sair};
        use std::collections::HashSet;
        let nossas: HashSet<String> = ["gd_Docs..home_a".to_string()].into();
        let trava = r#"{"Session":"gd_Docs..home_a","PID":"4242"}"#;
        let vivo = |pid: u32| pid == 4242;
        // O daemon roda um job que o app não conhece: a trava é dele e fica.
        assert!(!trava_pode_sair(
            "gd_Docs..home_a",
            trava,
            &nossas,
            pid_do_daemon_ocioso(Some(4242), true),
            vivo
        ));
        // Daemon sem job: a trava sobrou de uma rodada interrompida e sai.
        assert!(trava_pode_sair(
            "gd_Docs..home_a",
            trava,
            &nossas,
            pid_do_daemon_ocioso(Some(4242), false),
            vivo
        ));
    }

    #[test]
    fn job_list_desconta_a_propria_chamada() {
        use super::ha_job_rodando;
        use serde_json::json;
        // Saídas reais do rclone 1.75: cada `job/list` aparece rodando nela mesma.
        let so_a_lista_1 = json!({"jobids": [1], "runningIds": [1], "finishedIds": []});
        let so_a_lista_2 = json!({"jobids": [1, 2], "runningIds": [2], "finishedIds": [1]});
        assert_eq!(ha_job_rodando(&so_a_lista_1, &so_a_lista_2), Some(false));
        let com_job_1 = json!({"jobids": [4, 5], "runningIds": [4, 5], "finishedIds": []});
        let com_job_2 = json!({"jobids": [4, 5, 6], "runningIds": [4, 6], "finishedIds": [5]});
        assert_eq!(ha_job_rodando(&com_job_1, &com_job_2), Some(true));
        // rclone antigo, sem `runningIds`: quem chama confere `job/status`.
        assert_eq!(
            ha_job_rodando(&json!({"jobids": [1]}), &json!({"jobids": [1, 2]})),
            None
        );
    }

    #[test]
    fn conf_padrao_do_rclone_segue_o_sistema() {
        use super::{cache_padrao_de, conf_padrao_de};
        use std::ffi::OsString;
        let vars = |lista: &'static [(&'static str, &'static str)]| {
            move |chave: &str| {
                lista
                    .iter()
                    .find(|(k, _)| *k == chave)
                    .map(|(_, v)| OsString::from(v))
            }
        };
        assert_eq!(
            conf_padrao_de(vars(&[
                ("RCLONE_CONFIG", "/etc/x/rclone.conf"),
                ("HOME", "/h")
            ])),
            Some(PathBuf::from("/etc/x"))
        );
        if cfg!(windows) {
            assert_eq!(
                conf_padrao_de(vars(&[("APPDATA", r"C:\U\a\AppData\Roaming")])),
                Some(PathBuf::from(r"C:\U\a\AppData\Roaming").join("rclone"))
            );
            assert_eq!(
                cache_padrao_de(vars(&[("LOCALAPPDATA", r"C:\U\a\AppData\Local")])),
                Some(PathBuf::from(r"C:\U\a\AppData\Local").join("rclone"))
            );
        } else {
            assert_eq!(
                conf_padrao_de(vars(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")])),
                Some(PathBuf::from("/x/rclone"))
            );
            assert_eq!(
                conf_padrao_de(vars(&[("XDG_CONFIG_HOME", ""), ("HOME", "/h")])),
                Some(PathBuf::from("/h/.config/rclone"))
            );
        }
        if cfg!(target_os = "macos") {
            assert_eq!(
                cache_padrao_de(vars(&[("HOME", "/h")])),
                Some(PathBuf::from("/h/Library/Caches/rclone"))
            );
        } else if !cfg!(windows) {
            assert_eq!(
                cache_padrao_de(vars(&[("HOME", "/h")])),
                Some(PathBuf::from("/h/.cache/rclone"))
            );
            assert_eq!(
                cache_padrao_de(vars(&[("XDG_CACHE_HOME", "/c"), ("HOME", "/h")])),
                Some(PathBuf::from("/c/rclone"))
            );
        }
        assert_eq!(conf_padrao_de(vars(&[])), None);
    }

    #[test]
    fn protegidas_sem_daemon_incluem_conf_padrao() {
        use super::{cache_padrao, pastas_protegidas_de, rclone_conf_padrao};
        let dir = std::env::temp_dir().join("brisasync-teste-protegidas");
        let lista = pastas_protegidas_de(None, &dir);
        assert!(lista.contains(&canonico_com_ancestral(&dir)));
        let conf = rclone_conf_padrao().expect("HOME/APPDATA existe nos testes");
        assert!(lista.contains(&canonico_com_ancestral(&conf)), "{lista:?}");
        let cache = cache_padrao().expect("HOME/LOCALAPPDATA existe nos testes");
        assert!(lista.contains(&canonico_com_ancestral(&cache)), "{lista:?}");

        // Com o daemon, valem os caminhos que ele informa.
        let paths = serde_json::json!({
            "config": "/opt/conf/rclone.conf",
            "cache": "/opt/cache/rclone"
        });
        let lista = pastas_protegidas_de(Some(&paths), &dir);
        assert!(lista.contains(&canonico_com_ancestral(Path::new("/opt/conf"))));
        assert!(lista.contains(&canonico_com_ancestral(Path::new("/opt/cache/rclone"))));
    }

    #[test]
    fn retomada_pula_pastas_desativadas_e_barradas() {
        use super::perfis_para_retomar;
        let base = crate::models::Profile {
            id: "ok".into(),
            account: "A".into(),
            remote_path: "Docs".into(),
            local_path: "/home/a".into(),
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
        };
        let mut desativada = base.clone();
        desativada.id = "off".into();
        desativada.enabled = false;
        let mut barrada = base.clone();
        barrada.id = "barrada".into();
        barrada.deletes_blocked = true;
        let mut espera_resync = base.clone();
        espera_resync.id = "resync".into();
        espera_resync.resync_needed = true;
        espera_resync.last_error_code = Some("ressincronizar".into());
        // Resync por edição da pasta (sem o código) segue sozinho.
        let mut editada = base.clone();
        editada.id = "editada".into();
        editada.resync_needed = true;
        assert_eq!(
            perfis_para_retomar(&[base, desativada, barrada, espera_resync, editada]),
            vec!["ok".to_string(), "editada".to_string()]
        );
    }

    #[test]
    fn lixeira_de_pasta_removida_expira_sozinha() {
        use super::{lixeira_orfa_esvaziou, subpastas_da_lixeira_para_podar, PodaDeDias};
        // Toda subpasta válida entra na faxina: pastas ativas, removidas e
        // os backups de envio. Nome vazio ou com caminho fica de fora.
        let nomes: Vec<String> = ["p1", "removida", "envios", "", ".", "..", "a\\b"]
            .iter()
            .map(|nome| nome.to_string())
            .collect();
        assert_eq!(
            subpastas_da_lixeira_para_podar(&nomes),
            vec!["p1".to_string(), "removida".into(), "envios".into()]
        );
        // Pasta removida: o diretório só sai quando todos os dias venceram.
        let tudo = PodaDeDias {
            pastas: 2,
            apagadas: 2,
        };
        let parte = PodaDeDias {
            pastas: 2,
            apagadas: 1,
        };
        assert!(lixeira_orfa_esvaziou(tudo, false));
        assert!(!lixeira_orfa_esvaziou(parte, false));
        // Pasta cadastrada (ou `envios`) nunca perde o diretório.
        assert!(!lixeira_orfa_esvaziou(tudo, true));
    }

    #[tokio::test]
    async fn daemon_ocioso_nao_conta_a_propria_listagem_como_job() {
        if std::env::var_os("BRISASYNC_RCLONE").is_none() {
            let embutido = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("resources")
                .join(if cfg!(windows) {
                    "rclone.exe"
                } else {
                    "rclone"
                });
            if embutido.is_file() {
                std::env::set_var("BRISASYNC_RCLONE", embutido);
            }
        }
        if crate::rclone::Rclone::find_binary().is_none() {
            assert!(
                std::env::var_os("CI").is_none(),
                "rclone não encontrado no CI"
            );
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "brisasync-teste-joblist-{}-{}",
            std::process::id(),
            super::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let state = crate::state::AppState::load(dir.clone());
        state.rclone.ensure().await.expect("daemon do rclone");
        assert!(!super::daemon_tem_job(&state).await);
        state.rclone.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn retomada_so_avisa_falha_de_verdade() {
        use super::{erro_pausada, falha_de_retomada, PASTA_ALTERADA};
        use crate::error::AppError;
        // Pausado de novo durante a retomada: não é falha da pasta.
        assert!(!falha_de_retomada(&erro_pausada(), false));
        assert_eq!(erro_pausada().code.as_deref(), Some(super::PAUSADA));
        assert!(!falha_de_retomada(
            &AppError::com_codigo(PASTA_ALTERADA, "x"),
            false
        ));
        assert!(!falha_de_retomada(&AppError::new("qualquer"), true));
        assert!(falha_de_retomada(&AppError::new("sem rede"), false));
    }

    fn estado_de_teste(nome: &str) -> (crate::state::AppState, std::path::PathBuf) {
        let carimbo = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|tempo| tempo.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "brisasync-teste-{nome}-{}-{carimbo}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        (crate::state::AppState::load(dir.clone()), dir)
    }

    fn registro_de_teste(perfil: &str) -> crate::state::JobRecord {
        crate::state::JobRecord {
            profile_id: perfil.to_string(),
            profile_name: perfil.to_string(),
            started_at: 0,
            resync: false,
            done: false,
            misses: 0,
            manual: false,
            filtros: String::new(),
            escritas_locais: None,
            parada_pedida: false,
            geracao: 0,
            alvo: ("c:".to_string(), "/x".to_string()),
            modo: Default::default(),
            lixeira: None,
        }
    }

    fn perfil_de_teste(id: &str) -> crate::models::Profile {
        crate::models::Profile {
            id: id.into(),
            account: "A".into(),
            remote_path: "Docs".into(),
            local_path: "/home/a".into(),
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

    #[tokio::test]
    async fn aguardar_fim_devolve_true_assim_que_a_consulta_confirma() {
        let chamadas = std::cell::Cell::new(0);
        let terminou = super::aguardar_fim(
            || {
                chamadas.set(chamadas.get() + 1);
                std::future::ready(chamadas.get() >= 3)
            },
            std::time::Duration::from_secs(5),
            std::time::Duration::from_millis(1),
        )
        .await;
        assert!(terminou);
        assert_eq!(chamadas.get(), 3);
    }

    #[tokio::test]
    async fn aguardar_fim_com_prazo_zero_consulta_uma_vez_sem_dormir() {
        // Usado pelo monitor: insiste sem prender o tique.
        let chamadas = std::cell::Cell::new(0);
        let inicio = std::time::Instant::now();
        let terminou = super::aguardar_fim(
            || {
                chamadas.set(chamadas.get() + 1);
                std::future::ready(false)
            },
            std::time::Duration::ZERO,
            std::time::Duration::from_secs(5),
        )
        .await;
        assert!(!terminou);
        assert_eq!(chamadas.get(), 1);
        assert!(inicio.elapsed() < std::time::Duration::from_secs(1));
    }

    #[tokio::test]
    async fn aguardar_fim_nao_espera_se_ja_terminou() {
        let chamadas = std::cell::Cell::new(0);
        let inicio = std::time::Instant::now();
        let terminou = super::aguardar_fim(
            || {
                chamadas.set(chamadas.get() + 1);
                std::future::ready(true)
            },
            std::time::Duration::from_secs(5),
            std::time::Duration::from_secs(5),
        )
        .await;
        assert!(terminou);
        assert_eq!(chamadas.get(), 1);
        assert!(inicio.elapsed() < std::time::Duration::from_secs(1));
    }

    #[tokio::test]
    async fn aguardar_fim_desiste_no_prazo() {
        let chamadas = std::cell::Cell::new(0);
        let inicio = std::time::Instant::now();
        let terminou = super::aguardar_fim(
            || {
                chamadas.set(chamadas.get() + 1);
                std::future::ready(false)
            },
            std::time::Duration::from_millis(60),
            std::time::Duration::from_millis(10),
        )
        .await;
        assert!(!terminou);
        assert!(chamadas.get() >= 2);
        assert!(inicio.elapsed() < std::time::Duration::from_millis(500));
    }

    #[test]
    fn so_finished_ou_job_not_found_confirmam_o_fim() {
        use super::fim_pelo_status;
        use crate::error::AppError;
        assert!(fim_pelo_status(&Ok(
            serde_json::json!({ "finished": true })
        )));
        assert!(!fim_pelo_status(&Ok(
            serde_json::json!({ "finished": false })
        )));
        assert!(!fim_pelo_status(&Ok(serde_json::json!({}))));
        assert!(fim_pelo_status(&Err(AppError::new(
            "rclone job/status: job not found"
        ))));
        // Falha de comunicação não prova nada.
        assert!(!fim_pelo_status(&Err(AppError::new(
            "error sending request for url (http://127.0.0.1:1/job/status): timed out"
        ))));
        assert!(!fim_pelo_status(&Err(AppError::new(
            "rclone job/status: couldn't find method \"job/status\""
        ))));
    }

    #[tokio::test]
    async fn parada_nao_confirmada_continua_em_running_job_ids() {
        let (state, dir) = estado_de_teste("parada-nao-confirmada");
        state.registrar_job(5, registro_de_teste("p")).await;
        state.pedir_parada(5, 0).await;
        // Sem `mark_job_done`: o daemon não confirmou o fim.
        assert_eq!(state.running_job_ids().await, vec![5]);
        assert_eq!(state.paradas_pendentes().await, vec![(5, 0)]);
        // Monitor e pausa confirmando a mesma parada: a segunda é inócua.
        state.mark_job_done(5, 0).await;
        state.mark_job_done(5, 0).await;
        assert!(state.running_job_ids().await.is_empty());
        assert!(state.paradas_pendentes().await.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn paradas_rodam_ao_mesmo_tempo_e_contam_as_falhas() {
        // Cada parada só termina quando as três chegaram à barreira: em série,
        // a primeira nunca passaria dela.
        let barreira = tokio::sync::Barrier::new(3);
        let parar = |parou: bool| {
            let barreira = &barreira;
            async move {
                barreira.wait().await;
                parou
            }
        };
        let falhas = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            super::contar_falhas(vec![parar(true), parar(false), parar(false)]),
        )
        .await
        .expect("as paradas rodaram em série");
        assert_eq!(falhas, 2);
        assert_eq!(
            super::contar_falhas(Vec::<std::future::Ready<bool>>::new()).await,
            0
        );
    }

    #[tokio::test]
    async fn manutencao_recusa_rodada_com_o_codigo_da_pausa() {
        use std::sync::atomic::Ordering;
        let (state, dir) = estado_de_teste("manutencao-recusa");
        state.profiles.lock().await.push(perfil_de_teste("p"));
        state.em_manutencao.store(true, Ordering::SeqCst);
        let erro = super::perfil_pronto_para_rodar(&state, "p")
            .await
            .unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(super::PAUSADA));
        assert!(super::registrar_ou_parar(&state, 9, registro_de_teste("p"))
            .await
            .is_err());
        state.em_manutencao.store(false, Ordering::SeqCst);
        assert!(super::perfil_pronto_para_rodar(&state, "p").await.is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manutencao_recusa_mudar_a_pausa() {
        let erro = super::pausa_pode_mudar(true).unwrap_err();
        assert!(!erro.message.is_empty());
        assert!(super::pausa_pode_mudar(false).is_ok());
    }

    #[test]
    fn preparo_so_corresponde_a_mesma_pasta_e_regras() {
        use super::{preparo_corresponde, preparo_venceu, Preparada, VALIDADE_DO_PREPARO};
        let validade = VALIDADE_DO_PREPARO.as_millis() as u64;
        assert!(!preparo_venceu(1_000_000, 1_000_000 + validade));
        assert!(preparo_venceu(1_000_000, 1_000_001 + validade));
        // Relógio que voltou para trás.
        assert!(preparo_venceu(1_000_000, 999_999 - validade));

        let perfil = perfil_de_teste("p");
        let regras = vec!["*.tmp".to_string()];
        let preparada = Preparada {
            profile: perfil.clone(),
            remote: "A:Docs".into(),
            faltam: Default::default(),
            regras: regras.clone(),
            resync: false,
            filters: vec![],
            so_links: false,
            lados: Some((1, 1)),
            pronta_em: 0,
            geracao: 1,
        };
        let vale = |agora: &crate::models::Profile, regras: &[String]| {
            preparo_corresponde(&preparada, agora, regras)
        };
        assert!(vale(&perfil, &regras));
        assert!(!vale(&perfil, &[]));

        let mudancas: [fn(&mut crate::models::Profile); 6] = [
            |p| p.remote_path = "Outra".into(),
            |p| p.excluded_folders.push("Fora".into()),
            |p| p.enabled = false,
            |p| p.resync_needed = true,
            |p| p.deletes_blocked = true,
            |p| p.filters_applied = Some("- *.iso".into()),
        ];
        for mudar in mudancas {
            let mut agora = perfil.clone();
            mudar(&mut agora);
            assert!(!vale(&agora, &regras), "{agora:?}");
        }
        // Só o intervalo: a rodada é a mesma.
        let mut agora = perfil.clone();
        agora.sync_interval_min = Some(30);
        assert!(vale(&agora, &regras));
    }

    #[test]
    fn so_a_confirmacao_barrada_mantem_as_regras_antigas() {
        use super::{tipo_e_filtros_da_rodada, Pedido};
        let pedido = |force_resync, confirmar_exclusoes| Pedido {
            force_resync,
            confirmar_exclusoes,
            manual: true,
            segue_o_automatico: false,
            espera_condicoes: false,
            previa: false,
        };
        let novas = vec!["- *.tmp".to_string(), "- *.iso".to_string()];
        let mut perfil = perfil_de_teste("p");
        perfil.deletes_blocked = true;
        perfil.filters_applied = Some("- *.tmp\n- /Fora/**".into());
        let tipo = |p: &crate::models::Profile, pedido| {
            tipo_e_filtros_da_rodada(p, pedido, novas.clone()).unwrap()
        };
        // A das sobras é do app, e vai em toda rodada.
        let sobras = super::REGRA_DAS_SOBRAS.to_string();
        let antigas = vec![sobras.clone(), "- *.tmp".into(), "- /Fora/**".into()];
        assert_eq!(super::texto_das_regras(&antigas), "- *.tmp\n- /Fora/**");
        assert_eq!(tipo(&perfil, pedido(false, true)), (false, antigas));
        // Restaurar e ressincronização por outro motivo: como antes.
        assert_eq!(tipo(&perfil, pedido(true, false)), (true, novas.clone()));
        // Rodada comum desfaria as exclusões sem perguntar: pede a escolha. Sem
        // o bloqueio, ressincroniza pelas regras novas, como sempre.
        let erro =
            tipo_e_filtros_da_rodada(&perfil, pedido(false, false), novas.clone()).unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(super::ESCOLHA_PENDENTE));
        let mut livre = perfil.clone();
        livre.deletes_blocked = false;
        assert_eq!(tipo(&livre, pedido(false, false)), (true, novas.clone()));
        let mut marcada = perfil.clone();
        marcada.resync_needed = true;
        assert_eq!(tipo(&marcada, pedido(false, true)), (true, novas.clone()));
        // Mesmas regras: nada a adiar.
        perfil.filters_applied = Some(novas.join("\n"));
        assert_eq!(tipo(&perfil, pedido(false, true)), (false, novas.clone()));
        // Pasta que nunca registrou regras rodava sem nenhuma.
        perfil.filters_applied = None;
        assert_eq!(tipo(&perfil, pedido(false, true)), (false, vec![sobras]));
    }

    #[tokio::test]
    async fn edicao_espera_a_admissao_e_a_reconferencia_ve_a_mudanca() {
        use std::future::Future;
        use std::task::Poll;
        let (state, dir) = estado_de_teste("admissao");
        let perfil = perfil_de_teste("p");
        state.profiles.lock().await.push(perfil.clone());
        let regras = state.settings.lock().await.ignore_rules.clone();

        // Uma rodada está sendo admitida (o teste segura a trava).
        let admissao = state.admissao.lock().await;
        let mut edicao = Box::pin(state.editar_perfis(|perfis| {
            perfis[0].remote_path = "Outra".into();
            Ok(())
        }));
        let pendente =
            std::future::poll_fn(|cx| Poll::Ready(edicao.as_mut().poll(cx).is_pending())).await;
        assert!(pendente, "a edição não esperou a admissão");
        // Dentro da admissão a configuração ainda é a lida no início.
        assert!(super::conferir_admissao(&state, &perfil, &regras)
            .await
            .is_ok());
        drop(admissao);

        edicao.await.unwrap();
        let erro = super::conferir_admissao(&state, &perfil, &regras)
            .await
            .unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(super::PASTA_ALTERADA));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rodada_sem_id_so_desiste_com_prova() {
        use super::{desfecho_sem_id, SemId};
        use crate::error::AppError;
        let outra = || Err(AppError::com_codigo(crate::rclone::OUTRA_GERACAO, "x"));
        let falha = || Err(AppError::new("timeout"));
        assert_eq!(
            desfecho_sem_id(false, &Ok(Some(7)), false),
            SemId::Registrar(7)
        );
        assert_eq!(
            desfecho_sem_id(true, &Ok(Some(7)), false),
            SemId::Registrar(7)
        );
        // O rclone respondeu: busca vazia prova que não há rodada.
        assert_eq!(desfecho_sem_id(true, &Ok(None), false), SemId::Desistir);
        // Pedido sem resposta: o rclone pode criar a tarefa depois da busca.
        assert_eq!(desfecho_sem_id(false, &Ok(None), false), SemId::Reiniciar);
        assert_eq!(desfecho_sem_id(false, &outra(), false), SemId::Desistir);
        assert_eq!(desfecho_sem_id(true, &falha(), false), SemId::Reiniciar);
        assert_eq!(desfecho_sem_id(false, &falha(), false), SemId::Reiniciar);
        // Com outra rodada ou transferência no mesmo daemon, não reinicia: fica incerta.
        assert_eq!(desfecho_sem_id(false, &Ok(None), true), SemId::Incerta);
        assert_eq!(desfecho_sem_id(true, &falha(), true), SemId::Incerta);
        // Prova continua valendo com outros trabalhando.
        assert_eq!(desfecho_sem_id(true, &Ok(None), true), SemId::Desistir);
        assert_eq!(
            desfecho_sem_id(false, &Ok(Some(3)), true),
            SemId::Registrar(3)
        );
    }

    #[tokio::test]
    async fn regra_de_ignorar_mudada_na_preparacao_invalida_a_admissao() {
        let (state, dir) = estado_de_teste("admissao-regras");
        let perfil = perfil_de_teste("p");
        state.profiles.lock().await.push(perfil.clone());
        let regras = state.settings.lock().await.ignore_rules.clone();
        assert!(super::conferir_admissao(&state, &perfil, &regras)
            .await
            .is_ok());
        // O usuário acrescenta uma regra enquanto a rodada se prepara.
        state
            .settings
            .lock()
            .await
            .ignore_rules
            .push("*.iso".into());
        let erro = super::conferir_admissao(&state, &perfil, &regras)
            .await
            .unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(super::PASTA_ALTERADA));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A espera do pedido e o preparo pedem as mesmas travas. Com o preparo na fila de
    /// uma delas, a espera não pode deixar de consultá-lo: nenhum dos dois andaria, e
    /// a trava não voltaria para ninguém.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn trava_disputada_no_preparo_nao_congela() {
        use std::time::Duration;
        let (state, dir) = estado_de_teste("trava-disputada");
        state.profiles.lock().await.push(perfil_de_teste("p"));
        let state = std::sync::Arc::new(state);
        let pedido = super::Pedido {
            force_resync: false,
            confirmar_exclusoes: false,
            manual: true,
            segue_o_automatico: false,
            espera_condicoes: false,
            previa: false,
        };
        let (comecou, espera) = tokio::sync::oneshot::channel::<()>();
        let (pegou, pega) = tokio::sync::oneshot::channel::<()>();
        let dono = state.clone();
        tokio::spawn(async move {
            let _ = espera.await;
            let _presa = dono.profiles.lock().await;
            let _ = pegou.send(());
            tokio::time::sleep(super::PASSO_DA_FILA * 2).await;
        });
        let do_preparo = state.clone();
        let preparo = tokio::spawn(async move {
            super::enquanto_o_pedido_vale(&do_preparo, "p", pedido, async {
                let _ = comecou.send(());
                let _ = pega.await;
                do_preparo.profiles.lock().await.len()
            })
            .await
        });
        let fim = tokio::time::timeout(Duration::from_secs(5), preparo).await;
        assert_eq!(fim.expect("congelou").unwrap().unwrap(), 1);
        assert!(state.profiles.try_lock().is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

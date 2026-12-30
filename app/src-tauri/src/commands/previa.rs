//! Prévia: o que a próxima sincronização de uma pasta faria, sem mudar nada.
//!
//! É o próprio bisync em simulação (`dryRun`), com os parâmetros da rodada. Ele
//! trabalha em cópias das listas (`.lst-dry`), sem criar trava nem tocar nas
//! listas de verdade (conferido no rclone 1.76.1, inclusive ao abortar e ao ser
//! parado no meio). Vai para a mesma fila das rodadas, porque o log do rclone é
//! um só por processo, mas não é uma: não entra em `AppState::jobs`, não grava
//! `last_sync` nem atividade. A exceção é a pasta com uma rodada interrompida: as
//! listas voltam antes ao que eram, como a rodada seguinte faria (`listas.rs`).

use super::links::SemLinks;
use super::sincronia::*;
use crate::{
    error::{AppError, AppResult},
    models::{now_ms, Profile},
    monitor::texto,
    state::AppState,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::State;

/// Nomes guardados por grupo; a contagem é sempre a de todos.
const LIMITE_DE_NOMES: usize = 80;

/// Falhas seguidas ao consultar a simulação antes de desistir dela.
const FALHAS_TOLERADAS: u32 = 5;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Grupo {
    pub quantos: u32,
    /// Soma aproximada (o log arredonda). `None` = o tamanho de algum não é
    /// conhecido.
    pub bytes: Option<u64>,
    pub nomes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Previa {
    pub enviar: Grupo,
    pub baixar: Grupo,
    pub apagar_aqui: Grupo,
    pub apagar_na_nuvem: Grupo,
    /// Arquivos mudados dos dois lados, dos quais a rodada guarda as duas
    /// versões. As cópias que isso gera também contam em `enviar` e `baixar`.
    pub conflitos: Grupo,
    /// A trava de segurança em que a rodada pararia: `exclusoes` ou
    /// `todos_mudaram`, os mesmos códigos de `Profile::last_error_code`.
    pub barrada: Option<String>,
    /// A rodada junta os dois lados e não apaga nada.
    pub ressincroniza: bool,
    /// O rclone parou antes de decidir as cópias: só as exclusões estão aqui.
    pub parcial: bool,
    /// Quando a simulação terminou (epoch ms).
    pub feita_em: u64,
}

/// Pastas do par que ainda não existem. A rodada as criaria; a prévia usa uma
/// pasta vazia no lugar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Faltam {
    pub nuvem: bool,
    pub local: bool,
}

/// Código da prévia que parou porque pediram (botão, edição ou remoção da
/// pasta). A pausa tem o código dela (`PAUSADA`).
pub(crate) const PREVIA_CANCELADA: &str = "previa_cancelada";

pub(super) fn erro_previa_cancelada() -> AppError {
    AppError::com_codigo(
        PREVIA_CANCELADA,
        crate::idioma::texto("a prévia foi cancelada", "the preview was canceled"),
    )
}

pub(super) fn erro_motor_parou() -> AppError {
    AppError::com_codigo(
        "motor_parou",
        crate::idioma::texto(
            "o motor de sincronização parou no meio da prévia; nada foi alterado",
            "the sync engine stopped during the preview; nothing was changed",
        ),
    )
}

fn erro_pasta_sem_resposta() -> AppError {
    AppError::com_codigo(
        LISTAGEM_ADIADA,
        crate::idioma::texto(
            "a pasta na nuvem ou no computador não respondeu a tempo; nada foi alterado",
            "the cloud or computer folder did not respond in time; nothing was changed",
        ),
    )
}

/// Erro da simulação, com a causa estável e o texto amigável das rodadas.
pub(super) fn erro_do_motor(bruto: &str) -> AppError {
    let mensagem = texto::friendly_error(bruto);
    match texto::codigo_do_erro(bruto) {
        Some(codigo) => AppError::com_codigo(codigo, mensagem),
        None => AppError::new(mensagem),
    }
}

/// Parâmetros da simulação: os da rodada, sempre com `dryRun` e nunca com
/// `force`. `maxDelete` em 100% para listar também o que a trava barraria;
/// `barrada` diz se ela barra.
fn parametros(
    remote: &str,
    local: &str,
    resync: bool,
    filters: Vec<String>,
    trash_dir: &Path,
    trash_nuvem: &str,
    conflict_resolve: &str,
) -> Value {
    let mut params = parametros_do_bisync(
        remote,
        local,
        resync,
        filters,
        trash_dir,
        trash_nuvem,
        conflict_resolve,
        false,
    );
    params["dryRun"] = json!(true);
    params["maxDelete"] = json!(100);
    params
}

/// Confere as duas pastas como `preparar_pastas`, sem criar nenhuma. Devolve o
/// caminho do rclone para a da nuvem e as que faltam.
pub(super) async fn conferir_pastas(
    state: &AppState,
    profile: &Profile,
) -> AppResult<(String, Faltam)> {
    validar_pasta_local_permitida(state, &profile.local_path).await?;
    let caminho = PathBuf::from(&profile.local_path);
    let ja_sincronizou = profile.last_sync.is_some();
    let local = fora_do_executor(move || {
        if caminho.is_dir() {
            return Ok(false);
        }
        if ja_sincronizou {
            // Sumiu: o mesmo erro da rodada.
            return pasta_local_disponivel(&caminho, true).map(|()| false);
        }
        let motivo = match caminho.try_exists() {
            Ok(false) => return Ok(true),
            Ok(true) => std::io::ErrorKind::AlreadyExists,
            Err(erro) => erro.kind(),
        };
        // Os mesmos textos da rodada, que tentaria criá-la.
        Err(erro_do_lugar_da_pasta(&caminho, motivo)
            .unwrap_or_else(|| erro_pasta_local_sem_resposta(&caminho.to_string_lossy())))
    })
    .await??;
    let conta = format!("{}:", profile.account);
    let nuvem = if profile.remote_path.is_empty() {
        false
    } else {
        let resposta = state
            .rclone
            .call(
                "operations/stat",
                json!({ "fs": conta, "remote": profile.remote_path }),
                Duration::from_secs(30),
            )
            .await
            .map_err(|erro| erro_do_motor(&erro.message))?;
        // `{"item": null}` = não existe (ver `files::tipo_no_stat`).
        resposta["item"].is_null()
    };
    Ok((conta + &profile.remote_path, Faltam { nuvem, local }))
}

/// Os dois lados da simulação e a lixeira da nuvem, com uma pasta vazia do app
/// no lugar da que falta.
struct Lados {
    remoto: String,
    local: String,
    lixeira_da_nuvem: String,
    /// Pastas vazias criadas só para esta simulação.
    vazias: Vec<PathBuf>,
}

impl Lados {
    fn montar(state: &AppState, preparada: &Preparada) -> AppResult<Self> {
        let profile = &preparada.profile;
        let base = state.dir.join("previa");
        let mut lados = Self {
            remoto: preparada.remote.clone(),
            local: profile.local_path.clone(),
            lixeira_da_nuvem: lixeira_da_nuvem_do_dia(&profile.account, &profile.id, now_ms()),
            vazias: Vec::new(),
        };
        if preparada.faltam.nuvem {
            let vazia = base.join("nuvem");
            std::fs::create_dir_all(&vazia)?;
            lados.remoto = vazia.to_string_lossy().to_string();
            // O rclone exige a lixeira no mesmo lugar do lado dela.
            lados.lixeira_da_nuvem = base.join("lixeira").to_string_lossy().to_string();
            lados.vazias.push(vazia);
        }
        if preparada.faltam.local {
            let vazia = base.join("local");
            std::fs::create_dir_all(&vazia)?;
            lados.local = vazia.to_string_lossy().to_string();
            lados.vazias.push(vazia);
        }
        if !lados.vazias.is_empty() {
            lados.vazias.push(base);
        }
        Ok(lados)
    }
}

impl Drop for Lados {
    fn drop(&mut self) {
        for vazia in &self.vazias {
            // `remove_dir` só tira pasta vazia.
            let _ = std::fs::remove_dir(vazia);
        }
    }
}

/// Apaga as cópias das listas que uma simulação deste par deixou. Sem isto, com
/// as listas de verdade perdidas, a simulação seguinte partiria das cópias.
async fn limpar_copias_das_listas(state: &AppState, lados: &Lados) {
    let Some(dir) = pasta_das_listas(state).await else {
        return;
    };
    let sessoes = nomes_possiveis_da_sessao(&lados.remoto, &lados.local);
    let _ = fora_do_executor(move || {
        for sessao in sessoes {
            for lado in ["path1", "path2"] {
                for fim in ["", "-new", "-old", "-err"] {
                    let copia = dir.join(format!("{sessao}.{lado}.lst-dry{fim}"));
                    let _ = std::fs::remove_file(copia);
                }
            }
        }
    })
    .await;
}

/// `1.526Mi` → bytes. `None` quando o rclone não sabe o tamanho (`off`).
fn tamanho_do_log(valor: &str) -> Option<u64> {
    const UNIDADES: [&str; 6] = ["Ki", "Mi", "Gi", "Ti", "Pi", "Ei"];
    let (numero, fator) = UNIDADES
        .iter()
        .zip(1..)
        .find_map(|(unidade, potencia)| {
            let numero = valor.strip_suffix(unidade)?;
            Some((numero, 1024f64.powi(potencia)))
        })
        .unwrap_or((valor, 1.0));
    let numero: f64 = numero.parse().ok()?;
    (numero >= 0.0).then(|| (numero * fator).round() as u64)
}

/// `nome<marca>1.526Mi)` → nome e tamanho.
fn nome_e_tamanho<'a>(mensagem: &'a str, marca: &str) -> Option<(&'a str, Option<u64>)> {
    let (nome, valor) = texto::antes_da_marca(mensagem, marca)?;
    Some((nome, tamanho_do_log(valor)))
}

impl Grupo {
    fn somar(&mut self, nome: String, bytes: Option<u64>) {
        self.bytes = if self.quantos == 0 {
            bytes
        } else {
            self.bytes.zip(bytes).map(|(a, b)| a.saturating_add(b))
        };
        self.quantos += 1;
        if self.nomes.len() < LIMITE_DE_NOMES {
            self.nomes.push(nome);
        }
    }
}

/// Lê o log de uma simulação. Não preenche `barrada`, `ressincroniza` nem
/// `feita_em`.
fn ler_log(log: &str, remote: &str, local: &str) -> Previa {
    const DATA_SIMULADA: &str = ": Skipped update modification time as --dry-run is set (size ";
    const EXCLUSOES_SIMULADAS: [&str; 2] = [
        ": Skipped move into backup dir as --dry-run is set (size ",
        ": Skipped delete as --dry-run is set (size ",
    ];
    const DOIS_LADOS: &str = "New or changed in both paths";
    const RENOMEADO: &str = ": Skipped rename as --dry-run is set";

    let mut previa = Previa::default();
    let mut copias: HashMap<String, Option<u64>> = HashMap::new();
    let mut exclusoes: HashMap<String, Option<u64>> = HashMap::new();
    let mut dos_dois_lados: HashSet<String> = HashSet::new();
    let mut em_conflito: HashSet<String> = HashSet::new();
    for bruta in log.lines() {
        let linha = texto::sem_cores(bruta);
        let Some(mensagem) = texto::mensagem_da_linha(&linha) else {
            continue;
        };
        // O aviso primeiro: o nome que ele traz no fim pode imitar uma marca.
        if let Some(nome) = mensagem
            .strip_prefix("- WARNING  ")
            .and_then(|resto| texto::alvo_da_acao(resto, DOIS_LADOS))
        {
            dos_dois_lados.insert(nome.into_owned());
        } else if let Some((nome, bytes)) = nome_e_tamanho(mensagem, texto::COPIA_SIMULADA) {
            copias.entry(nome.to_string()).or_insert(bytes);
        } else if let Some((nome, _)) = nome_e_tamanho(mensagem, DATA_SIMULADA) {
            // Conteúdo igual: só a data atravessa.
            copias.entry(nome.to_string()).or_insert(Some(0));
        } else if let Some((nome, bytes)) = EXCLUSOES_SIMULADAS
            .iter()
            .find_map(|marca| nome_e_tamanho(mensagem, marca))
        {
            exclusoes.entry(nome.to_string()).or_insert(bytes);
        } else if let Some(nome) = mensagem.strip_suffix(RENOMEADO) {
            // Só é conflito se uma das versões ganharia outro nome: os que
            // mudaram para o mesmo conteúdo dos dois lados têm o aviso acima,
            // mas o rclone os reconhece como iguais.
            if dos_dois_lados.remove(nome) {
                em_conflito.insert(nome.to_string());
                previa.conflitos.somar(nome.to_string(), None);
            }
        }
    }
    let mut mudancas: Vec<(String, &'static str)> = Vec::new();
    texto::cada_mudanca_simulada(log, remote, local, |nome, acao| {
        mudancas.push((nome, acao));
    });
    let enviados: HashSet<String> = mudancas
        .iter()
        .filter(|(_, acao)| *acao == "sent")
        .map(|(nome, _)| nome.clone())
        .collect();
    // Um conflito novo toma o lugar das cópias do anterior ainda por resolver, e o que
    // mudou nelas também entra na fila. Aqui fica só o que a rodada faz de fato
    // (conferido no disco): a cópia nas duas direções sobe, e a que se apagou volta,
    // menos a da nuvem apagada neste computador.
    let engano = |nome: &str, acao: &str| {
        let copia_de = |fim: &str| {
            let base = nome.strip_suffix(fim);
            base.is_some_and(|base| em_conflito.contains(base))
        };
        let (da_nuvem, daqui) = (copia_de("..path1"), copia_de("..path2"));
        match acao {
            "sent" => false,
            "received" => daqui || (da_nuvem && enviados.contains(nome)),
            "deletedRemote" => da_nuvem || daqui,
            _ => daqui,
        }
    };
    for (nome, acao) in mudancas {
        if engano(&nome, acao) {
            continue;
        }
        let (grupo, tamanhos) = match acao {
            "sent" => (&mut previa.enviar, &copias),
            "received" => (&mut previa.baixar, &copias),
            // Sumiu da nuvem: seria apagado neste computador, e vice-versa.
            "deletedRemote" => (&mut previa.apagar_aqui, &exclusoes),
            _ => (&mut previa.apagar_na_nuvem, &exclusoes),
        };
        let bytes = tamanhos.get(&nome).copied().flatten();
        grupo.somar(nome, bytes);
    }
    previa
}

/// As exclusões de uma simulação abortada antes da fila, pelas diferenças que o
/// rclone lista de cada lado. Como ele: o que sumiu de um lado sai do outro, a
/// não ser que lá também tenha sumido ou mudado.
fn exclusoes_pelas_diferencas(log: &str, previa: &mut Previa) {
    let mut sumidos: [Vec<String>; 2] = Default::default();
    let mut com_diferenca: [HashSet<String>; 2] = Default::default();
    for bruta in log.lines() {
        let linha = texto::sem_cores(bruta);
        let Some((lado, resto)) =
            texto::mensagem_da_linha(&linha).and_then(texto::linha_de_um_lado)
        else {
            continue;
        };
        let lado = usize::from(lado == "Path2");
        if let Some(nome) = texto::alvo_da_acao(resto, "File was deleted") {
            com_diferenca[lado].insert(nome.to_string());
            sumidos[lado].push(nome.into_owned());
        } else if let Some(nome) = texto::alvo_da_acao(resto, "File is new") {
            com_diferenca[lado].insert(nome.into_owned());
        } else if let Some((_, nome)) = resto
            .strip_prefix("File changed: ")
            .and_then(|resto| resto.split_once(" - "))
        {
            com_diferenca[lado].insert(texto::sem_aspas(nome).into_owned());
        }
    }
    let [da_nuvem, daqui] = sumidos;
    for nome in da_nuvem {
        if !com_diferenca[1].contains(&nome) {
            previa.apagar_aqui.somar(nome, None);
        }
    }
    for nome in daqui {
        if !com_diferenca[0].contains(&nome) {
            previa.apagar_na_nuvem.somar(nome, None);
        }
    }
}

/// Quantos arquivos sumiram de cada lado desde a última rodada, pela conta do
/// próprio rclone (`Path1:    5 changes:    3 new,    1 modified,    1
/// deleted`): é ela que o `maxDelete` olha, e não a das exclusões na fila.
fn sumidos_de_um_lado(log: &str) -> u64 {
    log.lines()
        .filter_map(|bruta| {
            let linha = texto::sem_cores(bruta);
            let mensagem = texto::mensagem_da_linha(&linha)?;
            if !(mensagem.starts_with("Path1:") || mensagem.starts_with("Path2:")) {
                return None;
            }
            let (_, contas) = mensagem.split_once(" changes:")?;
            let sumidos = contas.rsplit(',').next()?.trim().strip_suffix("deleted")?;
            sumidos.trim().parse().ok()
        })
        .max()
        .unwrap_or(0)
}

/// O `maxDelete` da rodada a barraria? Como no rclone, só passando da
/// porcentagem, não ao igualá-la.
fn passa_do_limite(sumidos: u64, limite: u64, itens: Option<u64>) -> bool {
    let porcentagem = u64::from(crate::exclusoes::porcentagem(limite, itens));
    itens.is_some_and(|itens| {
        itens > 0 && sumidos.saturating_mul(100) > itens.saturating_mul(porcentagem)
    })
}

/// Pede a parada das prévias (`None` = todas) e espera que elas soltem a fila e
/// a pasta. Devolve quantas não soltaram no prazo.
pub(super) async fn parar_previas(state: &AppState, id: Option<&str>) -> usize {
    state.pedir_parada_das_previas(id);
    aguardar_fim(
        || std::future::ready(state.previas_em_curso(id) == 0),
        PRAZO_DA_PARADA,
        Duration::from_millis(50),
    )
    .await;
    state.previas_em_curso(id)
}

#[cfg(test)]
pub(super) async fn prever(state: &AppState, id: &str) -> AppResult<Previa> {
    prever_pedido(state, id, None).await
}

/// Cancela a prévia da pasta e espera ela soltar tudo. Com o número do `pedido`,
/// só ela, mesmo que ainda não tenha começado: os dois comandos da tela correm
/// juntos, e o cancelamento pode passar na frente.
pub(super) async fn cancelar(state: &AppState, id: &str, pedido: Option<u64>) {
    let Some(pedido) = pedido else {
        parar_previas(state, Some(id)).await;
        return;
    };
    if state.cancelar_pedido_de_previa(id, pedido) {
        aguardar_fim(
            || std::future::ready(!state.pedido_de_previa_em_curso(id, pedido)),
            PRAZO_DA_PARADA,
            Duration::from_millis(50),
        )
        .await;
    }
}

/// A prévia da pasta `id`, da fila ao resultado.
pub(super) async fn prever_pedido(
    state: &AppState,
    id: &str,
    pedido: Option<u64>,
) -> AppResult<Previa> {
    // Antes de qualquer espera, para um cancelamento já a encontrar.
    let Some(_em_curso) = state.comecar_previa(id, pedido) else {
        return Err(pasta_em_uso());
    };
    let profile = perfil_sem_pausa(state, id).await?;
    // Reservada até o fim, também na fila: nenhuma rodada dela começa no meio. Depois
    // de `_em_curso` para sair antes dele: quem espera em `parar_previas` já encontra a
    // pasta livre.
    let Some(_reserva) = state.reservar(id).await else {
        return Err(pasta_em_uso());
    };
    if state.esperando_na_fila(id) || state.perfil_tem_job_pendente(id).await {
        return Err(pasta_em_uso());
    }
    let pedido = Pedido {
        // O que a pasta espera é a escolha do usuário: mostra o que ela faria.
        force_resync: profile.espera_ressincronizar(),
        confirmar_exclusoes: profile.deletes_blocked,
        manual: true,
        segue_o_automatico: false,
        espera_condicoes: false,
        previa: true,
    };
    if profile.modo.e_backup() {
        super::backup::prever(state, id, pedido).await
    } else {
        na_fila(state, id, pedido).await
    }
}

fn pasta_em_uso() -> AppError {
    match resposta_de_pasta_ocupada(true) {
        Err(erro) => erro,
        Ok(()) => erro_pasta_alterada(),
    }
}

/// Prepara fora da vez e simula com ela, como uma rodada.
async fn na_fila(state: &AppState, id: &str, pedido: Pedido) -> AppResult<Previa> {
    let mut pode_refazer = true;
    loop {
        let preparada = preparar_rodada(state, id, pedido).await?;
        let vez = tomar_a_vez(state, id, pedido).await?;
        let resultado = simular(state, id, pedido, &preparada, pode_refazer).await;
        drop(vez);
        match resultado? {
            Some(previa) => return Ok(previa),
            None if pode_refazer => pode_refazer = false,
            None => return Err(erro_pasta_alterada()),
        }
    }
}

/// Só com a vez. `None` = a pasta, as regras ou o motor mudaram desde o preparo.
async fn simular(
    state: &AppState,
    id: &str,
    pedido: Pedido,
    preparada: &Preparada,
    pode_refazer: bool,
) -> AppResult<Option<Previa>> {
    conferir_espera(state, id, pedido).await?;
    let profile = perfil_sem_pausa(state, id).await?;
    let regras = state.settings.lock().await.ignore_rules.clone();
    if !preparo_corresponde(preparada, &profile, &regras)
        || (pode_refazer && preparada.geracao != state.rclone.geracao())
    {
        return Ok(None);
    }
    reiniciar_se_o_proxy_mudou(state).await;
    state.rclone.ensure().await?;
    if preparada.faltam != Faltam::default() {
        // A pasta que faltava pode ter nascido durante a espera.
        let conferir =
            tokio::time::timeout(PRAZO_DA_RECONFERENCIA, conferir_pastas(state, &profile));
        let (_, agora) = enquanto_o_pedido_vale(state, id, pedido, conferir)
            .await?
            .map_err(|_| erro_pasta_sem_resposta())??;
        if agora != preparada.faltam {
            return Ok(None);
        }
    }
    if !preparada.faltam.local {
        enquanto_o_pedido_vale(
            state,
            id,
            pedido,
            reconferir_na_vez(state, preparada, &profile),
        )
        .await??;
    }
    // Como a rodada: depois de uma interrompida, parte das listas de antes dela.
    if !super::listas::retomar_listas(
        state,
        &profile,
        preparada.resync,
        pedido.confirmar_exclusoes,
    )
    .await?
    {
        return Ok(None);
    }
    let filters = if preparada.faltam.local {
        preparada.filters.clone()
    } else {
        // O disco pode demorar: um cancelamento não espera por ele.
        let tirar = super::links::tirar_dos_dois_sentidos(
            state,
            &profile,
            &preparada.filters,
            preparada.resync,
            pedido,
        );
        match tirar.await? {
            SemLinks::Regras(filters) => filters,
            SemLinks::Refazer => return Ok(None),
            SemLinks::Nada => {
                return Ok(Some(Previa {
                    feita_em: now_ms(),
                    ..Previa::default()
                }))
            }
        }
    };
    if preparada.so_links {
        return Ok(None);
    }
    let lados = Lados::montar(state, preparada)?;
    let (_, conflict_resolve) = opcoes_da_rodada(state).await;
    let params = parametros(
        &lados.remoto,
        &lados.local,
        preparada.resync,
        filters,
        &state.dir.join("lixeira").join(id),
        &lados.lixeira_da_nuvem,
        conflict_resolve,
    );
    limpar_copias_das_listas(state, &lados).await;
    let status = rodar(state, id, pedido, preparada, params).await;
    limpar_copias_das_listas(state, &lados).await;
    let status = status?;
    let log = status["output"]["output"].as_str().unwrap_or_default();

    let mut previa = ler_log(log, &lados.remoto, &lados.local);
    if status["success"].as_bool() != Some(true) {
        let bruto = texto::erro_da_rodada(status["error"].as_str().unwrap_or_default(), log);
        if !texto::todos_mudaram(&bruto) {
            return Err(erro_do_motor(&bruto));
        }
        previa.barrada = Some("todos_mudaram".to_string());
        previa.parcial = true;
        exclusoes_pelas_diferencas(log, &mut previa);
    }
    if !preparada.resync {
        // Também no aborto: o rclone confere primeiro o excesso de exclusões.
        // A mesma conta de `start_profile_inner`.
        let limite = state.settings.lock().await.max_exclusoes;
        let itens = itens_da_lista_vigente(state, &preparada.remote, &profile.local_path)
            .await
            .or(profile.itens_na_ultima_rodada);
        if passa_do_limite(sumidos_de_um_lado(log), limite, itens) {
            previa.barrada = Some("exclusoes".to_string());
        }
    }
    previa.ressincroniza = preparada.resync;
    previa.feita_em = now_ms();
    Ok(Some(previa))
}

/// Dispara a simulação e devolve o `job/status` dela terminada. Se o pedido
/// deixar de valer no meio (cancelar, pausa, pasta editada), para a tarefa.
async fn rodar(
    state: &AppState,
    id: &str,
    pedido: Pedido,
    preparada: &Preparada,
    mut params: Value,
) -> AppResult<Value> {
    // Sob a admissão, como a rodada: quem pausa ou edita depois dela já
    // encontra a prévia registrada, e quem veio antes é visto aqui.
    let admissao = state.admissao.lock().await;
    conferir_espera(state, id, pedido).await?;
    conferir_admissao(state, &preparada.profile, &preparada.regras).await?;
    let grupo = grupo_da_rodada(id, now_ms());
    params["_group"] = json!(grupo);
    let geracao = state.rclone.geracao();
    let resposta = state
        .rclone
        .call_na_geracao(geracao, "sync/bisync", params, PRAZO_DO_PEDIDO_DA_RODADA)
        .await;
    drop(admissao);

    let job = resposta.as_ref().ok().and_then(|r| r["jobid"].as_u64());
    let Some(job) = job else {
        // Sem id a simulação pode ter começado mesmo assim: não muda nada, mas
        // o log dela se misturaria ao da próxima rodada.
        if let Ok(Some(job)) = procurar_rodada_do_grupo(state, &grupo, geracao).await {
            parar_simulacao(state, job, geracao).await;
        }
        return Err(resposta.err().unwrap_or_else(erro_motor_parou));
    };
    let resultado = enquanto_o_pedido_vale(state, id, pedido, esperar_fim(state, job, geracao))
        .await
        .and_then(|fim| fim);
    if resultado.is_err() {
        parar_simulacao(state, job, geracao).await;
    }
    state
        .rclone
        .descartar_estatisticas(Some(geracao), &grupo)
        .await;
    resultado
}

async fn esperar_fim(state: &AppState, job: u64, geracao: u64) -> AppResult<Value> {
    let mut falhas = 0;
    loop {
        let resposta = state
            .rclone
            .call_na_geracao(
                geracao,
                "job/status",
                json!({ "jobid": job }),
                Duration::from_secs(5),
            )
            .await;
        match resposta {
            Ok(status) if status["finished"].as_bool() == Some(true) => return Ok(status),
            Ok(_) => falhas = 0,
            Err(_) => {
                falhas += 1;
                let caiu = !state.rclone.is_running().await || geracao != state.rclone.geracao();
                if caiu || falhas > FALHAS_TOLERADAS {
                    return Err(erro_motor_parou());
                }
            }
        }
        tokio::time::sleep(PASSO_DA_FILA).await;
    }
}

/// Para a tarefa no rclone e espera, com prazo, ela terminar. `false` = sem
/// confirmação.
pub(super) async fn parar_simulacao(state: &AppState, job: u64, geracao: u64) -> bool {
    let parada = async {
        let _ = state
            .rclone
            .call_na_geracao(
                geracao,
                "job/stop",
                json!({ "jobid": job }),
                Duration::from_secs(2),
            )
            .await;
        aguardar_fim(
            || tarefa_ja_terminou(state, job, geracao),
            PRAZO_DA_PARADA,
            Duration::from_millis(100),
        )
        .await
    };
    let parou = matches!(
        tokio::time::timeout(PRAZO_DA_PARADA, parada).await,
        Ok(true)
    );
    if !parou {
        eprintln!("a tarefa {job} não confirmou a parada");
    }
    parou
}

/// Mostra o que a próxima sincronização da pasta faria. Demora o tempo da vez na
/// fila mais o da comparação; `cancel_preview` com o mesmo `pedido` a interrompe.
#[tauri::command]
pub async fn preview_sync(
    state: State<'_, AppState>,
    id: String,
    pedido: Option<u64>,
) -> AppResult<Previa> {
    prever_pedido(&state, &id, pedido).await
}

/// Cancela a prévia da pasta e só responde com ela já livre (ou no prazo).
#[tauri::command]
pub async fn cancel_preview(
    state: State<'_, AppState>,
    id: String,
    pedido: Option<u64>,
) -> AppResult<()> {
    cancelar(&state, &id, pedido).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Logs reais do rclone 1.75.2 (`output.output` do `job/status`) com
    // `dryRun`; só os caminhos dos dois lados foram trocados.

    /// Primeira vez. `ig.txt` tem tamanhos diferentes e a mesma data: a
    /// simulação o lista nas duas metades; a rodada real só copiou na primeira.
    const LOG_PRIMEIRA_VEZ: &str = "2026/12/23 14:26:59 INFO  : Synching Path1 \"nuvem:Docs/\" with Path2 \"/home/ana/Brisa/\"
2026/12/23 14:26:59 INFO  : Copying Path2 files to Path1
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35mResync is copying files to\u{1b}[0m         - \u{1b}[36mPath1\u{1b}[0m
2026/12/23 14:26:59 NOTICE: ig.txt: Skipped move as --dry-run is set (size 3)
2026/12/23 14:26:59 NOTICE: sub/Relatório - final.docx: Skipped copy as --dry-run is set (size 1)
2026/12/23 14:26:59 NOTICE: ig.txt: Skipped copy as --dry-run is set (size 5)
2026/12/23 14:26:59 NOTICE: sub: Skipped set directory modification time as --dry-run is set
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35mResync is copying files to\u{1b}[0m         - \u{1b}[36mPath2\u{1b}[0m
2026/12/23 14:26:59 NOTICE: foto 🌊 {1}: a.txt: Skipped copy as --dry-run is set (size 1)
2026/12/23 14:26:59 NOTICE: ig.txt: Skipped move as --dry-run is set (size 5)
2026/12/23 14:26:59 NOTICE: grande.bin: Skipped copy as --dry-run is set (size 1.526Mi)
2026/12/23 14:26:59 NOTICE: ig.txt: Skipped copy as --dry-run is set (size 3)
2026/12/23 14:26:59 INFO  : Resync updating listings
2026/12/23 14:26:59 INFO  : \u{1b}[32mBisync successful\u{1b}[0m
";

    /// Rodada comum. `conf.txt` mudou dos dois lados; `iguais.txt` também, mas
    /// para o mesmo conteúdo.
    const LOG_COMUM: &str = "2026/12/23 14:26:59 INFO  : Synching Path1 \"nuvem:Docs/\" with Path2 \"/home/ana/Brisa/\"
2026/12/23 14:26:59 INFO  : Building Path1 and Path2 listings
2026/12/23 14:26:59 INFO  : Path1 checking for diffs
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[33mFile changed: \u{1b}[35msize (larger)\u{1b}[0m, \u{1b}[35mtime (newer)\u{1b}[0m\u{1b}[0m\u{1b}[0m - \u{1b}[36mfoto 🌊 {1}: a.txt\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[31mFile was deleted\u{1b}[0m\u{1b}[0m          - \u{1b}[36mgrande.bin\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[32mFile is new\u{1b}[0m\u{1b}[0m               - \u{1b}[36mconf.txt\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[32mFile is new\u{1b}[0m\u{1b}[0m               - \u{1b}[36miguais.txt\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[32mFile is new\u{1b}[0m\u{1b}[0m               - \u{1b}[36mvazio.txt\u{1b}[0m
2026/12/23 14:26:59 INFO  : Path1:    5 changes: \u{1b}[32m   3 new\u{1b}[0m, \u{1b}[33m   1 modified\u{1b}[0m, \u{1b}[31m   1 deleted\u{1b}[0m
2026/12/23 14:26:59 INFO  : (\u{1b}[33mModified\u{1b}[0m: \u{1b}[36m   1 newer\u{1b}[0m, \u{1b}[34m   0 older\u{1b}[0m, \u{1b}[36m   1 larger\u{1b}[0m, \u{1b}[34m   0 smaller\u{1b}[0m)
2026/12/23 14:26:59 INFO  : Path2 checking for diffs
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[31mFile was deleted\u{1b}[0m\u{1b}[0m          - \u{1b}[36msub/Relatório - final.docx\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[32mFile is new\u{1b}[0m\u{1b}[0m               - \u{1b}[36mconf.txt\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[32mFile is new\u{1b}[0m\u{1b}[0m               - \u{1b}[36miguais.txt\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[32mFile is new\u{1b}[0m\u{1b}[0m               - \u{1b}[36mnovo - dois.txt\u{1b}[0m
2026/12/23 14:26:59 INFO  : Path2:    4 changes: \u{1b}[32m   3 new\u{1b}[0m, \u{1b}[33m   0 modified\u{1b}[0m, \u{1b}[31m   1 deleted\u{1b}[0m
2026/12/23 14:26:59 INFO  : Applying changes
2026/12/23 14:26:59 INFO  : Checking potential conflicts...
2026/12/23 14:26:59 NOTICE: Local file system at /home/ana/Brisa: 0 differences found
2026/12/23 14:26:59 NOTICE: Local file system at /home/ana/Brisa: 1 matching files
2026/12/23 14:26:59 INFO  : Finished checking the potential conflicts. %!s(<nil>)
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mWARNING\u{1b}[0m  \u{1b}[35mNew or changed in both paths\u{1b}[0m       - \u{1b}[36mconf.txt\u{1b}[0m
2026/12/23 14:26:59 NOTICE: conf.txt: Skipped rename as --dry-run is set
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path2\u{1b}[0m       - \u{1b}[36m/home/ana/Brisa/conf.txt..path1\u{1b}[0m
2026/12/23 14:26:59 NOTICE: conf.txt: Skipped rename as --dry-run is set
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path1\u{1b}[0m       - \u{1b}[36mnuvem:Docs/conf.txt..path2\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path2\u{1b}[0m       - \u{1b}[36m/home/ana/Brisa/foto 🌊 {1}: a.txt\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[31mQueue delete\u{1b}[0m\u{1b}[0m              - \u{1b}[36m/home/ana/Brisa/grande.bin\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mWARNING\u{1b}[0m  \u{1b}[35mNew or changed in both paths\u{1b}[0m       - \u{1b}[36miguais.txt\u{1b}[0m
2026/12/23 14:26:59 INFO  : iguais.txt: Files are equal but will copy anyway to update modtime (will not rename)
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path1\u{1b}[0m       - \u{1b}[36mnuvem:Docs/iguais.txt\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path2\u{1b}[0m       - \u{1b}[36m/home/ana/Brisa/vazio.txt\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path1\u{1b}[0m       - \u{1b}[36mnuvem:Docs/novo - dois.txt\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[31mQueue delete\u{1b}[0m\u{1b}[0m              - \u{1b}[36mnuvem:Docs/sub/Relatório - final.docx\u{1b}[0m
2026/12/23 14:26:59 NOTICE: - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35mDo queued copies to\u{1b}[0m                - \u{1b}[36mPath1\u{1b}[0m
2026/12/23 14:26:59 NOTICE: sub: Skipped set directory modification time as --dry-run is set (size 4Ki)
2026/12/23 14:26:59 NOTICE: novo - dois.txt: Skipped copy as --dry-run is set (size 3)
2026/12/23 14:26:59 NOTICE: iguais.txt: Skipped update modification time as --dry-run is set (size 1)
2026/12/23 14:26:59 NOTICE: sub/Relatório - final.docx: Skipped move into backup dir as --dry-run is set (size 1)
2026/12/23 14:26:59 NOTICE: Local file system at nuvem:Docs: Skipped set directory modification time as --dry-run is set
2026/12/23 14:26:59 NOTICE: - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35mDo queued copies to\u{1b}[0m                - \u{1b}[36mPath2\u{1b}[0m
2026/12/23 14:26:59 NOTICE: vazio.txt: Skipped copy as --dry-run is set (size 0)
2026/12/23 14:26:59 NOTICE: foto 🌊 {1}: a.txt: Skipped move as --dry-run is set (size 1)
2026/12/23 14:26:59 NOTICE: foto 🌊 {1}: a.txt: Skipped copy as --dry-run is set (size 4)
2026/12/23 14:26:59 NOTICE: grande.bin: Skipped move into backup dir as --dry-run is set (size 1.526Mi)
2026/12/23 14:26:59 INFO  : Updating listings
2026/12/23 14:26:59 INFO  : \u{1b}[32mBisync successful\u{1b}[0m
";

    fn grupo(bytes: Option<u64>, nomes: &[&str]) -> Grupo {
        Grupo {
            quantos: nomes.len() as u32,
            bytes,
            nomes: nomes.iter().map(|nome| nome.to_string()).collect(),
        }
    }

    #[test]
    fn le_a_simulacao_da_primeira_vez() {
        assert_eq!(
            ler_log(LOG_PRIMEIRA_VEZ, "nuvem:Docs", "/home/ana/Brisa"),
            Previa {
                enviar: grupo(Some(6), &["sub/Relatório - final.docx", "ig.txt"]),
                // 1.526Mi, como o log arredonda.
                baixar: grupo(Some(1_600_128), &["foto 🌊 {1}: a.txt", "grande.bin"]),
                ..Default::default()
            }
        );
    }

    #[test]
    fn le_a_simulacao_de_uma_rodada_comum() {
        let previa = ler_log(LOG_COMUM, "nuvem:Docs", "/home/ana/Brisa");
        assert_eq!(
            previa,
            Previa {
                // Sem o tamanho das cópias do conflito, não há soma.
                enviar: grupo(None, &["conf.txt..path2", "iguais.txt", "novo - dois.txt"]),
                baixar: grupo(
                    None,
                    &["conf.txt..path1", "foto 🌊 {1}: a.txt", "vazio.txt"]
                ),
                apagar_aqui: grupo(Some(1_600_127), &["grande.bin"]),
                apagar_na_nuvem: grupo(Some(1), &["sub/Relatório - final.docx"]),
                conflitos: grupo(None, &["conf.txt"]),
                ..Default::default()
            }
        );
        assert_eq!(sumidos_de_um_lado(LOG_COMUM), 1);
        assert_eq!(sumidos_de_um_lado(LOG_PRIMEIRA_VEZ), 0);
    }

    /// O log do rclone é um só: cópias de verdade de outra pasta (aba Arquivos)
    /// caem no meio da simulação.
    #[test]
    fn copia_de_verdade_de_outra_pasta_nao_entra() {
        let alheia = "2026/12/23 14:26:59 INFO  : alheio.txt: Copied (new)\n";
        let com_alheias: String = LOG_PRIMEIRA_VEZ
            .lines()
            .map(|linha| format!("{linha}\n{alheia}"))
            .collect();
        assert_eq!(
            ler_log(&com_alheias, "nuvem:Docs", "/home/ana/Brisa"),
            ler_log(LOG_PRIMEIRA_VEZ, "nuvem:Docs", "/home/ana/Brisa")
        );
    }

    /// Nomes que imitam as frases do rclone, e um com espaço no fim.
    #[test]
    fn nome_que_imita_o_log_da_simulacao_fica_inteiro() {
        let imita = "foo: Skipped copy as --dry-run is set (size 3)";
        let log = format!(
            "2026/12/23 14:26:59 NOTICE: - WARNING  New or changed in both paths       - {imita}\n\
             2026/12/23 14:26:59 NOTICE: {imita}: Skipped rename as --dry-run is set\n\
             2026/12/23 14:26:59 NOTICE: - Path1    File is new               - Queue delete - x.txt\n\
             2026/12/23 14:26:59 NOTICE: - Path1    Queue copy to Path2       - /b/Queue delete - x.txt\n\
             2026/12/23 14:26:59 NOTICE: - Path1    Queue copy to Path2       - /b/nota\n\
             2026/12/23 14:26:59 NOTICE: - Path1    Queue copy to Path2       - /b/nota \n\
             2026/12/23 14:26:59 NOTICE: Queue delete - x.txt: Skipped copy as --dry-run is set (size 1)\n\
             2026/12/23 14:26:59 NOTICE: nota: Skipped copy as --dry-run is set (size 2)\n\
             2026/12/23 14:26:59 NOTICE: nota : Skipped copy as --dry-run is set (size 4)\n"
        );
        assert_eq!(
            ler_log(&log, "nuvem:", "/b"),
            Previa {
                baixar: grupo(Some(7), &["Queue delete - x.txt", "nota", "nota "]),
                conflitos: grupo(None, &[imita]),
                ..Default::default()
            }
        );
        let log = format!(
            "2026/12/23 14:26:59 NOTICE: - Path2    Resync is copying files to         - Path1\n\
             2026/12/23 14:26:59 NOTICE: {imita}.txt: Skipped copy as --dry-run is set (size 9)\n\
             2026/12/23 14:26:59 NOTICE: {imita} b: Skipped set directory modification time as --dry-run is set\n"
        );
        assert_eq!(
            ler_log(&log, "nuvem:", "/b").enviar,
            grupo(Some(9), &[&format!("{imita}.txt")])
        );
    }

    /// Linhas reais: o bisync põe entre aspas, com escapes, e a cópia não.
    #[test]
    fn conflito_e_tamanho_de_nome_entre_aspas() {
        let log = r#"2026/12/23 14:26:59 NOTICE: - WARNING  New or changed in both paths       - "\"inteiro\""
2026/12/23 14:26:59 NOTICE: "inteiro": Skipped rename as --dry-run is set
2026/12/23 14:26:59 NOTICE: - Path1    Queue copy to Path2       - "/b/di\"r/f"
2026/12/23 14:26:59 NOTICE: di"r/f: Skipped copy as --dry-run is set (size 7)
"#;
        assert_eq!(
            ler_log(log, "nuvem:", "/b"),
            Previa {
                baixar: grupo(Some(7), &["di\"r/f"]),
                conflitos: grupo(None, &["\"inteiro\""]),
                ..Default::default()
            }
        );
    }

    #[test]
    fn exclusoes_pelas_diferencas_com_nome_entre_aspas() {
        let log = r#"2026/12/23 14:26:59 NOTICE: - Path1    File was deleted          - "asp\"as"
2026/12/23 14:26:59 NOTICE: - Path1    File was deleted          - "x: \"y\""
2026/12/23 14:26:59 NOTICE: - Path2    File changed: size (larger), time (newer) - "asp\"as"
"#;
        let mut previa = Previa::default();
        exclusoes_pelas_diferencas(log, &mut previa);
        assert_eq!(previa.apagar_aqui, grupo(None, &["x: \"y\""]));
    }

    #[test]
    fn grupo_guarda_oitenta_nomes_e_conta_todos() {
        let mut grupo = Grupo::default();
        for i in 0..200 {
            grupo.somar(format!("a{i}"), Some(2));
        }
        assert_eq!((grupo.quantos, grupo.bytes), (200, Some(400)));
        assert_eq!(grupo.nomes.len(), LIMITE_DE_NOMES);
        grupo.somar("sem tamanho".into(), None);
        grupo.somar("b".into(), Some(2));
        assert_eq!((grupo.quantos, grupo.bytes), (202, None));
    }

    #[test]
    fn le_os_tamanhos_do_log() {
        for (texto, esperado) in [
            ("0", Some(0)),
            ("999", Some(999)),
            ("4Ki", Some(4096)),
            ("1.500Gi", Some(1_610_612_736)),
            ("off", None),
            ("-1", None),
            ("", None),
        ] {
            assert_eq!(tamanho_do_log(texto), esperado, "{texto}");
        }
    }

    #[test]
    fn barra_so_ao_passar_da_porcentagem() {
        assert!(!passa_do_limite(100, 100, Some(1000)));
        assert!(passa_do_limite(101, 100, Some(1000)));
        // Só pela metade.
        assert!(!passa_do_limite(500, 0, Some(1000)));
        assert!(passa_do_limite(501, 0, Some(1000)));
        assert!(!passa_do_limite(0, 100, Some(1000)));
        assert!(!passa_do_limite(10, 100, None));
        assert!(!passa_do_limite(10, 100, Some(0)));
    }

    /// A prévia nunca pode alterar nada, seja qual for o pedido.
    #[test]
    fn parametros_sempre_simulam_e_nunca_forcam() {
        for resync in [false, true] {
            for resolve in ["none", "newer", "path1", "path2"] {
                for filtros in [vec![], vec!["- *.tmp".to_string()]] {
                    let p = parametros(
                        "A:Docs",
                        "/home/ana/Brisa",
                        resync,
                        filtros.clone(),
                        Path::new("/dados/lixeira/p"),
                        "A:.brisasync-lixeira/p/2026-12-23",
                        resolve,
                    );
                    assert_eq!(p["dryRun"], json!(true));
                    assert_eq!(p.get("force"), None);
                    assert_eq!(p["maxDelete"], json!(100));
                    // De resto, a mesma rodada.
                    let mut rodada = parametros_do_bisync(
                        "A:Docs",
                        "/home/ana/Brisa",
                        resync,
                        filtros,
                        Path::new("/dados/lixeira/p"),
                        "A:.brisasync-lixeira/p/2026-12-23",
                        resolve,
                        false,
                    );
                    rodada["dryRun"] = json!(true);
                    rodada["maxDelete"] = json!(100);
                    assert_eq!(p, rodada);
                }
            }
        }
    }
}

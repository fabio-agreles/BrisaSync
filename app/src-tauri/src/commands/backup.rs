//! Rodada das pastas de backup: cópia em um só sentido, com `sync/copy`, a única
//! operação que grava. Ela nunca apaga no destino, e a versão que uma cópia
//! substitui vai antes para uma lixeira só da rodada.
//!
//! O rclone 1.75.2 move a versão antiga para a lixeira **antes** de a nova
//! chegar. Uma rodada parada, um motor morto ou um arquivo alterado durante a
//! cópia deixam o destino sem nenhuma das duas, e se a origem perder o arquivo a
//! única cópia venceria com a lixeira. Por isso:
//!
//! * `MaxBacklog` mantém poucos arquivos entre a lixeira e a cópia;
//! * uma marca em disco, gravada antes de a rodada começar, só sai quando ela
//!   termina sem nenhum erro ou depois da devolução;
//! * a devolução copia da lixeira da rodada o que falta no destino, sem passar
//!   por cima de nada: logo que o motor fica livre e sempre antes da rodada
//!   seguinte da pasta. Sem ela a rodada não começa.
//!
//! O que não é copiado, e por quê: `links` (links do destino) e `espera`
//! (arquivos que falham). A marca e a devolução estão em `devolucao`.
//!
//! **O que se aceita:**
//!
//! * Um arquivo criado ou salvo no destino durante a rodada, com o nome de um que
//!   ela ainda vai copiar, pode ser trocado sem ir para a lixeira: o rclone decide
//!   pela listagem que fez antes. A janela vai da listagem da pasta até a cópia
//!   daquele arquivo.
//! * Volta também o que a pessoa apagou do destino entre a interrupção e a
//!   devolução.
//! * Um motor morto pode deixar um `.partial` no destino, que o app não apaga.

use super::devolucao::{
    gravar_marca, ler_marca, marcar_que_guardou, resolver_marca, tirar_marca, Marca,
};
use super::espera::{self, Fim};
use super::previa::{erro_do_motor, erro_motor_parou, parar_simulacao, Grupo, Previa};
use super::sincronia::*;
use super::{links, memoria, new_id, origem, perfis, provedor_da_conta, sinal, snapshot};
use crate::{
    error::{AppError, AppResult},
    filtro::Filtro,
    models::{now_ms, FileChange, Modo, Profile, Snapshot},
    state::{AppState, JobRecord, RodadaPerdida},
};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    future::Future,
    path::{Path, PathBuf},
    time::Duration,
};

/// A origem ficou vazia (disco desconectado?) e o destino não.
pub(crate) const ORIGEM_VAZIA: &str = "origem_vazia";

/// Nomes guardados por rodada; o total é sempre o de todos.
const LIMITE_DE_NOMES: usize = 80;
/// Arquivos com falha lembrados por rodada. Passando disso, espera a pasta.
const LIMITE_DE_FALHAS: usize = 200;
/// Falhas seguidas ao consultar a tarefa antes de desistir dela.
const FALHAS_TOLERADAS: u32 = 5;
const PRAZO_DA_CONSULTA: Duration = Duration::from_secs(5);
/// Conferência dos dois lados com a vez nas mãos, depois de uma devolução.
const PRAZO_DOS_LADOS_NA_VEZ: Duration = Duration::from_secs(60);

/// Começo do nome da pasta de cada rodada na lixeira.
pub(super) const RODADA: &str = ".brisasync-rodada-";

// ---------------------------------------------------------------- lixeira ---

/// A lixeira de uma rodada nova. Cada uma tem a sua: com uma só por dia, a
/// segunda troca do mesmo arquivo passaria por cima da primeira. Na nuvem fica
/// dentro da pasta do dia, que é por onde a limpeza de 30 dias vai. Numa pasta de
/// dois sentidos é a do computador; a da nuvem continua uma por dia.
pub(super) fn lixeira_da_rodada(dados: &Path, profile: &Profile) -> String {
    let rodada = format!("{RODADA}{}", new_id());
    if profile.modo == Modo::ParaNuvem {
        let dia = lixeira_da_nuvem_do_dia(&profile.account, &profile.id, now_ms());
        return format!("{dia}/{rodada}");
    }
    let pasta = dados.join("lixeira").join(&profile.id).join(rodada);
    pasta.to_string_lossy().to_string()
}

/// O caminho de um item da lixeira local sem a pasta da rodada:
/// `<id>/.brisasync-rodada-1798067738113-0/sub/a.txt` → `<id>/sub/a.txt`.
pub(super) fn sem_a_rodada(relativo: &str) -> String {
    let mut partes: Vec<&str> = relativo.split('/').collect();
    if partes.len() > 2 && partes[1].starts_with(RODADA) {
        partes.remove(1);
    }
    partes.join("/")
}

// ----------------------------------------------------- o que a rodada copiou ---

/// O que uma cópia fez, lido das estatísticas do grupo dela enquanto corre. O
/// rclone guarda só uns cem itens por grupo, contando os apenas comparados: os
/// nomes são os que deu para ver, e o total vem da contagem dele.
#[derive(Debug, Default, Clone)]
pub(crate) struct Copia {
    nomes: Vec<String>,
    /// `None` = não deu para ler.
    pub total: Option<u64>,
    /// `None` = não deu para saber.
    bytes: Option<u64>,
    /// A lixeira da rodada já recebeu alguma versão.
    pub guardou: bool,
    /// Os arquivos que falharam, com o erro do rclone, até onde deu para ver.
    pub falhas: BTreeMap<String, String>,
    /// Quantos erros ele contou.
    pub erros: u64,
    /// Quantos arquivos ele viu dos dois lados e comparou.
    pub comparados: u64,
    /// Os que ele pulou por haver outro com o mesmo nome na origem.
    pub repetidos: Vec<String>,
}

impl Copia {
    #[cfg(test)]
    pub fn com_falha(nome: &str, erro: &str, guardou: bool) -> Self {
        Self {
            guardou,
            erros: 1,
            falhas: [(nome.to_string(), erro.to_string())].into(),
            ..Self::default()
        }
    }

    pub fn nomes(&self) -> &[String] {
        &self.nomes
    }

    fn anotar_nomes(&mut self, resposta: &Value) {
        let itens = resposta["transferred"].as_array();
        for item in itens.into_iter().flatten() {
            let Some(nome) = item["name"].as_str() else {
                continue;
            };
            let erro = item["error"].as_str().unwrap_or_default();
            if !erro.is_empty() {
                // Cancelado não é falha dele: a rodada foi parada.
                if !erro.contains("context canceled") && self.falhas.len() < LIMITE_DE_FALHAS {
                    self.falhas.insert(nome.to_string(), erro.to_string());
                }
                continue;
            }
            if item["what"] == "transferring"
                && item["checked"] == false
                && self.nomes.len() < LIMITE_DE_NOMES
                && !self.nomes.iter().any(|visto| visto == nome)
            {
                self.nomes.push(nome.to_string());
            }
        }
    }

    /// O maior visto: relida depois de descartada, a contagem do grupo é zero.
    fn anotar_total(&mut self, stats: &Value) {
        if let Some(total) = stats["transfers"].as_u64() {
            self.total = Some(total.max(self.total.unwrap_or(0)));
            self.erros = self.erros.max(stats["errors"].as_u64().unwrap_or(0));
            self.comparados = self.comparados.max(stats["checks"].as_u64().unwrap_or(0));
            // Uma simulação soma também o tamanho das versões que iriam para a
            // lixeira, sem dizer quanto: aí o tamanho fica desconhecido.
            let simulou_trocas = stats["renames"].as_u64() > stats["serverSideMoves"].as_u64();
            self.bytes = stats["bytes"].as_u64().filter(|_| !simulou_trocas);
        }
    }
}

/// Lê o andamento do `grupo`: os nomes e as contagens. Sem a trava das cópias:
/// são chamadas ao motor.
async fn ler_grupo(state: &AppState, geracao: u64, grupo: &str) -> (Option<Value>, Option<Value>) {
    let ler = |metodo: &'static str| async move {
        let params = json!({ "group": grupo });
        let resposta = state
            .rclone
            .call_na_geracao(geracao, metodo, params, PRAZO_DA_CONSULTA)
            .await;
        resposta.ok()
    };
    (ler("core/transferred").await, ler("core/stats").await)
}

/// Quantos nomes repetidos entram no aviso, no máximo.
const REPETIDOS_NO_AVISO: usize = 5;
/// Quanto a conferência deles pode levar ao todo.
const PRAZO_DOS_REPETIDOS: Duration = Duration::from_secs(20);

/// Os nomes que o motor pulou nesta rodada por haver outro igual na origem. O log
/// dele é um só: fica o que existe mesmo na origem dela, e só depois disso corta.
async fn repetidos_na_origem(state: &AppState, record: &JobRecord) -> Vec<String> {
    let nomes = state.rclone.repetidos_desde(record.started_at);
    if nomes.is_empty() {
        return nomes;
    }
    if record.modo == Modo::ParaNuvem {
        let raiz = PathBuf::from(&record.alvo.1);
        let conferir = fora_do_executor(move || {
            let existem = nomes
                .into_iter()
                .filter(|nome| std::fs::symlink_metadata(raiz.join(nome)).is_ok());
            existem.take(REPETIDOS_NO_AVISO).collect()
        });
        let conferidos = tokio::time::timeout(PRAZO_DA_CONSULTA, conferir).await;
        return conferidos.unwrap_or(Ok(Vec::new())).unwrap_or_default();
    }
    let mut existem = Vec::new();
    let conferir = async {
        for nome in nomes {
            let pedido = json!({ "fs": record.alvo.0, "remote": nome });
            let resposta = state
                .rclone
                .call("operations/stat", pedido, PRAZO_DA_CONSULTA);
            if resposta.await.is_ok_and(|r| !r["item"].is_null()) {
                existem.push(nome);
                if existem.len() == REPETIDOS_NO_AVISO {
                    break;
                }
            }
        }
    };
    // No prazo, vale o que já se achou.
    let _ = tokio::time::timeout(PRAZO_DOS_REPETIDOS, conferir).await;
    existem
}

/// Chamada a cada leitura da tarefa, pelo monitor ou por quem a parou. `None` =
/// não é um backup. Senão, se algo foi copiado (na dúvida, sim).
///
/// Com a tarefa terminada sem erro, tira a marca, antes de a pasta poder começar
/// outra rodada.
pub(crate) async fn anotar_tarefa(
    state: &AppState,
    (job_id, geracao): (u64, u64),
    status: &Value,
) -> Option<bool> {
    let record = state.registro_do_job(job_id, geracao).await?;
    if !record.modo.e_backup() {
        return None;
    }
    let terminou = status["finished"].as_bool() == Some(true);
    let grupo = status["group"].as_str().unwrap_or_default();
    let (nomes, stats) = ler_grupo(state, geracao, grupo).await;
    let contagem = |campo: &str| stats.as_ref().and_then(|stats| stats[campo].as_u64());
    let sem_erro = contagem("errors").unwrap_or(0) == 0;
    if let Some(lixeira) = &record.lixeira {
        if terminou && status["success"].as_bool() == Some(true) && sem_erro {
            tirar_marca(&state.dir, &record.profile_id, lixeira);
        } else if contagem("renames").unwrap_or(0) > 0 {
            let ja_anotou = state
                .copias
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&record.profile_id)
                .is_some_and(|copia| copia.guardou);
            if !ja_anotou {
                marcar_que_guardou(&state.dir, &record.profile_id, lixeira);
            }
        }
    }
    if let Some(stats) = stats.as_ref().filter(|_| terminou) {
        let tarefa = (job_id, geracao);
        crate::volume::contar_backup(state, tarefa, &record, stats, nomes.as_ref()).await;
    }
    let guardou = contagem("renames").unwrap_or(0) > 0;
    let ultimo_erro = stats
        .as_ref()
        .and_then(|stats| Some(stats["lastError"].as_str()?.to_string()));
    let repetidos = if terminou && !record.parada_pedida {
        repetidos_na_origem(state, &record).await
    } else {
        Vec::new()
    };
    // Uma cópia, para gravar em disco fora da trava.
    let copia = {
        let mut copias = state.copias.lock().unwrap_or_else(|e| e.into_inner());
        let copia = copias.entry(record.profile_id.clone()).or_default();
        copia.guardou |= guardou;
        copia.repetidos = repetidos;
        if let Some(nomes) = nomes {
            copia.anotar_nomes(&nomes);
        }
        if let Some(stats) = stats.filter(|_| terminou) {
            copia.anotar_total(&stats);
        }
        copia.clone()
    };
    let copiou = copia.total != Some(0);
    if let (true, false, Some(lixeira)) = (terminou, record.parada_pedida, record.lixeira) {
        let (dados, status) = (state.dir.clone(), status.clone());
        let anotar = fora_do_executor(move || {
            let fim = match status["success"].as_bool() == Some(true) {
                true if sem_erro => Fim::Limpo,
                true => Fim::Parcial(ultimo_erro.as_deref().unwrap_or_default()),
                false => Fim::Erro(status["error"].as_str().unwrap_or_default()),
            };
            let (id, raiz) = (&record.profile_id, &record.alvo.1);
            espera::anotar(&dados, id, &lixeira, &copia, fim, record.manual, raiz);
        });
        if let Err(erro) = anotar.await {
            eprintln!("backup: não foi possível anotar o fim da rodada: {erro}");
        }
    }
    Some(copiou)
}

/// O aviso que a rodada deixou para a pasta, se deixou: `(texto, código)`.
pub(crate) fn aviso_da_rodada(state: &AppState, record: &JobRecord) -> Option<(String, String)> {
    let lixeira = record.lixeira.as_ref().filter(|_| record.modo.e_backup())?;
    espera::aviso_da_rodada(&state.dir, &record.profile_id, lixeira)
}

/// As rodadas automáticas da pasta estão em espera, depois de uma falha?
pub(crate) fn em_espera(state: &AppState, record: &JobRecord) -> bool {
    record.modo.e_backup() && espera::pasta_em_espera(&state.dir, &record.profile_id)
}

/// O que a rodada copiou, para a atividade; some da memória. `None` = não é um
/// backup; `Some(None)` = o rclone disse que ela não copiou nada.
pub(crate) fn tirar_copia(state: &AppState, record: &JobRecord) -> Option<Option<RodadaPerdida>> {
    if !record.modo.e_backup() {
        return None;
    }
    let copia = state
        .copias
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&record.profile_id)
        .unwrap_or_default();
    if copia.total == Some(0) {
        return Some(None);
    }
    let acao = if record.modo == Modo::ParaNuvem {
        "sent"
    } else {
        "received"
    };
    let sem_nome = copia
        .total
        .unwrap_or(0)
        .saturating_sub(copia.nomes.len() as u64);
    let mut rodada = RodadaPerdida::default();
    if sem_nome > 0 {
        let quantos = u32::try_from(sem_nome).unwrap_or(u32::MAX);
        rodada.omitidos.insert(acao.to_string(), quantos);
    }
    rodada.files = copia
        .nomes
        .into_iter()
        .map(|name| FileChange {
            name,
            action: acao.to_string(),
        })
        .collect();
    Some(Some(rodada))
}

// ------------------------------------------------------------ copiar e devolver ---

/// Parâmetros da rodada. Sem `BackupDir` uma versão seria substituída sem ficar
/// guardada: ele nunca fica de fora. O rclone recusa, sem mexer em nada, uma
/// lixeira em outro lugar que não o do destino ou dentro dele.
pub(crate) fn parametros(profile: &Profile, filters: &[String], lixeira: &str) -> Value {
    let (nuvem, computador) = (profile.remote(), profile.local_path.clone());
    let (origem, destino) = if profile.modo == Modo::ParaNuvem {
        (computador, nuvem)
    } else {
        (nuvem, computador)
    };
    json!({
        "srcFs": origem,
        "dstFs": destino,
        "_async": true,
        "_filter": { "FilterRule": filters },
        // Com a fila padrão (10 mil), uma parada pegaria quase todas as versões
        // antigas já na lixeira e as novas ainda por copiar.
        "_config": { "BackupDir": lixeira, "MaxBacklog": 1 },
    })
}

/// Os primeiros `nomes`, e quantos faltam.
pub(super) fn alguns_nomes(nomes: &[String]) -> String {
    const MOSTRAR: usize = 3;
    let lista: Vec<String> = nomes
        .iter()
        .take(MOSTRAR)
        .map(|nome| format!("“{nome}”"))
        .collect();
    let lista = lista.join(", ");
    match nomes.len().saturating_sub(MOSTRAR) {
        0 => lista,
        mais => crate::idioma::escolhe(
            format!("{lista} e mais {mais}"),
            format!("{lista} and {mais} more"),
        ),
    }
}

/// As regras da cópia: antes das da pasta, as que tiram dela os links do destino,
/// se ele fica no computador. Devolve também os links a avisar.
async fn regras_com_links(
    profile: &Profile,
    filters: &[String],
) -> AppResult<(Vec<String>, Vec<String>)> {
    if profile.modo == Modo::ParaNuvem {
        return Ok((filters.to_vec(), Vec::new()));
    }
    let links = links::procurar(&profile.local_path, filters).await?;
    // O sinal de novo, em qualquer caixa que o disco tome pelo mesmo nome.
    let mut fora = vec![sinal::NOME.to_string()];
    fora.extend(links.todos);
    Ok((links::com_exclusoes(&fora, filters), links.avisar))
}

/// Se a última rodada não leu a origem toda, procura quais pastas não abrem: o
/// aviso desta diz todas. Sem resposta do disco, ele diz a que o motor disser.
async fn procurar_fechadas(state: &AppState, profile: &Profile, filters: &[String]) {
    let parcial = memoria::ler(&state.dir, &profile.id).parcial;
    let fechadas = if parcial && profile.modo == Modo::ParaNuvem {
        origem::pastas_fechadas(&profile.local_path, filters).await
    } else {
        Ok(Vec::new())
    };
    memoria::mudar(&state.dir, &profile.id, |memoria| {
        memoria.fechadas = fechadas.unwrap_or_default();
    });
}

/// Os arquivos que falharam e ficam fora desta rodada (ver `espera`).
async fn arquivos_em_espera(
    state: &AppState,
    profile: &Profile,
    manual: bool,
) -> AppResult<Vec<String>> {
    let (dados, id) = (state.dir.clone(), profile.id.clone());
    let origem = (profile.modo == Modo::ParaNuvem).then(|| PathBuf::from(&profile.local_path));
    let conferir =
        fora_do_executor(move || espera::de_fora(&dados, &id, origem.as_deref(), manual));
    tokio::time::timeout(PRAZO_DA_RECONFERENCIA, conferir)
        .await
        .map_err(|_| erro_pasta_local_sem_resposta(&profile.local_path))?
}

/// Conta na atividade quantos links ficaram de fora, só quando eles mudam.
async fn avisar_dos_links(state: &AppState, profile: &Profile, links: &[String]) {
    let aviso = links::aviso(&profile.local_path, links);
    let (dados, id, novo) = (state.dir.clone(), profile.id.clone(), aviso.clone());
    let mudou = fora_do_executor(move || {
        memoria::mudar(&dados, &id, |memoria| {
            std::mem::replace(&mut memoria.links, novo.clone()) != novo
        })
    })
    .await;
    if mudou.unwrap_or(false) && !aviso.is_empty() {
        state
            .push_activity(
                "info",
                crate::idioma::texto("Links fora do backup", "Links left out of the backup"),
                &aviso,
                Some(&profile.id),
            )
            .await;
    }
}

/// Uma cópia que não é rodada (prévia ou devolução), do pedido ao fim. Só com a
/// vez. `conferir` é consultada o tempo todo: no primeiro erro dela a tarefa é
/// parada. `remoto` é o lado da nuvem, para o volume do dia.
pub(super) async fn copiar_ate_o_fim<F, Fut>(
    state: &AppState,
    id: &str,
    remoto: &str,
    mut params: Value,
    conferir: F,
) -> AppResult<Copia>
where
    F: Fn() -> Fut,
    Fut: Future<Output = AppResult<()>>,
{
    let grupo = grupo_da_rodada(id, now_ms());
    params["_group"] = json!(grupo);
    let simula = params["_config"]["DryRun"] == true;
    let admissao = state.admissao.lock().await;
    conferir().await?;
    let geracao = state.rclone.geracao();
    let job = iniciar_tarefa(state, "sync/copy", params, &grupo, geracao)
        .await
        .map_err(|sem| sem.erro)?;
    drop(admissao);

    let mut copia = Copia::default();
    let mut do_fim = None;
    let mut falhas = 0;
    let fim = loop {
        if let Err(erro) = conferir().await {
            break Err(erro);
        }
        let resposta = state
            .rclone
            .call_na_geracao(
                geracao,
                "job/status",
                json!({ "jobid": job }),
                PRAZO_DA_CONSULTA,
            )
            .await;
        match resposta {
            Ok(status) => {
                falhas = 0;
                let terminou = status["finished"].as_bool() == Some(true);
                let (nomes, stats) = ler_grupo(state, geracao, &grupo).await;
                copia.anotar_nomes(&nomes.unwrap_or_default());
                if terminou {
                    copia.anotar_total(stats.as_ref().unwrap_or(&Value::Null));
                    do_fim = stats;
                    break Ok(status);
                }
            }
            Err(_) => {
                falhas += 1;
                let caiu = !state.rclone.is_running().await || geracao != state.rclone.geracao();
                if caiu || falhas > FALHAS_TOLERADAS {
                    break Err(erro_motor_parou());
                }
            }
        }
        tokio::time::sleep(PASSO_DA_FILA).await;
    };
    if fim.is_err() && !parar_simulacao(state, job, geracao).await && !simula {
        parar_devolucao_muda(state, id, (job, geracao)).await;
    }
    // Uma simulação conta como se copiasse.
    if !simula {
        crate::volume::contar_devolucao(state, (job, geracao), remoto, &grupo, do_fim).await;
    }
    state
        .rclone
        .descartar_estatisticas(Some(geracao), &grupo)
        .await;
    let status = fim?;
    if status["success"].as_bool() != Some(true) {
        let bruto = status["error"].as_str().unwrap_or_default();
        return Err(erro_do_motor(bruto));
    }
    Ok(copia)
}

/// Uma devolução que não confirmou a parada, solta, poderia escrever no meio da rodada
/// seguinte: reinicia o motor. Com um envio ou uma cópia em curso, que isso cortaria,
/// ela vira uma tarefa a parar: a fila espera por ela, e o monitor insiste e, se for o
/// caso, reinicia o motor depois (`soltar_motor_preso`).
async fn parar_devolucao_muda(state: &AppState, id: &str, (job, geracao): (u64, u64)) {
    // Sob a admissão, nenhuma transferência começa entre a conferência e o reinício.
    let _admissao = state.admissao.lock().await;
    if state
        .transferencias
        .load(std::sync::atomic::Ordering::SeqCst)
        == 0
    {
        state.rclone.stop_na_geracao(geracao).await;
        return;
    }
    let registro = JobRecord {
        profile_id: id.to_string(),
        profile_name: id.to_string(),
        started_at: now_ms(),
        resync: false,
        done: false,
        misses: 0,
        manual: false,
        filtros: String::new(),
        escritas_locais: None,
        parada_pedida: false,
        geracao,
        alvo: Default::default(),
        // Não é uma rodada: nada dela vai para a memória nem para a marca do backup.
        modo: Modo::DoisSentidos,
        lixeira: None,
    };
    // Sem `registrar_job`, que daria por atendida a rodada adiada da pasta.
    state.jobs.lock().await.insert(job, registro);
    state.pedir_parada(job, geracao).await;
}

// ----------------------------------------------------------------- a rodada ---

/// O que a rodada precisa e pode demorar a obter, lido antes da vez.
struct Pronta {
    profile: Profile,
    regras: Vec<String>,
    filters: Vec<String>,
    /// A pasta do computador não tinha nada; `None` = lados não conferidos,
    /// porque uma devolução pendente ainda vai mexer neles.
    local_vazio: Option<bool>,
}

/// A rodada de backup da pasta `id`, já reservada (`begin_start`), da fila ao
/// registro da tarefa. Libera a pasta ao sair.
pub(super) async fn iniciar(state: &AppState, id: &str, pedido: Pedido) -> AppResult<Snapshot> {
    // Não há exclusões a confirmar: é um pedido comum, que pode esperar na fila.
    let pedido = Pedido {
        confirmar_exclusoes: false,
        ..pedido
    };
    // Com uma devolução pendente segue até ela, que não gasta a lixeira.
    if deve_esperar(state, id, pedido) && matches!(ler_marca(&state.dir, id), Ok(None)) {
        state.end_start(id).await;
        return Err(espera::erro_em_espera());
    }
    let mut pode_refazer = true;
    loop {
        let (pronta, vez) =
            preparar_e_tomar_a_vez(state, id, pedido, || preparar(state, id, pedido)).await?;
        let resultado = disparar(state, id, pedido, pronta).await;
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

fn deve_esperar(state: &AppState, id: &str, pedido: Pedido) -> bool {
    !pedido.manual && espera::pasta_em_espera(&state.dir, id)
}

async fn preparar(state: &AppState, id: &str, pedido: Pedido) -> AppResult<Pronta> {
    conferir_espera(state, id, pedido).await?;
    let profile = perfil_sem_pausa(state, id).await?;
    if state.rclone.proxy_desatualizado().await {
        if let Some(_vez) = vez_livre(state).await {
            reiniciar_se_o_proxy_mudou(state).await;
        }
    }
    state.rclone.ensure().await?;
    state.rclone.sem_motor_anterior().await?;
    let preparo = async {
        validar_pasta_local_permitida(state, &profile.local_path).await?;
        conferir_computador(state, &profile, pedido).await?;
        conferir_sobreposicao(state, &profile).await?;
        let regras = state.settings.lock().await.ignore_rules.clone();
        let filters = regras_de_filtro_com(state, &profile, &regras).await?;
        let pendente = !matches!(ler_marca(&state.dir, id), Ok(None));
        let local_vazio = if pendente {
            None
        } else {
            Some(conferir_lados(state, &profile, &filters, pedido).await?)
        };
        AppResult::Ok((regras, filters, local_vazio))
    };
    let (regras, filters, local_vazio) =
        enquanto_o_pedido_vale(state, id, pedido, preparo).await??;
    Ok(Pronta {
        profile,
        regras,
        filters,
        local_vazio,
    })
}

/// A prévia de um backup da nuvem cuja pasta local ainda vai ser criada.
const PASTA_A_CRIAR: &str = "pasta_a_criar";

/// A pasta do computador existe, e é ela? O backup nunca a cria: ela nasce no
/// cadastro, e ausente (ou sem o `sinal`) quer dizer disco desconectado.
async fn conferir_computador(state: &AppState, profile: &Profile, pedido: Pedido) -> AppResult<()> {
    let pasta = PathBuf::from(&profile.local_path);
    let conferir = fora_do_executor(move || pasta_local_disponivel(&pasta, true));
    let disponivel = tokio::time::timeout(PRAZO_DA_RECONFERENCIA, conferir)
        .await
        .map_err(|_| erro_pasta_local_sem_resposta(&profile.local_path))??;
    // Importada e ainda desativada: a pasta nasce ao ligar (`perfis::editar_pasta`).
    if disponivel.is_err() && !profile.enabled && perfis::nunca_recebeu(state, profile) {
        return Err(erro_pasta_a_criar(&profile.local_path));
    }
    disponivel?;
    let posto_em = memoria::ler(&state.dir, &profile.id).sinal;
    if sinal::esperado(profile, &posto_em) && !pedido.force_resync {
        sinal::exigir(&profile.local_path, &profile.id).await?;
    }
    Ok(())
}

fn erro_pasta_a_criar(pasta: &str) -> AppError {
    AppError::com_codigo(
        PASTA_A_CRIAR,
        crate::idioma::escolhe(
            format!("a pasta {pasta} ainda não existe neste computador. Ela é criada quando você ativar esta pasta."),
            format!("the folder {pasta} does not exist on this computer yet. It is created when you enable this folder."),
        ),
    )
}

/// Sobreposição que só o provedor decide: `Docs` e `docs` são a mesma pasta no
/// OneDrive e no Dropbox. Ao abrir o app ele ainda não é conhecido
/// (`perfis::desativar_ao_abrir`).
async fn conferir_sobreposicao(state: &AppState, profile: &Profile) -> AppResult<()> {
    let provedor = provedor_da_conta(state, &profile.account).await;
    let (perfis, profile) = (state.profiles.lock().await.clone(), profile.clone());
    fora_do_executor(move || perfis::validar_ao_ligar(&perfis, &profile, provedor.as_deref()))
        .await?
}

async fn computador_vazio(profile: &Profile, filters: &[String]) -> AppResult<bool> {
    let (pasta, filtro) = (PathBuf::from(&profile.local_path), Filtro::novo(filters));
    fora_do_executor(move || contar_itens_locais_ate(1, &pasta, &filtro) == 0).await
}

/// Barra o que parece um disco desconectado: a origem que ficou vazia (nada
/// sumiria no destino, mas a pasta diria "em dia"). Fazer mesmo assim
/// (`Pedido::force_resync`) é escolha da pessoa, e fica gravada na pasta. Devolve
/// se a do computador está vazia. Para o destino há o `sinal`.
async fn conferir_lados(
    state: &AppState,
    profile: &Profile,
    filters: &[String],
    pedido: Pedido,
) -> AppResult<bool> {
    let insistir = pedido.force_resync;
    let local_vazio = computador_vazio(profile, filters).await?;
    let sobe = profile.modo == Modo::ParaNuvem;
    let ja_copiou = profile.last_sync.is_some();
    let aceito = insistir || profile.vazio_aceito;
    let origem_vazia = if sobe {
        if local_vazio && ja_copiou && !aceito && !nuvem_vazia(state, profile, filters).await? {
            return Err(erro_origem_vazia(sobe));
        }
        local_vazio
    } else {
        let vazia = match nuvem_vazia(state, profile, filters).await {
            Ok(vazia) => vazia,
            // A conferência falhou, mas a pessoa mandou seguir.
            Err(_) if insistir => return Ok(local_vazio),
            Err(erro) => return Err(erro),
        };
        if ja_copiou && vazia && !local_vazio && !aceito {
            return Err(erro_origem_vazia(sobe));
        }
        vazia
    };
    // Aceito com a origem vazia continua valendo; com arquivos nela, acaba.
    let vale = origem_vazia && aceito && ja_copiou;
    if vale != profile.vazio_aceito && !pedido.previa {
        state
            .editar_perfis(|perfis| {
                if let Some(guardado) = perfis.iter_mut().find(|p| p.id == profile.id) {
                    guardado.vazio_aceito = vale;
                }
                Ok(())
            })
            .await?;
    }
    Ok(local_vazio)
}

/// A pasta da nuvem não tem o que copiar? Ausente, é erro se for a origem.
async fn nuvem_vazia(state: &AppState, profile: &Profile, filters: &[String]) -> AppResult<bool> {
    let (conta, caminho) = (&profile.account, &profile.remote_path);
    match contar_itens_remotos(state, 1, conta, caminho, &Filtro::novo(filters)).await {
        Ok(itens) => Ok(itens == 0),
        Err(erro) if erro.message.contains("directory not found") => {
            if profile.modo == Modo::DaNuvem {
                return Err(erro_origem_ausente(profile));
            }
            Ok(true)
        }
        Err(mut erro) => {
            // A dica é a do botão dos dois sentidos.
            for dica in DICA_DE_RESSINCRONIZAR {
                erro.message = erro.message.replace(dica, "");
            }
            Err(erro)
        }
    }
}

fn erro_origem_ausente(profile: &Profile) -> AppError {
    let nuvem = profile.remote();
    AppError::com_codigo(
        "pasta_ausente",
        crate::idioma::escolhe(
            format!("a pasta {nuvem} não existe mais na nuvem. O backup não foi alterado."),
            format!(
                "the folder {nuvem} no longer exists in the cloud. The backup was not changed."
            ),
        ),
    )
}

fn erro_origem_vazia(sobe: bool) -> AppError {
    let mensagem = if sobe {
        crate::idioma::texto(
            "a pasta do computador está vazia (disco desconectado?). O backup na nuvem não foi alterado. Se o vazio for intencional, confirme em Pastas.",
            "the computer folder is empty (disk unplugged?). The cloud backup was not changed. If the empty folder is intentional, confirm it in Folders.",
        )
    } else {
        crate::idioma::texto(
            "a pasta da nuvem está vazia. O backup neste computador não foi alterado. Se o vazio for intencional, confirme em Pastas.",
            "the cloud folder is empty. The backup on this computer was not changed. If the empty folder is intentional, confirm it in Folders.",
        )
    };
    AppError::com_codigo(ORIGEM_VAZIA, mensagem)
}

/// A preparação ainda descreve a pasta?
async fn corresponde(state: &AppState, id: &str, pronta: &Pronta) -> AppResult<bool> {
    let agora = perfil_sem_pausa(state, id).await?;
    let regras = state.settings.lock().await.ignore_rules.clone();
    Ok(mesma_configuracao(&pronta.profile, &agora) && regras == pronta.regras)
}

/// Só com a vez e a pasta reservada. `None` = algo mudou desde o preparo.
async fn disparar(
    state: &AppState,
    id: &str,
    pedido: Pedido,
    pronta: Pronta,
) -> AppResult<Option<Snapshot>> {
    conferir_espera(state, id, pedido).await?;
    if !corresponde(state, id, &pronta).await? {
        return Ok(None);
    }
    reiniciar_se_o_proxy_mudou(state).await;
    state.rclone.ensure().await?;
    // Devolver o que já saiu do lugar não espera horário, bateria nem rede.
    let da_devolucao = Pedido {
        espera_condicoes: false,
        ..pedido
    };
    let conferir = || conferir_espera(state, id, da_devolucao);
    let devolveu = resolver_marca(state, &pronta.profile, pedido.force_resync, conferir).await?;
    if deve_esperar(state, id, pedido) {
        return Err(espera::erro_em_espera());
    }
    let Pronta {
        profile,
        regras,
        filters,
        local_vazio,
    } = pronta;
    // O preparo pode ter esperado muito na fila.
    let na_vez = async {
        conferir_computador(state, &profile, pedido).await?;
        match local_vazio {
            Some(antes) if !devolveu => {
                let agora = tokio::time::timeout(
                    PRAZO_DA_RECONFERENCIA,
                    computador_vazio(&profile, &filters),
                )
                .await
                .map_err(|_| erro_pasta_local_sem_resposta(&profile.local_path))??;
                AppResult::Ok(agora == antes || !agora)
            }
            _ => {
                let lados = conferir_lados(state, &profile, &filters, pedido);
                tokio::time::timeout(PRAZO_DOS_LADOS_NA_VEZ, lados)
                    .await
                    .map_err(|_| erro_pasta_local_sem_resposta(&profile.local_path))?
                    .map(|_| true)
            }
        }
    };
    if !enquanto_o_pedido_vale(state, id, pedido, na_vez).await?? {
        return Ok(None);
    }
    // Por último: um link novo que ela não veja passaria.
    let (com_links, links) =
        enquanto_o_pedido_vale(state, id, pedido, regras_com_links(&profile, &filters)).await??;
    avisar_dos_links(state, &profile, &links).await;
    let fechadas = procurar_fechadas(state, &profile, &filters);
    enquanto_o_pedido_vale(state, id, pedido, fechadas).await?;
    let em_espera = arquivos_em_espera(state, &profile, pedido.manual).await?;
    let regras_da_copia = links::com_exclusoes_do_motor(&em_espera, &com_links);
    let (bandwidth, _) = opcoes_da_rodada(state).await;
    aplicar_bwlimit(state, &bandwidth).await;

    let lixeira = lixeira_da_rodada(&state.dir, &profile);
    let grupo = grupo_da_rodada(&profile.id, now_ms());
    let mut params = parametros(&profile, &regras_da_copia, &lixeira);
    params["_group"] = json!(grupo);
    let marca = Marca {
        modo: profile.modo.clone(),
        nuvem: profile.remote(),
        computador: profile.local_path.clone(),
        lixeira: lixeira.clone(),
        grupo: grupo.clone(),
        guardou: false,
    };

    // Da última conferência ao registro da tarefa, ninguém grava a pasta nem
    // coleta as tarefas para pausar (ver `AppState::admissao`).
    let admissao = state.admissao.lock().await;
    conferir_admissao(state, &profile, &regras).await?;
    let (dados, pasta, do_computador) = (
        state.dir.clone(),
        profile.id.clone(),
        profile.modo == Modo::DaNuvem,
    );
    if do_computador {
        let (dados, id, raiz) = (dados.clone(), pasta.clone(), profile.local_path.clone());
        let criado = fora_do_executor(move || {
            sinal::criar(Path::new(&raiz), &id)?;
            memoria::mudar(&dados, &id, |memoria| memoria.sinal = raiz);
            std::io::Result::Ok(())
        });
        tokio::time::timeout(PRAZO_DA_RECONFERENCIA, criado)
            .await
            .map_err(|_| erro_pasta_local_sem_resposta(&profile.local_path))??
            .map_err(|erro| sinal::erro_ao_criar(&profile.local_path, &erro))?;
    }
    fora_do_executor(move || {
        if do_computador {
            // Sem onde guardar, nem começa. A da rodada nasce com o primeiro
            // arquivo; na nuvem, o rclone deixa no lugar o que não conseguir mover.
            std::fs::create_dir_all(dados.join("lixeira").join(&pasta))?;
        }
        gravar_marca(&dados, &pasta, &marca)
    })
    .await?
    .map_err(|erro| erro_sem_lixeira(&erro))?;

    let geracao = state.rclone.geracao();
    let iniciada_em = now_ms();
    if let Ok(mut copias) = state.copias.lock() {
        copias.remove(&profile.id);
    }
    let job_id = match iniciar_tarefa(state, "sync/copy", params, &grupo, geracao).await {
        Ok(job_id) => job_id,
        Err(sem) => {
            if sem.nada_rodou {
                tirar_marca(&state.dir, &profile.id, &lixeira);
            }
            return Err(sem.erro);
        }
    };
    let registro = JobRecord {
        profile_id: profile.id.clone(),
        profile_name: nome_na_atividade(&profile),
        started_at: iniciada_em,
        resync: false,
        done: false,
        misses: 0,
        manual: pedido.manual,
        filtros: texto_das_regras(&filters),
        escritas_locais: None,
        parada_pedida: false,
        geracao,
        alvo: (profile.remote(), profile.local_path.clone()),
        modo: profile.modo.clone(),
        lixeira: Some(lixeira),
    };
    let orfao = state.registrar_job(job_id, registro).await;
    drop(admissao);
    depois_do_registro(state, (job_id, geracao), orfao).await?;
    if !perfil_continua_igual(state, &profile).await {
        parar_tarefa_em(state, (job_id, geracao), PRAZO_DA_PARADA).await;
        return Err(erro_pasta_alterada());
    }

    if pedido.manual {
        let (nuvem, local) = (profile.remote(), &profile.local_path);
        let detalhe = if profile.modo == Modo::ParaNuvem {
            format!("{local} → {nuvem}")
        } else {
            format!("{nuvem} → {local}")
        };
        state
            .push_activity(
                "sync",
                crate::idioma::texto("Backup iniciado", "Backup started"),
                &detalhe,
                Some(&profile.id),
            )
            .await;
    }
    Ok(Some(snapshot(state).await))
}

fn erro_sem_lixeira(erro: &std::io::Error) -> AppError {
    AppError::new(crate::idioma::escolhe(
        format!("não foi possível preparar a lixeira que guarda as versões substituídas, então a cópia não começou e nada foi alterado. Confira o espaço em disco ({erro})"),
        format!("could not prepare the trash that keeps replaced versions, so the copy did not start and nothing was changed. Check the disk space ({erro})"),
    ))
}

// ------------------------------------------------------------------- prévia ---

/// O que a próxima rodada copiaria: a mesma cópia em simulação (`DryRun`), que o
/// rclone conta como se tivesse copiado. Só com a pasta reservada.
pub(super) async fn prever(state: &AppState, id: &str, pedido: Pedido) -> AppResult<Previa> {
    let pronta = preparar(state, id, pedido).await?;
    let _vez = tomar_a_vez(state, id, pedido).await?;
    if !corresponde(state, id, &pronta).await? {
        return Err(erro_pasta_alterada());
    }
    reiniciar_se_o_proxy_mudou(state).await;
    state.rclone.ensure().await?;
    let profile = &pronta.profile;
    let lixeira = lixeira_da_rodada(&state.dir, profile);
    let regras = enquanto_o_pedido_vale(
        state,
        id,
        pedido,
        regras_com_links(profile, &pronta.filters),
    );
    let (regras, _) = regras.await??;
    let mut params = parametros(profile, &regras, &lixeira);
    params["_config"]["DryRun"] = json!(true);
    let copia = copiar_ate_o_fim(state, id, &profile.remote(), params, || async {
        conferir_espera(state, id, pedido).await?;
        conferir_admissao(state, profile, &pronta.regras).await
    })
    .await?;
    let Some(total) = copia.total else {
        return Err(erro_motor_parou());
    };
    let grupo = Grupo {
        quantos: u32::try_from(total).unwrap_or(u32::MAX),
        bytes: copia.bytes,
        nomes: copia.nomes,
    };
    let mut previa = Previa {
        feita_em: now_ms(),
        ..Previa::default()
    };
    if profile.modo == Modo::ParaNuvem {
        previa.enviar = grupo;
    } else {
        previa.baixar = grupo;
    }
    Ok(previa)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn nomes_acumulam_sem_repetir_nem_contar_comparados() {
        let item = |nome: &str, o_que: &str, comparado: bool, erro: &str| json!({ "name": nome, "what": o_que, "checked": comparado, "error": erro });
        let mut copia = Copia::default();
        for _ in 0..2 {
            copia.anotar_nomes(&json!({ "transferred": [
                item("a", "transferring", false, ""),
                item("b", "checking", true, ""),
                item("c", "moving", true, ""),
                item("d", "transferring", false, "context canceled"),
            ]}));
        }
        copia.anotar_nomes(&json!({ "transferred": [item("e", "transferring", false, "")] }));
        copia.anotar_nomes(&Value::Null);
        assert_eq!(copia.nomes, ["a", "e"]);
        copia.anotar_total(&json!({ "transfers": 5, "bytes": 9 }));
        // Estatísticas já descartadas, ou que não vieram.
        copia.anotar_total(&json!({ "transfers": 0, "bytes": 0 }));
        copia.anotar_total(&Value::Null);
        assert_eq!(copia.total, Some(5));
    }

    #[test]
    fn rodadas_no_mesmo_instante_nao_dividem_a_lixeira() {
        let mut perfil: Profile = serde_json::from_value(json!({
            "id": "p", "account": "A", "remotePath": "Docs", "localPath": "/x",
            "enabled": true, "resyncNeeded": false, "modo": "paraNuvem"
        }))
        .unwrap();
        for modo in [Modo::ParaNuvem, Modo::DaNuvem] {
            perfil.modo = modo;
            let muitas: HashSet<String> = (0..500)
                .map(|_| lixeira_da_rodada(Path::new("/dados"), &perfil))
                .collect();
            assert_eq!(muitas.len(), 500);
        }
    }

    #[test]
    fn caminho_na_lista_sai_sem_a_rodada() {
        let rodada = format!("{RODADA}{}", new_id());
        assert_eq!(sem_a_rodada(&format!("p/{rodada}/s/a.txt")), "p/s/a.txt");
        for igual in ["p/s/a.txt", "p/a.txt", "a.txt", "p/s/.brisasync-rodada-1/a"] {
            assert_eq!(sem_a_rodada(igual), igual);
        }
    }
}

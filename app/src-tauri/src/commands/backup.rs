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
//! * uma `Marca` em disco, gravada antes de a rodada começar, só sai quando ela
//!   termina sem nenhum erro ou depois da devolução;
//! * a devolução copia da lixeira da rodada o que falta no destino, sem passar
//!   por cima de nada: logo que o motor fica livre e sempre antes da rodada
//!   seguinte da pasta. Sem ela a rodada não começa.
//!
//! **O que se aceita:** volta também o que a pessoa apagou do destino entre a
//! interrupção e a devolução. Um motor morto pode deixar um `.partial` no
//! destino, que o app não apaga.

use super::previa::{erro_do_motor, erro_motor_parou, parar_simulacao, Grupo, Previa};
use super::sincronia::*;
use super::{new_id, perfis, provedor_da_conta, snapshot, tipo_na_nuvem};
use crate::{
    error::{AppError, AppResult},
    filtro::Filtro,
    models::{now_ms, FileChange, Modo, Profile, Snapshot},
    state::{write_bytes, AppState, JobRecord, RodadaPerdida},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    future::Future,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

/// A origem ficou vazia (disco desconectado?) e o destino não.
pub(crate) const ORIGEM_VAZIA: &str = "origem_vazia";
/// A pasta do computador que recebe o backup ficou vazia: pode ser um disco
/// desmontado, e a rodada encheria o do sistema.
pub(crate) const DESTINO_VAZIO: &str = "destino_vazio";
/// O que a última rodada tirou do destino ainda não voltou para ele.
pub(crate) const DEVOLUCAO_PENDENTE: &str = "devolucao_pendente";

/// Nomes guardados por rodada; o total é sempre o de todos.
const LIMITE_DE_NOMES: usize = 80;
/// Falhas seguidas ao consultar a tarefa antes de desistir dela.
const FALHAS_TOLERADAS: u32 = 5;
const PRAZO_DA_CONSULTA: Duration = Duration::from_secs(5);
/// Quanto a remoção de uma pasta espera a vez e a devolução.
const PRAZO_ANTES_DE_REMOVER: Duration = Duration::from_secs(60);

/// Começo do nome da pasta de cada rodada na lixeira.
const RODADA: &str = ".brisasync-rodada-";

// ---------------------------------------------------------------- lixeira ---

/// A lixeira de uma rodada nova. Cada uma tem a sua: com uma só por dia, a
/// segunda troca do mesmo arquivo passaria por cima da primeira. Na nuvem fica
/// dentro da pasta do dia, que é por onde a limpeza de 30 dias vai.
fn lixeira_da_rodada(dados: &Path, profile: &Profile) -> String {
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

// ------------------------------------------------------------------ marca ---

/// Uma rodada que ainda pode dever arquivos ao destino.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Marca {
    modo: Modo,
    nuvem: String,
    computador: String,
    lixeira: String,
    /// Grupo da tarefa no motor (ver `grupo_da_rodada`).
    #[serde(default)]
    grupo: String,
}

impl Marca {
    fn destino(&self) -> &str {
        destino(&self.modo, &self.nuvem, &self.computador)
    }
}

fn destino<'a>(modo: &Modo, nuvem: &'a str, computador: &'a str) -> &'a str {
    if *modo == Modo::ParaNuvem {
        nuvem
    } else {
        computador
    }
}

fn pasta_das_marcas(dados: &Path) -> PathBuf {
    dados.join("devolucoes")
}

fn arquivo_da_marca(dados: &Path, id: &str) -> PathBuf {
    pasta_das_marcas(dados).join(format!("{id}.json"))
}

/// `None` = nada a devolver. Ilegível é erro, e não ausência: não dá para saber
/// o que falta no destino.
pub(crate) fn ler_marca(dados: &Path, id: &str) -> std::io::Result<Option<Marca>> {
    match std::fs::read(arquivo_da_marca(dados, id)) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(None),
        Err(erro) => Err(erro),
    }
}

fn gravar_marca(dados: &Path, id: &str, marca: &Marca) -> std::io::Result<()> {
    std::fs::create_dir_all(pasta_das_marcas(dados))?;
    write_bytes(&arquivo_da_marca(dados, id), &serde_json::to_vec(marca)?)
}

/// Tira a marca, se ainda for a da rodada que usou `lixeira`: quem conclui uma
/// rodada pode chegar depois de a seguinte ter gravado a dela.
fn tirar_marca(dados: &Path, id: &str, lixeira: &str) {
    if let Ok(Some(marca)) = ler_marca(dados, id) {
        if marca.lixeira == lixeira {
            apagar_marca(dados, id);
        }
    }
}

fn apagar_marca(dados: &Path, id: &str) {
    if let Err(erro) = std::fs::remove_file(arquivo_da_marca(dados, id)) {
        if erro.kind() != ErrorKind::NotFound {
            eprintln!("backup: não foi possível tirar a marca da rodada: {erro}");
        }
    }
}

/// As pastas com devolução pendente. `None` = marca ilegível.
fn marcas(dados: &Path) -> Vec<(String, Option<Marca>)> {
    let Ok(entradas) = std::fs::read_dir(pasta_das_marcas(dados)) else {
        return Vec::new();
    };
    entradas
        .flatten()
        .filter_map(|entrada| {
            let nome = entrada.file_name().to_string_lossy().to_string();
            let id = nome.strip_suffix(".json")?.to_string();
            let marca = ler_marca(dados, &id).ok().flatten();
            Some((id, marca))
        })
        .collect()
}

pub(super) fn pastas_com_devolucao(dados: &Path) -> Vec<String> {
    marcas(dados).into_iter().map(|(id, _)| id).collect()
}

/// Pastas da lixeira local de que ainda sai uma devolução: a limpeza não as toca.
pub(super) fn lixeiras_locais_pendentes(dados: &Path) -> Vec<PathBuf> {
    marcas(dados)
        .into_iter()
        .map(|(id, marca)| match marca {
            Some(marca) if marca.modo == Modo::DaNuvem => PathBuf::from(marca.lixeira),
            _ => dados.join("lixeira").join(id),
        })
        .collect()
}

/// A pasta de dia `base/dia` da lixeira da nuvem tem devolução pendente?
pub(super) fn dia_pendente(dados: &Path, conta: &str, base: &str, dia: &str) -> bool {
    let pasta = format!("{conta}:{base}/{dia}/");
    marcas(dados).into_iter().any(|(id, marca)| match marca {
        Some(marca) => marca.lixeira.starts_with(&pasta),
        None => base.ends_with(&format!("/{id}")),
    })
}

// ----------------------------------------------------- o que a rodada copiou ---

/// O que uma cópia fez, lido das estatísticas do grupo dela enquanto corre. O
/// rclone guarda só uns cem itens por grupo, contando os apenas comparados: os
/// nomes são os que deu para ver, e o total vem da contagem dele.
#[derive(Debug, Default)]
pub(crate) struct Copia {
    nomes: Vec<String>,
    /// `None` = não deu para ler.
    total: Option<u64>,
    /// `None` = não deu para saber.
    bytes: Option<u64>,
}

impl Copia {
    fn anotar_nomes(&mut self, resposta: &Value) {
        let itens = resposta["transferred"].as_array();
        for item in itens.into_iter().flatten() {
            if self.nomes.len() >= LIMITE_DE_NOMES {
                return;
            }
            let copiado = item["what"] == "transferring"
                && item["checked"] == false
                && item["error"].as_str().unwrap_or_default().is_empty();
            if let (true, Some(nome)) = (copiado, item["name"].as_str()) {
                if !self.nomes.iter().any(|visto| visto == nome) {
                    self.nomes.push(nome.to_string());
                }
            }
        }
    }

    /// O maior visto: relida depois de descartada, a contagem do grupo é zero.
    fn anotar_total(&mut self, stats: &Value) {
        if let Some(total) = stats["transfers"].as_u64() {
            self.total = Some(total.max(self.total.unwrap_or(0)));
            // Uma simulação soma também o tamanho das versões que iriam para a
            // lixeira, sem dizer quanto: aí o tamanho fica desconhecido.
            let simulou_trocas = stats["renames"].as_u64() > stats["serverSideMoves"].as_u64();
            self.bytes = stats["bytes"].as_u64().filter(|_| !simulou_trocas);
        }
    }
}

/// Lê o andamento do `grupo`: os nomes e, no fim, o total. Devolve os erros que
/// o rclone contou. Sem a trava das cópias: são chamadas ao motor.
async fn ler_grupo(
    state: &AppState,
    geracao: u64,
    grupo: &str,
    terminou: bool,
) -> (Option<Value>, Option<Value>) {
    let ler = |metodo: &'static str| async move {
        let params = json!({ "group": grupo });
        let resposta = state
            .rclone
            .call_na_geracao(geracao, metodo, params, PRAZO_DA_CONSULTA)
            .await;
        resposta.ok()
    };
    let nomes = ler("core/transferred").await;
    let total = if terminou {
        ler("core/stats").await
    } else {
        None
    };
    (nomes, total)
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
    let (nomes, stats) = ler_grupo(state, geracao, grupo, terminou).await;
    let sem_erro = stats
        .as_ref()
        .is_none_or(|stats| stats["errors"].as_u64().unwrap_or(0) == 0);
    if terminou && status["success"].as_bool() == Some(true) && sem_erro {
        if let Some(lixeira) = &record.lixeira {
            tirar_marca(&state.dir, &record.profile_id, lixeira);
        }
    }
    let mut copias = state.copias.lock().unwrap_or_else(|e| e.into_inner());
    let copia = copias.entry(record.profile_id).or_default();
    if let Some(nomes) = nomes {
        copia.anotar_nomes(&nomes);
    }
    if let Some(stats) = stats {
        copia.anotar_total(&stats);
    }
    Some(copia.total != Some(0))
}

/// O que a rodada copiou, para a atividade; some da memória. `None` = não é um
/// backup.
pub(crate) fn tirar_copia(state: &AppState, record: &JobRecord) -> Option<RodadaPerdida> {
    if !record.modo.e_backup() {
        return None;
    }
    let copia = state
        .copias
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&record.profile_id)
        .unwrap_or_default();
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
    Some(rodada)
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

/// Uma cópia que não é rodada (prévia ou devolução), do pedido ao fim. Só com a
/// vez. `conferir` é consultada o tempo todo: no primeiro erro dela a tarefa é
/// parada.
async fn copiar_ate_o_fim<F, Fut>(
    state: &AppState,
    id: &str,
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
                let (nomes, stats) = ler_grupo(state, geracao, &grupo, terminou).await;
                copia.anotar_nomes(&nomes.unwrap_or_default());
                copia.anotar_total(&stats.unwrap_or_default());
                if terminou {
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
        // Solta, uma devolução poderia escrever no meio da rodada seguinte.
        state.rclone.stop_na_geracao(geracao).await;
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

/// Copia de volta ao destino o que a rodada da `marca` tirou e não repôs, e tira
/// a marca. Só com a vez e a pasta reservada. Sem filtros (o que foi tirado
/// passou por eles) e sem tocar no que já está lá.
async fn devolver<F, Fut>(state: &AppState, id: &str, marca: &Marca, conferir: F) -> AppResult<()>
where
    F: Fn() -> Fut,
    Fut: Future<Output = AppResult<()>>,
{
    conferir().await?;
    state.rclone.ensure().await?;
    // O motor não confirmou o começo dela (`RODADA_INCERTA`) e ela pode estar
    // copiando ainda, sem registro.
    let geracao = state.rclone.geracao();
    if let Some(job) = procurar_rodada_do_grupo(state, &marca.grupo, geracao).await? {
        if !parar_simulacao(state, job, geracao).await {
            return Err(erro_motor_parou());
        }
    }
    let existe = if marca.modo == Modo::ParaNuvem {
        let (conta, caminho) = marca.lixeira.split_once(':').unwrap_or_default();
        tipo_na_nuvem(state, &format!("{conta}:"), caminho)
            .await?
            .is_some()
    } else {
        let (pasta, lixeira) = (
            PathBuf::from(&marca.computador),
            PathBuf::from(&marca.lixeira),
        );
        let no_disco = fora_do_executor(move || {
            // Disco desmontado: a cópia criaria a pasta no do sistema.
            pasta_local_disponivel(&pasta, true)?;
            AppResult::Ok(lixeira.try_exists()?)
        });
        tokio::time::timeout(PRAZO_DA_RECONFERENCIA, no_disco)
            .await
            .map_err(|_| erro_pasta_local_sem_resposta(&marca.computador))???
    };
    // Sem lixeira da rodada, ela não tirou nada.
    if existe {
        let params = json!({
            "srcFs": marca.lixeira,
            "dstFs": marca.destino(),
            "_async": true,
            "_config": { "IgnoreExisting": true },
        });
        let copia = copiar_ate_o_fim(state, id, params, conferir).await?;
        let voltaram = copia.total.unwrap_or(0);
        if voltaram > 0 {
            state
                .push_activity(
                    "info",
                    crate::idioma::texto("Versões devolvidas", "Versions put back"),
                    &crate::idioma::escolhe(
                        format!("A última cópia parou no meio. {voltaram} arquivo(s) que ela ainda não tinha trocado voltaram para {}.", marca.destino()),
                        format!("The last copy stopped midway. {voltaram} file(s) it had not replaced yet were put back in {}.", marca.destino()),
                    ),
                    Some(id),
                )
                .await;
        }
    }
    tirar_marca(&state.dir, id, &marca.lixeira);
    Ok(())
}

fn erro_marca_ilegivel(erro: &std::io::Error) -> AppError {
    AppError::com_codigo(
        DEVOLUCAO_PENDENTE,
        crate::idioma::escolhe(
            format!("a última cópia desta pasta não terminou, e o registro dela não se deixa ler ({erro}). Para não perder nada, a cópia não começou. Remova a pasta e adicione de novo; as versões anteriores estão na lixeira."),
            format!("this folder's last copy did not finish, and its record can't be read ({erro}). To avoid losing anything, the copy did not start. Remove the folder and add it again; the previous versions are in the trash."),
        ),
    )
}

/// Resolve a marca pendente da pasta, se houver, antes de uma rodada dela.
/// `false` = não havia. Erro = a rodada não pode começar.
async fn resolver_marca<F, Fut>(state: &AppState, profile: &Profile, conferir: F) -> AppResult<bool>
where
    F: Fn() -> Fut,
    Fut: Future<Output = AppResult<()>>,
{
    let id = &profile.id;
    let Some(marca) = ler_marca(&state.dir, id).map_err(|e| erro_marca_ilegivel(&e))? else {
        return Ok(false);
    };
    let Err(erro) = devolver(state, id, &marca, &conferir).await else {
        return Ok(true);
    };
    // Pausa, pasta desativada, cancelamento: não é a devolução que falhou.
    conferir().await?;
    let atual = destino(&profile.modo, &profile.remote(), &profile.local_path).to_string();
    if marca.destino() != atual && !crate::retry::is_transient(&erro.message) {
        // A pasta já aponta para outro lugar, e o antigo pode nem existir mais:
        // não a prende nele.
        avisar_que_ficou_na_lixeira(state, id, &marca, &erro).await;
        tirar_marca(&state.dir, id, &marca.lixeira);
        return Ok(true);
    }
    let destino = marca.destino();
    Err(AppError::com_codigo(
        DEVOLUCAO_PENDENTE,
        crate::idioma::escolhe(
            format!("a última cópia parou no meio e algumas versões ainda não voltaram para {destino}. Elas estão guardadas na lixeira; a próxima cópia só começa depois de devolvê-las: {erro}"),
            format!("the last copy stopped midway and some versions are not back in {destino} yet. They are safe in the trash; the next copy only starts after putting them back: {erro}"),
        ),
    ))
}

async fn avisar_que_ficou_na_lixeira(state: &AppState, id: &str, marca: &Marca, erro: &AppError) {
    let destino = marca.destino();
    state
        .push_activity(
            "error",
            crate::idioma::texto(
                "Versões guardadas na lixeira",
                "Versions kept in the trash",
            ),
            &crate::idioma::escolhe(
                format!("A última cópia para {destino} parou no meio, e não deu para devolver as versões anteriores de alguns arquivos ({erro}). Elas ficam na lixeira por 30 dias."),
                format!("The last copy to {destino} stopped midway, and the previous versions of some files could not be put back ({erro}). They stay in the trash for 30 days."),
            ),
            Some(id),
        )
        .await;
}

/// Lixeiras cuja devolução já foi tentada fora de uma rodada: uma vez cada. A
/// rodada seguinte da pasta tenta de novo.
static TENTADAS: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn ja_tentada(lixeira: &str) -> bool {
    let tentadas = TENTADAS.lock().unwrap_or_else(|e| e.into_inner());
    tentadas.as_ref().is_some_and(|t| t.contains(lixeira))
}

/// As devoluções que ainda não foram tentadas.
fn a_tentar(state: &AppState) -> Vec<(String, Marca)> {
    marcas(&state.dir)
        .into_iter()
        .filter_map(|(id, marca)| Some((id, marca?)))
        .filter(|(_, marca)| !ja_tentada(&marca.lixeira))
        .collect()
}

pub(crate) fn ha_devolucao_a_tentar(state: &AppState) -> bool {
    !a_tentar(state).is_empty()
}

/// Devolve o que as rodadas interrompidas tiraram, se nada mais estiver
/// rodando. Pausado ou saindo, fica para depois. `true` = algo mudou na tela.
pub(crate) async fn devolver_em_segundo_plano(state: &AppState) -> bool {
    let conferir = || async {
        if rodadas_suspensas(state) {
            return Err(erro_pausada());
        }
        Ok(())
    };
    let mut mudou = false;
    for (id, marca) in a_tentar(state) {
        if conferir().await.is_err() {
            break;
        }
        let Some(vez) = vez_livre(state).await else {
            break;
        };
        if !state.begin_start(&id).await {
            continue;
        }
        // Uma rodada pode ter passado na frente e trocado a marca.
        let resultado = if ler_marca(&state.dir, &id).ok().flatten().as_ref() == Some(&marca) {
            devolver(state, &id, &marca, conferir).await
        } else {
            Ok(())
        };
        state.end_start(&id).await;
        drop(vez);
        if conferir().await.is_err() {
            break;
        }
        TENTADAS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashSet::new)
            .insert(marca.lixeira.clone());
        mudou = true;
        if let Err(erro) = resultado {
            registrar_falha_de_inicio(
                state,
                &id,
                "Versões ainda não devolvidas",
                "Versions not put back yet",
                &erro.message,
                &erro.message,
            )
            .await;
        }
    }
    mudou
}

/// A pasta vai ser removida: devolve o que ela deve ao destino, com prazo e
/// mesmo com o app pausado. Se não der, avisa onde as versões ficaram.
pub(super) async fn devolver_ou_avisar(state: &AppState, id: &str) {
    if matches!(ler_marca(&state.dir, id), Ok(None)) {
        return;
    }
    let limite = tokio::time::Instant::now() + PRAZO_ANTES_DE_REMOVER;
    let conferir = || async move {
        if tokio::time::Instant::now() < limite {
            return Ok(());
        }
        Err(AppError::new(crate::idioma::texto(
            "a devolução demorou demais",
            "putting them back took too long",
        )))
    };
    let resultado = async {
        let _vez = loop {
            conferir().await?;
            if let Some(vez) = vez_livre(state).await {
                if state.begin_start(id).await {
                    break vez;
                }
            }
            tokio::time::sleep(PASSO_DA_FILA).await;
        };
        // Relida com a pasta reservada: uma rodada pode ter terminado limpa.
        let feito = match ler_marca(&state.dir, id) {
            Ok(Some(marca)) => devolver(state, id, &marca, conferir).await,
            Ok(None) => Ok(()),
            Err(erro) => Err(erro_marca_ilegivel(&erro)),
        };
        state.end_start(id).await;
        feito
    }
    .await;
    if let Err(erro) = resultado {
        let marca = ler_marca(&state.dir, id).ok().flatten();
        let marca = match marca {
            Some(marca) => marca,
            None => Marca {
                modo: Modo::DaNuvem,
                nuvem: String::new(),
                computador: id.to_string(),
                lixeira: String::new(),
                grupo: String::new(),
            },
        };
        avisar_que_ficou_na_lixeira(state, id, &marca, &erro).await;
    }
    apagar_marca(&state.dir, id);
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

async fn preparar(state: &AppState, id: &str, pedido: Pedido) -> AppResult<Pronta> {
    conferir_espera(state, id, pedido).await?;
    let profile = perfil_sem_pausa(state, id).await?;
    if state.rclone.proxy_desatualizado().await {
        if let Some(_vez) = vez_livre(state).await {
            reiniciar_se_o_proxy_mudou(state).await;
        }
    }
    state.rclone.ensure().await?;
    let preparo = async {
        validar_pasta_local_permitida(state, &profile.local_path).await?;
        conferir_computador(&profile).await?;
        conferir_sobreposicao(state, &profile).await?;
        let regras = state.settings.lock().await.ignore_rules.clone();
        let filters = regras_de_filtro_com(state, &profile, &regras).await?;
        let pendente = !matches!(ler_marca(&state.dir, id), Ok(None));
        let local_vazio = if pendente {
            None
        } else {
            Some(conferir_lados(state, &profile, &filters, pedido.force_resync).await?)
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

/// A pasta do computador existe? O backup nunca a cria: ela nasce no cadastro, e
/// ausente quer dizer disco desconectado.
async fn conferir_computador(profile: &Profile) -> AppResult<()> {
    let pasta = PathBuf::from(&profile.local_path);
    let conferir = fora_do_executor(move || pasta_local_disponivel(&pasta, true));
    tokio::time::timeout(PRAZO_DA_RECONFERENCIA, conferir)
        .await
        .map_err(|_| erro_pasta_local_sem_resposta(&profile.local_path))??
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
/// sumiria no destino, mas a pasta diria "em dia") e a pasta do computador vazia
/// num backup que já foi feito, que encheria o disco do sistema. `insistir` =
/// Ressincronizar, a escolha da pessoa. Devolve se a do computador está vazia.
async fn conferir_lados(
    state: &AppState,
    profile: &Profile,
    filters: &[String],
    insistir: bool,
) -> AppResult<bool> {
    let local_vazio = computador_vazio(profile, filters).await?;
    let sobe = profile.modo == Modo::ParaNuvem;
    let ja_copiou = profile.last_sync.is_some();
    if insistir || (sobe && !(local_vazio && ja_copiou)) {
        return Ok(local_vazio);
    }
    let (conta, caminho) = (&profile.account, &profile.remote_path);
    let na_nuvem = contar_itens_remotos(state, 1, conta, caminho, &Filtro::novo(filters)).await;
    let nuvem_vazia = match na_nuvem {
        Ok(itens) => itens == 0,
        Err(erro) if erro.message.contains("directory not found") => {
            if !sobe {
                return Err(erro_origem_ausente(profile));
            }
            true
        }
        Err(erro) => return Err(erro),
    };
    if !ja_copiou || local_vazio == nuvem_vazia {
        return Ok(local_vazio);
    }
    if sobe || nuvem_vazia {
        return Err(erro_origem_vazia(sobe));
    }
    if local_vazio {
        return Err(erro_destino_vazio(&profile.local_path));
    }
    Ok(false)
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
            "a pasta do computador está vazia (disco desconectado?). O backup na nuvem não foi alterado. Se o vazio for intencional, escolha Ressincronizar.",
            "the computer folder is empty (disk unplugged?). The cloud backup was not changed. If the empty folder is intentional, choose Resync.",
        )
    } else {
        crate::idioma::texto(
            "a pasta da nuvem está vazia. O backup neste computador não foi alterado. Se o vazio for intencional, escolha Ressincronizar.",
            "the cloud folder is empty. The backup on this computer was not changed. If the empty folder is intentional, choose Resync.",
        )
    };
    AppError::com_codigo(ORIGEM_VAZIA, mensagem)
}

fn erro_destino_vazio(pasta: &str) -> AppError {
    AppError::com_codigo(
        DESTINO_VAZIO,
        crate::idioma::escolhe(
            format!("a pasta {pasta}, que guarda o backup, está vazia (disco desconectado?). Nada foi baixado. Para baixar tudo de novo, escolha Ressincronizar."),
            format!("the folder {pasta}, which holds the backup, is empty (disk unplugged?). Nothing was downloaded. To download everything again, choose Resync."),
        ),
    )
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
    let conferir = || conferir_espera(state, id, pedido);
    let devolveu = resolver_marca(state, &pronta.profile, conferir).await?;
    let Pronta {
        profile,
        regras,
        filters,
        local_vazio,
    } = pronta;
    // O preparo pode ter esperado muito na fila.
    let na_vez = async {
        conferir_computador(&profile).await?;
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
            _ => conferir_lados(state, &profile, &filters, pedido.force_resync)
                .await
                .map(|_| true),
        }
    };
    if !enquanto_o_pedido_vale(state, id, pedido, na_vez).await?? {
        return Ok(None);
    }
    let (bandwidth, _) = opcoes_da_rodada(state).await;
    aplicar_bwlimit(state, &bandwidth).await;

    let lixeira = lixeira_da_rodada(&state.dir, &profile);
    let grupo = grupo_da_rodada(&profile.id, now_ms());
    let mut params = parametros(&profile, &filters, &lixeira);
    params["_group"] = json!(grupo);
    let marca = Marca {
        modo: profile.modo.clone(),
        nuvem: profile.remote(),
        computador: profile.local_path.clone(),
        lixeira: lixeira.clone(),
        grupo: grupo.clone(),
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
        started_at: now_ms(),
        resync: false,
        done: false,
        misses: 0,
        manual: pedido.manual,
        filtros: filters.join("\n"),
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
    let mut params = parametros(profile, &pronta.filters, &lixeira);
    params["_config"]["DryRun"] = json!(true);
    let copia = copiar_ate_o_fim(state, id, params, || async {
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

    #[test]
    fn marca_de_outra_rodada_nao_sai() {
        let dados = std::env::temp_dir().join(format!("brisasync-marca-{}", new_id()));
        let marca = Marca {
            modo: Modo::ParaNuvem,
            nuvem: "A:Docs".into(),
            computador: "/x".into(),
            lixeira: "A:.brisasync-lixeira/p/2026-12-23/r2".into(),
            grupo: String::new(),
        };
        gravar_marca(&dados, "p", &marca).unwrap();
        tirar_marca(&dados, "p", "A:.brisasync-lixeira/p/2026-12-23/r1");
        assert_eq!(ler_marca(&dados, "p").unwrap(), Some(marca.clone()));
        assert!(dia_pendente(
            &dados,
            "A",
            ".brisasync-lixeira/p",
            "2026-12-23"
        ));
        assert!(!dia_pendente(
            &dados,
            "B",
            ".brisasync-lixeira/p",
            "2026-12-23"
        ));
        assert!(!dia_pendente(
            &dados,
            "A",
            ".brisasync-lixeira/p",
            "2026-12-22"
        ));
        tirar_marca(&dados, "p", &marca.lixeira);
        assert_eq!(ler_marca(&dados, "p").unwrap(), None);
        let _ = std::fs::remove_dir_all(&dados);
    }
}

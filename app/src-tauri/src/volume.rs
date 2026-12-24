//! Volume de dados por dia: quanto o app copiou, de que conta, e quantos arquivos
//! foram em cada sentido. É só um registro para a Visão geral: nada aqui pode
//! atrasar nem mudar o resultado de uma rodada; sem conseguir ler ou gravar, conta
//! zero e segue.
//!
//! O número vem do `core/stats` do grupo da tarefa, lido uma vez no fim dela e
//! antes do descarte. Medido no rclone 1.75.2:
//! - cópia comum: `bytes` e `transfers` exatos, também na rodada que falhou ou foi
//!   parada (vale o pedaço que passou) e na cópia em partes;
//! - feita dentro da nuvem: entra em `bytes` e `transfers`, e também em
//!   `serverSideCopyBytes`: sai da conta;
//! - versão antiga movida para a lixeira: só em `serverSideMoveBytes`, não em
//!   `bytes`; já a renomeada num conflito, ou por `operations/movefile`, entra nos
//!   dois (ver `medir`);
//! - simulação (`dryRun`): conta como se tivesse copiado; por isso a prévia nunca
//!   chega aqui;
//! - bytes por sentido: o bisync não separa.

use crate::login_comum::data_civil;
use crate::models::now_ms;
use crate::monitor::texto::{
    alvo_da_acao, cada_mudanca, linha_de_um_lado, mensagem_da_linha, sem_cores,
};
use crate::state::{read_json, write_json, AppState, JobRecord};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const ARQUIVO: &str = "volume.json";
const DIAS_GUARDADOS: usize = 90;
/// Um dia só envelhece por causa dos que vieram até um ano depois dele: a data de
/// um relógio errado, anos à frente, não expulsa os outros.
const ALCANCE_EM_DIAS: i64 = 366;
/// Teto do arquivo, para um relógio que muda a cada vez.
const DIAS_NO_ARQUIVO: usize = DIAS_GUARDADOS * 4;
/// Quantas tarefas já contadas lembrar: as leituras repetidas de uma tarefa vêm
/// logo em seguida.
const TAREFAS_LEMBRADAS: usize = 64;
/// Curto: a leitura fica no caminho do fim da rodada.
pub(crate) const PRAZO_DA_LEITURA: Duration = Duration::from_millis(500);

/// O que uma conta copiou num dia.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Valores {
    bytes: u64,
    enviados: u32,
    recebidos: u32,
}

/// Por dia (`AAAA-MM-DD`, na data do computador) e, dentro dele, por conta.
pub type Dias = BTreeMap<String, BTreeMap<String, Valores>>;

/// Uma conta num dia, para a tela.
#[derive(Debug, Clone, Serialize)]
pub struct DiaDeVolume {
    dia: String,
    conta: String,
    bytes: u64,
    enviados: u32,
    recebidos: u32,
}

/// Para onde foram os arquivos de uma cópia da aba Arquivos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Sentido {
    Envio,
    Recebimento,
    /// Dentro da própria nuvem, ou de volta da lixeira.
    Nenhum,
}

// ------------------------------------------------------------------ os dias ---

/// Soma ao dia e à conta, e tira os dias que passaram de `DIAS_GUARDADOS`.
pub fn somar(dias: &mut Dias, dia: &str, conta: &str, bytes: u64, enviados: u32, recebidos: u32) {
    if (bytes == 0 && enviados == 0 && recebidos == 0) || numero_do_dia(dia).is_none() {
        return;
    }
    let contas = dias.entry(dia.to_string()).or_default();
    let valores = contas.entry(conta.to_string()).or_default();
    valores.bytes = valores.bytes.saturating_add(bytes);
    valores.enviados = valores.enviados.saturating_add(enviados);
    valores.recebidos = valores.recebidos.saturating_add(recebidos);
    podar(dias);
}

fn podar(dias: &mut Dias) {
    if dias.len() <= DIAS_GUARDADOS {
        return;
    }
    let numeros: Vec<i64> = dias.keys().filter_map(|dia| numero_do_dia(dia)).collect();
    for (n, numero) in numeros.iter().enumerate() {
        let depois = numeros.get(n + DIAS_GUARDADOS);
        if depois.is_some_and(|depois| depois - numero <= ALCANCE_EM_DIAS) {
            dias.remove(&nome_do_dia(*numero));
        }
    }
    while dias.len() > DIAS_NO_ARQUIVO {
        dias.pop_first();
    }
}

fn nome_do_dia(numero: i64) -> String {
    let (ano, mes, dia) = data_civil(numero);
    format!("{ano:04}-{mes:02}-{dia:02}")
}

/// `AAAA-MM-DD` em dias desde 1970. `None` = não é uma data.
fn numero_do_dia(nome: &str) -> Option<i64> {
    let mut partes = nome.splitn(3, '-').map(|parte| parte.parse::<i64>().ok());
    let (ano, mes, dia) = (partes.next()??, partes.next()??, partes.next()??);
    if !(0..=9999).contains(&ano) || !(1..=12).contains(&mes) || !(1..=31).contains(&dia) {
        return None;
    }
    // O inverso de `data_civil`: o ano começa em março.
    let (ano, mes) = if mes > 2 {
        (ano, mes - 3)
    } else {
        (ano - 1, mes + 9)
    };
    let numero = ano * 365 + ano.div_euclid(4) - ano.div_euclid(100)
        + ano.div_euclid(400)
        + (153 * mes + 2) / 5
        + dia
        - 719_469;
    (nome_do_dia(numero) == nome).then_some(numero)
}

/// A data do computador agora.
fn hoje() -> String {
    dia_local_em((now_ms() / 1000) as i64)
}

fn dia_local_em(segundos: i64) -> String {
    match data_local(segundos) {
        Some((ano, mes, dia)) => format!("{ano:04}-{mes:02}-{dia:02}"),
        // Sem o fuso, a data de Greenwich ainda separa os dias.
        None => nome_do_dia(segundos.div_euclid(86_400)),
    }
}

/// O `std` não sabe o fuso, e uma dependência nova mudaria o `Cargo.lock`.
#[cfg(unix)]
fn data_local(segundos: i64) -> Option<(i64, u32, u32)> {
    use std::ffi::{c_int, c_long};

    /// `struct tm`: estes campos são os primeiros em todo Unix; a folga passa do
    /// que cada sistema põe depois.
    #[repr(C)]
    #[derive(Default)]
    struct Tm {
        segundo: c_int,
        minuto: c_int,
        hora: c_int,
        dia: c_int,
        mes: c_int,
        ano: c_int,
        folga: [c_long; 12],
    }
    extern "C" {
        fn tzset();
        fn localtime_r(tempo: *const c_long, saida: *mut Tm) -> *mut Tm;
    }
    let tempo = c_long::try_from(segundos).ok()?;
    let mut tm = Tm::default();
    // SAFETY: os dois ponteiros são de variáveis vivas, e `Tm` é maior que o
    // `struct tm`. `tzset` antes: o fuso pode ter mudado com o app aberto.
    let lido = unsafe {
        tzset();
        !localtime_r(&tempo, &mut tm).is_null()
    };
    let (mes, dia) = (u32::try_from(tm.mes).ok()?, u32::try_from(tm.dia).ok()?);
    lido.then(|| (i64::from(tm.ano) + 1900, mes + 1, dia))
}

#[cfg(windows)]
fn data_local(segundos: i64) -> Option<(i64, u32, u32)> {
    /// `SYSTEMTIME`.
    #[repr(C)]
    #[derive(Default)]
    struct Data {
        ano: u16,
        mes: u16,
        dia_da_semana: u16,
        dia: u16,
        hora: u16,
        minuto: u16,
        segundo: u16,
        milesimo: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn FileTimeToSystemTime(arquivo: *const u64, saida: *mut Data) -> i32;
        fn SystemTimeToTzSpecificLocalTime(
            fuso: *const std::ffi::c_void,
            universal: *const Data,
            local: *mut Data,
        ) -> i32;
    }
    // `FILETIME`: centenas de nanossegundos desde 1601.
    let arquivo = u64::try_from(segundos.checked_add(11_644_473_600)?)
        .ok()?
        .checked_mul(10_000_000)?;
    let (mut universal, mut local) = (Data::default(), Data::default());
    // SAFETY: ponteiros de variáveis vivas; fuso nulo é o do computador.
    let lido = unsafe {
        FileTimeToSystemTime(&arquivo, &mut universal) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &universal, &mut local) != 0
    };
    lido.then(|| (local.ano.into(), local.mes.into(), local.dia.into()))
}

// ----------------------------------------------------------- o que se guarda ---

#[derive(Default)]
struct Guardado {
    dias: Dias,
    contadas: VecDeque<(u64, u64)>,
    por_gravar: bool,
}

pub struct Volume {
    caminho: PathBuf,
    /// O arquivo existe mas não abriu: gravar apagaria o que há nele.
    ilegivel: bool,
    guardado: Mutex<Guardado>,
    /// Uma gravação por vez, para a mais nova não ser coberta pela anterior.
    gravacao: Mutex<()>,
}

impl Volume {
    /// Com o aviso para a atividade, se o arquivo estava ilegível.
    pub fn abrir(dir: &Path) -> (Self, Option<String>) {
        let caminho = dir.join(ARQUIVO);
        let (dias, aviso) = read_json::<Dias>(&caminho);
        let ilegivel = dias.is_none() && aviso.is_some() && caminho.exists();
        let mut dias = dias.unwrap_or_default();
        dias.retain(|dia, _| numero_do_dia(dia).is_some());
        let volume = Self {
            caminho,
            ilegivel,
            guardado: Mutex::new(Guardado {
                dias,
                ..Guardado::default()
            }),
            gravacao: Mutex::new(()),
        };
        (volume, aviso)
    }

    fn guardado(&self) -> MutexGuard<'_, Guardado> {
        self.guardado.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// O único lugar que soma. A `tarefa` `(id, geração)` conta uma vez, por mais
    /// que o monitor e as paradas a leiam: `false` = já tinha contado.
    fn contar(
        &self,
        tarefa: Option<(u64, u64)>,
        conta: &str,
        bytes: u64,
        enviados: u32,
        recebidos: u32,
    ) -> bool {
        let dia = hoje();
        let mut guardado = self.guardado();
        if let Some(tarefa) = tarefa {
            if guardado.contadas.contains(&tarefa) {
                return false;
            }
            if guardado.contadas.len() >= TAREFAS_LEMBRADAS {
                guardado.contadas.pop_front();
            }
            guardado.contadas.push_back(tarefa);
        }
        somar(&mut guardado.dias, &dia, conta, bytes, enviados, recebidos);
        guardado.por_gravar = true;
        true
    }

    /// Grava se algo mudou desde a última vez. Bloqueia: fora do executor.
    pub fn gravar(&self) {
        let _uma_por_vez = self.gravacao.lock().unwrap_or_else(|e| e.into_inner());
        let dias = {
            let mut guardado = self.guardado();
            if !std::mem::take(&mut guardado.por_gravar) || self.ilegivel {
                return;
            }
            guardado.dias.clone()
        };
        if let Err(erro) = write_json(&self.caminho, &dias) {
            eprintln!("volume: não foi possível salvar: {erro}");
            // Vai junto na próxima.
            self.guardado().por_gravar = true;
        }
    }

    pub fn historico(&self) -> Vec<DiaDeVolume> {
        let guardado = self.guardado();
        let dias = guardado.dias.iter().flat_map(|(dia, contas)| {
            contas.iter().map(|(conta, valores)| DiaDeVolume {
                dia: dia.clone(),
                conta: conta.clone(),
                bytes: valores.bytes,
                enviados: valores.enviados,
                recebidos: valores.recebidos,
            })
        });
        dias.collect()
    }
}

/// `(bytes, enviados, recebidos)` de tudo o que está guardado.
#[cfg(test)]
impl Volume {
    pub fn total(&self) -> (u64, u32, u32) {
        self.historico().iter().fold((0, 0, 0), |soma, dia| {
            (
                soma.0 + dia.bytes,
                soma.1 + dia.enviados,
                soma.2 + dia.recebidos,
            )
        })
    }
}

// ------------------------------------------------------------------ a medida ---

#[derive(Debug, Default, PartialEq)]
struct Medida {
    bytes: u64,
    arquivos: u32,
}

/// O que passou por este computador, pelo `core/stats` do grupo. Dos renomeados
/// no lugar (`bytes` e quantos) o rclone conta como se tivesse copiado.
fn medir(stats: &Value, bytes_renomeados: u64, renomeados: u64) -> Medida {
    let campo = |nome: &str| stats[nome].as_u64().unwrap_or(0);
    let arquivos = campo("transfers")
        .saturating_sub(campo("serverSideCopies"))
        .saturating_sub(renomeados);
    Medida {
        bytes: campo("bytes")
            .saturating_sub(campo("serverSideCopyBytes"))
            .saturating_sub(bytes_renomeados),
        arquivos: u32::try_from(arquivos).unwrap_or(u32::MAX),
    }
}

/// O que a rodada de dois sentidos ia fazer, pelo log dela.
#[derive(Default)]
struct Plano {
    enviar: u32,
    receber: u32,
    /// Versões de um conflito renomeadas no próprio lado.
    renomear: u64,
}

fn ler_plano(log: &str, remoto: &str, local: &str) -> Plano {
    let mut plano = Plano::default();
    cada_mudanca(log, remoto, local, |_, acao| match acao {
        "sent" => plano.enviar = plano.enviar.saturating_add(1),
        "received" => plano.receber = plano.receber.saturating_add(1),
        _ => {}
    });
    let renomeado = |linha: &str| {
        let linha = sem_cores(linha);
        let texto = mensagem_da_linha(&linha).and_then(linha_de_um_lado);
        texto.is_some_and(|(_, texto)| {
            ["Renaming Path1 copy", "Renaming Path2 copy"]
                .iter()
                .any(|acao| alvo_da_acao(texto, acao).is_some())
        })
    };
    plano.renomear = log.lines().filter(|linha| renomeado(linha)).count() as u64;
    plano
}

/// `(enviados, recebidos)` dos `arquivos` que o rclone terminou. O bisync copia
/// primeiro tudo o que vai para a nuvem e, se nada falhou, o que vem dela: uma
/// rodada parada no meio parou nessa ordem.
fn repartir(arquivos: u32, enviar: u32, receber: u32) -> (u32, u32) {
    let enviados = arquivos.min(enviar);
    (enviados, (arquivos - enviados).min(receber))
}

/// Tamanho dos arquivos do `core/transferred` que só mudaram de nome.
fn bytes_renomeados(transferidos: &Value) -> u64 {
    let itens = transferidos["transferred"].as_array();
    itens
        .into_iter()
        .flatten()
        .filter(|item| {
            let origem = item["srcFs"].as_str().unwrap_or_default();
            !origem.is_empty() && item["dstFs"] == item["srcFs"] && item["bytes"] == 0
        })
        .filter_map(|item| item["size"].as_u64())
        .fold(0, u64::saturating_add)
}

fn conta_de(remoto: &str) -> &str {
    remoto.split(':').next().unwrap_or(remoto)
}

/// Pergunta ao motor sobre o `grupo`. `None` = não respondeu a tempo.
async fn perguntar(state: &AppState, geracao: u64, metodo: &str, grupo: &str) -> Option<Value> {
    let params = json!({ "group": grupo });
    let resposta = state
        .rclone
        .call_na_geracao(geracao, metodo, params, PRAZO_DA_LEITURA)
        .await;
    resposta.ok()
}

fn anotar(
    state: &AppState,
    tarefa: Option<(u64, u64)>,
    conta: &str,
    bytes: u64,
    (enviados, recebidos): (u32, u32),
) {
    if bytes == 0 && enviados == 0 && recebidos == 0 {
        return;
    }
    if state
        .volume
        .contar(tarefa, conta, bytes, enviados, recebidos)
    {
        // Ninguém espera por ela: um disco lento não segura a rodada.
        let volume: Arc<Volume> = state.volume.clone();
        tokio::task::spawn_blocking(move || volume.gravar());
    }
}

/// Uma rodada de dois sentidos terminada, bem ou não, e com o grupo ainda no motor.
/// Chamada a cada leitura do fim dela; soma na primeira.
pub(crate) async fn contar_rodada(state: &AppState, tarefa: (u64, u64), status: &Value) {
    let log = status["output"]["output"].as_str().unwrap_or_default();
    // O caso comum, de minuto a minuto: nem pergunta.
    if status["success"] == true && !crate::monitor::texto::moved_anything(log) {
        return;
    }
    let (Some(grupo), Some(record)) = (
        status["group"].as_str(),
        state.registro_do_job(tarefa.0, tarefa.1).await,
    ) else {
        return;
    };
    let Some(stats) = perguntar(state, tarefa.1, "core/stats", grupo).await else {
        return;
    };
    if stats["bytes"].as_u64().unwrap_or(0) == 0 && stats["transfers"].as_u64().unwrap_or(0) == 0 {
        return;
    }
    let (remoto, local) = &record.alvo;
    let plano = ler_plano(log, remoto, local);
    let movidos = stats["serverSideMoves"].as_u64().unwrap_or(0);
    let renomeados = plano.renomear.min(movidos);
    let bytes_deles = if renomeados == 0 {
        0
    } else if renomeados == movidos {
        stats["serverSideMoveBytes"].as_u64().unwrap_or(0)
    } else {
        // Junto há versões antigas movidas para a lixeira, que não contam em
        // `bytes`: só a lista diz o tamanho de umas e das outras.
        let lista = perguntar(state, tarefa.1, "core/transferred", grupo).await;
        bytes_renomeados(&lista.unwrap_or_default())
    };
    let medida = medir(&stats, bytes_deles, renomeados);
    let sentidos = repartir(medida.arquivos, plano.enviar, plano.receber);
    anotar(
        state,
        Some(tarefa),
        conta_de(remoto),
        medida.bytes,
        sentidos,
    );
}

/// Uma rodada de backup terminada, com o `core/stats` que `anotar_tarefa` já leu.
pub(crate) fn contar_backup(
    state: &AppState,
    tarefa: (u64, u64),
    record: &JobRecord,
    stats: &Value,
) {
    let sentido = if record.modo == crate::models::Modo::ParaNuvem {
        Sentido::Envio
    } else {
        Sentido::Recebimento
    };
    contar_copia(state, Some(tarefa), &record.alvo.0, sentido, stats);
}

/// Uma cópia que não é rodada: aba Arquivos ou devolução. `remoto` diz a conta.
pub(crate) fn contar_copia(
    state: &AppState,
    tarefa: Option<(u64, u64)>,
    remoto: &str,
    sentido: Sentido,
    stats: &Value,
) {
    let medida = medir(stats, 0, 0);
    let sentidos = match sentido {
        Sentido::Envio => (medida.arquivos, 0),
        Sentido::Recebimento => (0, medida.arquivos),
        Sentido::Nenhum => (0, 0),
    };
    anotar(state, tarefa, conta_de(remoto), medida.bytes, sentidos);
}

/// Uma devolução terminada ou parada. `do_fim` é o `core/stats` já lido, se foi.
pub(crate) async fn contar_devolucao(
    state: &AppState,
    tarefa: (u64, u64),
    remoto: &str,
    grupo: &str,
    do_fim: Option<Value>,
) {
    let stats = match do_fim {
        Some(stats) => Some(stats),
        None => perguntar(state, tarefa.1, "core/stats", grupo).await,
    };
    let stats = stats.unwrap_or_default();
    contar_copia(state, Some(tarefa), remoto, Sentido::Nenhum, &stats);
}

/// `operations/movefile` no mesmo lugar: renomeado não é tráfego, mas o rclone o
/// põe em `bytes`.
pub(crate) fn contar_movido(state: &AppState, remoto: &str, stats: &Value) {
    let movidos = stats["serverSideMoveBytes"].as_u64().unwrap_or(0);
    let medida = medir(stats, movidos, 0);
    anotar(state, None, conta_de(remoto), medida.bytes, (0, 0));
}

/// O histórico guardado, do dia mais antigo ao mais novo; dia sem dados não vem.
#[tauri::command]
pub async fn volume_history(state: tauri::State<'_, AppState>) -> Result<Vec<DiaDeVolume>, String> {
    Ok(state.volume.historico())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dia(numero: i64) -> String {
        nome_do_dia(numero)
    }

    /// Um dia qualquer de 2026, em dias desde 1970.
    const HOJE: i64 = 20_811;

    fn valores(bytes: u64, enviados: u32, recebidos: u32) -> Valores {
        Valores {
            bytes,
            enviados,
            recebidos,
        }
    }

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "brisasync-volume-{nome}-{}-{}",
            std::process::id(),
            crate::models::now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn soma_no_mesmo_dia_sem_misturar_contas_nem_dias() {
        let mut dias = Dias::new();
        somar(&mut dias, "2026-12-24", "Google", 1000, 1, 0);
        somar(&mut dias, "2026-12-24", "Google", 500, 0, 2);
        somar(&mut dias, "2026-12-24", "OneDrive", 7, 1, 1);
        somar(&mut dias, "2026-12-25", "Google", 9, 0, 1);
        assert_eq!(dias["2026-12-24"]["Google"], valores(1500, 1, 2));
        assert_eq!(dias["2026-12-24"]["OneDrive"], valores(7, 1, 1));
        assert_eq!(dias["2026-12-25"]["Google"], valores(9, 0, 1));
        // Nada a somar não cria o dia; o limite do número não dá a volta.
        somar(&mut dias, "2026-12-26", "Google", 0, 0, 0);
        assert_eq!(dias.len(), 2);
        somar(&mut dias, "2026-12-25", "Google", u64::MAX, u32::MAX, 0);
        assert_eq!(dias["2026-12-25"]["Google"], valores(u64::MAX, u32::MAX, 1));
        somar(&mut dias, "amanhã", "Google", 1, 0, 0);
        assert_eq!(dias.len(), 2);
    }

    #[test]
    fn o_nonagesimo_primeiro_dia_sai() {
        let mut dias = Dias::new();
        for n in 0..91 {
            somar(&mut dias, &dia(HOJE + n), "Google", 1, 0, 0);
        }
        assert_eq!(dias.len(), 90);
        assert!(!dias.contains_key(&dia(HOJE)));
        assert!(dias.contains_key(&dia(HOJE + 1)));
    }

    #[test]
    fn relogio_errado_nao_apaga_os_outros_dias() {
        let mut dias = Dias::new();
        for n in 0..90 {
            somar(&mut dias, &dia(HOJE + n), "Google", 1, 0, 0);
        }
        let antes = dias.clone();
        // Anos à frente, por vários dias, e muito atrás.
        for n in 0..20 {
            somar(&mut dias, &dia(HOJE + 30_000 + n), "Google", 1, 0, 0);
            somar(&mut dias, &dia(n), "Google", 1, 0, 0);
        }
        assert!(antes.keys().all(|chave| dias.contains_key(chave)));
        // O relógio volta um pouco: soma no dia que já existe.
        somar(&mut dias, &dia(HOJE + 40), "Google", 1, 0, 0);
        assert_eq!(dias[&dia(HOJE + 40)]["Google"].bytes, 2);
        // Acertado, os dias velhos continuam saindo.
        somar(&mut dias, &dia(HOJE + 90), "Google", 1, 0, 0);
        assert!(!dias.contains_key(&dia(HOJE)));
        assert!(dias.contains_key(&dia(HOJE + 1)));
        // Nem um relógio que muda a cada vez faz o arquivo crescer sem fim.
        for n in 0..2_000 {
            somar(&mut dias, &dia(HOJE + n * 37), "Google", 1, 0, 0);
        }
        assert!(dias.len() <= DIAS_NO_ARQUIVO);
    }

    #[test]
    fn numero_e_nome_do_dia_combinam() {
        assert_eq!(numero_do_dia("1970-01-01"), Some(0));
        for n in [-1, 0, 59, 60, 11_016, 20_811, 60_000] {
            assert_eq!(numero_do_dia(&nome_do_dia(n)), Some(n));
        }
        for errado in [
            "",
            "2026-02-30",
            "2026-13-01",
            "2026-1-1",
            "hoje",
            "2026-12-24x",
        ] {
            assert_eq!(numero_do_dia(errado), None, "{errado}");
        }
    }

    /// Este mesmo teste, refeito num processo com outro fuso.
    #[cfg(unix)]
    #[test]
    fn o_dia_vira_a_meia_noite_do_fuso_do_computador() {
        const VARIAVEL: &str = "BRISASYNC_TESTE_DO_FUSO";
        if let Ok(casos) = std::env::var(VARIAVEL) {
            for caso in casos.split(',') {
                let (segundos, esperado) = caso.split_once('=').unwrap();
                let lido = dia_local_em(segundos.parse().unwrap());
                assert_eq!(lido, esperado, "{segundos}");
            }
            return;
        }
        // 2026-12-24T03:00:00Z = 1798081200: meia-noite em Brasília (UTC-3).
        // Horário de verão: Nova York sai dele em 2026-11-01, às 06:00Z.
        let casos = [
            ("BRT3", "1798081199=2026-12-23,1798081200=2026-12-24"),
            ("UTC0", "1798081199=2026-12-24,1798070399=2026-12-23"),
            ("NZST-12", "1798081199=2026-12-24,1798113600=2026-12-25"),
            (
                "EST5EDT,M3.2.0,M11.1.0",
                "1793505599=2026-10-31,1793505600=2026-11-01,1793595599=2026-11-01,1793595600=2026-11-02",
            ),
        ];
        for (fuso, lista) in casos {
            let saida = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "volume::tests::o_dia_vira_a_meia_noite_do_fuso_do_computador",
                ])
                .env("TZ", fuso)
                .env(VARIAVEL, lista)
                .output()
                .unwrap();
            let texto = String::from_utf8_lossy(&saida.stdout).into_owned();
            assert!(saida.status.success(), "{fuso}: {texto}");
            assert!(texto.contains("1 passed"), "{fuso}: {texto}");
        }
    }

    // Números medidos no rclone 1.75.2.
    #[test]
    fn o_que_a_nuvem_copia_sozinha_nao_conta() {
        // Cópia comum, troca com a versão antiga movida para a lixeira.
        let troca = json!({ "bytes": 1500, "transfers": 1, "renames": 1, "serverSideMoves": 1, "serverSideMoveBytes": 1000 });
        assert_eq!(
            medir(&troca, 0, 0),
            Medida {
                bytes: 1500,
                arquivos: 1
            }
        );
        // A versão antiga copiada para a lixeira dentro da própria nuvem.
        let no_servidor = json!({ "bytes": 2200, "transfers": 2, "renames": 1, "serverSideCopies": 1, "serverSideCopyBytes": 1000 });
        assert_eq!(
            medir(&no_servidor, 0, 0),
            Medida {
                bytes: 1200,
                arquivos: 1
            }
        );
        // Conflito: os dois lados renomeados entram em `bytes` e `transfers`.
        let conflito = json!({ "bytes": 60, "transfers": 5, "renames": 2, "serverSideMoves": 2, "serverSideMoveBytes": 30 });
        assert_eq!(
            medir(&conflito, 30, 2),
            Medida {
                bytes: 30,
                arquivos: 3
            }
        );
        assert_eq!(medir(&Value::Null, 9, 9), Medida::default());
    }

    const CONFLITO: &str = "2026/12/24 10:00:00 NOTICE: - Path1    Renaming Path1 copy                - /n/conf.txt.conflict1
2026/12/24 10:00:00 NOTICE: - Path1    Queue copy to Path2       - /l/conf.txt.conflict1
2026/12/24 10:00:00 NOTICE: - Path2    Renaming Path2 copy                - /l/conf.txt.conflict2
2026/12/24 10:00:00 NOTICE: - Path2    Queue copy to Path1       - /n/conf.txt.conflict2
2026/12/24 10:00:00 INFO  : - Path2    Queue copy to Path1       - /n/Renaming Path1 copy  - x.txt
";

    #[test]
    fn plano_da_rodada_sai_do_log() {
        let plano = ler_plano(CONFLITO, "/n", "/l");
        assert_eq!((plano.enviar, plano.receber, plano.renomear), (2, 1, 2));
    }

    #[test]
    fn rodada_parada_no_meio_conta_primeiro_os_envios() {
        // O bisync copia primeiro para a nuvem e só depois para o computador.
        assert_eq!(repartir(0, 6, 6), (0, 0));
        assert_eq!(repartir(4, 6, 6), (4, 0));
        assert_eq!(repartir(8, 6, 6), (6, 2));
        assert_eq!(repartir(12, 6, 6), (6, 6));
        // Mais cópias do que o log conta: sem saber o sentido, não inventa.
        assert_eq!(repartir(20, 6, 6), (6, 6));
    }

    #[test]
    fn so_soma_o_tamanho_dos_renomeados_dentro_do_mesmo_lado() {
        let lista = json!({ "transferred": [
            { "name": "c", "size": 10, "bytes": 0, "srcFs": "/n", "dstFs": "/n" },
            { "name": "c", "size": 20, "bytes": 0, "srcFs": "/l", "dstFs": "/l" },
            { "name": "z", "size": 800, "bytes": 800, "srcFs": "/l", "dstFs": "/n" },
            { "name": "z", "size": 50, "bytes": 0, "checked": true, "what": "moving" },
        ]});
        assert_eq!(bytes_renomeados(&lista), 30);
        assert_eq!(bytes_renomeados(&Value::Null), 0);
    }

    #[test]
    fn a_mesma_tarefa_soma_uma_vez_so() {
        let dir = pasta_temporaria("uma-vez");
        let volume = Volume::abrir(&dir).0;
        assert!(volume.contar(Some((7, 1)), "Google", 100, 1, 0));
        assert!(!volume.contar(Some((7, 1)), "Google", 100, 1, 0));
        // O mesmo número noutra geração do motor é outra tarefa.
        assert!(volume.contar(Some((7, 2)), "Google", 10, 1, 0));
        // Cópias da aba Arquivos não têm tarefa: cada chamada é uma.
        assert!(volume.contar(None, "Google", 1, 1, 0));
        assert!(volume.contar(None, "Google", 1, 1, 0));
        let lido = volume.historico();
        assert_eq!(lido.len(), 1);
        assert_eq!((lido[0].bytes, lido[0].enviados), (112, 4));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grava_so_quando_mudou_e_reabre_com_a_conta_removida() {
        let dir = pasta_temporaria("grava");
        let volume = Volume::abrir(&dir).0;
        volume.gravar();
        assert!(!dir.join(ARQUIVO).exists(), "nada mudou, nada a gravar");
        volume.contar(Some((1, 1)), "Conta antiga", 100, 1, 2);
        volume.gravar();
        let reaberto = Volume::abrir(&dir);
        assert!(reaberto.1.is_none());
        let dia = &reaberto.0.historico()[0];
        assert_eq!(dia.conta, "Conta antiga");
        assert_eq!((dia.bytes, dia.enviados, dia.recebidos), (100, 1, 2));
        std::fs::remove_file(dir.join(ARQUIVO)).unwrap();
        volume.gravar();
        assert!(!dir.join(ARQUIVO).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn falha_ao_gravar_nao_perde_o_que_ja_somou() {
        let dir = pasta_temporaria("falha");
        let volume = Volume::abrir(&dir).0;
        volume.contar(None, "Google", 100, 1, 0);
        std::fs::remove_dir_all(&dir).unwrap();
        volume.gravar();
        std::fs::create_dir_all(&dir).unwrap();
        volume.gravar();
        assert_eq!(Volume::abrir(&dir).0.historico()[0].bytes, 100);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arquivo_corrompido_comeca_vazio_e_volta_a_gravar() {
        for lixo in [
            "{ isto não é json",
            "[1,2]",
            "",
            "{\"2026-12-24\":{\"G\":{\"bytes\":-1}}}",
        ] {
            let dir = pasta_temporaria("corrompido");
            std::fs::write(dir.join(ARQUIVO), lixo).unwrap();
            let volume = Volume::abrir(&dir).0;
            assert!(volume.historico().is_empty(), "{lixo}");
            volume.contar(None, "Google", 5, 0, 1);
            volume.gravar();
            assert_eq!(Volume::abrir(&dir).0.historico()[0].bytes, 5, "{lixo}");
            let _ = std::fs::remove_dir_all(&dir);
        }
        // Um dia ilegível no meio dos bons não leva os outros.
        let dir = pasta_temporaria("dia-ruim");
        let texto = r#"{"ontem":{"G":{"bytes":1}},"2026-12-24":{"G":{"bytes":2,"novo":3}}}"#;
        std::fs::write(dir.join(ARQUIVO), texto).unwrap();
        let lido = Volume::abrir(&dir).0.historico();
        assert_eq!(lido.len(), 1);
        assert_eq!(lido[0].bytes, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Existe mas não abre: gravar por cima apagaria o histórico.
    #[test]
    fn arquivo_que_nao_se_deixa_ler_nao_e_trocado() {
        let dir = pasta_temporaria("ilegivel");
        std::fs::create_dir_all(dir.join(ARQUIVO).join("x")).unwrap();
        let (volume, aviso) = Volume::abrir(&dir);
        assert!(aviso.is_some());
        volume.contar(None, "Google", 5, 0, 1);
        volume.gravar();
        assert!(dir.join(ARQUIVO).join("x").is_dir());
        assert_eq!(volume.historico()[0].bytes, 5);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

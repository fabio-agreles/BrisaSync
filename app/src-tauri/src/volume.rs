//! Volume de dados por dia: quanto o app copiou, de que conta, e quantos arquivos
//! foram em cada sentido. É só um registro para a Visão geral: nada aqui pode
//! atrasar nem mudar o resultado de uma rodada; sem conseguir ler ou gravar, conta
//! zero e segue.
//!
//! O número vem do `core/stats` do grupo da tarefa, lido uma vez no fim dela e
//! antes do descarte. Medido no rclone 1.76.1:
//! - cópia comum: `bytes` e `transfers` exatos, também na rodada que falhou ou foi
//!   parada (vale o pedaço que passou) e na cópia em partes;
//! - feita dentro da nuvem: entra em `bytes` e `transfers`, e também em
//!   `serverSideCopyBytes`: sai da conta;
//! - versão antiga movida para a lixeira: só em `serverSideMoveBytes`, não em
//!   `bytes`; já a renomeada num conflito, ou por `operations/movefile`, entra nos
//!   dois (ver `medir`);
//! - no `core/transferred`, o que foi feito dentro da nuvem ou do disco mostra em
//!   `bytes` o tamanho do arquivo, como uma cópia de verdade (até o 1.75 mostrava
//!   zero); a versão movida para a lixeira aparece lá sem origem nem destino;
//! - versão antiga *copiada* para a lixeira, quando ela fica noutro disco (os dados
//!   do app no C: e a pasta no D:): entra em `bytes` e `transfers` como cópia comum.
//!   Só `renames`, maior que as movidas e copiadas no servidor, a denuncia;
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
use std::time::{Duration, Instant};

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
const PRAZO_DA_LIXEIRA: Duration = Duration::from_millis(300);
/// Bem acima do que 360 dias de muitas contas ocupam. Maior que isto, não é nosso.
const TAMANHO_MAXIMO: u64 = 8 * 1024 * 1024;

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
    pub(crate) bytes: u64,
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
pub(crate) fn numero_do_dia(nome: &str) -> Option<i64> {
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
    match relogio_local(segundos) {
        Some(((ano, mes, dia), _)) => format!("{ano:04}-{mes:02}-{dia:02}"),
        // Sem o fuso, a data de Greenwich ainda separa os dias.
        None => nome_do_dia(segundos.div_euclid(86_400)),
    }
}

/// Minutos desde a meia-noite, no relógio do computador.
pub(crate) fn minuto_local_em(segundos: i64) -> Option<u16> {
    relogio_local(segundos).map(|(_, minuto)| minuto)
}

/// O `std` não sabe o fuso, e uma dependência nova mudaria o `Cargo.lock`.
/// Devolve a data e os minutos desde a meia-noite.
#[cfg(unix)]
pub(crate) fn relogio_local(segundos: i64) -> Option<((i64, u32, u32), u16)> {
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
    let minuto = u16::try_from(tm.hora * 60 + tm.minuto).ok()?;
    lido.then(|| ((i64::from(tm.ano) + 1900, mes + 1, dia), minuto))
}

#[cfg(windows)]
pub(crate) fn relogio_local(segundos: i64) -> Option<((i64, u32, u32), u16)> {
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
    lido.then(|| {
        let data = (local.ano.into(), local.mes.into(), local.dia.into());
        (data, local.hora * 60 + local.minuto)
    })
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

fn copia_de(caminho: &Path) -> PathBuf {
    caminho.with_extension("json.bak")
}

fn enorme(caminho: &Path) -> bool {
    std::fs::metadata(caminho).is_ok_and(|m| m.is_file() && m.len() > TAMANHO_MAXIMO)
}

/// Tira do lugar, sem ler, o arquivo (e a cópia dele) grande demais para ser nosso:
/// adulterado, tomaria a memória na abertura. `false` = continua lá.
fn afastar_enorme(caminho: &Path) -> bool {
    [copia_de(caminho), caminho.to_path_buf()]
        .iter()
        .filter(|alvo| enorme(alvo))
        .all(|alvo| std::fs::rename(alvo, caminho.with_extension("json.corrompido")).is_ok())
}

impl Volume {
    /// Com o aviso para a atividade, se o arquivo estava ilegível.
    pub fn abrir(dir: &Path) -> (Self, Option<String>) {
        let caminho = dir.join(ARQUIVO);
        let grande = enorme(&caminho) || enorme(&copia_de(&caminho));
        let (dias, aviso) = if grande && !afastar_enorme(&caminho) {
            (None, None)
        } else {
            read_json::<Dias>(&caminho)
        };
        let aviso = aviso.or_else(|| {
            grande.then(|| {
                crate::idioma::escolhe(
                    format!("{ARQUIVO} estava grande demais para ser do app e foi posto de lado."),
                    format!("{ARQUIVO} was too large to be from the app and was set aside."),
                )
            })
        });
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
    /// Não deu para saber tudo o que foi para a lixeira: `bytes` é só o que se viu.
    duvida: Option<Duvida>,
}

/// O tamanho das `copiadas`, medido na lixeira, sai de `teto`.
#[derive(Debug, PartialEq)]
struct Duvida {
    copiadas: u64,
    teto: u64,
}

/// O que o `core/transferred` mostra de uma tarefa. Ele guarda só uns cem itens.
#[derive(Debug, Default, PartialEq)]
struct Vistos {
    /// Versões antigas que chegaram inteiras à lixeira.
    na_lixeira: u64,
    bytes_na_lixeira: u64,
    /// Destes, o que passou das que não chegaram.
    pedacos_na_lixeira: u64,
    renomeados: u64,
    bytes_renomeados: u64,
    /// Todo o resto: as cópias de verdade.
    bytes_copiados: u64,
}

/// Renomeado é o que ficou na mesma pasta base: uma cópia de verdade troca de lado.
/// Com `copiou_no_servidor`, o que foi para a lixeira da mesma conta não passou por
/// aqui, e já saiu da conta pelo `serverSideCopyBytes`.
fn ver_itens(lista: &Value, lixeira: &str, copiou_no_servidor: bool) -> Vistos {
    let lixeira = mesmo_formato(lixeira);
    let mut vistos = Vistos::default();
    for item in lista["transferred"].as_array().into_iter().flatten() {
        let (Some(origem), Some(destino)) = (item["srcFs"].as_str(), item["dstFs"].as_str()) else {
            continue;
        };
        let campo = |nome: &str| item[nome].as_u64().unwrap_or(0);
        let (bytes, tamanho) = (campo("bytes"), campo("size"));
        let inteiro = item["error"].as_str().unwrap_or_default().is_empty();
        let na_mesma_conta =
            conta_na_nuvem(origem).is_some_and(|conta| conta_na_nuvem(destino) == Some(conta));
        let (origem, destino) = (mesmo_formato(origem), mesmo_formato(destino));
        let dentro = destino.strip_prefix(&lixeira);
        if dentro.is_some_and(|resto| resto.is_empty() || resto.starts_with('/')) {
            if copiou_no_servidor && na_mesma_conta {
                continue;
            }
            vistos.bytes_na_lixeira += bytes;
            if !inteiro {
                vistos.pedacos_na_lixeira += bytes;
            } else if bytes > 0 || tamanho == 0 {
                vistos.na_lixeira += 1;
            }
        } else if destino == origem {
            if bytes > 0 || tamanho == 0 {
                vistos.renomeados += 1;
                vistos.bytes_renomeados += bytes;
            }
        } else {
            vistos.bytes_copiados += bytes;
        }
    }
    vistos
}

/// `Conta` em `Conta:pasta`. Uma letra só é um disco do Windows.
fn conta_na_nuvem(caminho: &str) -> Option<&str> {
    let (conta, _) = caminho.split_once(':')?;
    (conta.len() > 1 && !conta.contains(['/', '\\'])).then_some(conta)
}

/// O rclone escreve o caminho do Windows de outro jeito (`//?/C:/…`).
fn mesmo_formato(caminho: &str) -> String {
    let caminho = caminho.replace('\\', "/");
    let caminho = caminho.strip_prefix("//?/").unwrap_or(&caminho);
    caminho.trim_end_matches('/').to_lowercase()
}

/// A lista é necessária para separar o que não foi cópia de um lado para o outro?
fn precisa_da_lista(stats: &Value, renomeados: u64) -> bool {
    let movidos = stats["serverSideMoves"].as_u64().unwrap_or(0);
    copiadas_para_a_lixeira(stats) > 0
        || stats["errors"].as_u64().unwrap_or(0) > 0
        || (renomeados > 0 && renomeados < movidos)
}

fn copiadas_para_a_lixeira(stats: &Value) -> u64 {
    let campo = |nome: &str| stats[nome].as_u64().unwrap_or(0);
    campo("renames")
        .saturating_sub(campo("serverSideMoves"))
        .saturating_sub(campo("serverSideCopies"))
}

/// O que passou por este computador, pelo `core/stats` do grupo. `renomeados` são
/// os arquivos que só mudaram de nome, que o rclone conta como copiados. `lixeira` é
/// para onde a tarefa manda as versões antigas, se manda. Na dúvida, mostra a menos.
fn medir(stats: &Value, lista: Option<&Value>, lixeira: Option<&str>, renomeados: u64) -> Medida {
    let campo = |nome: &str| stats[nome].as_u64().unwrap_or(0);
    let movidos = campo("serverSideMoves");
    let renomeados = renomeados.min(movidos);
    let copiadas = lixeira.map_or(0, |_| copiadas_para_a_lixeira(stats));
    let no_servidor = campo("serverSideCopies") > 0;
    let vistos = lista.map(|lista| ver_itens(lista, lixeira.unwrap_or("\0"), no_servidor));
    let bytes_renomeados = match &vistos {
        _ if renomeados == 0 => 0,
        Some(vistos) if renomeados < movidos && vistos.renomeados >= renomeados => {
            vistos.bytes_renomeados
        }
        // Todos os movidos; ou, sem saber quais, junto com os que foram para a
        // lixeira, que não estão em `bytes`.
        _ => campo("serverSideMoveBytes"),
    };
    let teto = campo("bytes")
        .saturating_sub(campo("serverSideCopyBytes"))
        .saturating_sub(bytes_renomeados);
    let arquivos = campo("transfers")
        .saturating_sub(campo("serverSideCopies"))
        .saturating_sub(renomeados)
        .saturating_sub(copiadas);
    // Com falha ou parada, um pedaço pode ter ficado a caminho da lixeira.
    let separar = lixeira.is_some() && (copiadas > 0 || campo("errors") > 0);
    let (bytes, duvida) = match vistos {
        _ if !separar => (teto, None),
        Some(vistos) if vistos.na_lixeira >= copiadas => {
            (teto.saturating_sub(vistos.bytes_na_lixeira), None)
        }
        Some(vistos) => (
            vistos.bytes_copiados.min(teto),
            Some(Duvida {
                copiadas,
                teto: teto.saturating_sub(vistos.pedacos_na_lixeira),
            }),
        ),
        None => (0, None),
    };
    Medida {
        bytes,
        arquivos: u32::try_from(arquivos).unwrap_or(u32::MAX),
        duvida,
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

/// Quantos arquivos há na lixeira da rodada, e o tamanho deles. Curto e fora do
/// executor. `None` = não deu tempo.
async fn medir_a_lixeira(pasta: PathBuf) -> Option<(u64, u64)> {
    let limite = Instant::now() + PRAZO_DA_LIXEIRA;
    let medida = tokio::task::spawn_blocking(move || {
        let mut soma = (0u64, 0u64);
        let mut somar = |dados: &std::fs::Metadata| {
            if dados.is_file() {
                soma = (soma.0 + 1, soma.1.saturating_add(dados.len()));
            }
        };
        let mut pastas = vec![pasta];
        while let Some(pasta) = pastas.pop() {
            for item in std::fs::read_dir(pasta).ok()? {
                if Instant::now() > limite {
                    return None;
                }
                let item = item.ok()?;
                let dados = item.metadata().ok()?;
                if dados.is_dir() {
                    pastas.push(item.path());
                }
                somar(&dados);
            }
        }
        Some(soma)
    });
    // O disco pode não responder: a tarefa fica para trás, a rodada não.
    let medida = tokio::time::timeout(PRAZO_DA_LIXEIRA, medida).await;
    medida.ok()?.ok()?
}

/// Desfaz a dúvida com o que está na lixeira da rodada. Pode haver lá mais do que
/// ela terminou de pôr, e então o resultado fica abaixo do certo; menos, não serve.
async fn sem_duvida(medida: Medida, pasta: PathBuf) -> u64 {
    let Some(duvida) = medida.duvida else {
        return medida.bytes;
    };
    match medir_a_lixeira(pasta).await {
        Some((arquivos, bytes)) if arquivos >= duvida.copiadas => {
            medida.bytes.max(duvida.teto.saturating_sub(bytes))
        }
        _ => medida.bytes,
    }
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
    let lixeira = record.lixeira.clone().unwrap_or_default();
    let lista = if precisa_da_lista(&stats, plano.renomear) {
        perguntar(state, tarefa.1, "core/transferred", grupo).await
    } else {
        None
    };
    let medida = medir(
        &stats,
        lista.as_ref(),
        record.lixeira.as_deref(),
        plano.renomear,
    );
    let arquivos = medida.arquivos;
    let bytes = sem_duvida(medida, PathBuf::from(lixeira)).await;
    let sentidos = repartir(arquivos, plano.enviar, plano.receber);
    anotar(state, Some(tarefa), conta_de(remoto), bytes, sentidos);
}

/// Uma rodada de backup terminada, com o `core/stats` e o `core/transferred` que
/// `anotar_tarefa` já leu.
pub(crate) async fn contar_backup(
    state: &AppState,
    tarefa: (u64, u64),
    record: &JobRecord,
    stats: &Value,
    lista: Option<&Value>,
) {
    let mut medida = medir(stats, lista, record.lixeira.as_deref(), 0);
    let arquivos = medida.arquivos;
    let sentidos = if record.modo == crate::models::Modo::ParaNuvem {
        // A lixeira fica na nuvem: não há o que medir aqui.
        medida.duvida = None;
        (arquivos, 0)
    } else {
        (0, arquivos)
    };
    let lixeira = PathBuf::from(record.lixeira.clone().unwrap_or_default());
    let bytes = sem_duvida(medida, lixeira).await;
    anotar(
        state,
        Some(tarefa),
        conta_de(&record.alvo.0),
        bytes,
        sentidos,
    );
}

/// Uma cópia que não é rodada: aba Arquivos ou devolução. `remoto` diz a conta.
pub(crate) fn contar_copia(
    state: &AppState,
    tarefa: Option<(u64, u64)>,
    remoto: &str,
    sentido: Sentido,
    stats: &Value,
) {
    let medida = medir(stats, None, None, 0);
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
    let medida = medir(stats, None, None, u64::MAX);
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

    // Números medidos no rclone 1.76.1.
    const LIXEIRA: &str = "/dados/lixeira/p";

    /// `(bytes, arquivos)`, sem dúvida.
    fn certo(stats: &Value, lista: Option<&Value>, renomeados: u64) -> (u64, u32) {
        let medida = medir(stats, lista, Some(LIXEIRA), renomeados);
        assert_eq!(medida.duvida, None);
        (medida.bytes, medida.arquivos)
    }

    fn item(de: &str, para: &str, tamanho: u64, bytes: u64, erro: &str) -> Value {
        json!({ "name": "x", "size": tamanho, "bytes": bytes, "srcFs": de, "dstFs": para, "error": erro })
    }

    #[test]
    fn o_que_a_nuvem_copia_sozinha_nao_conta() {
        // Cópia comum, troca com a versão antiga movida para a lixeira.
        let troca = json!({ "bytes": 1500, "transfers": 1, "renames": 1, "serverSideMoves": 1, "serverSideMoveBytes": 1000 });
        assert_eq!(certo(&troca, None, 0), (1500, 1));
        // A versão antiga copiada para a lixeira dentro da própria nuvem.
        let no_servidor = json!({ "bytes": 2200, "transfers": 2, "renames": 1, "serverSideCopies": 1, "serverSideCopyBytes": 1000 });
        assert_eq!(certo(&no_servidor, None, 0), (1200, 1));
        // Conflito: os dois lados renomeados entram em `bytes` e `transfers`.
        let conflito = json!({ "bytes": 60, "transfers": 5, "renames": 2, "serverSideMoves": 2, "serverSideMoveBytes": 30 });
        assert_eq!(certo(&conflito, None, 2), (30, 3));
        assert_eq!(certo(&Value::Null, None, 9), (0, 0));
        // Fora da nossa lixeira (aba Arquivos), uma falha não tira nada.
        let falhou = json!({ "bytes": 4400, "transfers": 3, "errors": 1 });
        assert_eq!(medir(&falhou, None, None, 0).bytes, 4400);
    }

    #[test]
    fn conflito_e_troca_juntos_sem_a_lista_mostram_a_menos() {
        let stats = json!({ "bytes": 860, "transfers": 5, "renames": 4, "serverSideMoves": 4, "serverSideMoveBytes": 130 });
        let itens = [
            item("/n", "/n", 10, 10, ""),
            item("/l", "/l", 20, 20, ""),
            item("/l", "/n", 800, 800, ""),
        ];
        let lista = json!({ "transferred": itens });
        assert_eq!(certo(&stats, Some(&lista), 2), (830, 3));
        // A lista não veio, ou já esqueceu um deles: nunca acima dos 830.
        assert_eq!(certo(&stats, None, 2), (730, 3));
        let incompleta = json!({ "transferred": itens[1..] });
        assert_eq!(certo(&stats, Some(&incompleta), 2), (730, 3));
    }

    /// A versão antiga que a nuvem copiou para a própria lixeira já saiu com o
    /// `serverSideCopyBytes`; tirá-la de novo pela lista esconderia o que foi enviado.
    #[test]
    fn copia_no_servidor_para_a_lixeira_sai_uma_vez_so() {
        const NA_NUVEM: &str = "Conta:.brisasync-lixeira/p/2026-12-24";
        let itens = json!({ "transferred": [
            item("Conta:Docs", NA_NUVEM, 1000, 1000, ""),
            item("/l", "Conta:Docs", 1200, 1200, ""),
            item("/l", "Conta:Docs", 9, 0, "recusado"),
        ]});
        let mut stats = json!({ "bytes": 2200, "transfers": 2, "errors": 1, "renames": 1, "serverSideCopies": 1, "serverSideCopyBytes": 1000 });
        let medir = |stats: &Value| medir(stats, Some(&itens), Some(NA_NUVEM), 0);
        let medida = medir(&stats);
        assert_eq!((medida.bytes, medida.arquivos), (1200, 1));
        // Sem cópia no servidor, foi e voltou por este computador.
        stats["serverSideCopies"] = 0.into();
        stats["serverSideCopyBytes"] = 0.into();
        assert_eq!(medir(&stats).bytes, 1200);
        // No mesmo disco do Windows a letra não é uma conta.
        let lista = json!({ "transferred": [item("C:/Docs", "C:/lixeira", 5, 5, "")] });
        assert_eq!(ver_itens(&lista, "C:/lixeira", true).na_lixeira, 1);
    }

    #[test]
    fn versao_antiga_copiada_para_outro_disco_nao_conta() {
        let troca = json!({ "bytes": 5100, "transfers": 2, "renames": 1 });
        let itens = [
            item("/l", LIXEIRA, 5000, 5000, ""),
            item("nuvem:", "/l", 100, 100, ""),
        ];
        let lista = json!({ "transferred": itens });
        assert_eq!(certo(&troca, Some(&lista), 0), (100, 1));
        // Só apagou.
        let so_apagou = json!({ "bytes": 5000, "transfers": 1, "renames": 1 });
        let lista = json!({ "transferred": itens[..1] });
        assert_eq!(certo(&so_apagou, Some(&lista), 0), (0, 0));
        // Parada com as versões a caminho: nenhuma terminou, e nada foi copiado.
        let parada = json!({ "bytes": 700, "transfers": 0, "errors": 2 });
        let lista = json!({ "transferred": [item("/l", LIXEIRA, 999, 700, "context canceled")] });
        assert_eq!(certo(&parada, Some(&lista), 0), (0, 0));
        // Sem resposta, zero: nem o que foi para a lixeira.
        assert_eq!(certo(&troca, None, 0), (0, 1));
        assert_eq!(certo(&parada, None, 0), (0, 0));
        // Outra pasta de nome parecido não é a lixeira.
        let lista = json!({ "transferred": [item("nuvem:", "/dados/lixeira/p2", 9, 9, "")] });
        let falhou = json!({ "bytes": 9, "transfers": 1, "errors": 1 });
        assert_eq!(certo(&falhou, Some(&lista), 0), (9, 1));
    }

    #[test]
    fn lista_que_ja_esqueceu_itens_deixa_a_duvida() {
        let stats = json!({ "bytes": 1000, "transfers": 20, "renames": 10, "errors": 1 });
        let lista = json!({ "transferred": [
            item("/l", LIXEIRA, 50, 50, ""),
            item("/l", LIXEIRA, 50, 7, "context canceled"),
            item("nuvem:", "/l", 45, 45, ""),
        ]});
        let medida = medir(&stats, Some(&lista), Some(LIXEIRA), 0);
        assert_eq!((medida.bytes, medida.arquivos), (45, 10));
        let duvida = Duvida {
            copiadas: 10,
            teto: 993,
        };
        assert_eq!(medida.duvida, Some(duvida));
    }

    #[tokio::test]
    async fn a_duvida_se_desfaz_pelo_que_esta_na_lixeira() {
        let dir = pasta_temporaria("lixeira");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for nome in ["a", "sub/b", "c"] {
            std::fs::write(dir.join(nome), [0; 100]).unwrap();
        }
        let medida = |copiadas| Medida {
            bytes: 45,
            arquivos: 1,
            duvida: Some(Duvida {
                copiadas,
                teto: 993,
            }),
        };
        assert_eq!(sem_duvida(medida(2), dir.clone()).await, 693);
        assert_eq!(sem_duvida(medida(3), dir.clone()).await, 693);
        // Falta algo lá, ou a pasta: fica o que se viu.
        assert_eq!(sem_duvida(medida(4), dir.clone()).await, 45);
        assert_eq!(sem_duvida(medida(1), dir.join("nada")).await, 45);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lixeira_e_reconhecida_no_formato_do_windows() {
        let lista = json!({ "transferred": [item("D:/Docs", "//?/C:/Dados/lixeira/p", 5, 5, "")] });
        assert_eq!(
            ver_itens(&lista, r"c:\Dados\lixeira\p", false).na_lixeira,
            1
        );
    }

    #[test]
    fn arquivo_enorme_nao_e_lido() {
        let dir = pasta_temporaria("enorme");
        for nome in [ARQUIVO, "volume.json.bak"] {
            let arquivo = std::fs::File::create(dir.join(nome)).unwrap();
            arquivo.set_len(TAMANHO_MAXIMO + 1).unwrap();
        }
        let (volume, aviso) = Volume::abrir(&dir);
        assert!(aviso.is_some_and(|aviso| aviso.contains("grande demais")));
        assert!(volume.historico().is_empty());
        volume.contar(None, "Google", 5, 0, 1);
        volume.gravar();
        assert_eq!(Volume::abrir(&dir).0.historico()[0].bytes, 5);
        let _ = std::fs::remove_dir_all(&dir);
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

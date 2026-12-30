//! Resistência com o rclone de verdade: quatro pastas no mesmo app (uma por modo e
//! uma que ninguém toca), a pessoa mexendo nos dois lados e o app sendo pausado,
//! derrubado, reaberto e usado, tudo ao acaso e repetível pela semente.
//!
//! A versão longa é `#[ignore]`:
//! `BRISASYNC_SEMENTE=7 BRISASYNC_DURACAO_S=1800 cargo test resistencia_longa -- --ignored --nocapture`

use super::entre_nuvens::{copiar, depois, Local, Pedido};
use super::files::{
    enviar, esvaziar_lixeira_da_nuvem, esvaziar_lixeira_local, resolver_com_a_pasta_reservada,
    restaurar_item, rodar_depois_de_resolver, scan_conflicts_inner, sincronizar_depois_do_envio,
    varrer_lixeira, LIXEIRA_DA_NUVEM,
};
use super::perfis::editar_pasta;
use super::previa::{cancelar, prever};
use super::sincronia::*;
use super::teste_backup::Sorte;
use super::teste_bisync::{
    achar_rclone, conta_de_teste, pasta_temporaria, perfil_real, LimpezaDoCache,
};
use super::teste_entre_nuvens::{conta_do_tipo, servir_webdav};
use super::{limpar_lixeira_local, system::gravar_ajustes, versoes};
use crate::condicoes::{Bateria, FORA_DAS_CONDICOES};
use crate::models::{now_ms, Modo, Profile};
use crate::monitor;
use crate::state::{AppState, Conclusao};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::{oneshot, RwLock};
use tokio::task::JoinSet;

const CONFERIR_A_CADA: usize = 50;
const RODADAS_PARA_CONVERGIR: usize = 5;
/// A fila com alguém nela e nada começando nem terminando.
const FILA_PARADA: Duration = Duration::from_secs(90);
const SINAL: &str = ".brisasync-backup";
const DIAS_ATRAS: u64 = 10;

const NOMES: [&str; 13] = [
    "simples.txt",
    "Relat\u{f3}rio.doc",
    "Corac\u{327}a\u{303}o.doc",
    "f\u{e9}rias \u{1f3d6}\u{fe0f}\u{1f4f7}.jpg",
    "fim com espaço ",
    " começo com espaço.txt",
    "colchetes [1].txt",
    "[a-z]*",
    "chaves {a,b}.txt",
    "estrela * dupla **.txt",
    "por que?.txt",
    "rascunho.tmp",
    "sem extensao",
];
const PASTAS: [&str; 6] = [
    "",
    "d1",
    "d2/sub",
    "d3",
    "\u{c1}lbum [2026] \u{1f389}",
    "fim ",
];
/// Sai e volta às regras da pasta de dois sentidos.
const PASTA_EXCLUIVEL: &str = "d3";

// ------------------------------------------------------------- os arquivos ---

/// O que há num arquivo. Cada conteúdo gravado é único e se identifica sozinho.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
enum Lido {
    Vazio,
    Inteiro(u64),
    /// Começa como o conteúdo, mas não é ele inteiro.
    Cortado(u64),
    Outro,
}

const CABECALHO: usize = 20;

fn conteudo(serie: u64, tamanho: usize) -> Vec<u8> {
    if tamanho == 0 {
        return Vec::new();
    }
    let tamanho = tamanho.max(CABECALHO);
    let mut bytes = format!("#{serie:08}#{tamanho:09}#").into_bytes();
    let bloco: Vec<u8> = (0..4096u64)
        .map(|i| (serie.wrapping_mul(31).wrapping_add(i * i) % 251) as u8)
        .collect();
    while bytes.len() < tamanho {
        let falta = tamanho - bytes.len();
        bytes.extend_from_slice(&bloco[..falta.min(bloco.len())]);
    }
    bytes
}

/// Pelo cabeçalho e o tamanho; com `inteiro`, byte a byte.
fn ler(caminho: &Path, inteiro: bool) -> Option<Lido> {
    let mut arquivo = fs::File::open(caminho).ok()?;
    let tamanho = arquivo.metadata().ok()?.len();
    if tamanho == 0 {
        return Some(Lido::Vazio);
    }
    let mut bytes = Vec::new();
    arquivo
        .by_ref()
        .take(CABECALHO as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    let campos = (|| {
        let texto = std::str::from_utf8(&bytes).ok()?;
        let serie = texto.get(1..9)?.parse::<u64>().ok()?;
        Some((serie, texto.get(10..19)?.parse::<u64>().ok()?))
    })();
    let Some((serie, esperado)) = campos else {
        return Some(Lido::Outro);
    };
    if esperado != tamanho {
        return Some(Lido::Cortado(serie));
    }
    if inteiro {
        arquivo.read_to_end(&mut bytes).ok()?;
        if bytes != conteudo(serie, esperado as usize) {
            return Some(Lido::Cortado(serie));
        }
    }
    Some(Lido::Inteiro(serie))
}

fn sobra_de_copia(nome: &str) -> bool {
    let Some(antes) = nome.strip_suffix(".partial") else {
        return false;
    };
    antes.rsplit_once('.').is_some_and(|(inicio, hash)| {
        !inicio.is_empty() && hash.len() == 8 && hash.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

/// Os arquivos de `dir`, pelo caminho relativo. O que some no meio fica de fora.
fn nomes(dir: &Path) -> Vec<String> {
    let mut saida = Vec::new();
    let mut fila = vec![dir.to_path_buf()];
    while let Some(pasta) = fila.pop() {
        for item in fs::read_dir(&pasta).into_iter().flatten().flatten() {
            if item.file_type().is_ok_and(|tipo| tipo.is_dir()) {
                fila.push(item.path());
            } else if let Ok(nome) = item.path().strip_prefix(dir) {
                saida.push(nome.to_string_lossy().into_owned());
            }
        }
    }
    saida.sort_unstable();
    saida
}

type Arvore = BTreeMap<String, Lido>;

/// Os arquivos da pessoa: sem o sinal do app e sem as sobras de cópias interrompidas.
fn arvore(dir: &Path, inteiro: bool) -> Arvore {
    nomes(dir)
        .into_iter()
        .filter(|nome| nome != SINAL && !sobra_de_copia(nome))
        .filter_map(|nome| ler(&dir.join(&nome), inteiro).map(|lido| (nome, lido)))
        .collect()
}

/// Conteúdo e data, para o que não pode mudar em nada.
type Retrato = BTreeMap<String, (Lido, SystemTime)>;

fn retrato(dir: &Path) -> Retrato {
    arvore(dir, true)
        .into_iter()
        .filter_map(|(nome, lido)| {
            let data = fs::metadata(dir.join(&nome)).ok()?.modified().ok()?;
            Some((nome, (lido, data)))
        })
        .collect()
}

fn tamanho_dos_dados(dados: &Path) -> (u64, usize) {
    let arquivos = nomes(dados).into_iter();
    let arquivos = arquivos.filter(|nome| !nome.starts_with("lixeira/"));
    arquivos.fold((0, 0), |(bytes, quantos), nome| {
        let tamanho = fs::metadata(dados.join(nome)).map_or(0, |m| m.len());
        (bytes + tamanho, quantos + 1)
    })
}

/// Memória residente em KB e arquivos abertos de um processo.
fn uso(pid: u32) -> (u64, usize) {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let rss = status
        .lines()
        .find_map(|linha| linha.strip_prefix("VmRSS:"))
        .and_then(|resto| resto.split_whitespace().next()?.parse().ok());
    let abertos = fs::read_dir(format!("/proc/{pid}/fd")).map_or(0, Iterator::count);
    (rss.unwrap_or(0), abertos)
}

// --------------------------------------------------------------- o cenário ---

struct Pasta {
    id: &'static str,
    modo: Modo,
    conta: String,
    local: PathBuf,
    nuvem: PathBuf,
}

impl Pasta {
    fn lado(&self, na_nuvem: bool) -> &Path {
        if na_nuvem {
            &self.nuvem
        } else {
            &self.local
        }
    }

    /// A origem do backup fica na nuvem? `None` = dois sentidos.
    fn origem_na_nuvem(&self) -> Option<bool> {
        match self.modo {
            Modo::ParaNuvem => Some(false),
            Modo::DaNuvem => Some(true),
            _ => None,
        }
    }
}

/// O que a pessoa fez e o que ela tem direito de encontrar.
#[derive(Default)]
struct Registro {
    /// Conteúdos que têm de estar em algum lugar.
    vivos: HashSet<u64>,
    /// O último conteúdo visto em cada lugar da lixeira da nuvem.
    na_lixeira_da_nuvem: HashMap<PathBuf, Lido>,
    /// Os que saíram dela porque outra versão do mesmo dia tomou o lugar.
    substituidos: HashSet<u64>,
    /// Arquivos da nuvem que a pessoa tirou do lugar desde o fim da última rodada.
    tirados_da_nuvem: HashSet<PathBuf>,
    /// Quantas trocas na lixeira da nuvem pararam no meio (limite aceito).
    trocas_no_meio: usize,
    /// A origem de cada backup, como a pessoa a deixou.
    origens: HashMap<&'static str, Retrato>,
    /// Salvos no lado que recebe, com a rodada da pasta em curso, e onde.
    durante_a_rodada: HashMap<u64, (&'static str, PathBuf)>,
    /// Desses, os que a própria rodada trocou sem guardar (limite do rclone, no README).
    trocados_na_rodada: BTreeMap<&'static str, usize>,
    /// Trocados na lixeira da nuvem por outra versão do mesmo dia (limite aceito).
    trocados_no_dia: usize,
    /// Tirados pelo limite de versões por arquivo (limite aceito).
    alem_do_limite: usize,
    contagem: BTreeMap<String, usize>,
    diario: Vec<String>,
}

impl Registro {
    fn contar(&mut self, o_que: impl Into<String>) {
        *self.contagem.entry(o_que.into()).or_default() += 1;
    }
}

/// O que as tarefas de fundo compartilham com quem dirige o teste.
struct Comum {
    /// Trocado ao reabrir o app. Quem usa o estado segura a leitura.
    app: RwLock<Arc<AppState>>,
    registro: Mutex<Registro>,
    /// Só um por vez mexe na lixeira e a compara.
    lixeira: tokio::sync::Mutex<()>,
    /// O fim de uma rodada e a vista das lixeiras das nuvens são uma coisa só.
    lixeiras_das_nuvens: tokio::sync::Mutex<()>,
    bases: [PathBuf; 2],
    /// Os lados de cada pasta e as lixeiras.
    lugares: Vec<PathBuf>,
    dados: PathBuf,
    fim: AtomicBool,
    concluidas: AtomicU64,
    /// Pedidos de rodada que o teste fez e ainda não tiveram resposta.
    pedidos_em_curso: Mutex<Vec<&'static str>>,
    maior_espera_ms: AtomicU64,
    falha: Mutex<Option<String>>,
    inicio: Instant,
}

impl Comum {
    fn anotar(&self, texto: String) {
        let quando = self.inicio.elapsed().as_secs_f32();
        let mut registro = self.registro.lock().unwrap();
        registro.diario.push(format!("{quando:8.2} {texto}"));
    }

    fn contar(&self, o_que: impl Into<String>) {
        self.registro.lock().unwrap().contar(o_que);
    }

    fn falhar(&self, texto: String) {
        self.falha.lock().unwrap().get_or_insert(texto);
    }

    /// A pasta de um lugar da lixeira da nuvem, e o mesmo arquivo dentro dela.
    fn na_pasta(&self, lugar: &Path) -> Option<(String, PathBuf)> {
        self.bases.iter().find_map(|base| {
            let guardado = lugar.strip_prefix(base.join(LIXEIRA_DA_NUVEM)).ok()?;
            let mut partes = guardado.components();
            let (id, _dia) = (partes.next()?, partes.next()?);
            let id = id.as_os_str().to_string_lossy().into_owned();
            let atual = base.join(&id).join(partes.as_path());
            Some((id, atual))
        })
    }

    /// Anota o que está nas lixeiras das nuvens. Uma segunda versão do mesmo arquivo no
    /// mesmo dia toma o lugar da primeira. `interrompidas` = pastas cuja rodada acabou de
    /// ser cortada: ela pode ter parado entre tirar a versão antiga e pôr a seguinte, que
    /// então ainda está na pasta.
    async fn ver_lixeiras_das_nuvens(&self, state: &AppState, interrompidas: &[String]) {
        let _so_um = self.lixeiras_das_nuvens.lock().await;
        self.anotar_lixeiras_das_nuvens(state, interrompidas).await;
    }

    /// `ver_lixeiras_das_nuvens`, com a trava já nas mãos.
    async fn anotar_lixeiras_das_nuvens(&self, state: &AppState, interrompidas: &[String]) {
        let rodando = state.pastas_rodando().await;
        let mut registro = self.registro.lock().unwrap();
        let conhecidos: Vec<_> = registro.na_lixeira_da_nuvem.keys().cloned().collect();
        for lugar in conhecidos.into_iter().filter(|lugar| !lugar.exists()) {
            let na_pasta = self.na_pasta(&lugar);
            let e_de = |pastas: &[String]| {
                let id = na_pasta.as_ref().map(|(id, _)| id);
                id.is_some_and(|id| pastas.contains(id))
            };
            let cortada = e_de(interrompidas);
            if e_de(&rodando) && !cortada {
                continue;
            }
            let antes = registro.na_lixeira_da_nuvem.remove(&lugar);
            // Se a pessoa a tirou de lá nesse instante, o motor não teve o que guardar.
            let seguinte = na_pasta.is_some_and(|(_, atual)| {
                registro.tirados_da_nuvem.contains(&atual)
                    || matches!(ler(&atual, true), Some(Lido::Inteiro(_) | Lido::Vazio))
            });
            if !cortada || !seguinte {
                continue;
            }
            registro.trocas_no_meio += 1;
            if let Some(Lido::Inteiro(serie)) = antes {
                registro.substituidos.insert(serie);
            }
        }
        for base in &self.bases {
            let raiz = base.join(LIXEIRA_DA_NUVEM);
            for (nome, lido) in arvore(&raiz, false) {
                let antes = registro.na_lixeira_da_nuvem.insert(raiz.join(nome), lido);
                if let Some(Lido::Inteiro(serie)) = antes.filter(|antes| *antes != lido) {
                    registro.substituidos.insert(serie);
                }
            }
        }
    }

    /// A pasta de um arquivo que está na nuvem.
    fn id_na_nuvem(&self, lugar: &Path) -> Option<String> {
        let dentro = self.bases.iter().find_map(|b| lugar.strip_prefix(b).ok())?;
        let id = dentro.components().next()?;
        Some(id.as_os_str().to_string_lossy().into_owned())
    }

    /// Onde um conteúdo inteiro está agora.
    fn onde_esta(&self, serie: u64) -> Vec<PathBuf> {
        let mut achados = Vec::new();
        for lugar in &self.lugares {
            for (nome, lido) in arvore(lugar, false) {
                if lido == Lido::Inteiro(serie) {
                    achados.push(lugar.join(nome));
                }
            }
        }
        achados
    }

    /// Com a rodada da pasta terminada, acerta o que a pessoa salvou durante ela no lado
    /// que recebe. Só conta como limite do rclone se o lugar, em que ela não mexeu mais,
    /// ficou com outro conteúdo (na nuvem, pode ficar vago) e o dela não está em nenhum
    /// outro. O resto volta a ser devido como tudo.
    fn acertar_os_da_rodada(&self, em_andamento: &[String]) {
        let mut registro = self.registro.lock().unwrap();
        registro.tirados_da_nuvem.retain(|lugar| {
            let id = self.id_na_nuvem(lugar);
            id.is_some_and(|id| em_andamento.contains(&id))
        });
        let prontos: Vec<_> = registro
            .durante_a_rodada
            .iter()
            .filter(|(_, (id, _))| !em_andamento.iter().any(|outra| outra == id))
            .map(|(serie, (id, lugar))| (*serie, *id, lugar.clone()))
            .collect();
        for (serie, id, lugar) in prontos {
            registro.durante_a_rodada.remove(&serie);
            let agora = ler(&lugar, false);
            let na_nuvem = self.bases.iter().any(|base| lugar.starts_with(base));
            let trocado = agora != Some(Lido::Inteiro(serie)) && (agora.is_some() || na_nuvem);
            if trocado && self.onde_esta(serie).is_empty() && registro.vivos.remove(&serie) {
                *registro.trocados_na_rodada.entry(id).or_default() += 1;
                registro.diario.push(format!(
                    "{:8.2} a rodada trocou #{serie} por {agora:?} em {lugar:?}",
                    self.inicio.elapsed().as_secs_f32()
                ));
            }
        }
    }

    /// A pessoa mexeu de novo neste lugar: o que estava nele é com ela.
    fn pessoa_mexeu_em(&self, caminho: &Path) {
        let mut registro = self.registro.lock().unwrap();
        registro
            .durante_a_rodada
            .retain(|_, (_, lugar)| lugar != caminho);
        if self.id_na_nuvem(caminho).is_some() {
            registro.tirados_da_nuvem.insert(caminho.to_path_buf());
        }
    }

    /// A limpeza que o monitor faz depois das rodadas. Só pode sair o que tem ao menos
    /// três versões mais novas do mesmo arquivo.
    async fn limpar(&self, state: &AppState) {
        let _so_um = self.lixeira.lock().await;
        let raiz = self.dados.join("lixeira");
        let antes = arvore(&raiz, false);
        limpar_lixeira_local(state).await;
        let ficou = arvore(&raiz, false);
        let mut versoes: HashMap<String, usize> = HashMap::new();
        for nome in ficou.keys() {
            *versoes
                .entry(super::backup::sem_a_rodada(nome))
                .or_default() += 1;
        }
        for (nome, lido) in antes {
            if ficou.contains_key(&nome) {
                continue;
            }
            let arquivo = super::backup::sem_a_rodada(&nome);
            if versoes.get(&arquivo).copied().unwrap_or(0) < 3 {
                self.falhar(format!("a limpeza tirou {nome} da lixeira antes da hora"));
                continue;
            }
            let mut registro = self.registro.lock().unwrap();
            registro.alem_do_limite += 1;
            if let Lido::Inteiro(serie) = lido {
                registro.vivos.remove(&serie);
            }
        }
    }
}

/// O tique do monitor, sem a janela.
async fn tique(comum: &Comum, state: &AppState, esperas: &mut HashMap<(u64, u64), u32>) {
    comum.acertar_os_da_rodada(&state.pastas_em_andamento().await);
    if state.rclone.is_running().await {
        let paradas = state.paradas_pendentes().await;
        if !paradas.is_empty() && parar_tarefas_em(state, paradas, Duration::ZERO).await > 0 {
            soltar_motor_preso(state).await;
        }
    }
    if state.paused.load(Ordering::SeqCst) {
        return;
    }
    let vista = state.rclone.geracao();
    let vivo = state.rclone.is_running().await;
    let mortas = if vivo { vista.saturating_sub(1) } else { vista };
    for (id, record) in state.pending_jobs().await {
        if record.geracao <= mortas && state.concluir_se_pendente(id, record.geracao).await {
            monitor::desfecho_de_orfao(state, &record).await;
            comum.contar("rodada: motor morreu");
            comum.concluidas.fetch_add(1, Ordering::SeqCst);
        }
    }
    if !state.rclone.is_running().await {
        return;
    }
    let mut concluidas = 0;
    let vendo = comum.lixeiras_das_nuvens.lock().await;
    let mut falharam = Vec::new();
    for (id, record) in state.pending_jobs().await {
        if monitor::aplicar_se_terminou(state, id, record.geracao).await {
            concluidas += 1;
            let pastas = state.profiles.lock().await;
            let falhou = |p: &Profile| p.id == record.profile_id && p.last_error.is_some();
            if pastas.iter().any(falhou) {
                falharam.push(record.profile_id);
            }
            continue;
        }
        let Some(lida) = monitor::ler_tarefa(state, id, record.geracao).await else {
            continue;
        };
        // O que `aplicar_se_terminou` deixa para o monitor de verdade: o motor não
        // conhece mais a tarefa, ou a pasta mudou durante a rodada.
        let vezes = esperas.entry((id, record.geracao)).or_default();
        *vezes += u32::from(lida.finished);
        if *vezes < 3 {
            continue;
        }
        comum.contar("rodada: concluída por outro caminho");
        match state
            .concluir_job(id, record.geracao, None, lida.informado)
            .await
        {
            Conclusao::Aplicar => {
                let mut pastas = state.profiles.lock().await;
                if let Some(pasta) = pastas.iter_mut().find(|p| p.id == record.profile_id) {
                    monitor::aplicar_resultado(
                        pasta,
                        &record,
                        lida.success,
                        &lida.error,
                        &lida.error,
                        lida.itens,
                    );
                }
                let _ = state.save_profiles(&pastas);
            }
            Conclusao::Descartada => {
                monitor::registrar_rodada_descartada(state, &record, Some(&lida.log)).await;
            }
            Conclusao::Nada => {}
        }
        concluidas += 1;
    }
    if concluidas > 0 {
        comum.anotar_lixeiras_das_nuvens(state, &falharam).await;
        drop(vendo);
        comum.concluidas.fetch_add(concluidas, Ordering::SeqCst);
        comum.limpar(state).await;
        state.prune_jobs(12).await;
    }
}

async fn monitorar(comum: Arc<Comum>) {
    let mut esperas = HashMap::new();
    while !comum.fim.load(Ordering::SeqCst) {
        {
            let app = comum.app.read().await;
            tique(&comum, &app, &mut esperas).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// O monitor devolve em segundo plano o que um backup interrompido tirou.
async fn devolver(comum: Arc<Comum>) {
    while !comum.fim.load(Ordering::SeqCst) {
        {
            let app = comum.app.read().await;
            if app.rclone.is_running().await
                && app.pending_jobs().await.is_empty()
                && super::ha_devolucao_a_tentar(&app)
                && super::devolver_em_segundo_plano(&app).await
            {
                comum.contar("devolução em segundo plano");
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Com alguém na fila ou rodando, algo tem de começar ou terminar em `FILA_PARADA`.
async fn vigiar_a_fila(comum: Arc<Comum>) {
    let (mut antes, mut desde) = (None, Instant::now());
    while !comum.fim.load(Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let app = comum.app.read().await.clone();
        let mut rodando: Vec<_> = app
            .pending_jobs()
            .await
            .into_iter()
            .map(|(id, record)| (id, record.geracao))
            .collect();
        rodando.sort_unstable();
        let na_fila = app.pastas_em_andamento().await;
        let livre = na_fila.is_empty() || app.paused.load(Ordering::SeqCst);
        let agora = Some((rodando, comum.concluidas.load(Ordering::SeqCst)));
        if livre || agora != antes {
            (antes, desde) = (agora, Instant::now());
            continue;
        }
        let espera = desde.elapsed();
        comum
            .maior_espera_ms
            .fetch_max(espera.as_millis() as u64, Ordering::SeqCst);
        if espera > FILA_PARADA {
            comum.falhar(format!(
                "a fila parou por {espera:?}: {na_fila:?} {agora:?}"
            ));
            return;
        }
    }
}

/// Sai da lista ao fim do pedido, também se ele for abortado.
struct PedidoEmCurso(Arc<Comum>, &'static str);

impl Drop for PedidoEmCurso {
    fn drop(&mut self) {
        let mut pedidos = self.0.pedidos_em_curso.lock().unwrap();
        if let Some(este) = pedidos.iter().position(|id| *id == self.1) {
            pedidos.swap_remove(este);
        }
    }
}

struct Teste {
    raiz: PathBuf,
    comum: Arc<Comum>,
    pastas: Vec<Pasta>,
    /// Outra nuvem, de onde saem as cópias.
    conta_de_fora: String,
    serie: u64,
    sorte: Sorte,
    tarefas: JoinSet<()>,
    fundo: JoinSet<()>,
    retratos_da_parada: (Retrato, Retrato),
    medidas: Vec<String>,
    rodadas_ate_convergir: BTreeMap<usize, usize>,
    servidor: std::process::Child,
    maior_arquivo: usize,
    passo: usize,
    /// A bateria está barrando o que é automático.
    barrado: bool,
    /// O que a pessoa salvou no lado que recebe neste passo.
    salvos_no_destino: Vec<(u64, &'static str, PathBuf)>,
    _limpeza: LimpezaDoCache,
}

impl Drop for Teste {
    fn drop(&mut self) {
        let _ = self.servidor.kill();
        let _ = self.servidor.wait();
    }
}

impl Teste {
    async fn novo(semente: u64, maior_arquivo: usize) -> Option<Self> {
        if !achar_rclone() {
            assert!(
                std::env::var_os("CI").is_none(),
                "rclone não encontrado no CI"
            );
            eprintln!("rclone não encontrado: teste pulado");
            return None;
        }
        let raiz = pasta_temporaria("resiste");
        let bases = [raiz.join("base1"), raiz.join("base2")];
        for base in &bases {
            fs::create_dir_all(base).unwrap();
        }
        let (servidor, porta) = servir_webdav(&bases[0], "1ms").await;
        let url = format!("http://127.0.0.1:{porta}");
        let webdav = conta_do_tipo("resistew", "webdav", &url);
        // Sem isto o WebDAV não guarda a data dos arquivos, e o bisync não os compara.
        std::env::set_var(
            format!("RCLONE_CONFIG_{}_VENDOR", webdav.to_uppercase()),
            "rclone",
        );
        let alias = conta_de_teste("resistea", &bases[1]);
        let conta_de_fora = conta_de_teste("resistef", &raiz.join("outra-nuvem"));
        fs::create_dir_all(raiz.join("outra-nuvem")).unwrap();
        // Os dois backups trocam de tipo de nuvem conforme a semente.
        let (sobe, desce) = match semente.is_multiple_of(2) {
            true => (0, 1),
            false => (1, 0),
        };
        let pasta = |id, modo, qual: usize| Pasta {
            id,
            modo,
            conta: [webdav.clone(), alias.clone()][qual].clone(),
            local: raiz.join("pc").join(id),
            nuvem: bases[qual].join(id),
        };
        let pastas = vec![
            pasta("dois", Modo::DoisSentidos, 0),
            pasta("sobe", Modo::ParaNuvem, sobe),
            pasta("desce", Modo::DaNuvem, desce),
            pasta("parada", Modo::DoisSentidos, 0),
        ];
        fs::create_dir_all(raiz.join("oficina")).unwrap();
        let dados = raiz.join("dados");
        let state = AppState::load(dados.clone());
        let limpeza = LimpezaDoCache::preparar(&state, &raiz).await;
        let versao = state.rclone.call(
            "core/version",
            serde_json::json!({}),
            Duration::from_secs(5),
        );
        let versao = versao.await.expect("core/version");
        eprintln!("motor: rclone {}", versao["version"]);
        for pasta in &pastas {
            fs::create_dir_all(&pasta.local).unwrap();
            fs::create_dir_all(&pasta.nuvem).unwrap();
            let mut perfil = perfil_real(pasta.id, &pasta.conta, &pasta.local);
            perfil.remote_path = pasta.id.into();
            perfil.modo = pasta.modo.clone();
            perfil.resync_needed = !pasta.modo.e_backup();
            perfil.last_sync = None;
            state.profiles.lock().await.push(perfil);
        }
        let perfis = state.profiles.lock().await.clone();
        state.save_profiles(&perfis).unwrap();
        state.condicoes.fixar(None, None);
        let mut lugares = vec![dados.join("lixeira")];
        lugares.extend(bases.iter().map(|base| base.join(LIXEIRA_DA_NUVEM)));
        for pasta in &pastas {
            lugares.extend([pasta.local.clone(), pasta.nuvem.clone()]);
        }
        let comum = Arc::new(Comum {
            app: RwLock::new(Arc::new(state)),
            registro: Mutex::default(),
            lixeira: tokio::sync::Mutex::new(()),
            lixeiras_das_nuvens: tokio::sync::Mutex::new(()),
            bases,
            lugares,
            dados,
            fim: AtomicBool::new(false),
            concluidas: AtomicU64::new(0),
            pedidos_em_curso: Mutex::default(),
            maior_espera_ms: AtomicU64::new(0),
            falha: Mutex::default(),
            inicio: Instant::now(),
        });
        let mut fundo = JoinSet::new();
        fundo.spawn(monitorar(comum.clone()));
        fundo.spawn(devolver(comum.clone()));
        fundo.spawn(vigiar_a_fila(comum.clone()));
        let mut teste = Self {
            raiz,
            comum,
            pastas,
            conta_de_fora,
            serie: 0,
            sorte: Sorte(semente.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            tarefas: JoinSet::new(),
            fundo,
            retratos_da_parada: Default::default(),
            medidas: Vec::new(),
            rodadas_ate_convergir: BTreeMap::new(),
            servidor,
            maior_arquivo,
            passo: 0,
            barrado: false,
            salvos_no_destino: Vec::new(),
            _limpeza: limpeza,
        };
        teste.primeiros_arquivos().await;
        Some(teste)
    }

    async fn app(&self) -> Arc<AppState> {
        self.comum.app.read().await.clone()
    }

    fn contar(&self, o_que: impl Into<String>) {
        self.comum.contar(o_que);
    }

    // ------------------------------------------------------------- a pessoa ---

    fn tamanho(&mut self) -> usize {
        match self.sorte.ate(100) {
            0..=5 => 0,
            6..=79 => 20 + self.sorte.ate(50_000),
            80..=96 => 50_000 + self.sorte.ate(2_000_000),
            _ => 2_000_000 + self.sorte.ate(28_000_000),
        }
        .min(self.maior_arquivo)
    }

    /// Prepara fora das pastas um arquivo novo, com uma data que nenhum outro tem.
    fn preparar(&mut self, tamanho: usize) -> (u64, PathBuf) {
        self.serie += 1;
        let caminho = self.raiz.join("oficina").join(self.serie.to_string());
        fs::write(&caminho, conteudo(self.serie, tamanho)).unwrap();
        let ha = DIAS_ATRAS * 86_400 - self.serie * 3;
        let arquivo = fs::File::options().write(true).open(&caminho).unwrap();
        arquivo
            .set_modified(self.zero() - Duration::from_secs(ha))
            .unwrap();
        (self.serie, caminho)
    }

    fn zero(&self) -> SystemTime {
        SystemTime::now() - self.comum.inicio.elapsed()
    }

    /// A pessoa apagou ou trocou uma cópia: se era a única, foi ela quem o perdeu.
    fn pessoa_tirou(&self, lido: Option<Lido>) {
        if let Some(Lido::Inteiro(serie)) = lido {
            if self.comum.onde_esta(serie).is_empty() {
                self.comum.registro.lock().unwrap().vivos.remove(&serie);
                self.comum.anotar(format!("#{serie} era a única cópia"));
            }
        }
    }

    /// A origem do backup mudou pela mão da pessoa neste caminho.
    fn acertar_a_origem(&self, qual: usize, na_nuvem: bool, nome: &str) {
        let pasta = &self.pastas[qual];
        if pasta.origem_na_nuvem() != Some(na_nuvem) {
            return;
        }
        let caminho = pasta.lado(na_nuvem).join(nome);
        let agora = ler(&caminho, false)
            .and_then(|lido| Some((lido, fs::metadata(&caminho).ok()?.modified().ok()?)));
        let mut registro = self.comum.registro.lock().unwrap();
        let origem = registro.origens.entry(pasta.id).or_default();
        match agora {
            Some(agora) => origem.insert(nome.to_string(), agora),
            None => origem.remove(nome),
        };
    }

    fn pessoa_mexeu_em(&mut self, caminho: &Path) {
        self.salvos_no_destino
            .retain(|(_, _, lugar)| lugar != caminho);
        self.comum.pessoa_mexeu_em(caminho);
    }

    fn gravar(&mut self, qual: usize, na_nuvem: bool, nome: &str, tamanho: usize) {
        let caminho = self.pastas[qual].lado(na_nuvem).join(nome);
        if caminho.is_dir() || fs::create_dir_all(caminho.parent().unwrap()).is_err() {
            return;
        }
        let (serie, pronto) = self.preparar(tamanho);
        let antigo = ler(&caminho, false);
        // De uma vez, como os editores que salvam ao lado e trocam.
        if fs::rename(&pronto, &caminho).is_err() {
            return;
        }
        self.pessoa_mexeu_em(&caminho);
        if tamanho > 0 {
            self.comum.registro.lock().unwrap().vivos.insert(serie);
        }
        let lado = if na_nuvem { "nuvem" } else { "pc" };
        let id = self.pastas[qual].id;
        self.comum.anotar(format!(
            "gravou #{serie} ({tamanho}) em {id}/{lado}/{nome:?}, no lugar de {antigo:?}"
        ));
        // Nos dois sentidos, os dois lados recebem.
        let recebe = self.pastas[qual].origem_na_nuvem() != Some(na_nuvem);
        if recebe {
            self.salvos_no_destino.push((serie, id, caminho));
        }
        self.acertar_a_origem(qual, na_nuvem, nome);
        self.pessoa_tirou(antigo);
    }

    fn apagar(&mut self, qual: usize, na_nuvem: bool, nome: &str) {
        let caminho = self.pastas[qual].lado(na_nuvem).join(nome);
        let antigo = ler(&caminho, false);
        if fs::remove_file(&caminho).is_err() {
            return;
        }
        self.pessoa_mexeu_em(&caminho);
        let id = self.pastas[qual].id;
        self.comum.anotar(format!(
            "apagou {antigo:?} de {id}/{}/{nome:?}",
            if na_nuvem { "nuvem" } else { "pc" }
        ));
        self.acertar_a_origem(qual, na_nuvem, nome);
        self.pessoa_tirou(antigo);
    }

    fn mudar_de_lugar(&mut self, qual: usize, na_nuvem: bool, nome: &str, novo: &str) {
        let raiz = self.pastas[qual].lado(na_nuvem).to_path_buf();
        let (de, para) = (raiz.join(nome), raiz.join(novo));
        if para.exists() || fs::create_dir_all(para.parent().unwrap()).is_err() {
            return;
        }
        if fs::rename(&de, &para).is_ok() {
            self.pessoa_mexeu_em(&de);
            self.comum.anotar(format!(
                "renomeou {:?} em {}/{}: {nome:?} -> {novo:?}",
                ler(&para, false),
                self.pastas[qual].id,
                if na_nuvem { "nuvem" } else { "pc" }
            ));
            self.acertar_a_origem(qual, na_nuvem, nome);
            self.acertar_a_origem(qual, na_nuvem, novo);
        }
    }

    fn nome_ao_acaso(&mut self) -> String {
        let pasta = PASTAS[self.sorte.ate(PASTAS.len())];
        let nome = NOMES[self.sorte.ate(NOMES.len())];
        let numero = self.sorte.ate(4);
        // O número vai na frente para o fim difícil do nome continuar no fim.
        let nome = match numero {
            0 => nome.to_string(),
            _ => format!("{numero}{nome}"),
        };
        if pasta.is_empty() {
            nome
        } else {
            format!("{pasta}/{nome}")
        }
    }

    fn um_existente(&mut self, qual: usize, na_nuvem: bool) -> Option<String> {
        let todos: Vec<_> = arvore(self.pastas[qual].lado(na_nuvem), false)
            .into_keys()
            .collect();
        (!todos.is_empty()).then(|| todos[self.sorte.ate(todos.len())].clone())
    }

    /// Uma mudança da pessoa. Nos backups, mais na origem que no destino.
    fn pessoa_mexe(&mut self) {
        let qual = self.sorte.ate(3);
        let na_nuvem = match self.pastas[qual].origem_na_nuvem() {
            None => self.sorte.ate(2) == 0,
            Some(origem) => origem == (self.sorte.ate(4) != 0),
        };
        let existente = self.um_existente(qual, na_nuvem);
        let acao = self.sorte.ate(20);
        let Some(existente) = existente.filter(|_| acao >= 7) else {
            let (nome, tamanho) = (self.nome_ao_acaso(), self.tamanho());
            self.gravar(qual, na_nuvem, &nome, tamanho);
            return self.contar("pessoa: criou ou salvou por cima");
        };
        let caminho = self.pastas[qual].lado(na_nuvem).join(&existente);
        match acao {
            7..=9 => {
                let tamanho = fs::metadata(&caminho).map_or(0, |m| m.len()) as usize;
                self.gravar(qual, na_nuvem, &existente, tamanho);
                self.contar("pessoa: editou, mesmo tamanho");
            }
            10..=11 => {
                let tamanho = self.tamanho();
                self.gravar(qual, na_nuvem, &existente, tamanho);
                self.contar("pessoa: editou");
            }
            12..=14 => {
                self.apagar(qual, na_nuvem, &existente);
                self.contar("pessoa: apagou");
            }
            15..=16 => {
                let nome = self.nome_ao_acaso();
                let pasta = existente.rsplit_once('/').map_or("", |(pasta, _)| pasta);
                let nome = nome.rsplit_once('/').map_or(&*nome, |(_, nome)| nome);
                let novo = match pasta {
                    "" => nome.to_string(),
                    _ => format!("{pasta}/{nome}"),
                };
                self.mudar_de_lugar(qual, na_nuvem, &existente, &novo);
                self.contar("pessoa: renomeou");
            }
            17 => {
                let novo = self.nome_ao_acaso();
                self.mudar_de_lugar(qual, na_nuvem, &existente, &novo);
                self.contar("pessoa: moveu");
            }
            18 => {
                let raiz = self.pastas[qual].lado(na_nuvem);
                let vazia = raiz.join(format!("vazia {}/dentro", self.serie));
                fs::create_dir_all(vazia).unwrap();
                self.contar("pessoa: criou pasta vazia");
            }
            _ => {
                let pasta = existente.split_once('/').map(|(pasta, _)| pasta);
                let Some(pasta) = pasta.map(|pasta| format!("{pasta}/")) else {
                    return;
                };
                for nome in arvore(self.pastas[qual].lado(na_nuvem), false).keys() {
                    if nome.starts_with(&pasta) {
                        self.apagar(qual, na_nuvem, nome);
                    }
                }
                let vazia = self.pastas[qual].lado(na_nuvem).join(&pasta);
                // Pode sobrar o `.partial` de uma cópia em curso.
                let _ = fs::remove_dir(vazia);
                self.contar("pessoa: apagou uma pasta");
            }
        }
    }

    /// Mais da metade da pasta de dois sentidos: a rodada tem de perguntar.
    fn apagar_quase_tudo(&mut self) {
        let na_nuvem = self.sorte.ate(2) == 0;
        let todos: Vec<_> = arvore(self.pastas[0].lado(na_nuvem), false)
            .into_keys()
            .collect();
        for nome in todos.iter().take(todos.len() * 3 / 4) {
            self.apagar(0, na_nuvem, nome);
        }
        self.contar("pessoa: apagou quase tudo");
    }

    /// Cada pasta com arquivos dos dois lados, e a parada já sincronizada.
    async fn primeiros_arquivos(&mut self) {
        for qual in 0..3 {
            let origem = self.pastas[qual].origem_na_nuvem();
            for i in 0..40 {
                let (nome, tamanho) = (self.nome_ao_acaso(), self.tamanho().min(200_000));
                self.gravar(qual, origem.unwrap_or(i % 2 == 0), &nome, tamanho);
            }
        }
        for pasta in PASTAS {
            // Os `.tmp` entram e saem com as regras.
            for nome in NOMES.iter().filter(|nome| !nome.ends_with(".tmp")) {
                let nome = Path::new(pasta).join(nome);
                self.gravar(3, false, &nome.to_string_lossy(), 3000);
            }
        }
        self.assentar().await;
        self.convergir().await;
        let parada = &self.pastas[3];
        assert_eq!(arvore(&parada.nuvem, true).len(), 72);
        self.retratos_da_parada = (retrato(&parada.local), retrato(&parada.nuvem));
    }

    // ----------------------------------------------------------------- o app ---

    /// Uma rodada, como a pede o agendador ou o botão.
    async fn pedir_rodada(&mut self, qual: usize, automatica: bool) {
        let (comum, app, id) = (self.comum.clone(), self.app().await, self.pastas[qual].id);
        comum.pedidos_em_curso.lock().unwrap().push(id);
        let respondido = PedidoEmCurso(comum.clone(), id);
        self.tarefas.spawn(async move {
            let _respondido = respondido;
            let pedido = if automatica {
                super::start_profile_auto(&app, id).await
            } else {
                super::start_profile(&app, id, false).await
            };
            let quem = if automatica { "automática" } else { "pedida" };
            comum.contar(match pedido {
                Ok(_) => format!("rodada {quem}: começou"),
                Err(erro) => format!(
                    "rodada {quem}: recusada ({})",
                    erro.code.unwrap_or(erro.message)
                ),
            });
        });
    }

    /// A pessoa responde à pasta que espera por ela.
    async fn responder(&mut self, qual: usize) -> bool {
        let (app, id) = (self.app().await, self.pastas[qual].id);
        let perfil = self.perfil(&app, id).await;
        if !perfil.deletes_blocked && !perfil.espera_ressincronizar() {
            return false;
        }
        let resposta = if perfil.deletes_blocked && self.sorte.ate(2) == 0 {
            self.contar("app: exclusões confirmadas");
            super::start_profile_confirmando_exclusoes(&app, id).await
        } else {
            self.contar("app: restaurar ou ressincronizar");
            super::start_profile(&app, id, true).await
        };
        if let Err(erro) = resposta {
            let causa = erro.code.unwrap_or(erro.message);
            self.contar(format!("app: resposta recusada ({causa})"));
        }
        true
    }

    async fn perfil(&self, app: &AppState, id: &str) -> Profile {
        let perfis = app.profiles.lock().await;
        perfis.iter().find(|p| p.id == id).unwrap().clone()
    }

    async fn pausar(&self) {
        let app = self.app().await;
        let admissao = app.admissao.lock().await;
        app.paused.store(true, Ordering::SeqCst);
        drop(admissao);
        let cortadas = app.pastas_rodando().await;
        let falhas = stop_running_jobs(&app).await;
        self.comum.ver_lixeiras_das_nuvens(&app, &cortadas).await;
        self.contar("app: pausou");
        self.comum.anotar(format!("pausou, {falhas} por parar"));
    }

    async fn continuar(&mut self) {
        let app = self.app().await;
        if !app.paused.swap(false, Ordering::SeqCst) {
            return;
        }
        self.contar("app: continuou");
        self.comum.anotar("continuou".into());
        let ids = perfis_para_retomar(&app.profiles.lock().await);
        for qual in 0..self.pastas.len() {
            if ids.iter().any(|id| id == self.pastas[qual].id) {
                self.pedir_rodada(qual, true).await;
            }
        }
    }

    async fn matar_o_motor(&self) {
        let app = self.app().await;
        let Some(pid) = app.rclone.pid().await else {
            return;
        };
        let cortadas = app.pastas_rodando().await;
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
        // O servidor ainda pode terminar o último pedido.
        tokio::time::sleep(Duration::from_millis(30)).await;
        self.comum.ver_lixeiras_das_nuvens(&app, &cortadas).await;
        self.contar("app: motor morto");
        self.comum.anotar("matou o motor".into());
    }

    /// Fecha o app, ou o derruba junto com o motor, e abre outro sobre os mesmos dados.
    async fn reabrir(&mut self, derrubado: bool) {
        let app = self.app().await;
        if derrubado {
            self.matar_o_motor().await;
            self.tarefas.abort_all();
        } else {
            let cortadas = app.pastas_rodando().await;
            super::parar_ao_sair(&app).await;
            self.comum.ver_lixeiras_das_nuvens(&app, &cortadas).await;
        }
        let espera = async { while self.tarefas.join_next().await.is_some() {} };
        if tokio::time::timeout(Duration::from_secs(30), espera)
            .await
            .is_err()
        {
            self.comum
                .falhar("um pedido não terminou 30 s depois de sair do app".into());
        }
        let mut atual = self.comum.app.write().await;
        app.rclone.stop().await;
        let novo = AppState::load(self.comum.dados.clone());
        novo.condicoes.fixar(None, None);
        assert!(
            novo.recuperacao.is_empty(),
            "dados ilegíveis ao reabrir: {:?}",
            novo.recuperacao
        );
        *atual = Arc::new(novo);
        drop(atual);
        self.barrado = false;
        let como = if derrubado { "caiu" } else { "saiu" };
        self.contar(format!("app: {como} e reabriu"));
        self.comum.anotar(format!("{como} e reabriu"));
    }

    async fn ver_previa(&mut self) {
        let (qual, desiste) = (self.sorte.ate(4), self.sorte.ate(4) == 0);
        let (app, id) = (self.app().await, self.pastas[qual].id);
        let previa = async {
            match prever(&app, id).await {
                Ok(_) => self.contar("app: prévia"),
                Err(erro) => self.contar(format!(
                    "app: prévia recusada ({})",
                    erro.code.unwrap_or(erro.message)
                )),
            }
        };
        let cancela = async {
            if desiste {
                tokio::time::sleep(Duration::from_millis(150)).await;
                cancelar(&app, id, None).await;
            }
        };
        tokio::join!(previa, cancela);
    }

    /// Enviar pela aba Arquivos, às vezes com o motor morrendo no meio.
    async fn enviar_um(&mut self) {
        let qual = [0, 0, 2][self.sorte.ate(3)];
        let (nome, tamanho) = (self.nome_ao_acaso(), self.tamanho());
        let (serie, pronto) = self.preparar(tamanho);
        let so_o_nome = nome.rsplit('/').next().unwrap().to_string();
        let origem = self.raiz.join("oficina/enviar").join(&so_o_nome);
        fs::create_dir_all(origem.parent().unwrap()).unwrap();
        fs::rename(pronto, &origem).unwrap();
        let pasta = &self.pastas[qual];
        let destino = match nome.rsplit_once('/') {
            Some((dentro, _)) => format!("{}/{dentro}", pasta.id),
            None => pasta.id.to_string(),
        };
        let antigo = ler(&pasta.nuvem.join(&nome), false);
        let (app, conta) = (self.app().await, pasta.conta.clone());
        let (troca, morre) = (self.sorte.ate(2) == 0, self.sorte.ate(12) == 0);
        let texto = origem.to_string_lossy().into_owned();
        let envio = enviar(&app, &conta, &destino, &texto, Some(troca));
        let queda = async {
            if morre {
                tokio::time::sleep(Duration::from_millis(60)).await;
                self.matar_o_motor().await;
            }
        };
        let (enviado, ()) = tokio::join!(envio, queda);
        self.comum.anotar(format!(
            "enviou #{serie} para {destino:?} no lugar de {antigo:?}: {:?}",
            enviado.as_ref().map(|_| ())
        ));
        self.acertar_a_origem(qual, true, &nome);
        match enviado {
            Ok((_, _, cobertos)) => {
                if tamanho > 0 {
                    self.comum.registro.lock().unwrap().vivos.insert(serie);
                }
                self.contar("app: enviou");
                self.tarefas
                    .spawn(async move { sincronizar_depois_do_envio(&app, &cobertos).await });
            }
            Err(erro) => {
                let causa = erro.code.unwrap_or_else(|| "sem código".into());
                self.contar(format!("app: envio recusado ({causa})"));
            }
        }
        let _ = fs::remove_file(origem);
    }

    /// Copiar uma pasta de outra nuvem para dentro da de dois sentidos.
    async fn copiar_de_outra_nuvem(&mut self) {
        let outra = self.raiz.join("outra-nuvem");
        let _ = fs::remove_dir_all(outra.join("levar"));
        let mut origem = Vec::new();
        for _ in 0..6 {
            let (nome, tamanho) = (self.nome_ao_acaso(), self.tamanho().min(3_000_000));
            let (serie, pronto) = self.preparar(tamanho);
            let caminho = outra.join("levar").join(&nome);
            fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            fs::rename(pronto, caminho).unwrap();
            origem.push((serie, nome));
        }
        let antes = retrato(&outra);
        let local = |conta: &str, caminho: &str| Local {
            conta: conta.into(),
            caminho: caminho.into(),
        };
        let pedido = Pedido {
            origem: local(&self.conta_de_fora, "levar"),
            destino: local(&self.pastas[0].conta, "dois"),
            provedor_origem: "drive".into(),
            provedor_destino: "nextcloud".into(),
        };
        let app = self.app().await;
        let interrompe = self.sorte.ate(6);
        let (aviso, admitida) = oneshot::channel();
        let corte = async {
            tokio::time::sleep(Duration::from_millis(120)).await;
            match interrompe {
                0 => app.entre_nuvens.cancelar(),
                1 => self.matar_o_motor().await,
                _ => {}
            }
        };
        let (resultado, ()) = tokio::join!(copiar(&app, &pedido, aviso), corte);
        assert_eq!(
            retrato(&outra),
            antes,
            "a origem da cópia entre nuvens mudou"
        );
        let Some(resultado) = resultado else {
            let erro = admitida.await.unwrap().unwrap_err();
            let causa = erro.code.unwrap_or(erro.message);
            return self.contar(format!("app: cópia entre nuvens recusada ({causa})"));
        };
        let fim = match (&resultado.erro, resultado.cancelada) {
            (Some(_), _) => "parou",
            (_, true) => "cancelada",
            _ => "terminou",
        };
        self.contar(format!("app: cópia entre nuvens {fim}"));
        let mut chegaram = 0;
        for (serie, nome) in origem {
            let destino = self.pastas[0].nuvem.join("levar").join(nome);
            if ler(&destino, true) == Some(Lido::Inteiro(serie)) {
                self.comum.registro.lock().unwrap().vivos.insert(serie);
                chegaram += 1;
            }
        }
        self.comum.anotar(format!(
            "copiou entre nuvens: {fim}, {chegaram} no lugar, {} copiados, {} falhas {:?}",
            resultado.copiados, resultado.falhas, resultado.detalhes_das_falhas
        ));
        self.tarefas
            .spawn(async move { depois(&app, &pedido, &resultado).await });
    }

    async fn restaurar_da_lixeira(&mut self) {
        let app = self.app().await;
        let itens = varrer_lixeira(&app.dir, now_ms());
        let itens: Vec<_> = itens
            .into_iter()
            .filter(|item| matches!(item.profile_id.as_deref(), Some("dois" | "desce")))
            .collect();
        if itens.is_empty() {
            return;
        }
        let item = &itens[self.sorte.ate(itens.len())];
        let destino = self
            .pastas
            .iter()
            .find(|p| Some(p.id) == item.profile_id.as_deref())
            .unwrap()
            .local
            .join("d1");
        fs::create_dir_all(&destino).unwrap();
        let _so_um = self.comum.lixeira.lock().await;
        let destino = destino.to_string_lossy().into_owned();
        let feito = restaurar_item(&app, item.id.clone(), destino).await;
        self.comum
            .anotar(format!("restaurou {:?}: {feito:?}", item.id));
        self.contar(match feito {
            Ok(_) => "app: restaurou item".into(),
            Err(erro) => format!(
                "app: item não restaurado ({})",
                erro.code.unwrap_or(erro.message)
            ),
        });
    }

    async fn restaurar_versao(&mut self) {
        let app = self.app().await;
        let qual = self.sorte.ate(3);
        // Uma guardada de verdade; na nuvem o nome vem depois do dia.
        let id = self.pastas[qual].id;
        let base = self.pastas[qual].nuvem.parent().unwrap();
        let guardados: Vec<String> = arvore(&base.join(LIXEIRA_DA_NUVEM).join(id), false)
            .into_keys()
            .filter_map(|nome| nome.split_once('/').map(|(_, nome)| nome.to_string()))
            .chain(arvore(&app.dir.join("lixeira").join(id), false).into_keys())
            .filter_map(|nome| {
                let nome = super::backup::sem_a_rodada(&format!("{id}/{nome}"));
                nome.split_once('/').map(|(_, nome)| nome.to_string())
            })
            .collect();
        if guardados.is_empty() {
            return;
        }
        let nome = guardados[self.sorte.ate(guardados.len())].clone();
        let formas = [nome.clone()];
        let _so_um = self.comum.lixeira.lock().await;
        let mut versoes = versoes::no_computador(&app, id, &formas)
            .await
            .unwrap_or_default();
        versoes.extend(
            versoes::na_nuvem(&app, id, &formas)
                .await
                .unwrap_or_default(),
        );
        if versoes.is_empty() {
            return self.contar("app: nenhuma versão listada");
        }
        let versao = &versoes[self.sorte.ate(versoes.len())];
        let feito = versoes::restaurar(&app, &versao.id).await;
        self.comum
            .anotar(format!("restaurou a versão {:?}: {feito:?}", versao.id));
        self.contar(match feito {
            Ok(_) => format!("app: restaurou versão ({:?})", versao.onde),
            Err(erro) => format!(
                "app: versão não restaurada ({})",
                erro.code.unwrap_or(erro.message)
            ),
        });
    }

    /// Esvaziar é escolha da pessoa: o que estava na lixeira deixa de ser devido.
    async fn esvaziar(&mut self) {
        let app = self.app().await;
        // Quem espera a vez poderia começar a guardar arquivos no meio da conferência.
        let em_andamento = app.pastas_em_andamento().await.len();
        if em_andamento > app.pending_jobs().await.len() || em_andamento > 1 {
            return;
        }
        let na_nuvem = self.sorte.ate(2) == 0;
        if na_nuvem && em_andamento > 0 {
            return;
        }
        let _so_um = self.comum.lixeira.lock().await;
        let lixeiras: Vec<PathBuf> = if na_nuvem {
            self.comum
                .bases
                .iter()
                .map(|b| b.join(LIXEIRA_DA_NUVEM))
                .collect()
        } else {
            vec![app.dir.join("lixeira")]
        };
        self.comum.ver_lixeiras_das_nuvens(&app, &[]).await;
        let guardados: HashSet<Lido> = lixeiras
            .iter()
            .flat_map(|lixeira| arvore(lixeira, false).into_values())
            .collect();
        let mut fins = Vec::new();
        if na_nuvem {
            for (conta, provedor) in [(0, "nextcloud"), (1, "alias")] {
                let nuvem = &self.comum.bases[conta];
                let conta = self.pastas.iter().find(|p| p.nuvem.starts_with(nuvem));
                let conta = conta.unwrap().conta.clone();
                let feito = esvaziar_lixeira_da_nuvem(&app, &conta, provedor).await;
                fins.push(feito.err().map(|erro| erro.code.unwrap_or(erro.message)));
            }
        } else {
            let feito = esvaziar_lixeira_local(&app).await;
            fins.push(feito.err().map(|erro| erro.code.unwrap_or(erro.message)));
        }
        let onde = if na_nuvem { "nuvem" } else { "computador" };
        for fim in &fins {
            let fim = fim.clone().unwrap_or_else(|| "vazia".into());
            self.contar(format!("app: esvaziou a lixeira ({onde}): {fim}"));
        }
        self.comum.anotar(format!("esvaziou ({onde}): {fins:?}"));
        let mut registro = self.comum.registro.lock().unwrap();
        registro
            .na_lixeira_da_nuvem
            .retain(|lugar, _| lugar.exists());
        drop(registro);
        for guardado in guardados {
            self.pessoa_tirou(Some(guardado));
        }
    }

    async fn mudar_regra(&mut self) {
        let app = self.app().await;
        let feito = if self.sorte.ate(2) == 0 {
            let com_tmp = self.sorte.ate(2) == 0;
            let regras = [Some("*.tmp"), None][usize::from(com_tmp)];
            let regras: Vec<String> = regras.into_iter().map(String::from).collect();
            self.comum.anotar(format!("regras: {regras:?}"));
            let novos = |atual: &crate::models::Settings| {
                let mut novos = atual.clone();
                novos.ignore_rules = regras;
                Ok(novos)
            };
            gravar_ajustes(&app, novos).await.map(|_| ())
        } else {
            let mut perfil = self.perfil(&app, "dois").await;
            perfil.excluded_folders = match perfil.excluded_folders.is_empty() {
                true => vec![PASTA_EXCLUIVEL.into()],
                false => vec![],
            };
            self.comum
                .anotar(format!("excluídas: {:?}", perfil.excluded_folders));
            let cortadas = app.pastas_rodando().await;
            let sem_contas = || async { Ok(Vec::new()) };
            let feito = editar_pasta(&app, perfil, sem_contas).await.map(|_| ());
            self.comum.ver_lixeiras_das_nuvens(&app, &cortadas).await;
            feito
        };
        self.contar(match feito {
            Ok(()) => "app: mudou uma regra".into(),
            Err(erro) => format!("app: regra recusada ({})", erro.message),
        });
    }

    /// Fora da tomada: só o que é automático espera.
    async fn mudar_condicao(&mut self) {
        let app = self.app().await;
        let barrar = !self.barrado;
        self.barrado = barrar;
        app.settings.lock().await.pausar_na_bateria = Some(30);
        app.condicoes.fixar(
            Some(Bateria {
                carga: 5,
                na_tomada: !barrar,
            }),
            None,
        );
        self.contar(match barrar {
            true => "app: condição barrou",
            false => "app: condição liberou",
        });
        if barrar {
            let ocupada = |pastas: Vec<String>| pastas.iter().any(|id| id == "parada");
            // Os pedidos primeiro: um que acabe entre as duas leituras já deixou a tarefa.
            let pedida = {
                let pedidos = self.comum.pedidos_em_curso.lock().unwrap();
                pedidos.contains(&"parada")
            };
            let antes = pedida || ocupada(app.pastas_em_andamento().await);
            let resposta = super::start_profile_auto(&app, "parada").await;
            let depois = ocupada(app.pastas_em_andamento().await);
            match resposta.map_err(|erro| erro.code.unwrap_or(erro.message)) {
                Err(codigo) if codigo == FORA_DAS_CONDICOES || codigo == PAUSADA => {}
                // Com a pasta já em andamento ela é aceita calada e não começa nada.
                // Ocupada só depois não serve: poderia ser a própria automática.
                Ok(_) if antes => self.contar("app: automática com a pasta ocupada"),
                outra => self.comum.falhar(format!(
                    "automática fora das condições: {:?}, ocupada depois: {depois}",
                    outra.map(|_| "aceita")
                )),
            }
            return;
        }
        for id in app.condicoes.tomar_adiadas() {
            self.contar("app: adiada pedida ao liberar");
            let qual = self.pastas.iter().position(|p| p.id == id).unwrap();
            self.pedir_rodada(qual, true).await;
        }
    }

    async fn resolver_conflito(&mut self) {
        let app = self.app().await;
        let conflitos = scan_conflicts_inner(&app).await;
        if conflitos.is_empty() {
            return;
        }
        let conflito = conflitos[self.sorte.ate(conflitos.len())].clone();
        let acao = ["remote", "local", "both"][self.sorte.ate(3)];
        let pasta = fs::canonicalize(&conflito.local_folder).unwrap();
        let raiz = fs::canonicalize(&self.pastas[0].local).unwrap();
        let remoto = format!("{}:dois", self.pastas[0].conta);
        let Some(reserva) = app.reservar("dois").await else {
            return self.contar("app: conflito espera a rodada");
        };
        if app.perfil_tem_job_pendente("dois").await {
            return self.contar("app: conflito espera a rodada");
        }
        let _so_um = self.comum.lixeira.lock().await;
        let feito = resolver_com_a_pasta_reservada(
            &app,
            acao,
            &conflito.base_name,
            &pasta,
            ("dois", &raiz, &remoto),
            (conflito.path1.clone(), conflito.path2.clone()),
        )
        .await;
        drop(reserva);
        self.comum.anotar(format!(
            "conflito {:?} em {:?}, {acao}: {feito:?}",
            conflito.base_name, conflito.local_folder
        ));
        self.contar(match &feito {
            Ok(()) => format!("app: conflito resolvido ({acao})"),
            Err(erro) => format!("app: conflito recusado ({})", erro.message),
        });
        if feito.is_ok() {
            self.tarefas.spawn(async move {
                let _ = rodar_depois_de_resolver(&app, "dois").await;
            });
        }
    }

    // ------------------------------------------------------------ os passos ---

    async fn dar_um_passo(&mut self) {
        self.passo += 1;
        let app = self.app().await;
        self.comum.ver_lixeiras_das_nuvens(&app, &[]).await;
        while self.tarefas.try_join_next().is_some() {}
        let app = self.app().await;
        self.salvos_no_destino.clear();
        let mut ocupadas = app.pastas_em_andamento().await;
        for _ in 0..1 + self.sorte.ate(3) {
            self.pessoa_mexe();
        }
        ocupadas.extend(app.pastas_em_andamento().await);
        for (serie, id, lugar) in self.salvos_no_destino.drain(..) {
            if ocupadas.iter().any(|ocupada| ocupada == id) {
                let mut registro = self.comum.registro.lock().unwrap();
                registro.durante_a_rodada.insert(serie, (id, lugar));
            }
        }
        if app.paused.load(Ordering::SeqCst) && self.sorte.ate(3) == 0 {
            self.continuar().await;
        }
        match self.sorte.ate(100) {
            0..=29 => {
                let (qual, automatica) = (self.sorte.ate(4), self.sorte.ate(3) != 0);
                self.pedir_rodada(qual, automatica).await;
            }
            30..=33 => self.pausar().await,
            34..=36 => self.matar_o_motor().await,
            37 => self.reabrir(false).await,
            38 => self.reabrir(true).await,
            39..=42 => self.ver_previa().await,
            43..=47 => self.enviar_um().await,
            48..=49 => self.copiar_de_outra_nuvem().await,
            50..=53 => self.restaurar_da_lixeira().await,
            54..=57 => self.restaurar_versao().await,
            58 => self.esvaziar().await,
            59..=60 => self.mudar_regra().await,
            61..=62 => self.mudar_condicao().await,
            63..=68 => self.resolver_conflito().await,
            69..=71 => {
                let taxa = ["", "6M", "20M"][self.sorte.ate(3)];
                let mut ajustes = app.settings.lock().await;
                ajustes.bandwidth_up = taxa.into();
                ajustes.bandwidth_down = taxa.into();
                drop(ajustes);
                self.contar("app: mudou a velocidade");
            }
            72..=74 => {
                let id = self.pastas[self.sorte.ate(4)].id;
                let cortadas = app.pastas_rodando().await;
                stop_profile_jobs(&app, id).await;
                if cortadas.iter().any(|cortada| cortada == id) {
                    self.comum
                        .ver_lixeiras_das_nuvens(&app, &[id.to_string()])
                        .await;
                }
                self.contar("app: parou uma pasta");
            }
            75 if self.sorte.ate(3) == 0 => self.apagar_quase_tudo(),
            76..=80 => {
                let qual = self.sorte.ate(3);
                self.responder(qual).await;
            }
            _ => {}
        }
        let pausa = self.sorte.ate(500) as u64;
        tokio::time::sleep(Duration::from_millis(pausa)).await;
    }

    fn parar_se_falhou(&self) {
        let falha = self.comum.falha.lock().unwrap().clone();
        if let Some(falha) = falha {
            self.desistir(&falha, &[]);
        }
    }

    /// Conta tudo o que se sabe dos conteúdos `series` e falha. A pasta do teste fica.
    fn desistir(&self, falha: &str, series: &[u64]) -> ! {
        let registro = self.comum.registro.lock().unwrap();
        let de_um = |linha: &&String| {
            let mut series = series.iter();
            series.any(|s| {
                linha.contains(&format!("#{s} ")) || linha.contains(&format!("Inteiro({s})"))
            })
        };
        for linha in registro.diario.iter().filter(de_um) {
            eprintln!("  {linha}");
        }
        eprintln!("--- últimos acontecimentos");
        let ultimos = registro.diario.len().saturating_sub(80);
        for linha in &registro.diario[ultimos..] {
            eprintln!("  {linha}");
        }
        let _ = fs::write(self.raiz.join("diario.txt"), registro.diario.join("\n"));
        panic!(
            "passo {}, {:?}: {falha} (em {})",
            self.passo,
            self.comum.inicio.elapsed(),
            self.raiz.display()
        );
    }

    /// Espera o que está em curso terminar, com o app sem pausa nem condição.
    async fn assentar(&mut self) {
        let app = self.app().await;
        app.condicoes.fixar(None, None);
        self.barrado = false;
        self.continuar().await;
        loop {
            self.parar_se_falhou();
            while self.tarefas.try_join_next().is_some() {}
            if self.tarefas.is_empty()
                && app.pastas_em_andamento().await.is_empty()
                && app.pending_jobs().await.is_empty()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // O monitor ainda pode estar conferindo a lixeira da última.
        drop(self.comum.lixeira.lock().await);
    }

    /// As regras em vigor deixam este arquivo fora da pasta?
    fn fora_das_regras(nome: &str, regras: &[String], excluidas: &[String]) -> bool {
        (nome.ends_with(".tmp") && regras.iter().any(|regra| regra == "*.tmp"))
            || excluidas
                .iter()
                .any(|pasta| nome.starts_with(&format!("{pasta}/")))
    }

    /// O que falta para os lados de cada pasta concordarem.
    async fn diferencas(&self) -> Vec<String> {
        let app = self.app().await;
        let regras = app.settings.lock().await.ignore_rules.clone();
        let mut faltam = Vec::new();
        for pasta in &self.pastas {
            let excluidas = self.perfil(&app, pasta.id).await.excluded_folders;
            let ler_lado = |na_nuvem| {
                let mut lado = arvore(pasta.lado(na_nuvem), true);
                lado.retain(|nome, _| !Self::fora_das_regras(nome, &regras, &excluidas));
                lado
            };
            let (nuvem, pc) = (ler_lado(true), ler_lado(false));
            let (origem, destino) = match pasta.origem_na_nuvem() {
                Some(false) => (&pc, &nuvem),
                _ => (&nuvem, &pc),
            };
            for (nome, lido) in origem {
                if destino.get(nome) != Some(lido) {
                    let la = destino.get(nome);
                    faltam.push(format!("{}/{nome:?}: {lido:?} e {la:?}", pasta.id));
                }
            }
            if pasta.origem_na_nuvem().is_none() {
                let so_la = destino
                    .iter()
                    .filter(|(nome, _)| !origem.contains_key(*nome));
                faltam.extend(
                    so_la.map(|(nome, lido)| format!("{}/{nome:?}: só no pc {lido:?}", pasta.id)),
                );
            }
        }
        faltam
    }

    /// Sem mudanças da pessoa, até `RODADAS_PARA_CONVERGIR` rodadas de cada pasta deixam
    /// os lados de acordo. Ela responde ao que a pasta perguntar.
    async fn convergir(&mut self) {
        let mut faltam = Vec::new();
        for rodada in 0..=RODADAS_PARA_CONVERGIR {
            faltam = self.diferencas().await;
            if faltam.is_empty() && rodada > 0 {
                *self.rodadas_ate_convergir.entry(rodada).or_default() += 1;
                return;
            }
            if rodada == RODADAS_PARA_CONVERGIR {
                break;
            }
            for qual in 0..self.pastas.len() {
                if !self.responder(qual).await {
                    self.pedir_rodada(qual, false).await;
                }
            }
            self.assentar().await;
        }
        let app = self.app().await;
        for perfil in app.profiles.lock().await.iter() {
            eprintln!(
                "{}: {:?} {:?}, barrada {}",
                perfil.id, perfil.last_error, perfil.last_error_code, perfil.deletes_blocked
            );
        }
        self.desistir(&format!("não convergiu: {faltam:#?}"), &[]);
    }

    /// O que nunca pode acontecer, com o app parado.
    async fn conferir_invariantes(&self) {
        let app = self.app().await;
        self.comum.ver_lixeiras_das_nuvens(&app, &[]).await;
        let mut presentes = HashSet::new();
        let mut cortados = 0;
        for lugar in &self.comum.lugares {
            for lido in arvore(lugar, true).into_values() {
                match lido {
                    Lido::Inteiro(serie) => {
                        presentes.insert(serie);
                    }
                    Lido::Cortado(_) => cortados += 1,
                    Lido::Vazio | Lido::Outro => {}
                }
            }
        }
        let mut registro = self.comum.registro.lock().unwrap();
        if cortados > 0 {
            registro.contar("conferência com arquivo cortado em algum lugar");
        }
        let faltam: Vec<u64> = registro.vivos.difference(&presentes).copied().collect();
        let mut sumiram = Vec::new();
        for serie in faltam {
            // Limite aceito: na nuvem, uma versão por arquivo e por dia.
            let trocado = registro.substituidos.contains(&serie);
            if trocado {
                registro.trocados_no_dia += 1;
                registro.vivos.remove(&serie);
            } else {
                sumiram.push(serie);
            }
        }
        registro.vivos.extend(&presentes);
        registro.substituidos.retain(|s| !presentes.contains(s));
        drop(registro);
        if !sumiram.is_empty() {
            self.desistir(&format!("sumiram {sumiram:?}"), &sumiram);
        }
        for pasta in &self.pastas {
            let Some(na_nuvem) = pasta.origem_na_nuvem() else {
                continue;
            };
            let agora = retrato(pasta.lado(na_nuvem));
            let registro = self.comum.registro.lock().unwrap();
            let esperada = &registro.origens[pasta.id];
            if agora != *esperada {
                let nomes = agora.keys().chain(esperada.keys());
                let mudou: Vec<_> = nomes
                    .filter(|nome| agora.get(*nome) != esperada.get(*nome))
                    .map(|nome| (nome, esperada.get(nome), agora.get(nome)))
                    .collect();
                let falha = format!("a origem de {} mudou: {mudou:?}", pasta.id);
                drop(registro);
                self.desistir(&falha, &[]);
            }
        }
        let parada = &self.pastas[3];
        if (retrato(&parada.local), retrato(&parada.nuvem)) != self.retratos_da_parada {
            self.desistir("a pasta parada mudou", &[]);
        }
    }

    /// Arquivos pela metade que continuam nas pastas depois de elas concordarem.
    fn contar_cortados(&self) {
        for pasta in &self.pastas {
            for na_nuvem in [true, false] {
                for (nome, lido) in arvore(pasta.lado(na_nuvem), true) {
                    let Lido::Cortado(serie) = lido else { continue };
                    let lado = if na_nuvem { "nuvem" } else { "pc" };
                    self.contar(format!("cortado em {}/{lado}", pasta.id));
                    let onde = self.comum.onde_esta(serie);
                    self.comum.anotar(format!(
                        "CORTADO #{serie} em {}/{lado}/{nome:?}; inteiro em {onde:?}",
                        pasta.id
                    ));
                }
            }
        }
    }

    async fn medir(&mut self) {
        let app = self.app().await;
        let (memoria, abertos) = uso(std::process::id());
        let motor = app.rclone.pid().await.map_or((0, 0), uso);
        let (dados, arquivos) = tamanho_dos_dados(&self.comum.dados);
        let medida = format!(
            "{:5.0} s, passo {:5}: app {} MB e {abertos} abertos; motor {} (geração {}) {} MB e {} abertos; dados {} KB em {arquivos} arquivos; vivos {}",
            self.comum.inicio.elapsed().as_secs_f32(),
            self.passo,
            memoria / 1024,
            app.rclone.pid().await.unwrap_or(0),
            app.rclone.geracao(),
            motor.0 / 1024,
            motor.1,
            dados / 1024,
            self.comum.registro.lock().unwrap().vivos.len(),
        );
        eprintln!("{medida}");
        self.medidas.push(medida);
    }

    async fn conferir(&mut self) {
        self.assentar().await;
        self.conferir_invariantes().await;
        self.convergir().await;
        self.contar_cortados();
        self.conferir_invariantes().await;
        self.medir().await;
    }

    async fn encerrar(mut self, semente: u64) {
        self.comum.fim.store(true, Ordering::SeqCst);
        while self.fundo.join_next().await.is_some() {}
        self.app().await.rclone.stop().await;
        let registro = self.comum.registro.lock().unwrap();
        if let Some(destino) = std::env::var_os("BRISASYNC_DIARIO") {
            fs::write(destino, registro.diario.join("\n")).unwrap();
        }
        eprintln!("semente {semente}, {} passos", self.passo);
        eprintln!("rodadas até convergir: {:?}", self.rodadas_ate_convergir);
        eprintln!(
            "maior tempo da fila sem andar: {} ms",
            self.comum.maior_espera_ms.load(Ordering::SeqCst)
        );
        eprintln!(
            "limites aceitos: {} trocados no mesmo dia na nuvem ({} trocas paradas no meio), {} além das versões guardadas, salvos no destino durante a rodada {:?}",
            registro.trocados_no_dia, registro.trocas_no_meio, registro.alem_do_limite, registro.trocados_na_rodada
        );
        for (o_que, vezes) in &registro.contagem {
            eprintln!("  {vezes:5} {o_que}");
        }
        drop(registro);
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

async fn resistir(semente: u64, duracao: Duration, maior_arquivo: usize) {
    let Some(mut teste) = Teste::novo(semente, maior_arquivo).await else {
        return;
    };
    teste.medir().await;
    while teste.comum.inicio.elapsed() < duracao {
        teste.dar_um_passo().await;
        teste.parar_se_falhou();
        if teste.passo.is_multiple_of(CONFERIR_A_CADA) {
            teste.conferir().await;
        }
    }
    teste.conferir().await;
    teste.encerrar(semente).await;
}

/// A versão curta, com semente fixa.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resistencia_curta() {
    resistir(1, Duration::from_secs(9), 1_000_000).await;
}

fn da_variavel(nome: &str, padrao: u64) -> u64 {
    let valor = std::env::var(nome).ok();
    valor.map_or(padrao, |texto| texto.parse().expect(nome))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "30 minutos; ver o começo do arquivo"]
async fn resistencia_longa() {
    let semente = da_variavel("BRISASYNC_SEMENTE", now_ms());
    let duracao = Duration::from_secs(da_variavel("BRISASYNC_DURACAO_S", 1800));
    eprintln!("semente {semente}, {duracao:?}");
    resistir(semente, duracao, 30_000_000).await;
}

//! Copiar uma pasta ou um arquivo de uma nuvem para outra, na aba Arquivos.
//!
//! A origem nunca é escrita e nada no destino é trocado nem apagado. O
//! `sync/copy` direto no destino não serve, nem com `IgnoreExisting` (medido no
//! rclone 1.76.1): ele decide pela listagem do começo e troca, calado, o arquivo
//! que surgir ali durante a cópia; e um servidor que grava direto no nome final
//! (WebDAV) fica com arquivos cortados se ela parar. Por isso:
//!
//! 1. compara os dois lados, só lendo: o que já existe no destino não vai;
//! 2. envia o que falta para uma pasta do app na `.brisasync-lixeira` da conta de
//!    destino (`provisorio`), onde não há arquivo de ninguém;
//! 3. confere cada um com a origem;
//! 4. leva um por um ao lugar final com `operations/movefile` e `IgnoreExisting`,
//!    que não mexe em nada se o lugar foi ocupado;
//! 5. confere o que ficou no destino.
//!
//! **O que se aceita:** entre o `movefile` ver que o lugar está livre e o servidor
//! mover passam cerca de duas idas ao servidor, por arquivo (medido: 84 ms com o
//! servidor aqui; 200 ms, às vezes 500 ms, com 100 ms de atraso por pedido). Um
//! arquivo criado nesse intervalo pode ser trocado (ou ficar em dobro, no Google
//! Drive); não há operação que evite isso em todas as nuvens.

use super::motivos;
use super::provisorio::{self, Item, Registro};
use super::sincronia::{aplicar_bwlimit, fora_do_executor, opcoes_da_rodada};
use super::{
    colisao_de_tipo, filtro_do_tamanho, iniciar_job, parar_job, perfis, perfis_que_cobrem,
    provedor_da_conta, remote_fs, require_account, reservar_pastas, separar_remoto, sinal,
    sincronizar_depois_do_envio, tipo_na_nuvem,
};
use crate::{
    error::{AppError, AppResult},
    models::now_ms,
    state::{AppState, Transferencia},
    volume::Sentido,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, MutexGuard,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::oneshot;

pub(crate) const COPIA_EM_CURSO: &str = "copia_em_curso";

/// Nomes guardados de cada grupo do resultado.
const LIMITE_DE_NOMES: usize = 20;
/// Arquivos ao mesmo tempo onde o pedido é por arquivo.
const EM_PARALELO: usize = 4;
const PASSO: Duration = Duration::from_millis(300);
const PRAZO_DA_CONSULTA: Duration = Duration::from_secs(10);
/// Consultas seguidas sem resposta antes de dar o motor por perdido.
const FALHAS_TOLERADAS: u32 = 5;
const PRAZO_DA_PARADA: Duration = Duration::from_secs(15);
const PRAZO_PARA_MOVER: Duration = Duration::from_secs(180);
/// A cópia já terminou: conferir não pode segurar as pastas para sempre.
const PRAZO_DA_CONFERENCIA: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Local {
    pub conta: String,
    pub caminho: String,
}

pub(super) struct Pedido {
    pub origem: Local,
    /// A pasta que vai receber; o item entra nela com o nome que já tem.
    pub destino: Local,
    pub provedor_origem: String,
    pub provedor_destino: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Fase {
    Comparando,
    Enviando,
    Conferindo,
    Movendo,
    Verificando,
    Terminada,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressoDaCopia {
    pub id: u64,
    pub origem: Local,
    pub destino: Local,
    pub nome: String,
    pub fase: Fase,
    /// Arquivos já no lugar, dos que vão ser copiados.
    pub feitos: u64,
    pub total: u64,
    pub bytes: u64,
    /// `None` = algum tem tamanho desconhecido.
    pub total_bytes: Option<u64>,
    /// Pastas sincronizadas que esperam a cópia terminar.
    pub pastas: Vec<String>,
    pub cancelando: bool,
    pub resultado: Option<ResultadoDaCopia>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FalhaDaCopia {
    pub nome: String,
    pub motivo: String,
}

/// A conferência do que foi copiado, já no destino.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConferenciaDaCopia {
    pub conferem: u64,
    pub divergem: u64,
    /// Tamanho desconhecido, ou o destino não se deixou ler.
    pub sem_como_saber: u64,
    /// As duas nuvens não têm uma verificação em comum: só o tamanho foi visto.
    pub so_tamanho: bool,
    pub nomes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultadoDaCopia {
    pub copiados: u64,
    /// Já existiam no destino, iguais.
    pub iguais: u64,
    /// Os iguais foram comparados só pelo tamanho.
    pub iguais_so_no_tamanho: bool,
    /// Já existiam, com outro conteúdo.
    pub diferentes: u64,
    /// Já existiam, e não há como comparar.
    pub sem_como_saber: u64,
    /// O lugar foi ocupado durante a cópia.
    pub ocupados: u64,
    pub falhas: u64,
    pub nomes_diferentes: Vec<String>,
    pub nomes_sem_como_saber: Vec<String>,
    pub nomes_ocupados: Vec<String>,
    pub detalhes_das_falhas: Vec<FalhaDaCopia>,
    pub conferencia: Option<ConferenciaDaCopia>,
    /// A pessoa pulou, ou não deu para fazer.
    pub conferencia_pulada: bool,
    pub cancelada: bool,
    /// A cópia parou antes do fim.
    pub erro: Option<String>,
    /// Ficou no provisório algo que subiu e não foi para o lugar.
    pub sobrou: bool,
}

fn guardar_nome(nomes: &mut Vec<String>, nome: &str) {
    if nomes.len() < LIMITE_DE_NOMES {
        nomes.push(nome.to_string());
    }
}

impl ResultadoDaCopia {
    fn falhou(&mut self, nome: &str, motivo: &str) {
        self.falhas += 1;
        if self.detalhes_das_falhas.len() < LIMITE_DE_NOMES {
            self.detalhes_das_falhas.push(FalhaDaCopia {
                nome: nome.to_string(),
                motivo: motivo.to_string(),
            });
        }
    }
}

// ------------------------------------------------------------ cópia em curso ---

/// A cópia em curso, ou a última, até a tela a dispensar. Uma por vez.
#[derive(Default)]
pub struct EntreNuvens {
    progresso: Mutex<Option<ProgressoDaCopia>>,
    cancelar: AtomicBool,
    pular: AtomicBool,
}

impl EntreNuvens {
    fn trava(&self) -> MutexGuard<'_, Option<ProgressoDaCopia>> {
        self.progresso.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn progresso(&self) -> Option<ProgressoDaCopia> {
        self.trava().clone()
    }

    fn em_curso(&self) -> bool {
        self.trava()
            .as_ref()
            .is_some_and(|p| p.fase != Fase::Terminada)
    }

    /// A conta participa da cópia em curso?
    pub fn usa(&self, conta: &str) -> bool {
        self.trava().as_ref().is_some_and(|p| {
            p.fase != Fase::Terminada && (p.origem.conta == conta || p.destino.conta == conta)
        })
    }

    fn mudar(&self, mudanca: impl FnOnce(&mut ProgressoDaCopia)) {
        if let Some(progresso) = self.trava().as_mut() {
            mudanca(progresso);
        }
    }

    pub fn cancelar(&self) {
        if self.em_curso() {
            self.cancelar.store(true, Ordering::SeqCst);
            self.mudar(|p| p.cancelando = true);
        }
    }

    pub fn pular_conferencia(&self) {
        if self.em_curso() {
            self.pular.store(true, Ordering::SeqCst);
        }
    }

    fn dispensar(&self) {
        let mut progresso = self.trava();
        if progresso
            .as_ref()
            .is_some_and(|p| p.fase == Fase::Terminada)
        {
            *progresso = None;
        }
    }

    fn comecar(&self, pedido: &Pedido, nome: &str) -> AppResult<EmCurso<'_>> {
        static PROXIMA: AtomicU64 = AtomicU64::new(1);
        let mut progresso = self.trava();
        if progresso
            .as_ref()
            .is_some_and(|p| p.fase != Fase::Terminada)
        {
            return Err(AppError::com_codigo(
                COPIA_EM_CURSO,
                crate::idioma::texto(
                    "já há uma cópia entre nuvens em andamento; espere terminar ou cancele-a",
                    "a copy between clouds is already in progress; wait for it to finish or cancel it",
                ),
            ));
        }
        self.cancelar.store(false, Ordering::SeqCst);
        self.pular.store(false, Ordering::SeqCst);
        let id = PROXIMA.fetch_add(1, Ordering::SeqCst);
        *progresso = Some(ProgressoDaCopia {
            id,
            origem: pedido.origem.clone(),
            destino: pedido.destino.clone(),
            nome: nome.to_string(),
            fase: Fase::Comparando,
            feitos: 0,
            total: 0,
            bytes: 0,
            total_bytes: None,
            pastas: Vec::new(),
            cancelando: false,
            resultado: None,
        });
        Ok(EmCurso {
            copias: self,
            id,
            admitida: false,
        })
    }
}

/// Enquanto existir, a cópia está em curso. Largada antes da hora (pânico, tarefa
/// abortada), a cópia aparece como interrompida em vez de presa.
struct EmCurso<'a> {
    copias: &'a EntreNuvens,
    id: u64,
    admitida: bool,
}

impl EmCurso<'_> {
    fn terminar(self, resultado: ResultadoDaCopia) {
        self.copias.mudar(|p| {
            p.fase = Fase::Terminada;
            p.pastas.clear();
            p.resultado = Some(resultado);
        });
    }
}

impl Drop for EmCurso<'_> {
    fn drop(&mut self) {
        let mut progresso = self.copias.trava();
        if !self.admitida {
            *progresso = None;
        } else if let Some(p) = progresso.as_mut().filter(|p| p.fase != Fase::Terminada) {
            p.fase = Fase::Terminada;
            p.pastas.clear();
            p.resultado = Some(ResultadoDaCopia {
                erro: Some(
                    crate::idioma::texto(
                        "a cópia foi interrompida; repita para copiar o que falta",
                        "the copy was interrupted; repeat it to copy what is missing",
                    )
                    .to_string(),
                ),
                ..ResultadoDaCopia::default()
            });
        }
    }
}

/// As pastas sincronizadas que a cópia pode atingir. Solta ao sair de escopo.
pub(super) struct Reserva<'a> {
    state: &'a AppState,
    pastas: Vec<String>,
}

impl<'a> Reserva<'a> {
    pub(super) async fn tomar(state: &'a AppState, pastas: Vec<String>) -> AppResult<Self> {
        reservar_pastas(state, &pastas).await?;
        for id in &pastas {
            state.lixeira_nuvem.marcar_reservada(id, true);
        }
        Ok(Self { state, pastas })
    }
}

impl Drop for Reserva<'_> {
    fn drop(&mut self) {
        for id in &self.pastas {
            self.state.lixeira_nuvem.marcar_reservada(id, false);
            self.state.soltar_pasta(id);
        }
    }
}

// ------------------------------------------------------------------ recusas ---

fn partes(caminho: &str) -> impl Iterator<Item = &str> {
    caminho.split('/').filter(|parte| !parte.is_empty())
}

pub(super) fn juntar(pasta: &str, nome: &str) -> String {
    let pasta = pasta.trim_matches('/');
    match (pasta.is_empty(), nome.is_empty()) {
        (true, _) => nome.to_string(),
        (_, true) => pasta.to_string(),
        _ => format!("{pasta}/{nome}"),
    }
}

/// O que não depende da nuvem. Devolve o nome do item e onde ele vai ficar.
fn conferir_pedido(pedido: &Pedido) -> AppResult<(String, String)> {
    for lado in [&pedido.origem, &pedido.destino] {
        if !partes(&lado.caminho).all(|parte| parte != "." && parte != "..") {
            return Err(AppError::new(crate::idioma::texto(
                "caminho na nuvem inválido",
                "invalid cloud path",
            )));
        }
        if partes(&lado.caminho).any(|parte| parte.eq_ignore_ascii_case(".brisasync-lixeira")) {
            return Err(AppError::new(crate::idioma::texto(
                "a lixeira na nuvem não pode ser copiada nem receber uma cópia; escolha outra pasta",
                "the cloud trash can't be copied or receive a copy; choose another folder",
            )));
        }
    }
    let origem = pedido.origem.caminho.trim_matches('/');
    // Sem nome (a conta inteira), o conteúdo vai direto para a pasta escolhida.
    let nome = if origem.is_empty() {
        String::new()
    } else {
        separar_remoto(origem, false)?.1
    };
    let base = juntar(&pedido.destino.caminho, &nome);
    let sem_caixa = perfis::nuvem_sem_diferenciar_maiusculas(Some(&pedido.provedor_origem));
    if pedido.origem.conta == pedido.destino.conta
        && perfis::remotos_se_sobrepoem(origem, &base, sem_caixa)
    {
        return Err(AppError::com_codigo(
            "mesmo_lugar",
            crate::idioma::texto(
                "o destino é o próprio lugar da origem, ou um está dentro do outro; escolha outra pasta",
                "the destination is where the source already is, or one is inside the other; choose another folder",
            ),
        ));
    }
    Ok((nome, base))
}

// -------------------------------------------------------- pedidos ao motor ---

/// Por que um passo não chegou ao fim.
enum Parada {
    Cancelada,
    /// O motor parou ou deixou de responder: não há como continuar.
    Motor(AppError),
}

/// Uma tarefa do rclone que terminou com erro; as outras podem seguir.
struct Falhou(String);

struct Copia<'a> {
    state: &'a AppState,
    geracao: u64,
    grupo: String,
    src_fs: String,
    /// A conta de destino, `conta:`.
    conta_fs: String,
    /// Dentro da conta, a pasta de onde saem os caminhos dos itens.
    dst_dir: String,
    /// A origem é uma pasta: as regras que deixam de fora o que é do app.
    regras: Option<Vec<String>>,
    /// O arquivo, se a origem é um.
    arquivo: Option<Item>,
    /// O destino acha `A` e `a` o mesmo nome.
    sem_caixa: bool,
    /// Não se sabe se uma tarefa largada ainda grava no provisório.
    parada_incerta: AtomicBool,
    /// Os arquivos que o rclone disse que falharam no envio, com o erro dele.
    recusados: Mutex<HashMap<String, String>>,
    /// Quantas falhas ao mover foram olhadas de perto.
    olhadas: AtomicU64,
}

/// Uma comparação do rclone entre dois lugares, pelos nomes da origem.
#[derive(Default)]
struct Comparacao {
    iguais: HashSet<String>,
    diferentes: HashSet<String>,
    faltam: HashSet<String>,
    so_tamanho: bool,
}

fn motor_parou(erro: &AppError) -> Parada {
    eprintln!("cópia entre nuvens: o motor parou: {erro}");
    Parada::Motor(AppError::new(motivos::motor_parou()))
}

/// Um erro que não é de um arquivo: o texto do motor vai para o log.
fn erro_da_nuvem(bruto: &str) -> AppError {
    AppError::new(motivos::explicar(bruto, None))
}

fn sem_gravar_aqui(erro: &AppError) -> Parada {
    eprintln!("cópia entre nuvens: não gravou neste computador: {erro}");
    Parada::Motor(AppError::new(crate::idioma::texto(
        "não deu para gravar neste computador. Confira o espaço livre no disco e repita a cópia",
        "could not write on this computer. Check the free disk space and repeat the copy",
    )))
}

impl Copia<'_> {
    fn cancelada(&self) -> bool {
        self.state.entre_nuvens.cancelar.load(Ordering::SeqCst)
    }

    /// Uma tarefa do rclone, do pedido ao fim. `parar` a interrompe.
    async fn tarefa(
        &self,
        metodo: &str,
        params: Value,
        parar: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<Result<Value, Falhou>, Parada> {
        if parar() {
            return Err(Parada::Cancelada);
        }
        let job = match iniciar_job(self.state, self.geracao, metodo, params).await {
            Ok(job) => job,
            // Recusada por ele: o motor está bem.
            Err(erro) if erro.code.as_deref() == Some(crate::rclone::RECUSADO_PELO_RC) => {
                return Ok(Err(Falhou(erro.message)));
            }
            Err(erro) => return Err(self.sem_resposta(&erro).await),
        };
        let mut falhas = 0;
        let mut parar_ate = None;
        loop {
            if parar_ate.is_none() && parar() {
                parar_job(self.state, job, self.geracao).await;
                parar_ate = Some(tokio::time::Instant::now() + PRAZO_DA_PARADA);
            }
            let params = json!({ "jobid": job });
            let consulta = self.chamar("job/status", params, PRAZO_DA_CONSULTA).await;
            match consulta {
                Ok(status) if status["finished"] == true => {
                    if parar_ate.is_some() {
                        return Err(Parada::Cancelada);
                    }
                    return Ok(if status["success"] == true {
                        Ok(status["output"].clone())
                    } else {
                        Err(Falhou(
                            status["error"].as_str().unwrap_or_default().to_string(),
                        ))
                    });
                }
                Ok(_) => falhas = 0,
                Err(erro) => {
                    falhas += 1;
                    if falhas >= FALHAS_TOLERADAS || !self.state.rclone.is_running().await {
                        parar_job(self.state, job, self.geracao).await;
                        return Err(self.sem_resposta(&erro).await);
                    }
                }
            }
            // Só escreve no provisório: se não confirmar a parada, nada se perde.
            if parar_ate.is_some_and(|ate| tokio::time::Instant::now() >= ate) {
                self.parada_incerta.store(true, Ordering::SeqCst);
                return Err(Parada::Cancelada);
            }
            tokio::time::sleep(PASSO).await;
        }
    }

    /// O motor vivo que não responde pode estar com a tarefa em curso.
    async fn sem_resposta(&self, erro: &AppError) -> Parada {
        if self.state.rclone.is_running().await {
            self.parada_incerta.store(true, Ordering::SeqCst);
        }
        motor_parou(erro)
    }

    /// Lê quem falhou no envio. O rclone só guarda os últimos cem itens, então é
    /// lido também enquanto ele corre.
    async fn anotar_recusados(&self) {
        let params = json!({ "group": self.grupo });
        let lida = self.chamar("core/transferred", params, PRAZO_DA_CONSULTA);
        let Ok(lida) = lida.await else {
            return;
        };
        let mut recusados = self.recusados.lock().unwrap_or_else(|e| e.into_inner());
        for item in lida["transferred"].as_array().into_iter().flatten() {
            let (Some(nome), Some(erro)) = (item["name"].as_str(), item["error"].as_str()) else {
                continue;
            };
            if !erro.is_empty() && !erro.contains("context canceled") {
                recusados.insert(nome.to_string(), erro.to_string());
            }
        }
    }

    async fn chamar(&self, metodo: &str, params: Value, prazo: Duration) -> AppResult<Value> {
        self.state
            .rclone
            .call_na_geracao(self.geracao, metodo, params, prazo)
            .await
    }

    /// Uma leitura que precisa dar certo.
    async fn ler(&self, metodo: &str, params: Value) -> Result<Value, Parada> {
        let lida = self.tarefa(metodo, params, &|| self.cancelada()).await?;
        lida.map_err(|Falhou(erro)| Parada::Motor(erro_da_nuvem(&erro)))
    }

    /// Os arquivos da origem, e os nomes que aparecem mais de uma vez nela (o
    /// Google Drive aceita): não dá para saber qual é qual.
    async fn listar_origem(&self) -> Result<(BTreeMap<String, Item>, HashSet<String>), Parada> {
        let Some(regras) = &self.regras else {
            let nome = self.arquivo.as_ref().map(|a| a.caminho.as_str());
            let params = json!({ "fs": self.src_fs, "remote": nome });
            let item = self.ler("operations/stat", params).await?;
            let item = Some(&item["item"]).filter(|item| !item.is_null());
            let itens = item.and_then(item_da_lista).into_iter();
            return Ok((
                itens.map(|i| (i.caminho.clone(), i)).collect(),
                HashSet::new(),
            ));
        };
        let params = json!({
            "fs": self.src_fs,
            "remote": "",
            "opt": { "recurse": true, "filesOnly": true, "noMimeType": true },
            "_filter": { "FilterRule": regras },
        });
        let saida = self.ler("operations/list", params).await?;
        let (mut itens, mut repetidos) = (BTreeMap::new(), HashSet::new());
        for item in saida["list"].as_array().into_iter().flatten() {
            if let Some(item) = item_da_lista(item) {
                let caminho = item.caminho.clone();
                if itens.insert(caminho.clone(), item).is_some() {
                    repetidos.insert(caminho);
                }
            }
        }
        Ok((itens, repetidos))
    }

    /// `_filter` com os nomes exatos. O arquivo da lista só sai com o valor.
    async fn lista(&self, nomes: impl Iterator<Item = &str>) -> Result<Lista, Parada> {
        let arquivo = provisorio::arquivo_da_lista(&self.state.dir);
        let texto: String = nomes.flat_map(|nome| [nome, "\n"]).collect();
        let destino = arquivo.clone();
        let gravada = fora_do_executor(move || {
            std::fs::create_dir_all(destino.parent().unwrap_or(&destino))?;
            std::fs::write(&destino, texto)
        });
        let gravada = gravada
            .await
            .and_then(|feito| feito.map_err(AppError::from));
        gravada.map_err(|erro| sem_gravar_aqui(&erro))?;
        Ok(Lista(arquivo))
    }

    /// Só lê os dois lados.
    async fn comparar(
        &self,
        destino: &str,
        filtro: Value,
        parar: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<Result<Comparacao, Falhou>, Parada> {
        let params = json!({
            "srcFs": self.src_fs,
            "dstFs": destino,
            "oneWay": true,
            "match": true,
            "differ": true,
            "missingOnDst": true,
            "error": true,
            "_filter": filtro,
            "_config": self.nomes_exatos(),
        });
        let saida = match self.tarefa("operations/check", params, parar).await? {
            Ok(saida) => saida,
            Err(erro) => return Ok(Err(erro)),
        };
        let nomes = |campo: &str| -> HashSet<String> {
            let lista = saida[campo].as_array().into_iter().flatten();
            lista.filter_map(|n| Some(n.as_str()?.into())).collect()
        };
        let comparacao = Comparacao {
            iguais: nomes("match"),
            diferentes: nomes("differ"),
            faltam: nomes("missingOnDst"),
            so_tamanho: saida["hashType"] == "none",
        };
        // Uma listagem que falhou só aparece aqui.
        let vazia = comparacao.diferentes.is_empty() && comparacao.faltam.is_empty();
        if vazia && saida["success"] == false && nomes("error").is_empty() {
            let erro = saida["status"].as_str().unwrap_or_default();
            return Ok(Err(Falhou(erro.to_string())));
        }
        Ok(Ok(comparacao))
    }

    /// O rclone acha iguais dois nomes que só mudam no acento junto ou separado, e
    /// pula um deles calado. Onde o destino também não diferencia, é o certo.
    fn nomes_exatos(&self) -> Value {
        json!({ "NoUnicodeNormalization": !self.sem_caixa })
    }

    /// Quanto já subiu, do grupo da cópia.
    async fn enviado(&self) -> Option<Value> {
        let params = json!({ "group": self.grupo });
        self.chamar("core/stats", params, PRAZO_DA_CONSULTA)
            .await
            .ok()
    }
}

/// O arquivo com a lista de nomes, apagado deste computador ao sair de escopo.
struct Lista(std::path::PathBuf);

impl Lista {
    fn filtro(&self) -> Value {
        json!({ "FilesFromRaw": [self.0.to_string_lossy()] })
    }
}

impl Drop for Lista {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn item_da_lista(item: &Value) -> Option<Item> {
    if item["IsDir"] == true {
        return None;
    }
    Some(Item {
        caminho: item["Path"].as_str().filter(|c| !c.is_empty())?.into(),
        tamanho: item["Size"].as_i64().unwrap_or(-1),
        data: item["ModTime"].as_str().unwrap_or_default().into(),
    })
}

// ----------------------------------------------------------------- os passos ---

/// Copia, do pedido ao resultado. `aviso` recebe o id assim que ela é aceita, ou
/// a recusa; recusada, devolve `None` e nada foi mexido.
pub(super) async fn copiar(
    state: &AppState,
    pedido: &Pedido,
    aviso: oneshot::Sender<AppResult<u64>>,
) -> Option<ResultadoDaCopia> {
    let mut guardas = match admitir(state, pedido).await {
        Ok(guardas) => guardas,
        Err(erro) => {
            let _ = aviso.send(Err(erro));
            return None;
        }
    };
    guardas.em_curso.admitida = true;
    let _ = aviso.send(Ok(guardas.em_curso.id));
    let copia = &guardas.copia;

    let mut resultado = ResultadoDaCopia::default();
    let fim = passos(copia, pedido, &guardas.reserva.pastas, &mut resultado).await;
    contar_no_volume(copia, pedido).await;
    match fim {
        Ok(()) => {}
        Err(Parada::Cancelada) => resultado.cancelada = true,
        Err(Parada::Motor(erro)) => resultado.erro = Some(erro.message),
    }
    // O provisório conta no espaço da conta e na medida da lixeira.
    state.lixeira_nuvem.invalidar(&pedido.destino.conta);
    state
        .usage_lido_em
        .lock()
        .await
        .remove(&pedido.destino.conta);
    let Guardas {
        em_curso, reserva, ..
    } = guardas;
    // Livres antes de a tela saber que acabou.
    drop(reserva);
    em_curso.terminar(resultado.clone());
    Some(resultado)
}

struct Guardas<'a> {
    em_curso: EmCurso<'a>,
    copia: Copia<'a>,
    reserva: Reserva<'a>,
    /// A atualização e a saída esperam, e o Esvaziar deixa a pasta da cópia.
    _transferencia: Transferencia<'a>,
    _envio: crate::state::EnvioNaConta<'a>,
}

/// As contas ainda existem? Só depois de a cópia constar em curso e de passar pela
/// trava de `profiles`: `delete_account` olha `usa` e apaga com ela nas mãos, então
/// ou vê a cópia, ou a conta já não está aqui.
async fn conferir_contas(state: &AppState, pedido: &Pedido) -> AppResult<()> {
    let prazo = Duration::from_secs(30);
    let lidas = state.rclone.call("config/listremotes", json!({}), prazo);
    let lidas = lidas.await.map_err(|erro| erro_da_nuvem(&erro.message))?;
    let existe = |conta: &str| {
        let mut nomes = lidas["remotes"].as_array().into_iter().flatten();
        nomes.any(|nome| nome == conta)
    };
    if existe(&pedido.origem.conta) && existe(&pedido.destino.conta) {
        return Ok(());
    }
    Err(AppError::new(crate::idioma::texto(
        "conta não encontrada",
        "account not found",
    )))
}

async fn admitir<'a>(state: &'a AppState, pedido: &Pedido) -> AppResult<Guardas<'a>> {
    let (nome, base) = conferir_pedido(pedido)?;
    let mostrado = if nome.is_empty() {
        &pedido.origem.conta
    } else {
        &nome
    };
    let em_curso = state.entre_nuvens.comecar(pedido, mostrado)?;
    let transferencia = Transferencia::comecar(state).await?;
    let envio = state.lixeira_nuvem.comecar_envio(&pedido.destino.conta)?;
    let cobertas = perfis_que_cobrem(
        &state.profiles.lock().await,
        &pedido.destino.conta,
        Some(&pedido.provedor_destino),
        &base,
    );
    let reserva = Reserva::tomar(state, cobertas).await?;
    state
        .entre_nuvens
        .mudar(|p| p.pastas = reserva.pastas.clone());
    state.rclone.ensure().await?;
    let geracao = state.rclone.geracao();
    conferir_contas(state, pedido).await?;
    let (origem_fs, conta_fs) = (
        format!("{}:", pedido.origem.conta),
        format!("{}:", pedido.destino.conta),
    );

    let info = state
        .rclone
        .call(
            "operations/fsinfo",
            json!({ "fs": conta_fs }),
            Duration::from_secs(30),
        )
        .await
        .map_err(|erro| erro_da_nuvem(&erro.message))?;
    // Sem mover lá, cada arquivo passaria de novo por aqui, direto no nome final.
    if info["Features"]["Move"] != true {
        return Err(AppError::com_codigo(
            "sem_mover",
            crate::idioma::texto(
                "a conta de destino não permite uma cópia segura entre nuvens",
                "the destination account does not allow a safe copy between clouds",
            ),
        ));
    }
    let origem = pedido.origem.caminho.trim_matches('/');
    let e_pasta = origem.is_empty()
        || tipo_na_nuvem(state, &origem_fs, origem)
            .await?
            .ok_or_else(|| {
                AppError::new(crate::idioma::texto(
                    "o que você quer copiar não existe mais na nuvem; atualize a lista",
                    "what you want to copy no longer exists in the cloud; refresh the list",
                ))
            })?;
    if !base.is_empty() {
        let existente = tipo_na_nuvem(state, &conta_fs, &base).await?;
        colisao_de_tipo(existente, e_pasta)?;
    }
    let sem_caixa = info["Features"]["CaseInsensitive"] == true
        || perfis::nuvem_sem_diferenciar_maiusculas(Some(&pedido.provedor_destino));
    let mut copia = Copia {
        state,
        geracao,
        grupo: format!("brisasync/entre-nuvens/{}", em_curso.id),
        src_fs: remote_fs(&pedido.origem.conta, origem),
        conta_fs,
        dst_dir: base,
        regras: None,
        arquivo: None,
        sem_caixa,
        parada_incerta: AtomicBool::new(false),
        recusados: Mutex::default(),
        olhadas: AtomicU64::new(0),
    };
    if e_pasta {
        let mut regras = filtro_do_tamanho(&pedido.provedor_origem, origem);
        regras.push("- .brisasync-lixeira/**".into());
        regras.push(format!("- {}", sinal::NOME));
        copia.regras = Some(regras);
    } else {
        let pasta = origem.rsplit_once('/').map_or("", |(pasta, _)| pasta);
        copia.src_fs = remote_fs(&pedido.origem.conta, pasta);
        copia.dst_dir = pedido.destino.caminho.trim_matches('/').to_string();
        copia.arquivo = Some(Item {
            caminho: nome,
            tamanho: -1,
            data: String::new(),
        });
    }
    let (banda, _) = opcoes_da_rodada(state).await;
    aplicar_bwlimit(state, &banda).await;
    Ok(Guardas {
        em_curso,
        copia,
        reserva,
        _transferencia: transferencia,
        _envio: envio,
    })
}

async fn passos(
    c: &Copia<'_>,
    pedido: &Pedido,
    cobertas: &[String],
    resultado: &mut ResultadoDaCopia,
) -> Result<(), Parada> {
    let andamento = &c.state.entre_nuvens;
    let (itens, a_copiar) = separar(c, resultado).await?;
    if a_copiar.is_empty() {
        return Ok(());
    }
    let conhecido: i64 = a_copiar.iter().map(|item| item.tamanho.max(0)).sum();
    andamento.mudar(|p| {
        p.fase = Fase::Enviando;
        p.total = a_copiar.len() as u64;
        let todos = a_copiar.iter().all(|item| item.tamanho >= 0);
        p.total_bytes = todos.then_some(conhecido as u64);
    });

    let dados = c.state.dir.clone();
    let mut registro = Registro::abrir(
        &dados,
        &format!("{}\0{}", pedido.origem.conta, pedido.origem.caminho),
        &pedido.destino.conta,
        &juntar(&c.dst_dir, ""),
        now_ms(),
    );
    let lotes = registro.distribuir(&a_copiar, now_ms());
    // Antes do envio: o registro nunca pode saber menos do que está na nuvem.
    registro
        .gravar(&dados)
        .map_err(|erro| sem_gravar_aqui(&erro.into()))?;
    resultado.sobrou = true;
    // Antes de chegarem: não existem no destino, então uma linha deles numa lista só
    // pode ser velha, e a próxima rodada os apagaria.
    let nomes: std::collections::HashSet<String> =
        a_copiar.iter().map(|item| item.caminho.clone()).collect();
    let chegam = move |nome: &str| nomes.contains(nome);
    super::listas::esquecer_o_que_chegou_na_nuvem(c.state, cobertas, &c.dst_dir, false, chegam)
        .await;

    let feito = levar(
        c,
        &mut registro,
        &lotes,
        &itens,
        a_copiar.len() as u64,
        resultado,
    )
    .await;
    if feito.is_err() && c.parada_incerta.load(Ordering::SeqCst) {
        // O envio largado pode ainda gravar nestes lotes: a próxima usa outros.
        registro.esquecer(&dados);
    }
    let copiados = feito?;
    if copiados.is_empty() {
        return Ok(());
    }
    andamento.mudar(|p| p.fase = Fase::Verificando);
    resultado.conferencia = verificar(c, &copiados).await;
    resultado.conferencia_pulada = resultado.conferencia.is_none();
    Ok(())
}

/// Do provisório ao lugar final. Devolve os nomes copiados.
async fn levar(
    c: &Copia<'_>,
    registro: &mut Registro,
    lotes: &BTreeMap<usize, Vec<Item>>,
    itens: &BTreeMap<String, Item>,
    a_copiar: u64,
    resultado: &mut ResultadoDaCopia,
) -> Result<Vec<String>, Parada> {
    let andamento = &c.state.entre_nuvens;
    let dados = &c.state.dir;
    let (sem_tamanho, erro_do_envio) = enviar(c, registro, lotes).await?;
    andamento.mudar(|p| p.fase = Fase::Conferindo);
    let prontos = conferir(
        c,
        registro,
        lotes,
        itens,
        &sem_tamanho,
        erro_do_envio,
        resultado,
    )
    .await?;
    let _ = registro.gravar(dados);

    andamento.mudar(|p| {
        p.fase = Fase::Movendo;
        p.total = prontos.values().map(|nomes| nomes.len() as u64).sum();
    });
    // Um lote por vez: nomes que a nuvem pode tomar por um só estão em lotes
    // diferentes, e movidos juntos um passaria por cima do outro.
    let mut copiados = Vec::new();
    for (lote, nomes) in prontos {
        copiados.extend(mover(c, &registro.remoto(lote), nomes, resultado).await?);
    }
    resultado.sobrou = resultado.copiados < a_copiar;
    if !resultado.sobrou {
        registro.esquecer(dados);
    }
    Ok(copiados)
}

/// Compara antes de copiar. O que já existe no destino entra no resultado; volta
/// tudo o que há na origem e o que falta no destino.
async fn separar(
    c: &Copia<'_>,
    resultado: &mut ResultadoDaCopia,
) -> Result<(BTreeMap<String, Item>, Vec<Item>), Parada> {
    let (itens, repetidos) = c.listar_origem().await?;
    if itens.is_empty() {
        return Ok((itens, Vec::new()));
    }
    let lista;
    let filtro = match &c.regras {
        Some(regras) => json!({ "FilterRule": regras }),
        None => {
            lista = c.lista(itens.keys().map(String::as_str)).await?;
            lista.filtro()
        }
    };
    let destino = format!("{}{}", c.conta_fs, c.dst_dir);
    let comparacao = c
        .comparar(&destino, filtro, &|| c.cancelada())
        .await?
        .map_err(|Falhou(erro)| Parada::Motor(erro_da_nuvem(&erro)))?;

    let repetido = crate::idioma::texto(
        "há mais de um arquivo com esse nome na origem",
        "there is more than one file with this name in the source",
    );
    let mesmo_nome = crate::idioma::texto(
        "no destino, o nome é igual ao de outro arquivo desta cópia (só mudam maiúsculas ou acentos)",
        "at the destination the name is the same as another file in this copy (only case or accents differ)",
    );
    let quebra = crate::idioma::texto(
        "o nome tem uma quebra de linha; renomeie o arquivo",
        "the name has a line break; rename the file",
    );
    let mut vistos: HashMap<String, ()> = HashMap::new();
    let mut a_copiar = Vec::new();
    for (nome, item) in &itens {
        if repetidos.contains(nome) {
            resultado.falhou(nome, repetido);
        } else if comparacao.faltam.contains(nome) {
            if nome.contains(['\n', '\r']) {
                resultado.falhou(nome, quebra);
            } else if c.sem_caixa && vistos.insert(nome.to_lowercase(), ()).is_some() {
                resultado.falhou(nome, mesmo_nome);
            } else {
                a_copiar.push(item.clone());
            }
        } else if item.tamanho >= 0 && comparacao.iguais.contains(nome) {
            resultado.iguais += 1;
        } else if item.tamanho >= 0 && comparacao.diferentes.contains(nome) {
            resultado.diferentes += 1;
            guardar_nome(&mut resultado.nomes_diferentes, nome);
        } else if item.tamanho >= 0 && c.sem_caixa {
            // O rclone o deixou de fora por ter o nome de outro.
            resultado.falhou(nome, mesmo_nome);
        } else {
            resultado.sem_como_saber += 1;
            guardar_nome(&mut resultado.nomes_sem_como_saber, nome);
        }
    }
    resultado.iguais_so_no_tamanho = resultado.iguais > 0 && comparacao.so_tamanho;
    Ok((itens, a_copiar))
}

/// Envia cada lote para o provisório. Devolve os de tamanho desconhecido que
/// chegaram sem erro e o primeiro erro dos demais.
async fn enviar(
    c: &Copia<'_>,
    registro: &Registro,
    lotes: &BTreeMap<usize, Vec<Item>>,
) -> Result<(HashSet<String>, Option<String>), Parada> {
    let andar = async {
        loop {
            tokio::time::sleep(PASSO).await;
            c.anotar_recusados().await;
            if let Some(bytes) = c.enviado().await.and_then(|s| s["bytes"].as_u64()) {
                c.state.entre_nuvens.mudar(|p| p.bytes = p.bytes.max(bytes));
            }
        }
    };
    let parar = || c.cancelada();
    let envio = async {
        let (mut chegaram, mut erro) = (HashSet::new(), None);
        for (&lote, itens) in lotes {
            let provisorio = format!("{}{}", c.conta_fs, registro.remoto(lote));
            let (sabidos, sem_tamanho): (Vec<&Item>, Vec<&Item>) =
                itens.iter().partition(|item| item.tamanho >= 0);
            if !sabidos.is_empty() {
                let lista = c.lista(sabidos.iter().map(|i| i.caminho.as_str())).await?;
                let params = json!({
                    "srcFs": c.src_fs,
                    "dstFs": provisorio,
                    "_group": c.grupo,
                    "_filter": lista.filtro(),
                    "_config": c.nomes_exatos(),
                });
                if let Err(Falhou(texto)) = c.tarefa("sync/copy", params, &parar).await? {
                    erro.get_or_insert(texto);
                }
            }
            // Sem o tamanho não dá para ver se o que está lá é inteiro: vai sempre
            // de novo, e só vale o que terminou agora.
            let fila = Mutex::new(sem_tamanho.into_iter());
            let feitos = Mutex::new(Vec::new());
            let trabalhar = || async {
                loop {
                    let item = fila.lock().unwrap_or_else(|e| e.into_inner()).next();
                    let Some(item) = item else {
                        return Ok(());
                    };
                    let params = json!({
                        "srcFs": c.src_fs,
                        "srcRemote": item.caminho,
                        "dstFs": provisorio,
                        "dstRemote": item.caminho,
                        "_group": c.grupo,
                        "_config": { "IgnoreTimes": true },
                    });
                    let nome = item.caminho.clone();
                    match c.tarefa("operations/copyfile", params, &parar).await? {
                        Ok(_) => feitos.lock().unwrap_or_else(|e| e.into_inner()).push(nome),
                        Err(Falhou(erro)) => {
                            let mut recusados =
                                c.recusados.lock().unwrap_or_else(|e| e.into_inner());
                            recusados.insert(nome, erro);
                        }
                    }
                }
            };
            em_paralelo(trabalhar).await?;
            chegaram.extend(feitos.into_inner().unwrap_or_else(|e| e.into_inner()));
        }
        Ok((chegaram, erro))
    };
    tokio::select! {
        fim = envio => fim,
        () = andar => unreachable!("o andamento não termina sozinho"),
    }
}

/// `EM_PARALELO` vezes o mesmo trabalho; quem o faz divide a fila.
async fn em_paralelo<F>(trabalho: impl Fn() -> F) -> Result<(), Parada>
where
    F: std::future::Future<Output = Result<(), Parada>>,
{
    const { assert!(EM_PARALELO == 4) };
    let (a, b, c, d) = tokio::join!(trabalho(), trabalho(), trabalho(), trabalho());
    a.and(b).and(c).and(d)
}

/// Quais provisórios são, de fato, o que está na origem agora.
async fn conferir(
    c: &Copia<'_>,
    registro: &mut Registro,
    lotes: &BTreeMap<usize, Vec<Item>>,
    antes: &BTreeMap<String, Item>,
    sem_tamanho: &HashSet<String>,
    erro_do_envio: Option<String>,
    resultado: &mut ResultadoDaCopia,
) -> Result<BTreeMap<usize, Vec<String>>, Parada> {
    c.anotar_recusados().await;
    let recusados = std::mem::take(&mut *c.recusados.lock().unwrap_or_else(|e| e.into_inner()));
    // O erro da tarefa é o de um arquivo só: sem nenhum anotado, é o do envio todo.
    let geral = match erro_do_envio {
        Some(erro) if recusados.is_empty() => motivos::explicar(&erro, None),
        _ => motivos::nao_chegou(),
    };
    let mudou = crate::idioma::texto(
        "mudou na origem durante a cópia; repita-a para levar a versão nova",
        "changed at the source during the copy; repeat it to take the new version",
    );
    let (mut bons, mut faltaram) = (Vec::new(), Vec::new());
    for (&lote, itens) in lotes {
        let sabidos = itens.iter().filter(|item| item.tamanho >= 0);
        let nomes: Vec<&str> = sabidos.map(|item| item.caminho.as_str()).collect();
        let mut comparacao = Comparacao::default();
        if !nomes.is_empty() {
            let lista = c.lista(nomes.into_iter()).await?;
            let provisorio = format!("{}{}", c.conta_fs, registro.remoto(lote));
            comparacao = c
                .comparar(&provisorio, lista.filtro(), &|| c.cancelada())
                .await?
                .map_err(|Falhou(erro)| Parada::Motor(erro_da_nuvem(&erro)))?;
        }
        for item in itens {
            let nome = &item.caminho;
            let chegou = if item.tamanho >= 0 {
                comparacao.iguais.contains(nome)
            } else {
                sem_tamanho.contains(nome)
            };
            if chegou {
                bons.push((lote, nome.clone()));
            } else {
                // Cortado ou ausente, o próximo envio refaz; trocado, pode não ver.
                if comparacao.diferentes.contains(nome) {
                    registro.descartar(lote, nome);
                }
                faltaram.push(nome.clone());
            }
        }
    }
    // Os que dizem por que falharam primeiro: só os do começo aparecem com nome.
    faltaram.sort_by_key(|nome| !recusados.contains_key(nome));
    for nome in &faltaram {
        let motivo = recusados.get(nome);
        let motivo = motivo.map_or(geral, |erro| motivos::explicar(erro, Some(nome)));
        resultado.falhou(nome, motivo);
    }
    // Sem hash em comum, uma troca por outro do mesmo tamanho só aparece na data.
    let (agora, _) = c.listar_origem().await?;
    bons.retain(|(lote, nome)| {
        let igual = agora.get(nome) == antes.get(nome);
        if !igual {
            registro.descartar(*lote, nome);
            resultado.falhou(nome, mudou);
        }
        igual
    });
    let mut prontos: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (lote, nome) in bons {
        prontos.entry(lote).or_default().push(nome);
    }
    Ok(prontos)
}

enum Movido {
    Sim,
    Ocupado,
    Falhou(String),
}

/// Leva ao lugar final. Devolve os nomes que foram.
async fn mover(
    c: &Copia<'_>,
    provisorio: &str,
    prontos: Vec<String>,
    resultado: &mut ResultadoDaCopia,
) -> Result<Vec<String>, Parada> {
    let fila = Mutex::new(prontos.into_iter());
    let feitos = Mutex::new((Vec::new(), &mut *resultado));
    let trabalhar = || async {
        loop {
            if c.cancelada() {
                return Err(Parada::Cancelada);
            }
            let proximo = fila.lock().unwrap_or_else(|e| e.into_inner()).next();
            let Some(nome) = proximo else {
                return Ok(());
            };
            let movido = mover_um(c, provisorio, &nome).await?;
            let mut feitos = feitos.lock().unwrap_or_else(|e| e.into_inner());
            let (nomes, resultado) = &mut *feitos;
            match movido {
                Movido::Sim => {
                    resultado.copiados += 1;
                    nomes.push(nome);
                    c.state.entre_nuvens.mudar(|p| p.feitos += 1);
                }
                Movido::Ocupado => {
                    resultado.ocupados += 1;
                    guardar_nome(&mut resultado.nomes_ocupados, &nome);
                }
                Movido::Falhou(motivo) => resultado.falhou(&nome, &motivo),
            }
        }
    };
    let fim = em_paralelo(trabalhar).await;
    let (nomes, _) = feitos.into_inner().unwrap_or_else(|e| e.into_inner());
    fim.map(|()| nomes)
}

/// Move `de` para `para`, os dois como `(fs, caminho)` da mesma conta, sem mexer em nada
/// se o lugar foi ocupado (ver o que se aceita, no alto). Com o `core/stats` da tarefa,
/// para `foi_movido`.
pub(super) async fn mover_no_servidor(
    state: &AppState,
    de: (&str, &str),
    para: (&str, &str),
) -> (AppResult<Value>, Option<Value>) {
    let params = json!({
        "srcFs": de.0,
        "srcRemote": de.1,
        "dstFs": para.0,
        "dstRemote": para.1,
        // Onde não dá para mover (outra unidade), o rclone baixaria e enviaria
        // direto no nome final. O teto o faz desistir antes de gravar.
        "_config": { "IgnoreExisting": true, "MaxTransfer": 1, "CutoffMode": "HARD" },
    });
    state
        .rclone
        .call_transferencia("operations/movefile", params, PRAZO_PARA_MOVER)
        .await
}

/// Terminou sem erro: moveu, ou o lugar estava ocupado?
pub(super) fn foi_movido(stats: &Value) -> bool {
    let no_servidor = |campo: &str| stats[campo].as_u64().unwrap_or(0);
    no_servidor("serverSideMoves") + no_servidor("serverSideCopies") > 0
}

async fn mover_um(c: &Copia<'_>, provisorio: &str, nome: &str) -> Result<Movido, Parada> {
    let de = format!("{provisorio}/{nome}");
    let para = juntar(&c.dst_dir, nome);
    let (feito, stats) = mover_no_servidor(c.state, (&c.conta_fs, &de), (&c.conta_fs, &para)).await;
    let respondeu = match &feito {
        Ok(_) => true,
        Err(erro) => erro.code.as_deref() == Some(crate::rclone::RECUSADO_PELO_RC),
    };
    match (feito, stats) {
        (Ok(_), Some(stats)) => {
            return Ok(if foi_movido(&stats) {
                Movido::Sim
            } else {
                Movido::Ocupado
            });
        }
        (Err(erro), _) if respondeu => {
            return Ok(Movido::Falhou(porque_nao_moveu(c, nome, &erro).await))
        }
        (Err(erro), _)
            if !c.state.rclone.is_running().await || c.state.rclone.geracao() != c.geracao =>
        {
            return Err(motor_parou(&erro));
        }
        _ => {}
    }
    // Sem a resposta: se saiu do provisório, foi para o lugar.
    Ok(match tipo_na_nuvem(c.state, &c.conta_fs, &de).await {
        Ok(None) => Movido::Sim,
        _ if respondeu => Movido::Ocupado,
        _ => Movido::Falhou(
            crate::idioma::texto(
                "a nuvem não confirmou se o arquivo foi para o lugar; repita a cópia para conferir",
                "the cloud did not confirm whether the file reached its place; repeat the copy to check",
            )
            .to_string(),
        ),
    })
}

/// O lugar ocupado por outro tipo chega de cada nuvem com um erro, às vezes o de
/// permissão: nas primeiras falhas, olha o que há lá.
async fn porque_nao_moveu(c: &Copia<'_>, nome: &str, erro: &AppError) -> String {
    let texto = motivos::explicar(&erro.message, Some(nome));
    if c.olhadas.fetch_add(1, Ordering::SeqCst) < LIMITE_DE_NOMES as u64 {
        let destino = juntar(&c.dst_dir, nome);
        for (i, _) in destino.match_indices('/') {
            let tipo = tipo_na_nuvem(c.state, &c.conta_fs, &destino[..i]).await;
            match tipo {
                Ok(Some(false)) => return motivos::arquivo_no_lugar().to_string(),
                Ok(Some(true)) => {}
                // Daqui para baixo não há nada.
                _ => return texto.to_string(),
            }
        }
        if let Ok(Some(true)) = tipo_na_nuvem(c.state, &c.conta_fs, &destino).await {
            return motivos::pasta_no_lugar().to_string();
        }
    }
    texto.to_string()
}

/// Confere o que foi copiado, já no destino. `None` = pulada, vencida ou não deu.
async fn verificar(c: &Copia<'_>, copiados: &[String]) -> Option<ConferenciaDaCopia> {
    let andamento = &c.state.entre_nuvens;
    let ate = tokio::time::Instant::now() + PRAZO_DA_CONFERENCIA;
    let parar = || {
        c.cancelada()
            || andamento.pular.load(Ordering::SeqCst)
            || tokio::time::Instant::now() >= ate
    };
    let feita = async {
        let (origem, _) = c.listar_origem().await.ok()?;
        let lista = c.lista(copiados.iter().map(String::as_str)).await.ok()?;
        let destino = format!("{}{}", c.conta_fs, c.dst_dir);
        let comparacao = c.comparar(&destino, lista.filtro(), &parar).await;
        Some((origem, comparacao.ok()?.ok()?))
    };
    let espera = async {
        while !parar() {
            tokio::time::sleep(PASSO).await;
        }
    };
    let (origem, comparacao) = tokio::select! {
        biased;
        () = espera => None,
        feita = feita => feita,
    }?;
    let mut saida = ConferenciaDaCopia {
        so_tamanho: comparacao.so_tamanho,
        ..ConferenciaDaCopia::default()
    };
    let mut ausentes = Vec::new();
    for nome in copiados {
        if origem.get(nome).is_none_or(|item| item.tamanho < 0) {
            saida.sem_como_saber += 1;
        } else if comparacao.iguais.contains(nome) {
            saida.conferem += 1;
        } else if comparacao.diferentes.contains(nome) {
            saida.divergem += 1;
            guardar_nome(&mut saida.nomes, nome);
        } else {
            ausentes.push(nome);
        }
    }
    // O rclone dá por ausente também o que está numa pasta que não conseguiu ler:
    // só é erro o que se confirma. Muitos assim são dessa pasta.
    for (i, nome) in ausentes.into_iter().enumerate() {
        let caminho = juntar(&c.dst_dir, nome);
        let falta = i < LIMITE_DE_NOMES
            && !parar()
            && matches!(
                tipo_na_nuvem(c.state, &c.conta_fs, &caminho).await,
                Ok(None)
            );
        if falta {
            saida.divergem += 1;
            guardar_nome(&mut saida.nomes, nome);
        } else {
            saida.sem_como_saber += 1;
        }
    }
    Some(saida)
}

/// O que passou por este computador, uma vez, também numa cópia interrompida. Com
/// o motor morto, vale o último número visto.
async fn contar_no_volume(c: &Copia<'_>, pedido: &Pedido) {
    let visto = c.state.entre_nuvens.progresso().map_or(0, |p| p.bytes);
    let stats = c.enviado().await;
    if stats.is_some() {
        let rclone = &c.state.rclone;
        rclone
            .descartar_estatisticas(Some(c.geracao), &c.grupo)
            .await;
    }
    let stats = stats.unwrap_or_else(|| json!({ "bytes": visto }));
    let conta = &pedido.destino.conta;
    crate::volume::contar_copia(c.state, None, conta, Sentido::Envio, &stats);
}

// ----------------------------------------------------------------- comandos ---

/// Começa a copiar `origem` para dentro da pasta `destino` e devolve o número da
/// cópia; o andamento vem de `cloud_copy_status`.
#[tauri::command]
pub async fn copy_between_clouds(
    app: AppHandle,
    state: State<'_, AppState>,
    origem: Local,
    destino: Local,
) -> AppResult<u64> {
    require_account(&state, &origem.conta).await?;
    require_account(&state, &destino.conta).await?;
    let provedor = |conta: String| {
        let state = &state;
        async move { provedor_da_conta(state, &conta).await.unwrap_or_default() }
    };
    let pedido = Pedido {
        provedor_origem: provedor(origem.conta.clone()).await,
        provedor_destino: provedor(destino.conta.clone()).await,
        origem,
        destino,
    };
    let (aviso, admitida) = oneshot::channel();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let Some(resultado) = copiar(&state, &pedido, aviso).await else {
            return;
        };
        let _ = app.emit("sync://changed", ());
        depois(&state, &pedido, &resultado).await;
        let _ = app.emit("sync://changed", ());
    });
    admitida.await.map_err(|_| {
        AppError::new(crate::idioma::texto(
            "a cópia não começou",
            "the copy did not start",
        ))
    })?
}

/// O que segue o fim de uma cópia: a atividade e a rodada das pastas que esperaram.
pub(super) async fn depois(state: &AppState, pedido: &Pedido, resultado: &ResultadoDaCopia) {
    anotar(state, pedido, resultado).await;
    // Também sem nada copiado: o que o agendador pediu durante a reserva se perdeu.
    let (_, base) = conferir_pedido(pedido).unwrap_or_default();
    let cobertas = perfis_que_cobrem(
        &state.profiles.lock().await,
        &pedido.destino.conta,
        Some(&pedido.provedor_destino),
        &base,
    );
    sincronizar_depois_do_envio(state, &cobertas).await;
}

/// A cópia na lista de atividades.
async fn anotar(state: &AppState, pedido: &Pedido, r: &ResultadoDaCopia) {
    let titulo = if r.erro.is_some() {
        crate::idioma::texto("Cópia entre nuvens parou", "Copy between clouds stopped")
    } else if r.cancelada {
        crate::idioma::texto(
            "Cópia entre nuvens cancelada",
            "Copy between clouds canceled",
        )
    } else {
        crate::idioma::texto("Copiado entre nuvens", "Copied between clouds")
    };
    let pulados = r.iguais + r.diferentes + r.sem_como_saber + r.ocupados;
    let (de, para) = (
        remote_fs(&pedido.origem.conta, &pedido.origem.caminho),
        remote_fs(&pedido.destino.conta, &pedido.destino.caminho),
    );
    let (copiados, falhas) = (r.copiados, r.falhas);
    let mut texto = crate::idioma::escolhe(
        format!("{de} → {para} · copiados: {copiados}, já existiam: {pulados}, falhas: {falhas}"),
        format!("{de} → {para} · copied: {copiados}, already there: {pulados}, failures: {falhas}"),
    );
    if let Some(erro) = &r.erro {
        texto = format!("{texto} · {erro}");
    }
    state.push_activity("upload", titulo, &texto, None).await;
}

#[tauri::command]
pub async fn cloud_copy_status(state: State<'_, AppState>) -> AppResult<Option<ProgressoDaCopia>> {
    Ok(state.entre_nuvens.progresso())
}

#[tauri::command]
pub async fn cancel_cloud_copy(state: State<'_, AppState>) -> AppResult<()> {
    state.entre_nuvens.cancelar();
    Ok(())
}

/// Termina sem conferir o que já foi copiado.
#[tauri::command]
pub async fn skip_cloud_copy_check(state: State<'_, AppState>) -> AppResult<()> {
    state.entre_nuvens.pular_conferencia();
    Ok(())
}

/// A pessoa viu o resultado.
#[tauri::command]
pub async fn dismiss_cloud_copy(state: State<'_, AppState>) -> AppResult<()> {
    state.entre_nuvens.dispensar();
    Ok(())
}

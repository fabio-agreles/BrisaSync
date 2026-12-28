//! O que uma rodada de backup interrompida ainda deve ao destino.
//!
//! A `Marca` em disco nasce antes de a rodada começar e só sai quando ela termina
//! sem nenhum erro ou depois da devolução, que copia da lixeira da rodada o que
//! falta no destino, sem passar por cima de nada (ver `backup`).

use super::backup::{alguns_nomes, copiar_ate_o_fim, Copia};
use super::previa::{erro_motor_parou, parar_simulacao};
use super::sincronia::*;
use super::{links, memoria, sinal, tipo_na_nuvem};
use crate::{
    error::{AppError, AppResult},
    models::{Modo, Profile},
    motor_orfao::MOTOR_ANTERIOR,
    state::{write_bytes, AppState},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    future::Future,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

/// O que a última rodada tirou do destino ainda não voltou para ele.
pub(crate) const DEVOLUCAO_PENDENTE: &str = "devolucao_pendente";
/// Quanto a remoção de uma pasta espera a vez e a devolução.
const PRAZO_ANTES_DE_REMOVER: Duration = Duration::from_secs(60);

// ------------------------------------------------------------------ marca ---

/// Uma rodada que ainda pode dever arquivos ao destino.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Marca {
    pub modo: Modo,
    pub nuvem: String,
    pub computador: String,
    pub lixeira: String,
    /// Grupo da tarefa no motor (ver `grupo_da_rodada`).
    #[serde(default)]
    pub grupo: String,
    /// A rodada chegou a mandar alguma versão para a lixeira, até onde se viu.
    #[serde(default)]
    pub guardou: bool,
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

pub(super) fn gravar_marca(dados: &Path, id: &str, marca: &Marca) -> std::io::Result<()> {
    std::fs::create_dir_all(pasta_das_marcas(dados))?;
    write_bytes(&arquivo_da_marca(dados, id), &serde_json::to_vec(marca)?)
}

/// Tira a marca, se ainda for a da rodada que usou `lixeira`: quem conclui uma
/// rodada pode chegar depois de a seguinte ter gravado a dela.
pub(super) fn tirar_marca(dados: &Path, id: &str, lixeira: &str) {
    if let Ok(Some(marca)) = ler_marca(dados, id) {
        if marca.lixeira == lixeira {
            apagar_marca(dados, id);
            esquecer_lixeira(lixeira);
        }
    }
}

/// Anota que a rodada da `lixeira` já tirou algo do destino: se a lixeira sumir
/// antes da devolução, a pessoa precisa saber.
pub(super) fn marcar_que_guardou(dados: &Path, id: &str, lixeira: &str) {
    if let Ok(Some(mut marca)) = ler_marca(dados, id) {
        if marca.lixeira == lixeira && !marca.guardou {
            marca.guardou = true;
            if let Err(erro) = gravar_marca(dados, id, &marca) {
                eprintln!("backup: não foi possível completar a marca da rodada: {erro}");
            }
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

/// Uma lixeira cuja devolução foi abandonada. O aviso promete 30 dias, mas a limpeza
/// conta de quando a versão entrou nela, que pode ter sido muito antes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Abandonada {
    id: String,
    /// `None` = a marca não se deixou ler: vale para toda a lixeira da pasta.
    marca: Option<Marca>,
    /// Até quando a limpeza não a leva (epoch ms).
    ate: u64,
}

const PRAZO_DA_ABANDONADA: u64 = 30 * 24 * 60 * 60 * 1000;

fn arquivo_das_abandonadas(dados: &Path) -> PathBuf {
    dados.join("lixeiras-guardadas.json")
}

fn abandonadas(dados: &Path, agora: u64) -> Vec<Abandonada> {
    let lidas = std::fs::read(arquivo_das_abandonadas(dados)).ok();
    let mut todas: Vec<Abandonada> = lidas
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    // Um prazo muito maior é de um relógio que estava adiantado.
    todas.retain(|uma| uma.ate > agora && uma.ate <= agora + 2 * PRAZO_DA_ABANDONADA);
    todas
}

/// O app desistiu de devolver: a partir de agora, 30 dias. Antes de tirar a marca.
fn abandonar(dados: &Path, id: &str, marca: Option<&Marca>) {
    static TRAVA: Mutex<()> = Mutex::new(());
    let _trava = TRAVA.lock().unwrap_or_else(|e| e.into_inner());
    let agora = crate::models::now_ms();
    let mut todas = abandonadas(dados, agora);
    todas.push(Abandonada {
        id: id.to_string(),
        marca: marca.cloned(),
        ate: agora + PRAZO_DA_ABANDONADA,
    });
    let gravado = serde_json::to_vec(&todas)
        .map_err(std::io::Error::from)
        .and_then(|bytes| write_bytes(&arquivo_das_abandonadas(dados), &bytes));
    if let Err(erro) = gravado {
        eprintln!("backup: não foi possível guardar o prazo da lixeira de {id}: {erro}");
    }
}

/// As que a limpeza de 30 dias não leva em `agora`: as pendentes e as abandonadas há
/// menos do que isso.
fn que_nao_vencem(dados: &Path, agora: u64) -> Vec<(String, Option<Marca>)> {
    let guardadas = abandonadas(dados, agora).into_iter();
    let mut todas = marcas(dados);
    todas.extend(guardadas.map(|uma| (uma.id, uma.marca)));
    todas
}

/// Pastas da lixeira local de que ainda sai uma devolução: a limpeza não as toca.
pub(super) fn lixeiras_locais_pendentes(dados: &Path, agora: u64) -> Vec<PathBuf> {
    que_nao_vencem(dados, agora)
        .into_iter()
        .map(|(id, marca)| match marca {
            Some(marca) if marca.modo == Modo::DaNuvem => PathBuf::from(marca.lixeira),
            _ => dados.join("lixeira").join(id),
        })
        .collect()
}

/// A pasta de dia `base/dia` da lixeira da nuvem tem devolução pendente?
pub(super) fn dia_pendente(dados: &Path, conta: &str, base: &str, dia: &str, agora: u64) -> bool {
    let pasta = format!("{conta}:{base}/{dia}/");
    que_nao_vencem(dados, agora)
        .into_iter()
        .any(|(id, marca)| match marca {
            Some(marca) => marca.lixeira.starts_with(&pasta),
            None => base.ends_with(&format!("/{id}")),
        })
}

// --------------------------------------------------------------- devolução ---

/// O que há a devolver, visto antes de copiar.
struct ADevolver {
    /// A lixeira da rodada tem alguma coisa.
    tem: bool,
    /// O que não pode voltar porque há outra coisa no lugar.
    ocupados: Vec<String>,
}

/// Os arquivos em `raiz`, em caminhos relativos. `andou` = soma um a cada pasta e item lidos.
fn arquivos_em(raiz: &Path, andou: &AtomicU64) -> std::io::Result<Vec<PathBuf>> {
    let mut arquivos = Vec::new();
    let mut fila = vec![PathBuf::new()];
    while let Some(relativo) = fila.pop() {
        andou.fetch_add(1, Ordering::Relaxed);
        let entradas = match std::fs::read_dir(raiz.join(&relativo)) {
            Err(erro) if erro.kind() == ErrorKind::NotFound && relativo.as_os_str().is_empty() => {
                break
            }
            entradas => entradas?,
        };
        for entrada in entradas {
            andou.fetch_add(1, Ordering::Relaxed);
            let entrada = entrada?;
            let caminho = relativo.join(entrada.file_name());
            if entrada.file_type()?.is_dir() {
                fila.push(caminho);
            } else {
                arquivos.push(caminho);
            }
        }
    }
    arquivos.sort();
    Ok(arquivos)
}

/// Com `/`, como nas regras e nos avisos.
fn com_barras(relativo: &Path) -> String {
    let partes: Vec<_> = relativo.iter().map(|p| p.to_string_lossy()).collect();
    partes.join("/")
}

/// `relativo` não tem como voltar a `pasta`: no caminho há um link ou um arquivo,
/// ou no lugar dele há uma pasta ou um link.
fn ocupado_no_computador(pasta: &Path, relativo: &Path) -> bool {
    let mut atual = pasta.to_path_buf();
    let total = relativo.iter().count();
    for (i, parte) in relativo.iter().enumerate() {
        atual.push(parte);
        let Ok(tipo) = std::fs::symlink_metadata(&atual).map(|m| m.file_type()) else {
            return false;
        };
        if tipo.is_symlink() || tipo.is_dir() == (i + 1 == total) {
            return true;
        }
    }
    false
}

/// O que a comparação das listas não achou no destino, dentre os `total` itens da
/// lixeira da rodada.
struct Conferencia {
    total: u64,
    ausentes: Vec<String>,
}

/// `andou` = soma um a cada pasta lida e item conferido (ver `links::enquanto_anda`).
fn conferir_as_listas_no_computador(
    marca: &Marca,
    ocupados: &[String],
    andou: &AtomicU64,
) -> std::io::Result<Conferencia> {
    let pasta = Path::new(&marca.computador);
    let arquivos = arquivos_em(Path::new(&marca.lixeira), andou)?;
    let total = arquivos.len() as u64;
    let ausentes = arquivos.into_iter().filter(|relativo| {
        andou.fetch_add(1, Ordering::Relaxed);
        let voltou = std::fs::symlink_metadata(pasta.join(relativo)).is_ok_and(|m| m.is_file())
            && !ocupado_no_computador(pasta, relativo);
        !voltou && !ocupados.contains(&com_barras(relativo))
    });
    let ausentes = ausentes.map(|relativo| com_barras(&relativo)).collect();
    Ok(Conferencia { total, ausentes })
}

/// Confere a pasta do computador antes de devolver a ela.
fn conferir_no_computador(marca: &Marca) -> AppResult<ADevolver> {
    let pasta = Path::new(&marca.computador);
    // Ausente, a cópia criaria a pasta no disco do sistema.
    pasta_local_disponivel(pasta, true)?;
    let arquivos = arquivos_em(Path::new(&marca.lixeira), &AtomicU64::new(0))?;
    let tem = !arquivos.is_empty();
    let mut ocupados = Vec::new();
    for relativo in arquivos {
        if ocupado_no_computador(pasta, &relativo) {
            let nome = com_barras(&relativo);
            if relativo.to_str().is_none() {
                return Err(erro_nome_ilegivel(&nome));
            }
            ocupados.push(nome);
        }
    }
    Ok(ADevolver { tem, ocupados })
}

/// Lista `remoto` de `fs`: nome (ou caminho, com `tudo`) e se é pasta. `None` = não
/// existe.
async fn listar(
    state: &AppState,
    fs: &str,
    remoto: &str,
    tudo: bool,
) -> AppResult<Option<Vec<(String, bool)>>> {
    let params = json!({
        "fs": fs,
        "remote": remoto,
        "opt": { "recurse": tudo, "filesOnly": tudo, "noModTime": true },
    });
    let prazo = Duration::from_secs(if tudo { 600 } else { 60 });
    let resposta = match state.rclone.call("operations/list", params, prazo).await {
        Ok(resposta) => resposta,
        Err(erro) if erro.message.contains("directory not found") => return Ok(None),
        Err(erro) => return Err(erro),
    };
    let campo = if tudo { "Path" } else { "Name" };
    let itens = resposta["list"].as_array().cloned().unwrap_or_default();
    Ok(Some(
        itens
            .iter()
            .filter_map(|item| {
                let nome = item[campo].as_str()?.to_string();
                Some((nome, item["IsDir"].as_bool().unwrap_or(false)))
            })
            .collect(),
    ))
}

/// Há no lugar dele outra coisa, que uma regra não teria como distinguir.
fn erro_nome_ilegivel(nome: &str) -> AppError {
    AppError::new(crate::idioma::escolhe(
        format!("já há outra coisa no lugar de “{nome}”, cujo nome tem caracteres inválidos. Tire-a de lá"),
        format!("something else is in the place of “{nome}”, whose name has invalid characters. Move it away"),
    ))
}

/// Compara a lixeira da rodada com a nuvem: o que não tem como voltar porque há
/// uma pasta no lugar de um arquivo (ou o contrário), e o que apenas não está lá.
/// Custa uma listagem por pasta.
async fn conferir_na_nuvem(
    state: &AppState,
    marca: &Marca,
) -> AppResult<(Vec<String>, Conferencia)> {
    let guardados = listar(state, &marca.lixeira, "", true)
        .await?
        .unwrap_or_default();
    let total = guardados.len() as u64;
    let mut vistas: HashMap<String, Option<HashMap<String, bool>>> = HashMap::new();
    let (mut ocupados, mut ausentes) = (Vec::new(), Vec::new());
    for (relativo, _) in guardados {
        let partes: Vec<&str> = relativo.split('/').collect();
        let mut voltou = false;
        for i in 0..partes.len() {
            let pasta = partes[..i].join("/");
            if !vistas.contains_key(&pasta) {
                let itens = listar(state, &marca.nuvem, &pasta, false).await?;
                vistas.insert(
                    pasta.clone(),
                    itens.map(|itens| itens.into_iter().collect()),
                );
            }
            let Some(e_pasta) = vistas[&pasta].as_ref().and_then(|v| v.get(partes[i])) else {
                break;
            };
            let ultimo = i + 1 == partes.len();
            if *e_pasta == ultimo {
                ocupados.push(relativo.clone());
                voltou = true;
                break;
            }
            voltou = ultimo;
        }
        if !voltou {
            ausentes.push(relativo);
        }
    }
    Ok((ocupados, Conferencia { total, ausentes }))
}

async fn conferir_as_listas_na_nuvem(
    state: &AppState,
    marca: &Marca,
    ocupados: &[String],
) -> AppResult<Conferencia> {
    let (agora_ocupados, mut conferencia) = conferir_na_nuvem(state, marca).await?;
    let novos = agora_ocupados
        .into_iter()
        .filter(|nome| !ocupados.contains(nome));
    conferencia.ausentes.extend(novos);
    Ok(conferencia)
}

/// O que ainda falta, pelo critério do motor: para ele, um nome com o acento junto da
/// letra ou separado dela é o mesmo, e em algumas nuvens a caixa também não conta.
/// `simulada` = a mesma devolução, em simulação. Nada a copiar não basta: um arquivo
/// que as regras excluíssem por engano não apareceria. Por isso ele tem de ter
/// comparado todos os que não estão em `ocupados`.
fn faltam_para_o_motor(conferencia: Conferencia, ocupados: usize, simulada: &Copia) -> Vec<String> {
    let esperados = conferencia.total.saturating_sub(ocupados as u64);
    let nada_falta =
        simulada.total == Some(0) && simulada.erros == 0 && simulada.comparados >= esperados;
    if nada_falta {
        Vec::new()
    } else if simulada.nomes().is_empty() {
        conferencia.ausentes
    } else {
        simulada.nomes().to_vec()
    }
}

fn erro_nao_voltaram(faltam: &[String]) -> AppError {
    let nomes = alguns_nomes(faltam);
    AppError::new(crate::idioma::escolhe(
        format!("ainda faltam {nomes}"),
        format!("still missing: {nomes}"),
    ))
}

/// Ausente, a mensagem é a da pasta que sumiu.
async fn pasta_e_sinal(pasta: &str, id: &str) -> AppResult<()> {
    let raiz = PathBuf::from(pasta);
    let existe = fora_do_executor(move || pasta_local_disponivel(&raiz, true));
    tokio::time::timeout(PRAZO_DA_RECONFERENCIA, existe)
        .await
        .map_err(|_| erro_pasta_local_sem_resposta(pasta))???;
    sinal::exigir(pasta, id).await
}

/// Copia de volta ao destino o que a rodada da `marca` tirou e não repôs, e tira
/// a marca, depois de conferir cada item. Só com a vez e a pasta reservada. Não usa
/// os filtros da pasta (o que foi tirado passou por eles), não toca no que já está lá
/// nem passa por links.
/// `insistir` = a pessoa mandou seguir sem o `sinal` na pasta do computador.
async fn devolver<F, Fut>(
    state: &AppState,
    id: &str,
    marca: &Marca,
    insistir: bool,
    conferir: F,
) -> AppResult<()>
where
    F: Fn() -> Fut,
    Fut: Future<Output = AppResult<()>>,
{
    conferir().await?;
    state.rclone.ensure().await?;
    state.rclone.sem_motor_anterior().await?;
    // O motor não confirmou o começo dela (`RODADA_INCERTA`) e ela pode estar
    // copiando ainda, sem registro.
    let geracao = state.rclone.geracao();
    if let Some(job) = procurar_rodada_viva(state, &marca.grupo, geracao).await? {
        if !parar_simulacao(state, job, geracao).await {
            return Err(erro_motor_parou());
        }
    }
    let sobe = marca.modo == Modo::ParaNuvem;
    // Os nomes do computador vêm do disco; os da nuvem, do motor.
    let (mut a_devolver, links) = if sobe {
        let (conta, caminho) = marca.lixeira.split_once(':').unwrap_or_default();
        let lixeira = tipo_na_nuvem(state, &format!("{conta}:"), caminho).await?;
        let a_devolver = ADevolver {
            tem: lixeira.is_some(),
            ocupados: Vec::new(),
        };
        (a_devolver, Vec::new())
    } else {
        let (da_marca, dona) = (marca.clone(), id.to_string());
        if !insistir {
            // Outra pasta no lugar dela: o disco certo segue sem as versões.
            pasta_e_sinal(&marca.computador, id).await?;
        }
        let no_disco = fora_do_executor(move || {
            let a_devolver = conferir_no_computador(&da_marca)?;
            let raiz = Path::new(&da_marca.computador);
            sinal::criar(raiz, &dona)
                .map_err(|e| sinal::erro_ao_criar(&da_marca.computador, &e))?;
            AppResult::Ok(a_devolver)
        });
        let a_devolver = tokio::time::timeout(PRAZO_DA_RECONFERENCIA, no_disco)
            .await
            .map_err(|_| erro_pasta_local_sem_resposta(&marca.computador))???;
        let links = links::procurar(&marca.computador, &[]);
        let links = enquanto_vale(&conferir, links).await??;
        (a_devolver, links.todos)
    };
    if a_devolver.tem {
        let copiar = |ocupados: &[String], simular: bool| {
            let regras = if sobe {
                links::com_exclusoes_do_motor(ocupados, &[])
            } else {
                links::com_exclusoes(&links, &links::com_exclusoes(ocupados, &[]))
            };
            let params = json!({
                "srcFs": marca.lixeira,
                "dstFs": marca.destino(),
                "_async": true,
                "_filter": { "FilterRule": regras },
                "_config": { "IgnoreExisting": true, "DryRun": simular },
            });
            copiar_ate_o_fim(state, id, &marca.nuvem, params, &conferir)
        };
        let copia = match copiar(&a_devolver.ocupados, false).await {
            Err(erro) if sobe => {
                let na_nuvem = conferir_na_nuvem(state, marca);
                a_devolver.ocupados = enquanto_vale(&conferir, na_nuvem).await??.0;
                // Rede, espaço, autorização: a marca fica.
                if a_devolver.ocupados.is_empty() {
                    return Err(erro);
                }
                if let Some(nome) = a_devolver.ocupados.iter().find(|n| links::ilegivel(n)) {
                    return Err(erro_nome_ilegivel(nome));
                }
                copiar(&a_devolver.ocupados, false).await?
            }
            copia => copia?,
        };
        let ocupados = &a_devolver.ocupados;
        let conferencia = if sobe {
            let na_nuvem = conferir_as_listas_na_nuvem(state, marca, ocupados);
            enquanto_vale(&conferir, na_nuvem).await??
        } else {
            let (da_marca, ocupados) = (marca.clone(), ocupados.clone());
            let andou = Arc::new(AtomicU64::new(0));
            let contador = andou.clone();
            let no_disco = links::enquanto_anda(&marca.computador, &andou, move || {
                conferir_as_listas_no_computador(&da_marca, &ocupados, &contador)
            });
            enquanto_vale(&conferir, no_disco).await???
        };
        let faltam = if conferencia.ausentes.is_empty() {
            Vec::new()
        } else {
            let simulada = copiar(ocupados, true).await?;
            faltam_para_o_motor(conferencia, ocupados.len(), &simulada)
        };
        contar_devolucao(state, id, marca, copia.total.unwrap_or(0)).await;
        if !faltam.is_empty() {
            return Err(erro_nao_voltaram(&faltam));
        }
    } else if marca.guardou {
        avisar_da_lixeira_vazia(state, id, marca).await;
    }
    if !a_devolver.ocupados.is_empty() {
        abandonar(&state.dir, id, Some(marca));
        avisar_dos_ocupados(state, id, marca, &a_devolver.ocupados).await;
    }
    tirar_marca(&state.dir, id, &marca.lixeira);
    // A pasta já foi para outro lugar: no antigo não há mais o que esperar.
    let mudou = {
        let perfis = state.profiles.lock().await;
        let perfil = perfis.iter().find(|perfil| perfil.id == id);
        perfil.is_some_and(|perfil| perfil.local_path != marca.computador)
    };
    if mudou {
        sinal::tirar_de(&marca.modo, &marca.computador, id).await;
    }
    Ok(())
}

async fn contar_devolucao(state: &AppState, id: &str, marca: &Marca, voltaram: u64) {
    if voltaram == 0 {
        return;
    }
    let destino = marca.destino();
    let titulo = crate::idioma::texto("Versões devolvidas", "Versions put back");
    let detalhe = crate::idioma::escolhe(
        format!("A última cópia não terminou. {voltaram} arquivo(s) que ela ainda não tinha trocado voltaram para {destino}."),
        format!("The last copy did not finish. {voltaram} file(s) it had not replaced yet were put back in {destino}."),
    );
    // Um arquivo que falha sempre repetiria a mesma linha a cada tentativa.
    let falha_sempre = !memoria::ler(&state.dir, id).falhas.is_empty();
    let repetida = falha_sempre
        && state
            .activity
            .lock()
            .await
            .iter()
            .find(|linha| linha.profile.as_deref() == Some(id) && linha.title == titulo)
            .is_some_and(|linha| linha.detail == detalhe);
    if !repetida {
        state
            .push_activity("info", titulo, &detalhe, Some(id))
            .await;
    }
}

async fn avisar_da_lixeira_vazia(state: &AppState, id: &str, marca: &Marca) {
    let destino = marca.destino();
    state
        .push_activity(
            "error",
            crate::idioma::texto("Confira o seu backup", "Check your backup"),
            &crate::idioma::escolhe(
                format!("A última cópia para {destino} parou no meio e a lixeira foi esvaziada antes de as versões anteriores voltarem. Alguns arquivos podem faltar lá. O próximo backup repõe os que ainda existem na origem."),
                format!("The last copy to {destino} stopped midway and the trash was emptied before the previous versions were put back. Some files may be missing there. The next backup restores the ones that still exist at the source."),
            ),
            Some(id),
        )
        .await;
}

async fn avisar_dos_ocupados(state: &AppState, id: &str, marca: &Marca, ocupados: &[String]) {
    let (destino, nomes) = (marca.destino(), alguns_nomes(ocupados));
    state
        .push_activity(
            "error",
            crate::idioma::texto(
                "Versões guardadas na lixeira",
                "Versions kept in the trash",
            ),
            &crate::idioma::escolhe(
                format!("Não voltaram para {destino} porque já há outra coisa no lugar (uma pasta, um arquivo ou um link): {nomes}. As versões anteriores ficam na lixeira por 30 dias."),
                format!("Not put back in {destino} because something else is in their place (a folder, a file or a link): {nomes}. The previous versions stay in the trash for 30 days."),
            ),
            Some(id),
        )
        .await;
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
pub(super) async fn resolver_marca<F, Fut>(
    state: &AppState,
    profile: &Profile,
    insistir: bool,
    conferir: F,
) -> AppResult<bool>
where
    F: Fn() -> Fut,
    Fut: Future<Output = AppResult<()>>,
{
    let id = &profile.id;
    let Some(marca) = ler_marca(&state.dir, id).map_err(|e| erro_marca_ilegivel(&e))? else {
        return Ok(false);
    };
    let Err(erro) = devolver(state, id, &marca, insistir, &conferir).await else {
        return Ok(true);
    };
    // Pausa, pasta desativada, cancelamento: não é a devolução que falhou.
    conferir().await?;
    let atual = destino(&profile.modo, &profile.remote(), &profile.local_path).to_string();
    if marca.destino() != atual && !crate::retry::is_transient(&erro.message) {
        // A pasta já aponta para outro lugar, e o antigo pode nem existir mais:
        // não a prende nele.
        abandonar(&state.dir, id, Some(&marca));
        avisar_que_ficou_na_lixeira(state, id, Some(marca.destino()), &erro).await;
        tirar_marca(&state.dir, id, &marca.lixeira);
        return Ok(true);
    }
    if matches!(
        erro.code.as_deref(),
        Some(sinal::DESTINO_TROCADO | sinal::SINAL_OCUPADO)
    ) {
        return Err(erro);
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

/// `destino` = `None` quando nem o registro da rodada se deixou ler.
async fn avisar_que_ficou_na_lixeira(
    state: &AppState,
    id: &str,
    destino: Option<&str>,
    erro: &AppError,
) {
    let destino = destino.unwrap_or(crate::idioma::texto("o destino", "the destination"));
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
/// As que esperam o motor anterior e já disseram isso.
static A_ESPERA: Mutex<Option<HashSet<String>>> = Mutex::new(None);

type Lixeiras = Mutex<Option<HashSet<String>>>;

fn esta_em(lixeiras: &Lixeiras, lixeira: &str) -> bool {
    let lixeiras = lixeiras.lock().unwrap_or_else(|e| e.into_inner());
    lixeiras.as_ref().is_some_and(|l| l.contains(lixeira))
}

/// `false` = já estava.
fn por_em(lixeiras: &Lixeiras, lixeira: &str) -> bool {
    let mut lixeiras = lixeiras.lock().unwrap_or_else(|e| e.into_inner());
    lixeiras
        .get_or_insert_with(HashSet::new)
        .insert(lixeira.to_string())
}

/// A devolução dela acabou, ou não vai mais acontecer.
fn esquecer_lixeira(lixeira: &str) {
    for lixeiras in [&TENTADAS, &A_ESPERA] {
        let mut lixeiras = lixeiras.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lixeiras) = lixeiras.as_mut() {
            lixeiras.remove(lixeira);
        }
    }
}

#[cfg(test)]
pub(super) fn lembra_da(lixeira: &str) -> bool {
    esta_em(&TENTADAS, lixeira) || esta_em(&A_ESPERA, lixeira)
}

/// As devoluções que ainda não foram tentadas.
fn a_tentar(state: &AppState) -> Vec<(String, Marca)> {
    marcas(&state.dir)
        .into_iter()
        .filter_map(|(id, marca)| Some((id, marca?)))
        .filter(|(_, marca)| !esta_em(&TENTADAS, &marca.lixeira))
        .collect()
}

pub(crate) fn ha_devolucao_a_tentar(state: &AppState) -> bool {
    !a_tentar(state).is_empty()
}

/// Faz a devolução em segundo plano desistir: pediram para parar, ou a pasta vai
/// ser removida.
pub(super) fn interromper(state: &AppState) {
    state.paradas_da_devolucao.fetch_add(1, Ordering::SeqCst);
}

/// Devolve o que as rodadas interrompidas tiraram, se nada mais estiver
/// rodando. Pausado ou saindo, fica para depois. `true` = algo mudou na tela.
pub(crate) async fn devolver_em_segundo_plano(state: &AppState) -> bool {
    let paradas = state.paradas_da_devolucao.load(Ordering::SeqCst);
    let pararam = || state.paradas_da_devolucao.load(Ordering::SeqCst) != paradas;
    let conferir = || async {
        if rodadas_suspensas(state) || pararam() {
            return Err(erro_pausada());
        }
        Ok(())
    };
    let mut mudou = false;
    for (id, marca) in a_tentar(state) {
        if conferir().await.is_err() {
            break;
        }
        // Ainda à espera: nem toma a vez.
        if esta_em(&A_ESPERA, &marca.lixeira) && state.rclone.sem_motor_anterior().await.is_err() {
            continue;
        }
        let Some(vez) = vez_livre(state).await else {
            break;
        };
        let Some(reserva) = state.reservar(&id).await else {
            continue;
        };
        // Uma rodada pode ter passado na frente e trocado a marca.
        let resultado = if ler_marca(&state.dir, &id).ok().flatten().as_ref() == Some(&marca) {
            devolver(state, &id, &marca, false, conferir).await
        } else {
            Ok(())
        };
        drop(reserva);
        drop(vez);
        // Pausada, recomeça sozinha; parada, só com a próxima rodada da pasta.
        if rodadas_suspensas(state) {
            break;
        }
        let espera = |e: &AppError| e.code.as_deref() == Some(MOTOR_ANTERIOR);
        // À espera do motor anterior nada foi tentado: volta no próximo ciclo.
        if resultado.as_ref().is_err_and(espera) {
            if !por_em(&A_ESPERA, &marca.lixeira) {
                continue;
            }
        } else if ler_marca(&state.dir, &id)
            .ok()
            .flatten()
            .is_some_and(|atual| atual.lixeira == marca.lixeira)
        {
            por_em(&TENTADAS, &marca.lixeira);
        }
        if pararam() {
            break;
        }
        mudou = true;
        if let Err(erro) = resultado {
            registrar_falha_de_inicio(
                state,
                &id,
                "Versões ainda não devolvidas",
                "Versions not put back yet",
                &erro,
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
    interromper(state);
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
        let (_vez, _reserva) = loop {
            conferir().await?;
            if let Some(vez) = vez_livre(state).await {
                if let Some(reserva) = state.reservar(id).await {
                    break (vez, reserva);
                }
            }
            tokio::time::sleep(PASSO_DA_FILA).await;
        };
        // Relida com a pasta reservada: uma rodada pode ter terminado limpa.
        match ler_marca(&state.dir, id) {
            Ok(Some(marca)) => devolver(state, id, &marca, false, conferir).await,
            Ok(None) => Ok(()),
            Err(erro) => Err(erro_marca_ilegivel(&erro)),
        }
    }
    .await;
    if let Err(erro) = resultado {
        let marca = ler_marca(&state.dir, id).ok().flatten();
        abandonar(&state.dir, id, marca.as_ref());
        let destino = marca.as_ref().map(Marca::destino);
        avisar_que_ficou_na_lixeira(state, id, destino, &erro).await;
        if let Some(marca) = &marca {
            esquecer_lixeira(&marca.lixeira);
        }
    }
    apagar_marca(&state.dir, id);
}

#[cfg(test)]
mod tests {
    use super::super::new_id;
    use super::*;

    #[test]
    fn marca_de_outra_rodada_nao_sai() {
        let dados = std::env::temp_dir().join(format!("brisasync-marca-{}", new_id()));
        let marca = Marca {
            modo: Modo::ParaNuvem,
            nuvem: "A:Docs".into(),
            computador: "/x".into(),
            lixeira: "A:.brisasync-lixeira/p/2026-12-23/r2".into(),
            grupo: String::new(),
            guardou: false,
        };
        gravar_marca(&dados, "p", &marca).unwrap();
        tirar_marca(&dados, "p", "A:.brisasync-lixeira/p/2026-12-23/r1");
        assert_eq!(ler_marca(&dados, "p").unwrap(), Some(marca.clone()));
        assert!(dia_pendente(
            &dados,
            "A",
            ".brisasync-lixeira/p",
            "2026-12-23",
            0
        ));
        assert!(!dia_pendente(
            &dados,
            "B",
            ".brisasync-lixeira/p",
            "2026-12-23",
            0
        ));
        assert!(!dia_pendente(
            &dados,
            "A",
            ".brisasync-lixeira/p",
            "2026-12-22",
            0
        ));
        tirar_marca(&dados, "p", &marca.lixeira);
        assert_eq!(ler_marca(&dados, "p").unwrap(), None);
        let _ = std::fs::remove_dir_all(&dados);
    }

    /// Nada a copiar só prova que tudo voltou se o motor viu cada item.
    #[test]
    fn item_que_o_motor_nao_comparou_continua_faltando() {
        let conferir = |total: u64, ocupados: usize, simulada: Copia| {
            let ausentes = vec!["vizinho".to_string()];
            faltam_para_o_motor(Conferencia { total, ausentes }, ocupados, &simulada)
        };
        let copia = |total, erros, comparados| {
            let mut copia = Copia::default();
            copia.total = total;
            copia.erros = erros;
            copia.comparados = comparados;
            copia
        };
        assert!(conferir(3, 0, copia(Some(0), 0, 3)).is_empty());
        assert!(conferir(3, 1, copia(Some(0), 0, 2)).is_empty());
        // Excluído por engano, a copiar, com erro ou sem resposta.
        for simulada in [
            copia(Some(0), 0, 2),
            copia(Some(1), 0, 2),
            copia(Some(0), 1, 3),
            copia(None, 0, 0),
        ] {
            assert_eq!(conferir(3, 0, simulada), ["vizinho"]);
        }
    }
}

//! As versões anteriores de um arquivo que o app guardou ao sincronizar.
//!
//! Cada rodada guarda numa pasta só dela (`backup::lixeira_da_rodada`), então a
//! segunda troca do mesmo arquivo não passa por cima da primeira. Para um arquivo
//! que muda sempre não encher o disco, a lixeira do computador das pastas de dois
//! sentidos tem um limite por caminho (ver `SEMPRE`).

use super::backup::{sem_a_rodada, RODADA};
use super::entre_nuvens::{foi_movido, juntar, mover_no_servidor, Reserva};
use super::files::{
    baixar_para, copiar_ao_lado, copiar_e_contar, data_do_item, em_segundo_plano,
    erro_sem_nome_livre, esquecer_itens, perfis_que_cobrem_local, purgar_lixeira_vencida,
    separar_itens, sincronizar_depois_do_envio, tipo_na_nuvem, unique_path, LIXEIRA_DA_NUVEM,
};
use super::links::{mesmo_nome, padrao_do_nome};
use super::sincronia::{
    contar_itens_locais_ate, dia_da_lixeira, erro_pasta_local_sem_resposta, escapar_glob,
    pasta_local_disponivel, PRAZO_DA_RECONFERENCIA,
};
use super::{fs_da_lixeira, perfis_que_cobrem, provedor_da_conta, remote_fs};
use crate::{
    error::{AppError, AppResult},
    filtro::Filtro,
    models::{now_ms, Modo, Profile, TrashItem},
    state::{AppState, Transferencia},
    volume::{relogio_local, Sentido},
};
use serde::Serialize;
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path, PathBuf},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::MutexGuard;

/// De cada arquivo ficam as `SEMPRE` mais recentes e, até `LIMITE`, as seguintes que
/// couberem em `ESPACO` junto das que ficam.
const SEMPRE: usize = 3;
const LIMITE: usize = 20;
const ESPACO: u64 = 500 * 1024 * 1024;
/// Em bytes. O disco aceita 255, e o motor ainda põe um sufixo enquanto copia.
const MAIOR_NOME: usize = 230;
/// Quanto a tela espera pelas versões da nuvem.
const PRAZO_DA_NUVEM: Duration = Duration::from_secs(30);

/// Começo do `Versao::id`, antes do caminho na lixeira.
const COMPUTADOR: &str = "computador:";
const NUVEM: &str = "nuvem:";

// ------------------------------------------------------------------ limite ---

/// A rodada que guardou o item, pelo nome da pasta dela: `(ms, contador)`. `None` =
/// de antes de haver uma pasta por rodada.
pub(super) fn rodada(id: &str) -> Option<(u64, u64)> {
    ler_rodada(id.split('/').nth(1)?)
}

fn ler_rodada(pasta: &str) -> Option<(u64, u64)> {
    let (ms, contador) = pasta.strip_prefix(RODADA)?.split_once('-')?;
    Some((ms.parse().ok()?, contador.parse().ok()?))
}

/// Vistos pela primeira vez juntos, a data empata e vale a ordem das rodadas; o de
/// antes delas, sem ordem conhecida, fica como o mais recente. Nenhum item é visto
/// antes da rodada que o guardou: se o índice diz isso, vale a data dela.
fn ordem(item: &TrashItem) -> (u64, (u64, u64)) {
    match rodada(&item.id) {
        Some(rodada) => (item.deleted_at.max(rodada.0), rodada),
        None => (item.deleted_at, (u64::MAX, u64::MAX)),
    }
}

/// Os itens da pasta `id` que passam do limite.
fn excedentes(itens: &[TrashItem], id: &str, agora: u64) -> Vec<String> {
    let mut por_caminho: HashMap<&str, Vec<&TrashItem>> = HashMap::new();
    for item in itens {
        if item.profile_id.as_deref() == Some(id) {
            let versoes = por_caminho.entry(&item.relative_path).or_default();
            versoes.push(item);
        }
    }
    let mut saem = Vec::new();
    for mut versoes in por_caminho.into_values() {
        if versoes.len() <= SEMPRE {
            continue;
        }
        // Com o relógio para trás, a que acabou de chegar pareceria a mais velha.
        let do_futuro = |item: &&TrashItem| {
            item.deleted_at > agora || rodada(&item.id).is_some_and(|(ms, _)| ms > agora)
        };
        if versoes.iter().any(do_futuro) {
            continue;
        }
        versoes.sort_by_key(|item| std::cmp::Reverse(ordem(item)));
        let (mut ficam, mut soma) = (0, 0u64);
        for item in versoes {
            // Visto agora pela primeira vez: a data dele ainda é a desta varredura.
            let fica = item.deleted_at >= agora
                || ficam < SEMPRE
                || (ficam < LIMITE && soma.saturating_add(item.size) <= ESPACO);
            if fica {
                ficam += 1;
                soma = soma.saturating_add(item.size);
            } else {
                saem.push(item.id.clone());
            }
        }
    }
    saem
}

/// Tira da lixeira o que passa do limite. Devolve os itens que saíram. Só as pastas
/// de dois sentidos: a tela dos backups já avisa do espaço, e de uma pasta removida
/// não se sabe o modo.
async fn aplicar_limite(
    state: &AppState,
    itens: &[TrashItem],
    agora: u64,
) -> AppResult<HashSet<String>> {
    let pastas: Vec<String> = {
        let perfis = state.profiles.lock().await;
        let dois_sentidos = perfis.iter().filter(|p| p.modo == Modo::DoisSentidos);
        dois_sentidos.map(|p| p.id.clone()).collect()
    };
    let mut sairam = HashSet::new();
    for id in pastas {
        let excedentes = excedentes(itens, &id, agora);
        if excedentes.is_empty() {
            continue;
        }
        // Sob a admissão, como o Esvaziar: nenhuma rodada da pasta começa no meio.
        let _admissao = state.admissao.lock().await;
        if state.pastas_rodando().await.contains(&id)
            || state.lixeiras_em_restauracao().contains(&id)
        {
            continue;
        }
        let root = state.dir.join("lixeira");
        sairam.extend(em_segundo_plano(move || Ok(separar_itens(&root, excedentes))).await?);
    }
    if !sairam.is_empty() {
        let (dir, ids) = (state.dir.clone(), sairam.clone());
        em_segundo_plano(move || {
            esquecer_itens(&dir, &ids);
            Ok(())
        })
        .await?;
    }
    Ok(sairam)
}

/// Varre a lixeira do computador (`purgar_lixeira_vencida`) e tira o que passa do
/// limite. Devolve o que ficou, do mais recente ao mais antigo.
pub(super) async fn varrer(
    state: &AppState,
    _guarda: &MutexGuard<'_, ()>,
    agora: u64,
) -> AppResult<Vec<TrashItem>> {
    let dir = state.dir.clone();
    let em_copia = state.lixeiras_em_restauracao();
    let mut itens =
        em_segundo_plano(move || Ok(purgar_lixeira_vencida(&dir, agora, &em_copia))).await?;
    let sairam = aplicar_limite(state, &itens, agora).await?;
    itens.retain(|item| !sairam.contains(&item.id));
    itens.sort_by_key(|item| std::cmp::Reverse(ordem(item)));
    Ok(itens)
}

/// A limpeza diária da lixeira do computador, e depois das rodadas que guardaram
/// alguma coisa: a data de cada versão é a de quando ela é vista aqui.
pub(crate) async fn limpar_lixeira_local(state: &AppState) {
    let guarda = state.lixeira_trava.lock().await;
    if let Err(erro) = varrer(state, &guarda, now_ms()).await {
        eprintln!("lixeira local: a limpeza falhou: {erro}");
    }
}

// ------------------------------------------------------------------ listar ---

/// Onde a versão está guardada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Onde {
    Computador,
    Nuvem,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Versao {
    pub id: String,
    /// Quando ela deu lugar a outra, ou foi apagada (ms).
    pub quando: u64,
    /// Só se sabe o dia: a nuvem de uma pasta de dois sentidos tem uma pasta por dia.
    pub so_dia: bool,
    pub tamanho: u64,
    pub onde: Onde,
}

/// Um caminho relativo da nuvem, sem `..` nem partes vazias. Nela, `a:b` é um nome.
fn caminho_na_nuvem(caminho: &str) -> bool {
    let mut partes = caminho.split('/');
    partes.all(|parte| !matches!(parte, "" | "." | ".."))
}

/// Um caminho relativo comum no disco: sem `..`, sem partes vazias e sem começar na raiz.
fn caminho_simples(caminho: &str) -> bool {
    caminho.split('/').all(|parte| {
        let mut partes = Path::new(parte).components();
        matches!(partes.next(), Some(Component::Normal(_))) && partes.next().is_none()
    })
}

/// `guardado` é o arquivo procurado, num dos jeitos de `formas`? A tela manda o nome
/// com o acento junto e separado. O caminho pode ter vindo do disco (Lixeira) ou do
/// motor (aba Arquivos), que troca alguns caracteres por símbolos.
fn procurado(formas: &[String], guardado: &str, onde: Onde) -> bool {
    formas.iter().any(|forma| {
        forma == guardado
            || match onde {
                Onde::Computador => mesmo_nome(guardado, forma),
                Onde::Nuvem => mesmo_nome(forma, guardado),
            }
    })
}

/// As versões de um arquivo da pasta `id` na lixeira do computador, da mais recente
/// para a mais antiga. `formas` = o caminho dele dentro da pasta (ver `procurado`).
pub(super) async fn no_computador(
    state: &AppState,
    id: &str,
    formas: &[String],
) -> AppResult<Vec<Versao>> {
    let guarda = state.lixeira_trava.lock().await;
    let mut itens = varrer(state, &guarda, now_ms()).await?;
    itens.retain(|item| {
        let caminho = item.relative_path.strip_prefix(id);
        caminho
            .and_then(|caminho| caminho.strip_prefix('/'))
            .is_some_and(|caminho| procurado(formas, caminho, Onde::Computador))
    });
    let versao = |item: TrashItem| Versao {
        id: format!("{COMPUTADOR}{}", item.id),
        quando: item.deleted_at,
        so_dia: false,
        tamanho: item.size,
        onde: Onde::Computador,
    };
    Ok(itens.into_iter().map(versao).collect())
}

/// Um item da lixeira da nuvem: `<dia>/<caminho>` numa pasta de dois sentidos,
/// `<dia>/.brisasync-rodada-…/<caminho>` num backup.
struct NaNuvem<'a> {
    quando: u64,
    so_dia: bool,
    caminho: &'a str,
}

fn ler_item_da_nuvem(item: &str) -> Option<NaNuvem<'_>> {
    let (dia, resto) = item.split_once('/')?;
    let numero = crate::volume::numero_do_dia(dia)?;
    if let Some((pasta, caminho)) = resto.split_once('/') {
        if let Some((ms, _)) = ler_rodada(pasta) {
            return Some(NaNuvem {
                quando: ms,
                so_dia: false,
                caminho,
            });
        }
    }
    Some(NaNuvem {
        // Meio-dia de Greenwich: a mesma data em quase todo fuso.
        quando: u64::try_from(numero).ok()? * 86_400_000 + 43_200_000,
        so_dia: true,
        caminho: resto,
    })
}

async fn pasta(state: &AppState, id: &str) -> Option<Profile> {
    let pastas = state.profiles.lock().await;
    pastas.iter().find(|pasta| pasta.id == id).cloned()
}

/// O mesmo na lixeira da nuvem. Só lê, com uma
/// listagem e pouco tempo.
pub(super) async fn na_nuvem(
    state: &AppState,
    id: &str,
    formas: &[String],
) -> AppResult<Vec<Versao>> {
    let Some(pasta) = pasta(state, id).await else {
        return Ok(Vec::new());
    };
    // Um backup da nuvem no computador nunca troca nada na nuvem.
    let validas = !formas.is_empty() && formas.iter().all(|forma| caminho_na_nuvem(forma));
    if pasta.modo == Modo::DaNuvem || !validas {
        return Ok(Vec::new());
    }
    state.rclone.ensure().await?;
    let provedor = provedor_da_conta(state, &pasta.account).await;
    let conta = fs_da_lixeira(&pasta.account, provedor.as_deref().unwrap_or_default());
    let mut regras = Vec::new();
    for forma in formas {
        for nome in [escapar_glob(forma), padrao_do_nome(forma)] {
            regras.push(format!("+ /*/{nome}"));
            regras.push(format!("+ /*/{RODADA}*/{nome}"));
        }
    }
    regras.push("- *".to_string());
    let params = json!({
        "fs": format!("{conta}{LIXEIRA_DA_NUVEM}/{id}"),
        "remote": "",
        "opt": { "recurse": true, "filesOnly": true, "noModTime": true, "noMimeType": true },
        "_filter": { "FilterRule": regras },
    });
    let resposta = match state
        .rclone
        .call("operations/list", params, PRAZO_DA_NUVEM)
        .await
    {
        Ok(resposta) => resposta,
        // Ainda não há lixeira.
        Err(erro) if erro.message.contains("directory not found") => return Ok(Vec::new()),
        Err(erro) => return Err(erro),
    };
    let mut versoes: Vec<Versao> = Vec::new();
    for item in resposta["list"].as_array().into_iter().flatten() {
        let guardado = item["Path"].as_str().unwrap_or_default();
        let Some(lido) =
            ler_item_da_nuvem(guardado).filter(|lido| procurado(formas, lido.caminho, Onde::Nuvem))
        else {
            continue;
        };
        versoes.push(Versao {
            id: format!("{NUVEM}{id}/{guardado}"),
            quando: lido.quando,
            so_dia: lido.so_dia,
            tamanho: item["Size"].as_u64().unwrap_or(0),
            onde: Onde::Nuvem,
        });
    }
    versoes.sort_by(|a, b| (b.quando, &b.id).cmp(&(a.quando, &a.id)));
    // O Google Drive aceita dois arquivos com o mesmo nome.
    versoes.dedup_by(|a, b| a.id == b.id);
    Ok(versoes)
}

// --------------------------------------------------------------- restaurar ---

/// Copia a versão para um arquivo novo ao lado do original, no lado em que ela
/// está. Nunca por cima de nada, e a versão continua guardada. Devolve o caminho.
pub(super) async fn restaurar(state: &AppState, id: &str) -> AppResult<String> {
    let (onde, item) = match (id.strip_prefix(COMPUTADOR), id.strip_prefix(NUVEM)) {
        (Some(item), _) => (Onde::Computador, item),
        (_, Some(item)) => (Onde::Nuvem, item),
        _ => return Err(erro_sem_a_versao()),
    };
    let (pasta_id, guardado) = item.split_once('/').ok_or_else(erro_sem_a_versao)?;
    let valido = match onde {
        Onde::Computador => caminho_simples(item),
        Onde::Nuvem => caminho_na_nuvem(item),
    };
    if !valido {
        return Err(erro_sem_a_versao());
    }
    let pasta = pasta(state, pasta_id).await.ok_or_else(|| {
        AppError::new(crate::idioma::texto(
            "a pasta deste arquivo não está mais no BrisaSync. Use “Restaurar”, na Lixeira, e escolha onde pôr",
            "this file's folder is no longer in BrisaSync. Use “Restore”, in the Trash, and choose where to put it",
        ))
    })?;
    match onde {
        Onde::Computador => restaurar_no_computador(state, &pasta, item).await,
        Onde::Nuvem => restaurar_na_nuvem(state, &pasta, guardado).await,
    }
}

/// Copia a versão para um arquivo novo em `destino`, uma pasta do computador que a
/// pessoa escolheu: serve quando a de origem não está disponível. Como `restaurar`,
/// nunca por cima de nada, e a versão continua guardada.
pub(super) async fn restaurar_em(state: &AppState, id: &str, destino: &str) -> AppResult<String> {
    let pasta = PathBuf::from(destino);
    let existe = pasta.clone();
    let existe = em_segundo_plano(move || Ok(existe.is_absolute() && existe.is_dir()));
    let existe = tokio::time::timeout(PRAZO_DA_RECONFERENCIA, existe).await;
    if !existe.map_err(|_| erro_pasta_local_sem_resposta(destino))?? {
        return Err(AppError::new(crate::idioma::texto(
            "pasta de destino inválida",
            "invalid destination folder",
        )));
    }
    let criado = match (id.strip_prefix(COMPUTADOR), id.strip_prefix(NUVEM)) {
        (Some(item), _) if caminho_simples(item) => copiar_daqui_para(state, item, pasta).await?,
        (_, Some(item)) if caminho_na_nuvem(item) => baixar_da_nuvem(state, item, pasta).await?,
        _ => return Err(erro_sem_a_versao()),
    };
    Ok(criado.to_string_lossy().to_string())
}

async fn copiar_daqui_para(state: &AppState, item: &str, destino: PathBuf) -> AppResult<PathBuf> {
    let guarda = state.lixeira_trava.lock().await;
    // A pasta escolhida pode ser uma do app.
    let cobertas = perfis_que_cobrem_local(&state.profiles.lock().await, &destino);
    let _reserva = Reserva::tomar(state, cobertas.clone()).await?;
    let _em_copia = state
        .proteger_na_lixeira(item)
        .ok_or_else(erro_ja_restaurando)?;
    drop(guarda);
    let (dir, item) = (state.dir.clone(), item.to_string());
    let copiada = em_segundo_plano(move || {
        let guardado = VersaoDaqui::achar(&dir, &item)?;
        copiar_ao_lado(&guardado.arquivo, &destino, &guardado.nome)
    })
    .await?;
    super::listas::esquecer_caminho(state, &cobertas, &copiada).await;
    Ok(copiada)
}

async fn baixar_da_nuvem(state: &AppState, item: &str, destino: PathBuf) -> AppResult<PathBuf> {
    let (id, guardado) = item.split_once('/').ok_or_else(erro_sem_a_versao)?;
    let lido = ler_item_da_nuvem(guardado).ok_or_else(erro_sem_a_versao)?;
    // Sem a pasta no app não se sabe de que conta é.
    let conta = pasta(state, id)
        .await
        .ok_or_else(erro_sem_a_versao)?
        .account;
    let _transferencia = Transferencia::comecar(state).await?;
    let cobertas = perfis_que_cobrem_local(&state.profiles.lock().await, &destino);
    // Com a pasta de origem reservada, o Esvaziar da lixeira na nuvem deixa a dela para
    // depois. A escolhida pode estar dentro da mesma: uma reserva só, da união.
    let mut reservadas = cobertas.clone();
    if !reservadas.iter().any(|coberta| coberta == id) {
        reservadas.push(id.to_string());
    }
    let _reserva = Reserva::tomar(state, reservadas).await?;
    state.rclone.ensure().await?;
    let origem = format!("{LIXEIRA_DA_NUVEM}/{item}");
    if tipo_na_nuvem(state, &remote_fs(&conta, ""), &origem).await? != Some(false) {
        return Err(erro_sem_a_versao());
    }
    let nome = nome_da_versao(separar(lido.caminho).1, lido.quando, lido.so_dia);
    for _ in 0..5 {
        let (pasta, nome) = (destino.clone(), nome.clone());
        let alvo = em_segundo_plano(move || unique_path(&pasta, &nome)).await?;
        match baixar_para(state, &conta, separar(&origem), &destino, &alvo, &cobertas).await {
            Ok(()) => return Ok(alvo),
            Err(erro) if erro.code.as_deref() == Some("destino_apareceu") => {}
            Err(erro) => return Err(erro),
        }
    }
    Err(erro_sem_nome_livre())
}

fn erro_ja_restaurando() -> AppError {
    AppError::new(crate::idioma::texto(
        "esta versão já está sendo restaurada",
        "this version is already being restored",
    ))
}

fn erro_sem_a_versao() -> AppError {
    AppError::new(crate::idioma::texto(
        "esta versão não está mais guardada",
        "this version is no longer kept",
    ))
}

/// `nome (guardada em 22-12-2026 10h10).ext`, na hora do computador. É quando a
/// versão deu lugar a outra; o conteúdo é de antes. Quando só se sabe o dia, é o de
/// Greenwich, menos se aqui ele ainda não chegou.
fn nome_da_versao(nome: &str, quando: u64, so_dia: bool) -> String {
    let segundos = (quando / 1000) as i64;
    let ((ano, mes, dia), minuto) = match relogio_local(segundos).filter(|_| !so_dia) {
        Some(((ano, mes, dia), minuto)) => ((ano, mes, dia), Some(minuto)),
        None => {
            let dia = crate::login_comum::data_civil(segundos / 86_400);
            let hoje = relogio_local((now_ms() / 1000) as i64).map(|(hoje, _)| hoje);
            (hoje.map_or(dia, |hoje| dia_que_ja_chegou(dia, hoje)), None)
        }
    };
    let hora = minuto.map_or(String::new(), |m| format!(" {:02}h{:02}", m / 60, m % 60));
    let versao = crate::idioma::escolhe(
        format!(" (guardada em {dia:02}-{mes:02}-{ano}{hora})"),
        format!(" (kept on {ano}-{mes:02}-{dia:02}{hora})"),
    );
    // Um trecho enorme depois do ponto não é extensão, e `nome.` não tem.
    let (base, extensao) = match nome.rfind('.') {
        Some(ponto) if ponto > 0 && (2..=40).contains(&(nome.len() - ponto)) => {
            nome.split_at(ponto)
        }
        _ => (nome, ""),
    };
    let mut cabe = base
        .len()
        .min(MAIOR_NOME.saturating_sub(versao.len() + extensao.len()));
    while !base.is_char_boundary(cabe) {
        cabe -= 1;
    }
    format!("{}{versao}{extensao}", &base[..cabe])
}

/// O dia de Greenwich de uma versão pode ser o de amanhã aqui.
fn dia_que_ja_chegou(dia: (i64, u32, u32), hoje: (i64, u32, u32)) -> (i64, u32, u32) {
    dia.min(hoje)
}

/// O nome e a pasta (relativa) de um caminho com `/`.
fn separar(caminho: &str) -> (&str, &str) {
    caminho.rsplit_once('/').unwrap_or(("", caminho))
}

async fn restaurar_no_computador(
    state: &AppState,
    pasta: &Profile,
    item: &str,
) -> AppResult<String> {
    let guarda = state.lixeira_trava.lock().await;
    let _reserva = Reserva::tomar(state, vec![pasta.id.clone()]).await?;
    conferir_a_pasta(pasta).await.map_err(com_a_saida)?;
    // Com ele protegido, a lixeira não fica presa pela cópia, que pode demorar.
    let _em_copia = state
        .proteger_na_lixeira(item)
        .ok_or_else(erro_ja_restaurando)?;
    drop(guarda);
    let (dir, raiz, item) = (
        state.dir.clone(),
        PathBuf::from(&pasta.local_path),
        item.to_string(),
    );
    let copiada = em_segundo_plano(move || copiar_no_computador(&dir, &item, &raiz)).await;
    let copiada = copiada?;
    // Com a pasta ainda reservada, como em `restaurar_item`.
    super::listas::esquecer_caminho(state, std::slice::from_ref(&pasta.id), &copiada).await;
    Ok(copiada.to_string_lossy().to_string())
}

/// A pasta de origem não está disponível: diz como restaurar mesmo assim.
fn com_a_saida(mut erro: AppError) -> AppError {
    let mensagem = erro.message.trim_end_matches('.');
    erro.message = crate::idioma::escolhe(
        format!("{mensagem}. Para restaurar agora, use “Escolher onde pôr”"),
        format!("{mensagem}. To restore now, use “Choose where to put it”"),
    );
    erro
}

/// Com o disco desconectado, o caminho não existe ou é um ponto de montagem vazio:
/// um arquivo ali enganaria a trava da rodada seguinte.
async fn conferir_a_pasta(pasta: &Profile) -> AppResult<()> {
    let raiz = PathBuf::from(&pasta.local_path);
    let ja_sincronizou = pasta.last_sync.is_some();
    let conferir = em_segundo_plano(move || {
        pasta_local_disponivel(&raiz, true)?;
        Ok(ja_sincronizou && contar_itens_locais_ate(1, &raiz, &Filtro::novo(&[])) == 0)
    });
    let vazia = tokio::time::timeout(PRAZO_DA_RECONFERENCIA, conferir)
        .await
        .map_err(|_| erro_pasta_local_sem_resposta(&pasta.local_path))??;
    if pasta.modo == Modo::DaNuvem && ja_sincronizou {
        return super::sinal::exigir(&pasta.local_path, &pasta.id).await;
    }
    if vazia {
        return Err(AppError::new(crate::idioma::escolhe(
            format!(
                "a pasta {} está vazia (disco desconectado?). Nada foi restaurado",
                pasta.local_path
            ),
            format!(
                "the folder {} is empty (disk unplugged?). Nothing was restored",
                pasta.local_path
            ),
        )));
    }
    Ok(())
}

fn erro_lugar_da_pasta(pasta: &str) -> AppError {
    AppError::new(crate::idioma::escolhe(
        format!("no lugar da pasta {pasta} há outra coisa. Nada foi restaurado"),
        format!("something else is in the place of the folder {pasta}. Nothing was restored"),
    ))
}

/// `relativa` dentro de `raiz`, criando o que falta. Um link no caminho levaria
/// para fora dela.
fn pasta_dentro_de(raiz: &Path, relativa: &str) -> AppResult<PathBuf> {
    let mut atual = raiz.canonicalize()?;
    for parte in relativa.split('/').filter(|parte| !parte.is_empty()) {
        atual.push(parte);
        match std::fs::symlink_metadata(&atual) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(erro_lugar_da_pasta(&atual.display().to_string()));
            }
            Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&atual)?;
            }
            Err(erro) => return Err(erro.into()),
        }
    }
    Ok(atual)
}

/// Uma versão guardada na lixeira do computador.
struct VersaoDaqui {
    arquivo: PathBuf,
    /// A pasta em que estava, dentro da pasta do app.
    relativa: String,
    /// O nome da cópia, com a data.
    nome: String,
}

impl VersaoDaqui {
    fn achar(dir_do_app: &Path, item: &str) -> AppResult<Self> {
        let lixeira = dir_do_app
            .join("lixeira")
            .canonicalize()
            .map_err(|_| erro_sem_a_versao())?;
        let guardado = lixeira.join(item);
        // Igual ao caminho real: não passa por nenhum link.
        let real = guardado.canonicalize().map_err(|_| erro_sem_a_versao())?;
        if real != guardado || !real.is_file() {
            return Err(erro_sem_a_versao());
        }
        let mostrado = sem_a_rodada(item);
        let caminho = mostrado.split_once('/').map_or("", |(_, caminho)| caminho);
        let (relativa, nome) = separar(caminho);
        let quando = data_do_item(dir_do_app, item, &real)?;
        Ok(Self {
            arquivo: real,
            relativa: relativa.to_string(),
            nome: nome_da_versao(nome, quando, false),
        })
    }
}

fn copiar_no_computador(dir_do_app: &Path, item: &str, raiz: &Path) -> AppResult<PathBuf> {
    let guardado = VersaoDaqui::achar(dir_do_app, item)?;
    let destino = pasta_dentro_de(raiz, &guardado.relativa)?;
    copiar_ao_lado(&guardado.arquivo, &destino, &guardado.nome)
}

async fn restaurar_na_nuvem(
    state: &AppState,
    pasta: &Profile,
    guardado: &str,
) -> AppResult<String> {
    let lido = ler_item_da_nuvem(guardado).ok_or_else(erro_sem_a_versao)?;
    let conta = &pasta.account;
    let _transferencia = Transferencia::comecar(state).await?;
    // O Esvaziar da lixeira na nuvem não leva a cópia que está a caminho.
    let _envio = state.lixeira_nuvem.comecar_envio(conta)?;
    let provedor = provedor_da_conta(state, conta).await;
    let raiz = pasta.remote_path.trim_matches('/');
    let mut cobertas = perfis_que_cobrem(
        &state.profiles.lock().await,
        conta,
        provedor.as_deref(),
        raiz,
    );
    if !cobertas.contains(&pasta.id) {
        cobertas.push(pasta.id.clone());
    }
    let _reserva = Reserva::tomar(state, cobertas).await?;
    state.rclone.ensure().await?;
    let conta_fs = remote_fs(conta, "");
    let origem = format!("{LIXEIRA_DA_NUVEM}/{}/{guardado}", pasta.id);
    if tipo_na_nuvem(state, &conta_fs, &origem).await? != Some(false) {
        return Err(erro_sem_a_versao());
    }
    if !raiz.is_empty() && tipo_na_nuvem(state, &conta_fs, raiz).await? != Some(true) {
        return Err(AppError::new(crate::idioma::escolhe(
            format!("a pasta {conta}:{raiz} não existe mais na nuvem. Nada foi restaurado"),
            format!(
                "the folder {conta}:{raiz} no longer exists in the cloud. Nothing was restored"
            ),
        )));
    }
    let (relativa, nome) = separar(lido.caminho);
    // Antes de copiar: com um arquivo no lugar de uma pasta, cada nuvem dá um erro.
    let pasta_la = juntar(raiz, relativa);
    for (fim, _) in pasta_la.match_indices('/').chain([(pasta_la.len(), "")]) {
        let acima = &pasta_la[..fim];
        if fim <= raiz.len() {
            continue;
        }
        match tipo_na_nuvem(state, &conta_fs, acima).await? {
            Some(true) => {}
            Some(false) => return Err(erro_lugar_da_pasta(&format!("{conta}:{acima}"))),
            None => break,
        }
    }
    let nome = nome_da_versao(nome, lido.quando, lido.so_dia);
    // Como a cópia entre nuvens: primeiro para a pasta provisória do app, que a
    // limpeza de 30 dias recolhe, e só depois para o lugar, sem trocar nada.
    let provisorio = format!(
        "{LIXEIRA_DA_NUVEM}/{}/{}/{}/{nome}",
        super::provisorio::PASTA,
        dia_da_lixeira(now_ms()),
        super::new_id()
    );
    let params = json!({
        "srcFs": conta_fs,
        "srcRemote": origem,
        "dstFs": conta_fs,
        "dstRemote": provisorio,
    });
    let copia = copiar_e_contar(state, conta, Sentido::Nenhum, "operations/copyfile", params);
    let copia = copia.await;
    state.reler_cota(conta).await;
    copia?;
    for n in 1..100 {
        let destino = juntar(&juntar(raiz, relativa), &com_numero(&nome, n));
        if tipo_na_nuvem(state, &conta_fs, &destino).await?.is_some() {
            continue;
        }
        if mover_sem_substituir(state, (&conta_fs, &provisorio), (&conta_fs, &destino)).await? {
            // Como a do computador: um nome já usado antes pode estar numa lista velha.
            let ids = std::slice::from_ref(&pasta.id);
            super::listas::esquecer_o_que_chegou_na_nuvem(state, ids, &destino, true, |_| true)
                .await;
            return Ok(format!("{conta}:{destino}"));
        }
    }
    Err(erro_sem_nome_livre())
}

/// `nome.ext` → `nome 2.ext`, como `files::unique_path`.
fn com_numero(nome: &str, n: usize) -> String {
    match nome.rfind(')') {
        Some(fim) if n > 1 => format!("{} {n}{}", &nome[..=fim], &nome[fim + 1..]),
        _ => nome.to_string(),
    }
}

/// Leva `de` para `para`, os dois como `(fs, caminho)` da mesma conta. `false` = o lugar
/// foi ocupado, e nada mudou.
pub(super) async fn mover_sem_substituir(
    state: &AppState,
    de: (&str, &str),
    para: (&str, &str),
) -> AppResult<bool> {
    let (feito, stats) = mover_no_servidor(state, de, para).await;
    if let (Ok(_), Some(stats)) = (&feito, &stats) {
        crate::volume::contar_movido(state, de.0, stats);
        return Ok(foi_movido(stats));
    }
    // Sem a resposta inteira: se saiu do provisório, foi para o lugar.
    match tipo_na_nuvem(state, de.0, de.1).await? {
        None => Ok(true),
        Some(_) => feito.map(|_| false),
    }
}

// ---------------------------------------------------------------- comandos ---

#[tauri::command]
pub async fn list_versions(
    state: State<'_, AppState>,
    profile_id: String,
    formas: Vec<String>,
) -> AppResult<Vec<Versao>> {
    no_computador(&state, &profile_id, &formas).await
}

#[tauri::command]
pub async fn restore_version_to(
    state: State<'_, AppState>,
    id: String,
    destination_dir: String,
) -> AppResult<String> {
    restaurar_em(&state, &id, &destination_dir).await
}

/// Separado de `list_versions`: as do computador aparecem sem esperar a nuvem, e uma
/// falha dela não as esconde.
#[tauri::command]
pub async fn list_cloud_versions(
    state: State<'_, AppState>,
    profile_id: String,
    formas: Vec<String>,
) -> AppResult<Vec<Versao>> {
    na_nuvem(&state, &profile_id, &formas).await
}

#[tauri::command]
pub async fn restore_version(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<String> {
    let restaurado = restaurar(&state, &id).await?;
    if id.starts_with(NUVEM) {
        let _ = app.emit("sync://changed", json!({ "concluidas": 0, "cota": true }));
    }
    // Numa pasta de dois sentidos a cópia feita na nuvem desce logo; a feita no
    // computador é notada pelo app sozinha.
    if let Some((pasta, _)) = id.strip_prefix(NUVEM).and_then(|id| id.split_once('/')) {
        let pasta = pasta.to_string();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            let dois_sentidos = self::pasta(&state, &pasta)
                .await
                .is_some_and(|pasta| pasta.modo == Modo::DoisSentidos);
            if dois_sentidos {
                sincronizar_depois_do_envio(&state, &[pasta]).await;
                let _ = app.emit("sync://changed", ());
            }
        });
    }
    Ok(restaurado)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 22-12-2026 13:10 em Greenwich.
    const QUANDO: u64 = 1_797_945_000_000;

    #[test]
    fn nome_da_versao_mantem_a_extensao() {
        let so_dia = |nome: &str| nome_da_versao(nome, QUANDO, true);
        assert_eq!(so_dia("nota.txt"), "nota (guardada em 22-12-2026).txt");
        assert_eq!(so_dia("a.tar.gz"), "a.tar (guardada em 22-12-2026).gz");
        assert_eq!(so_dia("LEIAME"), "LEIAME (guardada em 22-12-2026)");
        assert_eq!(so_dia(".env"), ".env (guardada em 22-12-2026)");
        // O Windows recusa nome que termina em ponto ou espaço.
        assert_eq!(so_dia("fim."), "fim. (guardada em 22-12-2026)");
        // A hora é a do computador.
        let ((ano, mes, dia), minuto) = relogio_local((QUANDO / 1000) as i64).unwrap();
        let (hora, minuto) = (minuto / 60, minuto % 60);
        assert_eq!(
            nome_da_versao("é - 🌊 {1}.txt", QUANDO, false),
            format!("é - 🌊 {{1}} (guardada em {dia:02}-{mes:02}-{ano} {hora:02}h{minuto:02}).txt")
        );
    }

    #[test]
    fn nome_da_versao_nao_traz_um_dia_no_futuro() {
        let (hoje, amanha) = ((2026, 12, 31), (2027, 1, 1));
        assert_eq!(dia_que_ja_chegou(amanha, hoje), hoje);
        assert_eq!(dia_que_ja_chegou(hoje, hoje), hoje);
        assert_eq!(dia_que_ja_chegou((2026, 12, 22), hoje), (2026, 12, 22));
    }

    #[test]
    fn nome_comprido_encurta_sem_perder_a_extensao() {
        let nome = nome_da_versao(&format!("{}.docx", "ção".repeat(50)), QUANDO, false);
        assert!(nome.len() <= MAIOR_NOME, "{}", nome.len());
        assert!(
            nome.starts_with("çãoção") && nome.ends_with(").docx"),
            "{nome}"
        );
        // Um "ponto" no meio de um nome enorme não é extensão.
        let nome = nome_da_versao(&format!("a.{}", "x".repeat(250)), QUANDO, true);
        assert!(
            nome.len() <= MAIOR_NOME && nome.ends_with("22-12-2026)"),
            "{nome}"
        );
    }
}

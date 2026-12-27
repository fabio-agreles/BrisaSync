//! As versões anteriores de um arquivo que o app guardou ao sincronizar.
//!
//! Cada rodada guarda numa pasta só dela (`backup::lixeira_da_rodada`), então a
//! segunda troca do mesmo arquivo não passa por cima da primeira. Para um arquivo
//! que muda sempre não encher o disco, a lixeira do computador das pastas de dois
//! sentidos fica com as `LIMITE` versões mais recentes de cada caminho; das que
//! passam de `GRANDE`, só as `LIMITE_DAS_GRANDES` mais recentes.

use super::backup::RODADA;
use super::files::{em_segundo_plano, esquecer_itens, purgar_lixeira_vencida, separar_itens};
use crate::{
    error::AppResult,
    models::{now_ms, Modo, TrashItem},
    state::AppState,
};
use std::collections::{HashMap, HashSet};
use tokio::sync::MutexGuard;

const LIMITE: usize = 20;
const LIMITE_DAS_GRANDES: usize = 3;
const GRANDE: u64 = 100 * 1000 * 1000;

// ------------------------------------------------------------------ limite ---

/// A rodada que guardou o item, pelo nome da pasta dela: `(ms, contador)`. `None` =
/// de antes de haver uma pasta por rodada.
fn rodada(id: &str) -> Option<(u64, u64)> {
    let pasta = id.split('/').nth(1)?.strip_prefix(RODADA)?;
    let (ms, contador) = pasta.split_once('-')?;
    Some((ms.parse().ok()?, contador.parse().ok()?))
}

/// Os itens da pasta `id` que passam do limite. Vistos pela primeira vez juntos, a
/// data empata e vale a ordem das rodadas; o de antes delas, sem ordem conhecida,
/// fica como o mais recente.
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
        if versoes.len() <= LIMITE_DAS_GRANDES {
            continue;
        }
        // Com o relógio para trás, a que acabou de chegar pareceria a mais velha.
        let do_futuro = |item: &&TrashItem| {
            item.deleted_at > agora || rodada(&item.id).is_some_and(|(ms, _)| ms > agora)
        };
        if versoes.iter().any(do_futuro) {
            continue;
        }
        versoes.sort_by_key(|item| {
            let rodada = rodada(&item.id).unwrap_or((u64::MAX, u64::MAX));
            std::cmp::Reverse((item.deleted_at, rodada))
        });
        let mut grandes = 0;
        for (n, item) in versoes.into_iter().enumerate() {
            let grande = item.size > GRANDE;
            grandes += usize::from(grande);
            if n >= LIMITE || (grande && grandes > LIMITE_DAS_GRANDES) {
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
        if state.pastas_rodando().await.contains(&id) {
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
/// limite. Devolve o que ficou.
pub(super) async fn varrer(
    state: &AppState,
    _guarda: &MutexGuard<'_, ()>,
) -> AppResult<Vec<TrashItem>> {
    let dir = state.dir.clone();
    let mut itens = em_segundo_plano(move || Ok(purgar_lixeira_vencida(&dir))).await?;
    let sairam = aplicar_limite(state, &itens, now_ms()).await?;
    itens.retain(|item| !sairam.contains(&item.id));
    Ok(itens)
}

/// A limpeza diária da lixeira do computador, e depois das rodadas que guardaram
/// alguma coisa: a data de cada versão é a de quando ela é vista aqui.
pub(crate) async fn limpar_lixeira_local(state: &AppState) {
    let guarda = state.lixeira_trava.lock().await;
    if let Err(erro) = varrer(state, &guarda).await {
        eprintln!("lixeira local: a limpeza falhou: {erro}");
    }
}

//! O que uma rodada de backup interrompida ainda deve ao destino.
//!
//! A `Marca` em disco nasce antes de a rodada começar e só sai quando ela termina
//! sem nenhum erro ou depois da devolução, que copia da lixeira da rodada o que
//! falta no destino, sem passar por cima de nada (ver `backup`).

use super::backup::copiar_ate_o_fim;
use super::previa::{erro_motor_parou, parar_simulacao};
use super::sincronia::*;
use super::tipo_na_nuvem;
use crate::{
    error::{AppError, AppResult},
    models::{Modo, Profile},
    state::{write_bytes, AppState},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::HashSet,
    future::Future,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Mutex,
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

// --------------------------------------------------------------- devolução ---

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
pub(super) async fn resolver_marca<F, Fut>(
    state: &AppState,
    profile: &Profile,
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
    let Err(erro) = devolver(state, id, &marca, &conferir).await else {
        return Ok(true);
    };
    // Pausa, pasta desativada, cancelamento: não é a devolução que falhou.
    conferir().await?;
    let atual = destino(&profile.modo, &profile.remote(), &profile.local_path).to_string();
    if marca.destino() != atual && !crate::retry::is_transient(&erro.message) {
        // A pasta já aponta para outro lugar, e o antigo pode nem existir mais:
        // não a prende nele.
        avisar_que_ficou_na_lixeira(state, id, Some(marca.destino()), &erro).await;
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
        let destino = marca.as_ref().map(Marca::destino);
        avisar_que_ficou_na_lixeira(state, id, destino, &erro).await;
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

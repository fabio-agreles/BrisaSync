//! A parte da origem que não se deixou ler.
//!
//! O rclone pula uma pasta que não abre, conta o erro e termina com sucesso. O
//! backup não está em dia: a pasta mostra o que ficou de fora, e o resto segue.
//! O motor só diz o nome de uma; as outras são procuradas na rodada seguinte, e
//! só enquanto houver o problema.

use crate::{error::AppResult, filtro::Filtro};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

/// Código do aviso de que parte da origem ficou de fora.
pub(crate) const ORIGEM_PARCIAL: &str = "origem_parcial";

/// As pastas de `raiz` que não abrem, sem seguir links nem entrar no que o filtro
/// exclui.
fn varrer(raiz: &Path, filtro: &Filtro, andou: &AtomicU64) -> Vec<String> {
    let mut fechadas = Vec::new();
    let mut fila = vec![(raiz.to_path_buf(), String::new())];
    while let Some((pasta, relativo)) = fila.pop() {
        andou.fetch_add(1, Ordering::Relaxed);
        let entradas = match std::fs::read_dir(&pasta) {
            Ok(entradas) => entradas,
            Err(erro) => {
                if erro.kind() != std::io::ErrorKind::NotFound && !relativo.is_empty() {
                    fechadas.push(relativo);
                }
                continue;
            }
        };
        for entrada in entradas.flatten() {
            andou.fetch_add(1, Ordering::Relaxed);
            if !entrada.file_type().is_ok_and(|tipo| tipo.is_dir()) {
                continue;
            }
            let nome = entrada.file_name().to_string_lossy().into_owned();
            let caminho = if relativo.is_empty() {
                nome
            } else {
                format!("{relativo}/{nome}")
            };
            if !filtro.exclui_pasta(&caminho) {
                fila.push((entrada.path(), caminho));
            }
        }
    }
    fechadas.sort();
    fechadas
}

/// Erro = o disco parou de responder.
pub(super) async fn pastas_fechadas(raiz: &str, filters: &[String]) -> AppResult<Vec<String>> {
    let andou = Arc::new(AtomicU64::new(0));
    let (pasta, filtro, contador) = (PathBuf::from(raiz), Filtro::novo(filters), andou.clone());
    super::links::enquanto_anda(raiz, &andou, move || varrer(&pasta, &filtro, &contador)).await
}

/// A pasta de `failed to open directory "a/b": …`. `None` = o erro não diz.
pub(super) fn pasta_do_erro(erro: &str) -> Option<String> {
    let (_, resto) = erro.split_once("directory \"")?;
    let (nome, _) = resto.split_once("\": ")?;
    // Com escapes, o nome mostrado não seria o da pasta.
    (!nome.is_empty() && !nome.contains('\\')).then(|| nome.to_string())
}

/// `pastas` = as que se sabe quais são.
pub(super) fn aviso(pastas: &[String]) -> String {
    if pastas.is_empty() {
        return crate::idioma::texto(
            "parte da origem não pôde ser lida e ficou fora do backup. O resto foi copiado",
            "part of the source could not be read and was left out of the backup. The rest was copied",
        )
        .to_string();
    }
    let nomes = super::backup::alguns_nomes(pastas);
    crate::idioma::escolhe(
        format!("parte da origem não pôde ser lida e ficou fora do backup: {nomes}. Confira a permissão. O resto foi copiado"),
        format!("part of the source could not be read and was left out of the backup: {nomes}. Check its permission. The rest was copied"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasta_vem_do_erro_so_quando_ele_diz() {
        let casos = [
            (
                "failed to open directory \"a/b c\": open /x/a/b c: permission denied",
                Some("a/b c"),
            ),
            ("failed to open directory \"a\\tb\": x", None),
            ("failed to open directory \"\": x", None),
            ("status 503", None),
        ];
        for (erro, pasta) in casos {
            assert_eq!(pasta_do_erro(erro).as_deref(), pasta, "{erro}");
        }
    }
}

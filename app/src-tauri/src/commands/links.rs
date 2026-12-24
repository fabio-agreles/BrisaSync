//! Links dentro da pasta do computador que recebe um backup.
//!
//! O rclone pula links ao listar o destino: acha que o arquivo não existe e grava
//! através do link, por cima do que está do outro lado, sem lixeira. O outro lado
//! pode ser outro disco, outra pasta cadastrada ou a própria origem. Por isso
//! todo link do destino (de pasta, de arquivo, junção do Windows) fica fora da
//! rodada, com o que há debaixo dele, por regras que vêm antes das demais.
//!
//! Um link criado depois da varredura, com a rodada em curso, não é visto.

use super::sincronia::{erro_pasta_local_sem_resposta, fora_do_executor};
use crate::{
    error::{AppError, AppResult},
    filtro::Filtro,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

/// Quanto a varredura pode ficar sem ler nenhuma pasta nova: um disco de rede que
/// parou de responder não pode prender a fila.
const PRAZO_SEM_ANDAR: Duration = Duration::from_secs(20);

/// Uma regra de exclusão para exatamente `relativo` e o que houver abaixo dele.
///
/// O nome vai como expressão regular (`{{…}}`), sem nada especial solto. O rclone
/// pode mostrar um caractere de outro jeito que o disco (`:` no lugar de `：`,
/// acento separado da letra), e aí ele casa também com a outra forma.
pub(super) fn regras_de(relativo: &str) -> [String; 2] {
    let mut nome = String::new();
    for c in relativo.chars() {
        match c {
            '/' => nome.push('/'),
            // Formas largas e símbolos de controle: o que o rclone põe no disco no
            // lugar de um caractere ASCII que ele não aceita.
            '\u{ff01}'..='\u{ff5e}' => alternativa(&mut nome, c as u32 - 0xfee0),
            '\u{2400}'..='\u{241f}' => alternativa(&mut nome, c as u32 - 0x2400),
            // A marca com que ele distingue uma forma larga que já era do nome.
            '\u{201b}' => nome.push_str("[^\\x00-\\x7F]{0,3}"),
            // Não era texto válido: ele mostra o byte em hexadecimal.
            '\u{fffd}' => nome.push_str("[^\\x00-\\x7F]{1,3}(?:[0-9A-F]{2})?"),
            // O macOS separa a letra do acento.
            c if !c.is_ascii() && cfg!(target_os = "macos") => {
                nome.push_str("[A-Za-z]?[^\\x00-\\x7F]{1,3}")
            }
            c if !c.is_ascii() => nome.push_str(&format!("\\x{{{:x}}}", c as u32)),
            c if c.is_ascii_alphanumeric() => nome.push(c),
            c => nome.push_str(&format!("\\x{:02x}", c as u32)),
        }
    }
    // Onde o disco não diferencia maiúsculas, `Sub` é o mesmo link que `sub`.
    let caixa = if cfg!(any(windows, target_os = "macos")) {
        "(?i)"
    } else {
        ""
    };
    let nome = format!("{{{{{caixa}(?:{nome})}}}}");
    [format!("- /{nome}"), format!("- /{nome}/**")]
}

fn alternativa(nome: &mut String, ascii: u32) {
    nome.push_str(&format!("(?:[^\\x00-\\x7F]{{1,3}}|\\x{ascii:02x})"));
}

/// `regras_de` para vários caminhos, na frente de `demais`.
pub(super) fn com_exclusoes(caminhos: &[String], demais: &[String]) -> Vec<String> {
    caminhos
        .iter()
        .flat_map(|caminho| regras_de(caminho))
        .chain(demais.iter().cloned())
        .collect()
}

/// Os links em `raiz`, sem seguir nenhum e sem entrar no que `filtro` já exclui.
/// Uma pasta que não se deixa ler é erro: pode esconder um.
fn varrer(raiz: &Path, filtro: &Filtro, andou: &AtomicU64) -> std::io::Result<Vec<String>> {
    let mut links = Vec::new();
    let mut fila = vec![(raiz.to_path_buf(), String::new())];
    while let Some((pasta, relativo)) = fila.pop() {
        let com_nome = |erro: std::io::Error| {
            std::io::Error::new(erro.kind(), format!("{}: {erro}", pasta.display()))
        };
        for entrada in std::fs::read_dir(&pasta).map_err(com_nome)? {
            let entrada = entrada.map_err(com_nome)?;
            let nome = entrada.file_name().to_string_lossy().into_owned();
            let caminho = if relativo.is_empty() {
                nome
            } else {
                format!("{relativo}/{nome}")
            };
            let tipo = entrada.file_type().map_err(com_nome)?;
            // Inclui as junções do Windows (ver `files::e_link`).
            if tipo.is_symlink() {
                if !filtro.exclui(&caminho, false) && !filtro.exclui_pasta(&caminho) {
                    links.push(caminho);
                }
            } else if tipo.is_dir() && !filtro.exclui_pasta(&caminho) {
                fila.push((entrada.path(), caminho));
            }
        }
        andou.fetch_add(1, Ordering::Relaxed);
    }
    links.sort();
    Ok(links)
}

/// Os links da pasta `raiz` do computador, em caminhos relativos. Erro = a rodada
/// não pode começar.
pub(super) async fn procurar(raiz: &str, filters: &[String]) -> AppResult<Vec<String>> {
    let andou = Arc::new(AtomicU64::new(0));
    let (pasta, filtro, contador) = (PathBuf::from(raiz), Filtro::novo(filters), andou.clone());
    let mut varredura =
        std::pin::pin!(fora_do_executor(move || varrer(&pasta, &filtro, &contador)));
    let mut antes = 0;
    loop {
        if let Ok(fim) = tokio::time::timeout(PRAZO_SEM_ANDAR, varredura.as_mut()).await {
            return fim?.map_err(|erro| {
                AppError::new(crate::idioma::escolhe(
                    format!("não deu para conferir a pasta que recebe o backup, então ele não começou ({erro}). Confira a permissão dela ou tire-a do backup em Escolher subpastas"),
                    format!("could not check the folder that receives the backup, so it did not start ({erro}). Check its permission or leave it out in Choose subfolders"),
                ))
            });
        }
        let agora = andou.load(Ordering::Relaxed);
        if agora == antes {
            return Err(erro_pasta_local_sem_resposta(raiz));
        }
        antes = agora;
    }
}

/// O aviso dos links que ficaram fora de `pasta`. Vazio sem nenhum.
pub(super) fn aviso(pasta: &str, links: &[String]) -> String {
    if links.is_empty() {
        return String::new();
    }
    let (quantos, nomes) = (links.len(), super::backup::alguns_nomes(links));
    crate::idioma::escolhe(
        format!("{quantos} link(s) em {pasta} ficaram fora do backup, com o que há dentro deles: {nomes}. O backup não grava através de links. Para incluir um, troque-o por uma pasta comum."),
        format!("{quantos} link(s) in {pasta} were left out of the backup, along with what is inside them: {nomes}. The backup does not write through links. To include one, replace it with a regular folder."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_do_link_vira_regra_sem_caractere_solto() {
        let [arquivo, pasta] = regras_de("a b/{x}*");
        let caixa = if cfg!(any(windows, target_os = "macos")) {
            "(?i)"
        } else {
            ""
        };
        assert_eq!(
            arquivo,
            format!("- /{{{{{caixa}(?:a\\x20b/\\x7bx\\x7d\\x2a)}}}}")
        );
        assert_eq!(pasta, format!("{arquivo}/**"));
        // As chaves da regra nunca fecham antes da hora.
        for nome in ["}}", "{{", "é}}🌊", "：}"] {
            let [regra, _] = regras_de(nome);
            assert_eq!(regra.matches("}}").count(), 1, "{regra}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn pasta_que_nao_se_deixa_ler_e_erro() {
        use std::os::unix::fs::PermissionsExt;
        let raiz = std::env::temp_dir().join(format!("brisasync-links-{}", std::process::id()));
        let fechada = raiz.join("fechada");
        std::fs::create_dir_all(&fechada).unwrap();
        std::fs::set_permissions(&fechada, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Como root a leitura passa mesmo assim: o teste não se aplica.
        let aplica = std::fs::read_dir(&fechada).is_err();
        let andou = AtomicU64::new(0);
        let tudo = varrer(&raiz, &Filtro::novo(&[]), &andou);
        let sem_ela = varrer(&raiz, &Filtro::novo(&["- /fechada/**".into()]), &andou);
        std::fs::set_permissions(&fechada, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&raiz);
        assert!(!aplica || tudo.is_err());
        assert!(sem_ela.unwrap().is_empty());
    }
}

//! Limite de exclusões de uma rodada também por quantidade de arquivos.
//!
//! O rclone só aceita uma porcentagem inteira (`maxDelete`): a quantidade
//! escolhida vira porcentagem dos itens da lista que ele vai usar como base.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

/// Porcentagem que o app sempre usou e que continua sendo o teto.
pub(crate) const METADE: u8 = 50;

/// `maxDelete` de uma rodada. `limite` é a quantidade escolhida (0 = só a
/// metade) e `itens`, o total de antes da rodada (`None` = desconhecido).
/// Arredonda para baixo, para perguntar antes e não depois; só o mínimo de 1%
/// deixa passar mais que o limite, em pastas muito grandes.
pub(crate) fn porcentagem(limite: u64, itens: Option<u64>) -> u8 {
    match itens {
        Some(itens) if limite > 0 && itens > 0 => limite
            .saturating_mul(100)
            .checked_div(itens)
            .unwrap_or_default()
            .clamp(1, u64::from(METADE)) as u8,
        _ => METADE,
    }
}

/// Itens de uma lista do bisync (`listing1`): as linhas que não são comentário.
/// `None` = não deu para ler. Bloqueia: chamar fora do executor assíncrono.
pub(crate) fn contar_itens_da_lista(lista: &Path) -> Option<u64> {
    // Por bytes: um nome que não é UTF-8 não pode invalidar a contagem.
    let mut itens = 0;
    for linha in BufReader::new(File::open(lista).ok()?).split(b'\n') {
        let linha = linha.ok()?;
        if !linha.is_empty() && !linha.starts_with(b"#") {
            itens += 1;
        }
    }
    Some(itens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantidade_vira_porcentagem_entre_um_e_cinquenta() {
        for (limite, itens, esperado) in [
            (500, None, 50),
            (500, Some(600), 50),
            (500, Some(12_000), 4),
            (100, Some(12_000), 1),
            (500, Some(1_000_000), 1),
            (0, Some(12_000), 50),
            (500, Some(0), 50),
            (100, Some(1000), 10),
            (100, Some(9999), 1),
            (u64::MAX, Some(10), 50),
        ] {
            assert_eq!(porcentagem(limite, itens), esperado, "{limite} {itens:?}");
        }
    }

    #[test]
    fn conta_so_as_linhas_de_itens_da_lista() {
        let arquivo =
            std::env::temp_dir().join(format!("brisasync-lista-{}.lst", std::process::id()));
        std::fs::write(
            &arquivo,
            b"# bisync listing v1 from 2026-12-22\n- 1 - - 2026 \"a.txt\"\n- 1 - - 2026 \"# b\"\n- 1 - - 2026 \"\xff\"\n",
        )
        .unwrap();
        assert_eq!(contar_itens_da_lista(&arquivo), Some(3));
        let _ = std::fs::remove_file(&arquivo);
        assert_eq!(contar_itens_da_lista(&arquivo), None);
    }
}

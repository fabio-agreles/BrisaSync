//! Aviso de nuvem quase cheia: os níveis de ocupação e quando avisar. Só as
//! regras, sem E/S: quem lê a cota e grava o nível são o monitor e o estado.

use crate::models::AccountUsage;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Último nível avisado de cada conta, para não repetir o aviso a cada abertura.
pub const ARQUIVO: &str = "avisos-de-cota.json";

/// De quanto em quanto tempo o monitor confere a cota.
pub const INTERVALO_MS: u64 = 6 * 60 * 60 * 1000;

const ALTA_PCT: f64 = 90.0;
const CRITICA_PCT: f64 = 98.0;
/// Só abaixo disto o aviso volta a valer: oscilar em volta dos 90% não repete.
const REARMA_PCT: f64 = 85.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Nivel {
    #[default]
    Normal,
    Alta,
    Critica,
}

/// Quanto do total está ocupado (pode passar de 100). `None` sem total ou sem uso.
fn percentual(used: Option<u64>, total: Option<u64>) -> Option<f64> {
    match (used, total) {
        (Some(used), Some(total)) if total > 0 => Some(used as f64 * 100.0 / total as f64),
        _ => None,
    }
}

/// Nível da ocupação atual, sem olhar o que já foi avisado.
pub fn nivel(used: Option<u64>, total: Option<u64>) -> Nivel {
    percentual(used, total).map_or(Nivel::Normal, |pct| deve_avisar(Nivel::Normal, pct).0)
}

/// Nível a guardar depois desta leitura e se ela merece um aviso (subiu).
pub fn deve_avisar(anterior: Nivel, usado_pct: f64) -> (Nivel, bool) {
    let novo = if usado_pct >= CRITICA_PCT {
        Nivel::Critica
    } else if usado_pct >= ALTA_PCT {
        anterior.max(Nivel::Alta)
    } else if usado_pct >= REARMA_PCT {
        anterior
    } else {
        Nivel::Normal
    };
    (novo, novo > anterior)
}

/// Atualiza o nível da conta com uma leitura. Devolve o nível e o percentual
/// (no máximo 100) quando há o que avisar. Leitura que falhou, antiga ou sem
/// total não mexe no que estava guardado.
pub fn aplicar_leitura(
    niveis: &mut HashMap<String, Nivel>,
    leitura: &AccountUsage,
) -> Option<(Nivel, u64)> {
    if leitura.stale || leitura.error.is_some() {
        return None;
    }
    let pct = percentual(leitura.used, leitura.total)?;
    let anterior = niveis.get(&leitura.account).copied().unwrap_or_default();
    let (novo, avisar) = deve_avisar(anterior, pct);
    if novo == Nivel::Normal {
        niveis.remove(&leitura.account);
    } else {
        niveis.insert(leitura.account.clone(), novo);
    }
    avisar.then(|| (novo, pct.min(100.0) as u64))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::models::AccountUsage;
    use std::collections::HashMap;

    fn leitura(used: Option<u64>, total: Option<u64>) -> AccountUsage {
        AccountUsage {
            account: "Drive".to_string(),
            label: "Google Drive".to_string(),
            provider: "drive".to_string(),
            total,
            used,
            free: None,
            error: None,
            stale: false,
            nivel: Nivel::Normal,
        }
    }

    #[test]
    fn niveis_de_ocupacao() {
        assert_eq!(nivel(Some(899), Some(1000)), Nivel::Normal);
        assert_eq!(nivel(Some(900), Some(1000)), Nivel::Alta);
        assert_eq!(nivel(Some(979), Some(1000)), Nivel::Alta);
        assert_eq!(nivel(Some(980), Some(1000)), Nivel::Critica);
        // "Usado" pode passar do total.
        assert_eq!(nivel(Some(1200), Some(1000)), Nivel::Critica);
        assert_eq!(nivel(Some(5), None), Nivel::Normal);
        assert_eq!(nivel(Some(5), Some(0)), Nivel::Normal);
        assert_eq!(nivel(None, Some(1000)), Nivel::Normal);
    }

    #[test]
    fn avisa_uma_vez_por_nivel_e_rearma_abaixo_de_85() {
        assert_eq!(deve_avisar(Nivel::Normal, 89.9), (Nivel::Normal, false));
        assert_eq!(deve_avisar(Nivel::Normal, 90.0), (Nivel::Alta, true));
        assert_eq!(deve_avisar(Nivel::Alta, 95.0), (Nivel::Alta, false));
        assert_eq!(deve_avisar(Nivel::Alta, 98.0), (Nivel::Critica, true));
        assert_eq!(deve_avisar(Nivel::Critica, 95.0), (Nivel::Critica, false));
        assert_eq!(deve_avisar(Nivel::Critica, 99.0), (Nivel::Critica, false));
        assert_eq!(deve_avisar(Nivel::Alta, 86.0), (Nivel::Alta, false));
        assert_eq!(deve_avisar(Nivel::Alta, 85.0), (Nivel::Alta, false));
        assert_eq!(deve_avisar(Nivel::Alta, 84.0), (Nivel::Normal, false));
    }

    #[test]
    fn falha_ou_leitura_sem_total_nao_muda_o_nivel() {
        let mut niveis = HashMap::from([("Drive".to_string(), Nivel::Alta)]);

        let mut antiga = leitura(Some(10), Some(1000));
        antiga.stale = true;
        antiga.error = Some("403".to_string());
        assert_eq!(aplicar_leitura(&mut niveis, &antiga), None);

        let mut falhou = leitura(None, None);
        falhou.error = Some("sem rede".to_string());
        assert_eq!(aplicar_leitura(&mut niveis, &falhou), None);

        assert_eq!(aplicar_leitura(&mut niveis, &leitura(Some(10), None)), None);
        assert_eq!(niveis.get("Drive"), Some(&Nivel::Alta));
    }

    #[test]
    fn leitura_boa_avisa_guarda_e_rearma() {
        let mut niveis = HashMap::new();
        assert_eq!(
            aplicar_leitura(&mut niveis, &leitura(Some(917), Some(1000))),
            Some((Nivel::Alta, 91))
        );
        assert_eq!(
            aplicar_leitura(&mut niveis, &leitura(Some(917), Some(1000))),
            None
        );
        assert_eq!(
            aplicar_leitura(&mut niveis, &leitura(Some(1100), Some(1000))),
            Some((Nivel::Critica, 100))
        );
        assert_eq!(
            aplicar_leitura(&mut niveis, &leitura(Some(100), Some(1000))),
            None
        );
        assert!(niveis.is_empty());
    }
}

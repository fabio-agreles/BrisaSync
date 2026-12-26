//! A última defesa contra um backup rodar como dois sentidos: nada que não seja
//! `DoisSentidos` passa do preparo do bisync, e um modo desconhecido não roda de
//! jeito nenhum.

use super::previa::prever;
use super::sincronia::{
    mesma_configuracao, preparar_rodada, Pedido, MODO_DESCONHECIDO, MODO_DE_BACKUP,
};
use super::teste_bisync::{escrever, pasta_temporaria, perfil_real, walk};
use super::{
    start_profile, start_profile_auto, start_profile_confirmando_exclusoes, PASTA_SINCRONIZANDO,
};
use crate::models::Modo;
use crate::state::AppState;
use serde_json::json;

#[tokio::test]
async fn nenhuma_rodada_de_backup_chega_ao_bisync() {
    let casos = [
        (Modo::ParaNuvem, MODO_DE_BACKUP),
        (Modo::DaNuvem, MODO_DE_BACKUP),
        (Modo::Desconhecido(json!("espelho")), MODO_DESCONHECIDO),
    ];
    for (modo, codigo) in casos {
        let raiz = pasta_temporaria("modobarrado");
        let local = raiz.join("local");
        escrever(&local, "a.txt", "abc");
        let state = AppState::load(raiz.join("dados"));
        let mut perfil = perfil_real("p", "conta-que-nao-existe", &local);
        perfil.modo = modo.clone();
        // Os estados em que a rodada comum, a ressincronização e a confirmação
        // de exclusões seguiriam caminhos diferentes.
        for (resync, barrada) in [(false, false), (true, false), (false, true)] {
            perfil.resync_needed = resync;
            perfil.deletes_blocked = barrada;
            *state.profiles.lock().await = vec![perfil.clone()];
            // O preparo por onde passa tudo que chega ao bisync.
            for (force_resync, confirmar_exclusoes, previa) in [
                (false, false, false),
                (true, false, false),
                (false, true, false),
                (false, false, true),
            ] {
                let pedido = Pedido {
                    force_resync,
                    confirmar_exclusoes,
                    manual: true,
                    segue_o_automatico: false,
                    espera_condicoes: false,
                    previa,
                };
                let recusa = preparar_rodada(&state, "p", pedido).await.map(|_| ());
                let erro = recusa.expect_err("a rodada passou");
                assert_eq!(erro.code.as_deref(), Some(codigo), "{modo:?}: {erro}");
            }
            if modo.e_backup() {
                continue;
            }
            let recusas = [
                start_profile(&state, "p", false).await.map(|_| ()),
                start_profile(&state, "p", true).await.map(|_| ()),
                start_profile_auto(&state, "p").await.map(|_| ()),
                start_profile_confirmando_exclusoes(&state, "p")
                    .await
                    .map(|_| ()),
                prever(&state, "p").await.map(|_| ()),
            ];
            for (i, recusa) in recusas.into_iter().enumerate() {
                let erro = recusa.expect_err("a rodada passou");
                assert_eq!(erro.code.as_deref(), Some(codigo), "{modo:?} {i}: {erro}");
            }
        }
        // Nada começou nem ficou preso, e o motor nem foi chamado.
        assert!(state.pastas_em_andamento().await.is_empty());
        assert!(state.pastas_na_fila().is_empty());
        assert!(state.vez_da_rodada.try_lock().is_ok());
        assert_eq!(state.rclone.geracao(), 0);
        assert_eq!(walk(&local).len(), 1);

        if modo.e_backup() {
            let _ = std::fs::remove_dir_all(&raiz);
            continue;
        }
        // Com outra pasta na vez, a recusa vem na hora, sem esperar na fila.
        let vez = state.vez_da_rodada.lock().await;
        let erro = start_profile(&state, "p", false).await.map(|_| ());
        let erro = erro.expect_err("a rodada passou");
        assert_ne!(erro.code.as_deref(), Some(PASTA_SINCRONIZANDO));
        assert_eq!(erro.code.as_deref(), Some(codigo));
        assert!(state.pastas_na_fila().is_empty());
        drop(vez);
        let _ = std::fs::remove_dir_all(&raiz);
    }
}

/// O preparo de uma rodada não serve para a pasta com outro modo.
#[test]
fn modo_faz_parte_da_configuracao() {
    let antes = perfil_real("p", "c", std::path::Path::new("/tmp/x"));
    let mut agora = antes.clone();
    assert!(mesma_configuracao(&antes, &agora));
    agora.modo = Modo::ParaNuvem;
    assert!(!mesma_configuracao(&antes, &agora));
}

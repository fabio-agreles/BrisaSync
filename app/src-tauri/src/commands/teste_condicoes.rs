//! Horário, bateria e rede limitada seguram só o que é automático, com o rclone de
//! verdade: nada se perde, nada em andamento para e o pedido da pessoa passa.

use super::devolucao::devolver_em_segundo_plano;
use super::files::sincronizar_depois_do_envio;
use super::previa::prever;
use super::sincronia::*;
use super::teste_backup::Cena;
use super::teste_bisync::{escrever, walk};
use crate::condicoes::{Bateria, Condicoes, Motivo, FORA_DAS_CONDICOES};
use crate::models::Modo;
use crate::state::AppState;
use std::time::Duration;

const MODOS: [Modo; 3] = [Modo::DoisSentidos, Modo::ParaNuvem, Modo::DaNuvem];

/// Fora da tomada, com a bateria no fim.
async fn barrar(state: &AppState) {
    state.settings.lock().await.pausar_na_bateria = Some(30);
    let gasta = Bateria {
        carga: 5,
        na_tomada: false,
    };
    state.condicoes.fixar(Some(gasta), None);
}

fn liberar(state: &AppState) {
    let ligada = Bateria {
        carga: 5,
        na_tomada: true,
    };
    state.condicoes.fixar(Some(ligada), None);
}

async fn recusada(state: &AppState) {
    let erro = start_profile_auto(state, "p").await.unwrap_err();
    assert_eq!(erro.code.as_deref(), Some(FORA_DAS_CONDICOES), "{erro}");
    // Quem chama (retomada, retentativa) não a mostra como falha.
    assert!(!falha_de_retomada(&erro, false));
}

/// Nos três modos: a automática espera, sem erro nem atividade, e a prévia e o
/// pedido da pessoa seguem.
#[tokio::test]
async fn so_o_automatico_espera() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("espera", modo).await else {
            return;
        };
        escrever(c.origem(), "a.txt", "a");
        if *modo == Modo::DoisSentidos {
            c.state.profiles.lock().await[0].resync_needed = true;
        }
        barrar(&c.state).await;
        for _ in 0..3 {
            recusada(&c.state).await;
        }
        assert!(c.state.activity.lock().await.is_empty(), "{modo:?}");
        assert!(c.state.profiles.lock().await[0].last_error.is_none());
        assert!(c.state.pastas_em_andamento().await.is_empty());
        assert!(c.state.vez_da_rodada.try_lock().is_ok());
        assert!(c.state.condicoes.ha_adiadas(), "a rodada se perdeu");

        prever(&c.state, "p").await.expect("a prévia não espera");
        assert!(c.state.condicoes.ha_adiadas(), "a prévia não é uma rodada");
        c.rodar().await.expect("o pedido da pessoa não espera");
        assert!(c.destino().join("a.txt").is_file(), "{modo:?}");
        // Esta rodada levou o que a adiada levaria.
        assert!(!c.state.condicoes.ha_adiadas());

        recusada(&c.state).await;
        liberar(&c.state);
        assert_eq!(c.state.condicoes.tomar_adiadas(), ["p"]);
        start_profile_auto(&c.state, "p").await.expect("liberada");
        c.concluir().await;
        c.encerrar().await;
    }
}

/// Fora das condições, uma automática só é aceita sem erro com a pasta já ocupada, e
/// não começa nada. Livre, é sempre recusada.
#[tokio::test]
async fn automatica_so_e_aceita_calada_com_a_pasta_ocupada() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("calada", modo).await else {
            return;
        };
        barrar(&c.state).await;
        for _ in 0..50 {
            let reserva = c.state.reservar("p").await.expect("livre");
            start_profile_auto(&c.state, "p").await.expect("calada");
            drop(reserva);
            let na_fila = c.state.entrar_na_fila("p").expect("fora da fila");
            start_profile_auto(&c.state, "p").await.expect("calada");
            drop(na_fila);
            assert!(c.state.pending_jobs().await.is_empty(), "{modo:?}: começou");
            recusada(&c.state).await;
        }
        c.encerrar().await;
    }
}

#[tokio::test]
async fn rodada_em_andamento_nao_para_quando_a_condicao_muda() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("andando", modo).await else {
            return;
        };
        for i in 0..4 {
            escrever(c.origem(), &format!("{i}.bin"), &"x".repeat(1 << 20));
        }
        if *modo == Modo::DoisSentidos {
            c.state.profiles.lock().await[0].resync_needed = true;
        }
        c.lento("3M").await;
        start_profile_auto(&c.state, "p").await.expect("rodada");
        barrar(&c.state).await;
        assert_eq!(c.state.running_job_ids().await.len(), 1);
        tokio::time::sleep(PASSO_DA_FILA * 2).await;
        assert_eq!(c.state.running_job_ids().await.len(), 1, "parou");
        c.concluir().await;
        assert!(c.state.profiles.lock().await[0].last_error.is_none());
        assert_eq!(walk(c.origem()).len(), 4);
        for i in 0..4 {
            assert!(c.destino().join(format!("{i}.bin")).is_file(), "{modo:?}");
        }
        c.encerrar().await;
    }
}

/// Barrada enquanto esperava a vez: sai da fila, solta tudo e fica guardada. A
/// pedida pela pessoa continua nela.
#[tokio::test]
async fn na_fila_so_a_automatica_desiste() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("naespera", modo).await else {
            return;
        };
        escrever(c.origem(), "a.txt", "a");
        if *modo == Modo::DoisSentidos {
            c.state.profiles.lock().await[0].resync_needed = true;
        }
        let na_fila = async {
            while !c.state.esperando_na_fila("p") {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let vez = c.state.vez_da_rodada.lock().await;
        let automatica =
            tokio::time::timeout(Duration::from_secs(10), start_profile_auto(&c.state, "p"));
        let (erro, ()) = tokio::join!(automatica, async {
            na_fila.await;
            barrar(&c.state).await;
        });
        assert_eq!(
            erro.expect("continuou na fila")
                .unwrap_err()
                .code
                .as_deref(),
            Some(FORA_DAS_CONDICOES),
            "{modo:?}"
        );
        assert!(c.state.pastas_em_andamento().await.is_empty());
        assert!(c.state.condicoes.ha_adiadas());

        let pedida = start_profile(&c.state, "p", false);
        let (pedida, ()) = tokio::join!(pedida, async {
            tokio::time::sleep(PASSO_DA_FILA * 4).await;
            assert!(c.state.esperando_na_fila("p"));
            drop(vez);
        });
        pedida.expect("a pedida pela pessoa fica na fila");
        c.concluir().await;
        assert!(c.destino().join("a.txt").is_file());
        c.encerrar().await;
    }
}

/// "Sincronizar agora" com a automática da mesma pasta já na fila: a resposta é que
/// ela já vai sincronizar, então a condição que fecha depois não pode tirá-la.
#[tokio::test]
async fn automatica_que_a_pessoa_tambem_pediu_nao_sai_da_fila() {
    let Some(c) = Cena::nova("promovida", &Modo::ParaNuvem).await else {
        return;
    };
    escrever(c.origem(), "a.txt", "a");
    let vez = c.state.vez_da_rodada.lock().await;
    let (automatica, ()) = tokio::join!(start_profile_auto(&c.state, "p"), async {
        while !c.state.esperando_na_fila("p") {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let erro = start_profile(&c.state, "p", false).await.unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(PASTA_SINCRONIZANDO));
        barrar(&c.state).await;
        tokio::time::sleep(PASSO_DA_FILA * 4).await;
        drop(vez);
    });
    automatica.expect("saiu da fila");
    c.concluir().await;
    assert!(c.destino().join("a.txt").is_file());
    // Vale só para aquela rodada.
    recusada(&c.state).await;
    c.encerrar().await;
}

/// O clique que chega enquanto a automática ainda lê a bateria também conta.
#[tokio::test]
async fn pedido_da_pessoa_durante_a_leitura_nao_se_perde() {
    let Some(mut c) = Cena::nova("clique", &Modo::ParaNuvem).await else {
        return;
    };
    escrever(c.origem(), "a.txt", "a");
    c.state.condicoes = Condicoes::com_bateria(|| {
        std::thread::sleep(Duration::from_millis(300));
        Some(Bateria {
            carga: 5,
            na_tomada: false,
        })
    });
    c.state.settings.lock().await.pausar_na_bateria = Some(30);
    let (automatica, ()) = tokio::join!(start_profile_auto(&c.state, "p"), async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let erro = start_profile(&c.state, "p", false).await.unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(PASTA_SINCRONIZANDO));
    });
    automatica.expect("o clique se perdeu");
    assert!(!c.state.condicoes.ha_adiadas());
    c.concluir().await;
    assert!(c.destino().join("a.txt").is_file());
    c.encerrar().await;
}

/// O envio da aba Arquivos é um pedido da pessoa: a rodada que o traz também.
#[tokio::test]
async fn rodada_depois_do_envio_nao_espera() {
    let Some(c) = Cena::nova("envio", &Modo::DaNuvem).await else {
        return;
    };
    escrever(c.origem(), "a.txt", "a");
    barrar(&c.state).await;
    sincronizar_depois_do_envio(&c.state, &["p".to_string()]).await;
    c.concluir().await;
    assert!(c.destino().join("a.txt").is_file());
    c.encerrar().await;
}

/// Devolver o que um backup interrompido tirou é segurança: não espera.
#[tokio::test]
async fn devolucao_do_backup_nao_espera() {
    let Some(c) = Cena::nova("devolve", &Modo::ParaNuvem).await else {
        return;
    };
    for i in 0..12 {
        let velho = format!("v1 {i}");
        escrever(c.destino(), &format!("{i}.bin"), &velho);
        escrever(c.origem(), &format!("{i}.bin"), &"x".repeat(1 << 20));
    }
    c.comecar_devagar().await;
    barrar(&c.state).await;
    stop_profile_jobs(&c.state, "p").await;
    recusada(&c.state).await;
    assert!(c.tem_marca());
    devolver_em_segundo_plano(&c.state).await;
    assert!(!c.tem_marca(), "a devolução esperou");
    assert_eq!(walk(c.destino()).len(), 12);
    c.encerrar().await;
}

#[tokio::test]
async fn com_a_automatica_desligada_so_sobra_o_que_nao_depende_dela() {
    let state = AppState::load(super::teste_bisync::pasta_temporaria("adiadas"));
    state.condicoes.adiar("agendada", true);
    state.condicoes.adiar("retentativa", false);
    state.condicoes.esquecer_as_do_automatico();
    assert_eq!(state.condicoes.tomar_adiadas(), ["retentativa"]);
    barrar(&state).await;
    let ajustes = state.settings.lock().await.clone();
    assert_eq!(
        state.condicoes.avaliar(&ajustes).await,
        Some(Motivo::Bateria)
    );
}

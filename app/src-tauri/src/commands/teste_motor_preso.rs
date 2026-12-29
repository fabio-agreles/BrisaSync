//! Uma tarefa que o app mandou parar e que nunca confirma não pode prender a fila.

use super::sincronia::*;
use super::start_profile;
use super::teste_bisync::{conta_com_nome_proprio, rodada_do_app, walk, PastaDaFila};
use crate::state::AppState;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Uma rodada lenta em andamento, com o motor de verdade.
async fn com_rodada(nome: &str) -> Option<PastaDaFila> {
    // Com o motor morto, a cópia das listas só vale com o nome que o app deriva.
    let p = PastaDaFila::preparar_na_conta(nome, 3, conta_com_nome_proprio).await?;
    p.state.settings.lock().await.bandwidth_up = "100k".into();
    std::fs::write(p.local.join("grande.bin"), vec![7u8; 3 << 20]).unwrap();
    start_profile(&p.state, "p", false).await.expect("rodada");
    Some(p)
}

pub(super) async fn sinal(state: &AppState, nome: &str) {
    let pid = state.rclone.pid().await.expect("motor vivo").to_string();
    let feito = std::process::Command::new("kill")
        .args([nome, &pid])
        .status();
    assert!(feito.unwrap().success());
}

async fn titulos(state: &AppState) -> Vec<String> {
    let atividade = state.activity.lock().await;
    atividade.iter().map(|linha| linha.title.clone()).collect()
}

/// Sem pedido de parada, uma rodada longa segue, por mais que demore.
#[tokio::test]
async fn rodada_viva_nunca_e_parada_pelo_prazo() {
    let Some(p) = com_rodada("presaviva").await else {
        return;
    };
    tokio::time::sleep(PRAZO_DO_MOTOR_PRESO + Duration::from_secs(1)).await;
    assert!(!soltar_motor_preso(&p.state).await);
    assert!(p.state.rclone.is_running().await);
    assert_eq!(p.state.pending_jobs().await.len(), 1);
    let tarefas = p.state.tarefas_ativas().await;
    assert_eq!(parar_tarefas(&p.state, tarefas).await, 0);
    p.encerrar().await;
}

/// O motor congelado não confirma a parada: passado o prazo ele é reiniciado, e a
/// pasta volta a rodar sem perder nada.
#[tokio::test]
async fn parada_sem_confirmacao_reinicia_o_motor_e_a_fila_anda() {
    let Some(p) = com_rodada("presacongelada").await else {
        return;
    };
    let geracao = p.state.rclone.geracao();
    sinal(&p.state, "-STOP").await;
    let tarefas = p.state.tarefas_ativas().await;
    let falhas = parar_tarefas_em(&p.state, tarefas, Duration::ZERO).await;
    assert_eq!(falhas, 1);

    // Com um envio em curso, só avisa, uma vez, e espera por ele.
    tokio::time::sleep(PRAZO_DO_MOTOR_PRESO).await;
    p.state.transferencias.fetch_add(1, Ordering::SeqCst);
    let antes = titulos(&p.state).await.len();
    assert!(soltar_motor_preso(&p.state).await);
    assert!(!soltar_motor_preso(&p.state).await);
    assert_eq!(titulos(&p.state).await.len(), antes + 1);
    assert!(p.state.rclone.is_running().await);
    assert_eq!(p.state.pending_jobs().await.len(), 1);

    p.state.transferencias.fetch_sub(1, Ordering::SeqCst);
    assert!(soltar_motor_preso(&p.state).await);
    assert!(!p.state.rclone.is_running().await);
    assert!(p.state.pending_jobs().await.is_empty());
    assert!(p.state.pastas_em_andamento().await.is_empty());
    assert_eq!(titulos(&p.state).await[0], "Motor reiniciado");

    p.state.settings.lock().await.bandwidth_up = String::new();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(p.state.rclone.geracao() > geracao);
    // Na nuvem pode sobrar o `.partial` do envio cortado.
    let grande = std::fs::read(p.nuvem.join("grande.bin")).unwrap();
    assert!(grande == vec![7u8; 3 << 20]);
    assert_eq!(walk(&p.local).len(), 4);
    for i in 0..3 {
        assert!(p.nuvem.join(format!("a{i}.txt")).is_file());
    }
    p.encerrar().await;
}

/// Pedida agora, a parada ainda tem o prazo dela.
#[tokio::test]
async fn parada_recente_nao_reinicia_o_motor() {
    let Some(p) = com_rodada("presarecente").await else {
        return;
    };
    sinal(&p.state, "-STOP").await;
    let tarefas = p.state.tarefas_ativas().await;
    let (job, geracao) = tarefas[0];
    p.state.pedir_parada(job, geracao).await;
    assert!(!soltar_motor_preso(&p.state).await);
    sinal(&p.state, "-CONT").await;
    assert_eq!(p.state.pending_jobs().await.len(), 1);
    p.encerrar().await;
}

//! O que a pessoa faz entre uma rodada interrompida e a seguinte não é desfeito.

use super::*;
use std::collections::BTreeMap;

fn conteudos(dir: &Path) -> BTreeMap<String, String> {
    nomes(dir)
        .into_iter()
        .map(|nome| {
            let texto = fs::read_to_string(dir.join(&nome)).unwrap();
            (nome, texto)
        })
        .collect()
}

async fn nova(nome: &str, n: usize) -> Option<PastaDaFila> {
    let p = PastaDaFila::preparar_na_conta(nome, n, conta_com_nome_proprio).await?;
    p.state.settings.lock().await.max_exclusoes = 0;
    Some(p)
}

async fn comecar(state: &AppState) {
    super::super::start_profile_with(state, "p", false, false, true)
        .await
        .expect("rodada");
}

/// A rodada acaba no rclone, mas o app ainda não leu o resultado.
async fn terminar_sem_ler(p: &PastaDaFila) {
    let (job, _) = p.state.pending_jobs().await.remove(0);
    for _ in 0..1500 {
        let status = p
            .state
            .rclone
            .call(
                "job/status",
                serde_json::json!({ "jobid": job }),
                Duration::from_secs(5),
            )
            .await
            .unwrap();
        if status["finished"] == true {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("a rodada não terminou");
}

/// Nomes na cópia pendente, por lado.
fn na_copia(p: &PastaDaFila) -> [BTreeSet<String>; 2] {
    ["path1", "path2"].map(|lado| {
        walk(&guarda(p))
            .into_iter()
            .filter(|c| c.to_string_lossy().ends_with(&format!(".{lado}.lst")))
            .flat_map(|c| {
                fs::read_to_string(c)
                    .unwrap()
                    .lines()
                    .filter(|linha| !linha.starts_with('#'))
                    .map(|linha| linha.split('"').nth(1).unwrap().to_string())
                    .collect::<Vec<_>>()
            })
            .collect()
    })
}

/// Pausada depois de terminar e antes de o monitor ler: ninguém a interrompeu.
#[tokio::test]
async fn pausa_depois_do_fim_aplica_o_resultado() {
    let Some(p) = nova("depoisfim", 300).await else {
        return;
    };
    for n in 0..60 {
        escrever(&p.local, &format!("n/f{n}.txt"), &format!("v1-{n}"));
    }
    for n in 0..10 {
        escrever(&p.nuvem, &format!("a{n}.txt"), "nuvem-v2");
    }
    p.state.profiles.lock().await[0].last_sync = Some(1);
    comecar(&p.state).await;
    terminar_sem_ler(&p).await;
    parar(&p.state, true).await;
    assert!(!tem_copia(&p), "o resultado vale");
    assert!(p.state.profiles.lock().await[0].last_sync > Some(1));
    assert!(p
        .state
        .activity
        .lock()
        .await
        .iter()
        .any(|entrada| !entrada.files.is_empty()));

    for n in 0..10 {
        fs::remove_file(p.local.join(format!("n/f{n}.txt"))).unwrap();
        let velho = p.local.join(format!("n/f{}.txt", n + 10));
        fs::rename(velho, p.local.join(format!("n/ren{n}.txt"))).unwrap();
        escrever(&p.local, &format!("n/f{}.txt", n + 20), "v2 editado");
    }
    for n in 0..5 {
        escrever(&p.local, &format!("a{n}.txt"), "local-v3");
    }
    let esperado = conteudos(&p.local);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(conteudos(&p.local), esperado);
    assert_eq!(conteudos(&p.nuvem), esperado);
    p.encerrar().await;
}

/// Uma falha que a rodada já tinha dado também vale, e não some com a pausa.
#[tokio::test]
async fn pausa_depois_da_falha_aplica_a_falha() {
    let Some(p) = nova("depoisfalha", 20).await else {
        return;
    };
    p.apagar_do_computador(0..15);
    comecar(&p.state).await;
    terminar_sem_ler(&p).await;
    parar(&p.state, false).await;
    assert!(p.state.profiles.lock().await[0].deletes_blocked);
    assert_eq!(p.na_nuvem(), 20);
    p.encerrar().await;
}

/// Pasta pequena com tudo mudado, metade em cada lado.
#[tokio::test]
async fn pausa_depois_do_fim_nao_barra_a_pasta_pequena() {
    let Some(p) = nova("depoistodos", 6).await else {
        return;
    };
    for n in 0..3 {
        escrever(&p.local, &format!("a{n}.txt"), "L");
        escrever(&p.nuvem, &format!("a{}.txt", n + 3), "NN");
    }
    comecar(&p.state).await;
    terminar_sem_ler(&p).await;
    parar(&p.state, true).await;
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(conteudos(&p.local), conteudos(&p.nuvem));
    p.encerrar().await;
}

/// Editada no meio (outras excluídas): o resultado antigo não apaga o pedido de
/// ressincronização da edição.
#[tokio::test]
async fn fim_de_rodada_nao_desfaz_a_edicao_da_pasta() {
    let Some(p) = nova("depoisedita", 20).await else {
        return;
    };
    escrever(&p.local, "novo.txt", "n");
    comecar(&p.state).await;
    terminar_sem_ler(&p).await;
    p.state.profiles.lock().await[0].resync_needed = true;
    parar(&p.state, false).await;
    assert!(p.state.profiles.lock().await[0].resync_needed);
    p.encerrar().await;
}

/// Parada no meio: o que entra na cópia está inteiro e igual dos dois lados, e
/// apagar esses arquivos depois vale.
#[tokio::test]
async fn copia_so_ganha_o_que_esta_provado() {
    let Some(p) = nova("depoisprova", 1000).await else {
        return;
    };
    let mut ganhos = 0;
    for (i, quantos) in [100, 300, 500, 700, 850, 895].into_iter().enumerate() {
        for n in 0..NOVOS {
            escrever(&p.local, &format!("n{i}/novo{n}.txt"), "novo");
        }
        comecar_e_parar(
            &p,
            Copiados(quantos),
            &p.nuvem.join(format!("n{i}")),
            i % 2 == 0,
        )
        .await;
        let [nuvem, local] = na_copia(&p);
        assert_eq!(nuvem, local);
        let novos: Vec<_> = nuvem
            .iter()
            .filter(|nome| nome.starts_with(&format!("n{i}/")))
            .collect();
        ganhos += novos.len();
        for nome in &novos {
            assert_eq!(
                fs::read_to_string(p.nuvem.join(nome)).unwrap(),
                "novo",
                "{nome}"
            );
        }
        for nome in novos.iter().take(20) {
            fs::remove_file(p.local.join(nome)).unwrap();
        }
        let esperado = nomes(&p.local);
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        assert_eq!(nomes(&p.local), esperado, "{quantos}");
        assert_eq!(nomes(&p.nuvem), esperado, "{quantos}");
        assert!(walk(&p.raiz.join("dados/lixeira")).is_empty());
    }
    eprintln!("arquivos provados nas paradas: {ganhos}");
    p.encerrar().await;
}

/// Duas paradas seguidas: a segunda pega a rodada conferindo o que já está igual.
#[tokio::test]
async fn duas_paradas_seguidas_nao_duplicam_nem_apagam() {
    let Some(p) = nova("depoisduas", 300).await else {
        return;
    };
    for (i, ms) in [30, 60, 90, 120, 160, 220].into_iter().enumerate() {
        for n in 0..NOVOS {
            escrever(&p.local, &format!("n{i}/novo{n}.txt"), "novo");
        }
        let esperado = nomes(&p.local);
        let destino = p.nuvem.join(format!("n{i}"));
        comecar_e_parar(&p, Copiados(700), &destino, true).await;
        comecar_e_parar(&p, Ms(ms), &destino, false).await;
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        assert_eq!(nomes(&p.local), esperado, "{ms} ms");
        assert_eq!(nomes(&p.nuvem), esperado, "{ms} ms");
    }
    p.encerrar().await;
}

/// Motor vivo que não responde: a consulta desiste logo e conta como parada.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn motor_mudo_nao_prende_a_pausa() {
    let Some(p) = nova("depoismudo", 5).await else {
        return;
    };
    comecar(&p.state).await;
    terminar_sem_ler(&p).await;
    let (job, record) = p.state.pending_jobs().await.remove(0);
    let pid = p.state.rclone.pid().await.unwrap().to_string();
    let sinal = |s: &str| {
        std::process::Command::new("kill")
            .args([s, &pid])
            .status()
            .unwrap()
    };
    assert!(sinal("-STOP").success());
    let inicio = std::time::Instant::now();
    let aplicou = crate::monitor::aplicar_se_terminou(&p.state, job, record.geracao).await;
    let levou = inicio.elapsed();
    sinal("-CONT");
    assert!(!aplicou);
    assert!(levou < Duration::from_secs(3), "{levou:?}");
    parar(&p.state, true).await;
    assert!(!tem_copia(&p));
    p.encerrar().await;
}

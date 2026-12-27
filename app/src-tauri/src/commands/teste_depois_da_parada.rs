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

/// Restaura pelo app tudo o que está na lixeira da pasta.
async fn restaurar_tudo(p: &PastaDaFila) -> Vec<String> {
    let lixeira = p.raiz.join("dados/lixeira");
    let mut restaurados = Vec::new();
    for item in walk(&lixeira) {
        let id = item.strip_prefix(&lixeira).unwrap().to_string_lossy();
        super::super::files::restaurar_item(
            &p.state,
            id.into_owned(),
            p.local.to_string_lossy().into_owned(),
        )
        .await
        .expect("restaurar");
        restaurados.push(item.file_name().unwrap().to_string_lossy().into_owned());
    }
    restaurados
}

/// Linhas das listas cujo caminho termina em `fim`, sob `dir`, sem repetir.
fn linhas(dir: &Path, marca: &str, fim: &str) -> BTreeSet<String> {
    walk(dir)
        .into_iter()
        .filter(|c| {
            let caminho = c.to_string_lossy();
            caminho.contains(marca) && caminho.ends_with(fim)
        })
        .flat_map(|c| {
            let texto = fs::read_to_string(c).unwrap();
            let linhas = texto.lines().filter(|linha| !linha.starts_with('#'));
            linhas.map(str::to_string).collect::<Vec<_>>()
        })
        .collect()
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

/// Apagados na nuvem, tirados daqui pela rodada e restaurados pelo app.
#[tokio::test]
async fn restaurado_da_lixeira_nao_e_apagado_de_novo() {
    for caso in ["pausa depois do fim", "queda", "parada no meio"] {
        let Some(mut p) = nova("depoislixeira", 1000).await else {
            return;
        };
        for n in 0..300 {
            fs::remove_file(p.nuvem.join(format!("a{n}.txt"))).unwrap();
        }
        comecar(&p.state).await;
        let lixeira = p.raiz.join("dados/lixeira/p");
        if caso == "parada no meio" {
            for _ in 0..20_000 {
                if walk(&lixeira).len() >= 60 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            parar(&p.state, true).await;
        } else {
            terminar_sem_ler(&p).await;
            if caso == "queda" {
                reabrir(&mut p).await;
            } else {
                parar(&p.state, true).await;
            }
        }
        let restaurados = restaurar_tudo(&p).await;
        assert!(restaurados.len() >= 60, "{caso}");
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "", "{caso}");
        let (aqui, la) = (nomes(&p.local), nomes(&p.nuvem));
        let sumiram = restaurados.iter().filter(|n| !aqui.contains(*n)).count();
        assert_eq!(sumiram, 0, "{caso}: de {}", restaurados.len());
        assert_eq!(aqui, la, "{caso}");
        p.encerrar().await;
    }
}

/// O invariante de `listas.rs`: depois de qualquer parada, cada linha da cópia já
/// estava, igual, na lista de antes da rodada, e os dois lados têm os mesmos nomes.
#[tokio::test]
async fn copia_so_perde_linhas() {
    let Some(p) = nova("depoisperde", 1000).await else {
        return;
    };
    let raiz = p.raiz.file_name().unwrap().to_string_lossy().into_owned();
    let dir = super::super::pasta_das_listas(&p.state).await.unwrap();
    let paradas = [
        Ms(0),
        Copiados(20),
        Ms(60),
        Copiados(100),
        Copiados(250),
        Ms(120),
        Copiados(400),
        Copiados(550),
        Copiados(700),
        Copiados(800),
        Copiados(870),
        Copiados(899),
    ];
    for (i, momento) in paradas.into_iter().enumerate() {
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        for n in 0..NOVOS {
            escrever(&p.local, &format!("n{i}/novo{n}.txt"), "novo");
        }
        for n in 0..20 {
            fs::remove_file(p.nuvem.join(format!("a{}.txt", i * 20 + n))).unwrap();
            escrever(&p.local, &format!("a{}.txt", 500 + i * 20 + n), "editado");
        }
        let antes = ["path1", "path2"].map(|l| linhas(&dir, &raiz, &format!(".{l}.lst")));
        let destino = p.nuvem.join(format!("n{i}"));
        comecar_e_parar(&p, momento, &destino, i % 2 == 0).await;
        if !tem_copia(&p) {
            continue; // acabou antes da parada
        }
        let depois = ["path1", "path2"].map(|l| linhas(&guarda(&p), "", &format!(".{l}.lst")));
        for (antes, depois) in antes.iter().zip(&depois) {
            let novas: Vec<_> = depois.difference(antes).take(3).collect();
            assert!(novas.is_empty(), "{momento:?}: {novas:?}");
        }
        let nomes = |linhas: &BTreeSet<String>| -> BTreeSet<String> {
            let nome = |linha: &String| linha.split_once('"').unwrap().1.to_string();
            linhas.iter().map(nome).collect()
        };
        assert_eq!(nomes(&depois[0]), nomes(&depois[1]), "{momento:?}");
    }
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

/// Começa uma rodada e tira a nuvem do lugar entre a última conferência do app e o
/// pedido ao rclone. A rodada passa duas vezes pela admissão: no começo e, com as
/// listas já copiadas, para fazer o pedido. O teste a segura até ver a cópia nova;
/// se a pegou cedo demais, solta e tenta de novo.
async fn comecar_sem_a_nuvem(p: &PastaDaFila, fora: &Path) {
    let registro = || fs::read(guarda(p).join("registro.json")).unwrap_or_default();
    let antes = registro();
    let tirar = async {
        for _ in 0..1000 {
            let admissao = p.state.admissao.lock().await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            if registro() != antes {
                fs::rename(&p.nuvem, fora).unwrap();
                return;
            }
            drop(admissao);
            tokio::task::yield_now().await;
        }
        panic!("a rodada não chegou ao pedido");
    };
    tokio::join!(comecar(&p.state), tirar);
}

/// Queda, e a rodada seguinte falha: ela gasta a cópia, e a lista em uso continua
/// a antiga.
#[tokio::test]
async fn restaurado_depois_de_uma_rodada_que_falhou_nao_e_apagado() {
    let Some(mut p) = nova("depoisrede", 1000).await else {
        return;
    };
    for n in 0..300 {
        fs::remove_file(p.nuvem.join(format!("a{n}.txt"))).unwrap();
    }
    comecar(&p.state).await;
    terminar_sem_ler(&p).await;
    reabrir(&mut p).await;
    // A nuvem some com a rodada já decidida, e o rclone não a acha.
    let fora = p.raiz.join("base/fora");
    comecar_sem_a_nuvem(&p, &fora).await;
    terminar_sem_ler(&p).await;
    let (job, record) = p.state.pending_jobs().await.remove(0);
    let resultado = crate::monitor::ler_tarefa(&p.state, job, record.geracao)
        .await
        .unwrap();
    p.state.mark_job_done(job, record.geracao).await;
    let _ = fs::remove_dir_all(&p.nuvem);
    fs::rename(&fora, &p.nuvem).unwrap();
    assert!(!resultado.success, "a rodada precisava falhar");
    assert!(!tem_copia(&p));
    let restaurados = restaurar_tudo(&p).await;
    assert_eq!(restaurados.len(), 300);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let aqui = nomes(&p.local);
    let sumiram = restaurados.iter().filter(|n| !aqui.contains(*n)).count();
    assert_eq!(sumiram, 0);
    assert_eq!(aqui, nomes(&p.nuvem));
    p.encerrar().await;
}

/// Nomes que a lista do rclone escreve de outro jeito.
#[cfg(unix)]
#[tokio::test]
async fn restaurado_de_nome_especial_nao_e_apagado() {
    let Some(mut p) = nova("depoisnomes", 100).await else {
        return;
    };
    let especiais = [
        "x/asp\"as.txt",
        "x/nbsp\u{a0}x.txt",
        "x/barra\\inv.txt",
        "x/fim ",
        "x/emoji 😀.txt",
        "x/tab\tx.txt",
        "x/linha\nnova.txt",
        "x/volta\rx.txt",
        "x/ctl\u{1}.txt",
        "x/a\u{7f}.txt",
        "x/símbolo\u{2409}.txt",
    ];
    for nome in especiais {
        escrever(&p.local, nome, nome);
    }
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    for nome in especiais {
        fs::remove_file(p.nuvem.join(nome)).unwrap();
    }
    comecar(&p.state).await;
    terminar_sem_ler(&p).await;
    reabrir(&mut p).await;
    let guardados = super::super::files::varrer_lixeira(&p.state.dir, super::super::now_ms());
    for nome in especiais {
        assert!(!p.local.join(nome).exists(), "{nome:?}");
        let item = guardados
            .iter()
            .find(|item| item.relative_path == format!("p/{nome}"));
        super::super::files::restaurar_item(
            &p.state,
            item.unwrap_or_else(|| panic!("{nome:?}")).id.clone(),
            p.local.join("x").to_string_lossy().into_owned(),
        )
        .await
        .expect("restaurar");
    }
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let sumiram: Vec<_> = especiais
        .iter()
        .filter(|nome| !p.local.join(nome).exists() || !p.nuvem.join(nome).exists())
        .collect();
    assert!(sumiram.is_empty(), "{sumiram:?}");
    p.encerrar().await;
}

/// Vindo da 1.2.1: restaurado com a mesma data não é apagado, e uma exclusão em
/// massa que já valeu não pede confirmação de novo. A feita agora, vale.
#[tokio::test]
async fn atualizacao_nao_repete_exclusoes_antigas() {
    let Some(mut p) = nova("depoisvelha", 100).await else {
        return;
    };
    p.apagar_do_computador(0..70);
    assert_eq!(
        rodada_do_app(&p.state, "p", false).await,
        "too many deletes"
    );
    assert_eq!(rodada_do_app(&p.state, "p", true).await, "");
    assert_eq!(p.na_nuvem(), 30);
    vindo_da_1_2_1(&mut p).await;
    // Restaurado da lixeira da nuvem, com a data de antes.
    let volta = walk(&p.raiz.join("base/.brisasync-lixeira"))
        .into_iter()
        .find(|c| c.ends_with("a5.txt"))
        .expect("a5 na lixeira da nuvem");
    fs::hard_link(&volta, p.local.join("a5.txt")).unwrap();
    fs::remove_file(p.local.join("a90.txt")).unwrap();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    for lado in [&p.local, &p.nuvem] {
        assert!(lado.join("a5.txt").exists(), "restaurado");
        assert!(!lado.join("a90.txt").exists(), "apagado agora");
        assert_eq!(nomes(lado).len(), 30);
    }
    p.encerrar().await;
}

/// Nada em comum entre as duas gerações: não há exclusão a aplicar, e a rodada
/// junta os dois lados sozinha.
#[tokio::test]
async fn atualizacao_sem_nada_em_comum_junta_os_lados() {
    let Some(mut p) = nova("depoisnada", 1).await else {
        return;
    };
    escrever(&p.local, "b.txt", "b");
    p.apagar_do_computador(0..1);
    assert_eq!(rodada_do_app(&p.state, "p", true).await, "");
    vindo_da_1_2_1(&mut p).await;
    escrever(&p.local, "c.txt", "c");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let esperado = ["b.txt", "c.txt"].map(String::from).into();
    assert_eq!(nomes(&p.local), esperado);
    assert_eq!(nomes(&p.nuvem), esperado);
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

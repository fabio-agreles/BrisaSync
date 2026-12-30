//! O volume do dia contra o rclone de verdade: cada tarefa conta uma vez, com o
//! que passou pelo computador, e contar não muda a rodada.

use super::files::copiar_e_contar;
use super::previa::prever;
use super::sincronia::*;
use super::teste_bisync::{escrever, rodada_do_app, PastaDaFila};
use crate::models::Modo;
use crate::monitor;
use crate::state::AppState;
use crate::volume::Sentido;
use serde_json::json;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

const MEGA: usize = 1000 * 1000;

/// `n` arquivos de `tamanho` bytes.
fn encher(dir: &Path, prefixo: &str, n: usize, tamanho: usize) {
    for i in 0..n {
        escrever(dir, &format!("{prefixo}{i}.txt"), &"b".repeat(tamanho));
    }
}

/// Quanto somou desde `antes`.
fn somou(state: &AppState, antes: (u64, u32, u32)) -> (u64, u32, u32) {
    let agora = state.volume.total();
    (agora.0 - antes.0, agora.1 - antes.1, agora.2 - antes.2)
}

async fn sem_grupo_no_motor(state: &AppState) {
    let stats = state
        .rclone
        .call("core/stats", json!({}), Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(stats["transfers"], 0, "o grupo não foi descartado: {stats}");
}

/// Começa uma rodada e espera ela acabar no motor, sem o app ler.
async fn acabar_sem_ler(state: &AppState) -> (u64, u64) {
    super::start_profile_with(state, "p", false, false, true)
        .await
        .expect("rodada");
    let (job, record) = state.pending_jobs().await.remove(0);
    for _ in 0..1500 {
        let status = state
            .rclone
            .call(
                "job/status",
                json!({ "jobid": job }),
                Duration::from_secs(5),
            )
            .await
            .unwrap();
        if status["finished"] == true {
            return (job, record.geracao);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("a rodada não terminou");
}

async fn lento(state: &AppState, taxa: &str) {
    let mut ajustes = state.settings.lock().await;
    ajustes.bandwidth_up = taxa.into();
    ajustes.bandwidth_down = taxa.into();
}

#[tokio::test]
async fn rodada_de_dois_sentidos_soma_o_que_copiou() {
    let Some(p) = PastaDaFila::preparar("voldois", 3).await else {
        return;
    };
    // A primeira vez baixou três arquivos de um byte.
    assert_eq!(p.state.volume.total(), (3, 0, 3));

    let antes = p.state.volume.total();
    encher(&p.local, "envio", 3, 1000);
    encher(&p.nuvem, "recebe", 2, 500);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(somou(&p.state, antes), (4000, 3, 2));
    sem_grupo_no_motor(&p.state).await;

    // Sem mudança, e a prévia de uma mudança: nada.
    let antes = p.state.volume.total();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    encher(&p.local, "envio", 1, 1500);
    let previa = super::previa::prever_pedido(&p.state, "p", None).await;
    assert_eq!(previa.expect("prévia").enviar.quantos, 1);
    assert_eq!(somou(&p.state, antes), (0, 0, 0));

    // Troca (a versão antiga vai para a lixeira) e exclusão, junto de um conflito,
    // que o rclone resolve renomeando antes de copiar.
    fs::remove_file(p.local.join("envio2.txt")).unwrap();
    escrever(&p.nuvem, "conf.txt", &"n".repeat(10));
    escrever(&p.local, "conf.txt", &"l".repeat(20));
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(somou(&p.state, antes), (1530, 2, 1));
    p.encerrar().await;
}

/// O monitor, a pausa e uma segunda leitura veem a mesma tarefa.
#[tokio::test]
async fn cada_tarefa_conta_uma_vez() {
    let Some(p) = PastaDaFila::preparar("volumavez", 2).await else {
        return;
    };
    for caso in 0..4 {
        let antes = p.state.volume.total();
        encher(&p.local, &format!("c{caso}-"), 3, 1000);
        let (job, geracao) = acabar_sem_ler(&p.state).await;
        match caso {
            // Duas paradas ao mesmo tempo que o monitor lê.
            0 => {
                let (a, b, lida) = tokio::join!(
                    super::stop_profile_jobs(&p.state, "p"),
                    stop_running_jobs(&p.state),
                    monitor::ler_tarefa(&p.state, job, geracao),
                );
                assert_eq!((a, b), (0, 0));
                assert!(lida.unwrap().finished);
            }
            // O monitor leu; a pausa chega antes de ele concluir.
            1 => {
                assert!(monitor::ler_tarefa(&p.state, job, geracao).await.is_some());
                assert_eq!(super::stop_profile_jobs(&p.state, "p").await, 0);
            }
            // A pausa aplica o resultado; ninguém mais lê.
            2 => assert!(monitor::aplicar_se_terminou(&p.state, job, geracao).await),
            // Parada marcada antes de o app saber do fim: o resultado é descartado,
            // mas o que passou conta.
            _ => {
                p.state.pedir_parada(job, geracao).await;
                assert_eq!(super::stop_profile_jobs(&p.state, "p").await, 0);
            }
        }
        monitor::ler_tarefa(&p.state, job, geracao).await;
        assert!(p.state.pending_jobs().await.is_empty(), "caso {caso}");
        assert_eq!(somou(&p.state, antes), (3000, 3, 0), "caso {caso}");
    }
    p.encerrar().await;
}

/// Parada no meio, conta o que já passou, começando pelos envios.
#[tokio::test]
async fn rodada_parada_conta_o_que_ja_passou() {
    let Some(p) = PastaDaFila::preparar("volparada", 2).await else {
        return;
    };
    let antes = p.state.volume.total();
    encher(&p.local, "sobe", 5, MEGA);
    encher(&p.nuvem, "desce", 5, MEGA);
    lento(&p.state, "3M").await;
    super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .expect("rodada");
    for _ in 0..400 {
        if p.nuvem.join("sobe0.txt").exists() && p.nuvem.join("sobe4.txt").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(super::stop_profile_jobs(&p.state, "p").await, 0);
    let (bytes, enviados, recebidos) = somou(&p.state, antes);
    assert!(bytes > 0 && bytes < 10 * MEGA as u64, "{bytes}");
    assert!((3..=5).contains(&enviados), "{enviados}");
    assert!(recebidos < 5, "{recebidos}");
    p.encerrar().await;
}

#[tokio::test]
async fn backup_soma_no_seu_sentido_e_a_previa_nao() {
    for modo in [Modo::ParaNuvem, Modo::DaNuvem] {
        let Some(c) = super::teste_backup::Cena::nova("volume", &modo).await else {
            return;
        };
        let sentidos = |n: u32| match modo {
            Modo::ParaNuvem => (n, 0),
            _ => (0, n),
        };
        encher(c.origem(), "a", 3, 1000);
        let previa = prever(&c.state, "p").await;
        previa.expect("prévia");
        assert_eq!(c.state.volume.total(), (0, 0, 0));
        c.rodar().await.unwrap();
        let (foram, vieram) = sentidos(3);
        assert_eq!(c.state.volume.total(), (3000, foram, vieram));
        c.rodar().await.unwrap();
        assert_eq!(c.state.volume.total(), (3000, foram, vieram));
        // A versão antiga vai para a lixeira sem contar.
        encher(c.origem(), "a", 1, 1500);
        c.rodar().await.unwrap();
        let (foram, vieram) = sentidos(4);
        assert_eq!(c.state.volume.total(), (4500, foram, vieram));
        sem_grupo_no_motor(&c.state).await;
        c.encerrar().await;
    }
}

/// Parada e devolução: os dados de cada uma contam, a devolução sem sentido.
#[tokio::test]
async fn devolucao_soma_so_os_dados() {
    let Some(c) = super::teste_backup::Cena::nova("voldevolve", &Modo::ParaNuvem).await else {
        return;
    };
    encher(c.origem(), "a", 40, MEGA / 4);
    c.rodar().await.unwrap();
    let antes = c.state.volume.total();
    encher(c.origem(), "a", 40, MEGA / 4 + 1);
    c.comecar_devagar().await;
    assert_eq!(super::stop_profile_jobs(&c.state, "p").await, 0);
    let parada = somou(&c.state, antes);
    assert!(parada.0 > 0 && parada.0 < 10 * MEGA as u64, "{parada:?}");
    assert!(parada.1 < 40 && parada.2 == 0, "{parada:?}");
    let faltavam = (0..40)
        .filter(|i| !c.destino().join(format!("a{i}.txt")).exists())
        .count() as u64;
    assert!(faltavam > 0);

    let antes = c.state.volume.total();
    assert!(super::devolver_em_segundo_plano(&c.state).await);
    assert_eq!(somou(&c.state, antes), (faltavam * (MEGA as u64 / 4), 0, 0));
    c.encerrar().await;
}

#[tokio::test]
async fn copias_da_aba_arquivos_somam_e_as_da_propria_nuvem_nao() {
    let Some(p) = PastaDaFila::preparar("volarquivos", 1).await else {
        return;
    };
    let fora = p.raiz.join("fora");
    encher(&fora, "f", 3, 1000);
    let copiar = |sentido, origem: String, destino: String| {
        let state = &p.state;
        async move {
            let params = json!({ "srcFs": origem, "dstFs": destino });
            copiar_e_contar(state, "Conta", sentido, "sync/copy", params).await
        }
    };
    let texto = |caminho: &Path| caminho.to_string_lossy().into_owned();
    let antes = p.state.volume.total();
    // `:memory:` copia de uma pasta para outra sem passar por aqui, como as nuvens.
    copiar(Sentido::Envio, texto(&fora), ":memory:v/um".into())
        .await
        .unwrap();
    assert_eq!(somou(&p.state, antes), (3000, 3, 0));
    copiar(
        Sentido::Nenhum,
        ":memory:v/um".into(),
        ":memory:v/dois".into(),
    )
    .await
    .unwrap();
    assert_eq!(somou(&p.state, antes), (3000, 3, 0));
    let volta = p.raiz.join("volta");
    copiar(Sentido::Recebimento, ":memory:v/dois".into(), texto(&volta))
        .await
        .unwrap();
    assert_eq!(somou(&p.state, antes), (6000, 3, 3));

    // Falhou num arquivo: conta os outros, e o erro chega a quem pediu.
    let ocupada = p.raiz.join("ocupada");
    fs::create_dir_all(ocupada.join("f0.txt/x")).unwrap();
    encher(&ocupada, "f0.txt/x/k", 1, 1);
    let falha = copiar(Sentido::Recebimento, texto(&fora), texto(&ocupada)).await;
    assert!(falha.is_err());
    let (_, enviados, recebidos) = somou(&p.state, antes);
    assert_eq!((enviados, recebidos), (3, 5));

    // Renomear na nuvem não é tráfego.
    let antes = p.state.volume.total();
    super::files::espelhar_na_nuvem(
        &p.state,
        &texto(&fora),
        "",
        &[super::files::Passo::Renomear {
            de: "f1.txt".into(),
            para: "g1.txt".into(),
        }],
        &texto(&p.raiz.join("sem-uso")),
    )
    .await
    .unwrap();
    assert!(fora.join("g1.txt").exists());
    assert_eq!(somou(&p.state, antes), (0, 0, 0));
    sem_grupo_no_motor(&p.state).await;
    p.encerrar().await;
}

/// Sem poder gravar, a rodada termina igual; ao sair, o que falta vai para o disco.
#[tokio::test]
async fn gravacao_que_falha_nao_atrapalha_a_rodada_e_a_saida_grava() {
    let Some(p) = PastaDaFila::preparar("volgrava", 2).await else {
        return;
    };
    let arquivo = p.state.dir.join("volume.json");
    // A gravação em segundo plano da primeira rodada.
    for _ in 0..100 {
        if arquivo.is_file() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    fs::remove_file(&arquivo).unwrap();
    fs::create_dir_all(arquivo.join("no-lugar")).unwrap();
    encher(&p.local, "novo", 3, 1000);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(p.na_nuvem(), 5);
    assert_eq!(p.state.volume.total(), (3002, 3, 2));

    fs::remove_dir_all(&arquivo).unwrap();
    // A última gravação pode ainda estar em curso; a saída espera por ela.
    super::parar_ao_sair(&p.state).await;
    assert!(p.state.saindo.load(Ordering::SeqCst));
    let reaberto = AppState::load(p.state.dir.clone());
    assert_eq!(reaberto.volume.total(), (3002, 3, 2));
    p.encerrar().await;
}

/// Põe a lixeira local num outro sistema de arquivos, como quando a pasta está num
/// disco e os dados do app em outro. Sair de escopo a apaga.
#[cfg(unix)]
pub(super) struct OutroDisco(std::path::PathBuf);

#[cfg(unix)]
impl OutroDisco {
    /// `None` = não há outro disco nesta máquina: o teste é pulado.
    pub(super) fn para_a_lixeira(state: &AppState) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        let memoria = Path::new("/dev/shm");
        let disco = |caminho: &Path| fs::metadata(caminho).ok().map(|m| m.dev());
        if disco(memoria)? == disco(&state.dir)? {
            eprintln!("sem outro sistema de arquivos: teste pulado");
            return None;
        }
        let la = memoria.join(format!(
            "brisasync-volume-{}-{}",
            std::process::id(),
            super::new_id()
        ));
        let lixeira = state.dir.join("lixeira");
        fs::create_dir_all(la.join("p")).ok()?;
        let _ = fs::remove_dir_all(&lixeira);
        std::os::unix::fs::symlink(&la, &lixeira).unwrap();
        Some(Self(la))
    }

    /// As versões inteiras: as que estão a caminho terminam em `.partial`.
    fn guardados(&self) -> usize {
        let versoes = super::teste_bisync::walk(&self.0);
        let inteira = |c: &&std::path::PathBuf| c.extension().is_none_or(|e| e != "partial");
        versoes.iter().filter(inteira).count()
    }
}

#[cfg(unix)]
impl Drop for OutroDisco {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// O rclone não consegue renomear de um disco para o outro: copia a versão antiga
/// para a lixeira, e essa cópia não é dado sincronizado.
#[cfg(unix)]
#[tokio::test]
async fn lixeira_noutro_disco_nao_conta_nos_dois_sentidos() {
    let Some(p) = PastaDaFila::preparar("voldisco", 4).await else {
        return;
    };
    let Some(disco) = OutroDisco::para_a_lixeira(&p.state) else {
        return p.encerrar().await;
    };
    encher(&p.nuvem, "g", 3, 5000);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");

    let antes = p.state.volume.total();
    encher(&p.nuvem, "g", 1, 100);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(
        disco.guardados(),
        1,
        "a versão antiga foi para o outro disco"
    );
    assert_eq!(somou(&p.state, antes), (100, 0, 1), "troca");

    let antes = p.state.volume.total();
    fs::remove_file(p.nuvem.join("g1.txt")).unwrap();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(disco.guardados(), 2);
    assert_eq!(somou(&p.state, antes), (0, 0, 0), "exclusão");

    let antes = p.state.volume.total();
    escrever(&p.nuvem, "g2.txt", &"n".repeat(300));
    escrever(&p.nuvem, "conf.txt", &"n".repeat(10));
    escrever(&p.local, "conf.txt", &"l".repeat(20));
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(somou(&p.state, antes), (330, 1, 2), "conflito e troca");

    // Mais do que cabe na lista do motor: vale o tamanho do que está na lixeira.
    encher(&p.nuvem, "m", 150, 50);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let antes = p.state.volume.total();
    encher(&p.nuvem, "m", 150, 70);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(somou(&p.state, antes), (150 * 70, 0, 150), "muitas trocas");
    p.encerrar().await;
}

#[cfg(unix)]
#[tokio::test]
async fn lixeira_noutro_disco_nao_conta_no_backup_da_nuvem() {
    let Some(c) = super::teste_backup::Cena::nova("voldisco", &Modo::DaNuvem).await else {
        return;
    };
    let Some(disco) = OutroDisco::para_a_lixeira(&c.state) else {
        return c.encerrar().await;
    };
    encher(c.origem(), "a", 3, 5000);
    c.rodar().await.unwrap();
    let antes = c.state.volume.total();
    encher(c.origem(), "a", 3, 5100);
    c.rodar().await.unwrap();
    assert_eq!(disco.guardados(), 3);
    assert_eq!(somou(&c.state, antes), (15_300, 0, 3), "três trocas");

    encher(c.origem(), "m", 150, 50);
    c.rodar().await.unwrap();
    let antes = c.state.volume.total();
    encher(c.origem(), "m", 150, 70);
    c.rodar().await.unwrap();
    assert_eq!(somou(&c.state, antes), (150 * 70, 0, 150), "muitas trocas");

    // Parada no meio das trocas: no máximo o que chegou e o que estava a caminho.
    encher(c.origem(), "g", 12, MEGA);
    c.rodar().await.unwrap();
    let antes = c.state.volume.total();
    encher(c.origem(), "g", 12, MEGA + 1);
    let ja = disco.guardados();
    lento(&c.state, "3M").await;
    super::start_profile(&c.state, "p", false).await.unwrap();
    for _ in 0..400 {
        if disco.guardados() >= ja + 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(super::stop_profile_jobs(&c.state, "p").await, 0);
    let (bytes, _, recebidos) = somou(&c.state, antes);
    let chegaram = (0..12)
        .filter(|i| {
            fs::metadata(c.destino().join(format!("g{i}.txt")))
                .is_ok_and(|m| m.len() == MEGA as u64 + 1)
        })
        .count() as u64;
    assert!(disco.guardados() > ja, "a parada não pegou nenhuma troca");
    assert_eq!(u64::from(recebidos), chegaram);
    assert!(
        bytes <= (chegaram + 4) * (MEGA as u64 + 1),
        "{bytes} para {chegaram}"
    );
    c.encerrar().await;
}

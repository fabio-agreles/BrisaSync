//! Links na pasta do computador de uma sincronização nos dois sentidos, com o
//! rclone real e pelo caminho do app: nada é gravado através deles, e o que a
//! nuvem tem com o mesmo nome não some.

use super::teste_bisync::*;
use std::fs;
use std::os::unix::fs::symlink;

/// Quantas vezes a atividade tem `titulo`.
async fn avisos(p: &PastaDaFila, titulo: &str) -> usize {
    let atividade = p.state.activity.lock().await;
    atividade.iter().filter(|e| e.title == titulo).count()
}

fn ler(dir: &std::path::Path, nome: &str) -> String {
    fs::read_to_string(dir.join(nome)).unwrap_or_else(|e| panic!("{nome}: {e}"))
}

/// A nuvem ganha uma pasta e um arquivo com o nome de links que já existem.
#[tokio::test]
async fn nada_e_gravado_atraves_do_link_nem_some_da_nuvem() {
    let Some(p) = PastaDaFila::preparar("links", 5).await else {
        return;
    };
    let fora = p.raiz.join("fora");
    escrever(&fora, "f.txt", "unico da pessoa");
    escrever(&fora, "alvo.txt", "unico tambem");
    symlink(&fora, p.local.join("fotos é [1]")).unwrap();
    symlink(fora.join("alvo.txt"), p.local.join("arq.txt")).unwrap();
    escrever(&p.nuvem, "fotos é [1]/f.txt", "da nuvem");
    escrever(&p.nuvem, "fotos é [1]/g.txt", "outro da nuvem");
    escrever(&p.nuvem, "arq.txt", "da nuvem");
    escrever(&p.nuvem, "fotos/f.txt", "comum");

    let previa = super::previa::prever(&p.state, "p").await.unwrap();
    assert_eq!(previa.baixar.nomes, ["fotos/f.txt"]);
    for rodada in 0..3 {
        if rodada == 2 {
            // Também numa ressincronização.
            p.state.profiles.lock().await[0].resync_needed = true;
        }
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "", "{rodada}");
        assert_eq!(ler(&fora, "f.txt"), "unico da pessoa");
        assert_eq!(ler(&fora, "alvo.txt"), "unico tambem");
        assert_eq!(walk(&fora).len(), 2, "gravou através do link");
        assert_eq!(p.na_nuvem(), 9, "sumiu algo da nuvem");
        assert_eq!(ler(&p.nuvem, "fotos é [1]/f.txt"), "da nuvem");
        assert_eq!(ler(&p.local, "fotos/f.txt"), "comum");
        for link in ["fotos é [1]", "arq.txt"] {
            let tipo = fs::symlink_metadata(p.local.join(link)).unwrap();
            assert!(tipo.is_symlink(), "{link} deixou de ser link");
        }
        assert_eq!(avisos(&p, "Links fora da sincronização").await, 1);
    }

    // O link saiu: o que está na nuvem desce, sem apagar nem ressincronizar.
    let ressincronizacoes = avisos(&p, "Ressincronização iniciada").await;
    fs::remove_file(p.local.join("fotos é [1]")).unwrap();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(ler(&p.local, "fotos é [1]/f.txt"), "da nuvem");
    assert_eq!(p.na_nuvem(), 9);
    assert_eq!(
        avisos(&p, "Ressincronização iniciada").await,
        ressincronizacoes
    );
    p.encerrar().await;
}

/// A pessoa levou uma pasta já sincronizada para outro disco e pôs um link no
/// lugar: as listas ainda têm os arquivos dela, mais do que o limite deixa apagar.
#[tokio::test]
async fn pasta_trocada_por_link_nao_conta_como_exclusao() {
    let conta = conta_com_nome_proprio;
    let Some(p) = PastaDaFila::preparar_na_conta("trocada", 5, conta).await else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    for i in 0..40 {
        escrever(&p.local, &format!("fotos/{i}.jpg"), "x");
    }
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(p.na_nuvem(), 45);
    let ressincronizacoes = avisos(&p, "Ressincronização iniciada").await;

    let fora = p.raiz.join("fora");
    fs::rename(p.local.join("fotos"), &fora).unwrap();
    symlink(&fora, p.local.join("fotos")).unwrap();
    fs::remove_file(p.local.join("a0.txt")).unwrap();
    escrever(&p.local, "novo.txt", "novo");
    let previa = super::previa::prever(&p.state, "p").await.unwrap();
    assert_eq!(previa.barrada, None);
    assert_eq!(previa.apagar_na_nuvem.nomes, ["a0.txt"]);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(p.na_nuvem(), 45, "só a0.txt sai, e novo.txt entra");
    assert_eq!(walk(&fora).len(), 40);
    assert_eq!(
        avisos(&p, "Ressincronização iniciada").await,
        ressincronizacoes
    );
    assert_eq!(avisos(&p, "Links fora da sincronização").await, 1);

    // De volta a uma pasta comum, com uma foto a menos: os lados são comparados.
    fs::remove_file(p.local.join("fotos")).unwrap();
    fs::rename(&fora, p.local.join("fotos")).unwrap();
    fs::remove_file(p.local.join("fotos/0.jpg")).unwrap();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!((walk(&p.local).len(), p.na_nuvem()), (45, 45));
    p.encerrar().await;
}

/// Numa conta cujo nome das listas o app não deriva, a troca ainda conta como
/// exclusão, mas confirmar não apaga nada.
#[tokio::test]
async fn confirmar_com_listas_de_nome_desconhecido_nao_apaga() {
    let Some(p) = PastaDaFila::preparar("trocada-alias", 5).await else {
        return;
    };
    for i in 0..40 {
        escrever(&p.local, &format!("fotos/{i}.jpg"), "x");
    }
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let fora = p.raiz.join("fora");
    fs::rename(p.local.join("fotos"), &fora).unwrap();
    symlink(&fora, p.local.join("fotos")).unwrap();
    let erro = rodada_do_app(&p.state, "p", false).await;
    assert_eq!(erro, "too many deletes");
    assert_eq!(rodada_do_app(&p.state, "p", true).await, "");
    assert_eq!((p.na_nuvem(), walk(&fora).len()), (45, 40));
    p.encerrar().await;
}

/// Quem tem links sem nada igual na nuvem não nota diferença nenhuma.
#[tokio::test]
async fn link_sem_igual_na_nuvem_nao_muda_nada() {
    let Some(p) = PastaDaFila::preparar("sem-igual", 5).await else {
        return;
    };
    let (regras, atividade) = (
        p.state.profiles.lock().await[0].filters_applied.clone(),
        p.state.activity.lock().await.len(),
    );
    escrever(&p.raiz.join("fora"), "f.txt", "x");
    symlink(p.raiz.join("fora"), p.local.join("atalho")).unwrap();
    symlink(p.raiz.join("sumiu"), p.local.join("quebrado")).unwrap();
    for _ in 0..2 {
        super::start_profile_auto(&p.state, "p").await.unwrap();
        while !p.state.pending_jobs().await.is_empty() {
            colher_rodadas(&p.state).await;
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }
    let pasta = p.state.profiles.lock().await[0].clone();
    assert_eq!(pasta.filters_applied, regras);
    assert!(!pasta.resync_needed);
    assert_eq!(p.state.activity.lock().await.len(), atividade);
    assert_eq!(p.na_nuvem(), 5);
    p.encerrar().await;
}

/// Numa nuvem que não responde, conferir os links a cada rodada seguraria a fila: a
/// tentativa também é lembrada, e a próxima vem depois de um tempo.
#[tokio::test]
async fn conferencia_dos_links_que_falha_nao_se_repete_a_cada_rodada() {
    let Some(p) = PastaDaFila::preparar("linksfalha", 2).await else {
        return;
    };
    let mut pasta = p.state.profiles.lock().await[0].clone();
    pasta.account = "nao-existe".into();
    let links = ["fotos".to_string()];
    let lembrado = || super::memoria::ler(&p.state.dir, "p").links_conferidos_em;
    super::links::avisar_dos_dois_lados(&p.state, &pasta, &links).await;
    let primeira = lembrado();
    assert!(primeira > 0, "a tentativa não foi lembrada");
    super::links::avisar_dos_dois_lados(&p.state, &pasta, &links).await;
    assert_eq!(lembrado(), primeira, "tentou de novo");
    // Passado o tempo, com a nuvem de volta, a pessoa fica sabendo.
    super::memoria::mudar(&p.state.dir, "p", |m| {
        m.links_conferidos_em -= 2 * 3_600_000
    });
    escrever(&p.nuvem, "fotos/a.jpg", "x");
    let pasta = p.state.profiles.lock().await[0].clone();
    super::links::avisar_dos_dois_lados(&p.state, &pasta, &links).await;
    assert_eq!(avisos(&p, "Links fora da sincronização").await, 1);
    p.encerrar().await;
}

/// Sem arquivo comum de nenhum lado, só um link e, talvez, a pasta igual na nuvem: não
/// há o que sincronizar. Gravar listas vazias faria a rodada seguinte falhar e pedir
/// uma ressincronização sem fim.
#[tokio::test]
async fn pasta_em_que_tudo_virou_link_fica_em_dia() {
    let conta = conta_com_nome_proprio;
    for na_nuvem in [true, false] {
        let Some(p) = PastaDaFila::preparar_na_conta("tudolink", 3, conta).await else {
            return;
        };
        p.state.settings.lock().await.max_exclusoes = 0;
        for i in 0..5 {
            escrever(&p.local, &format!("fotos/{i}.jpg"), "x");
        }
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        for i in 0..3 {
            for lado in [&p.local, &p.nuvem] {
                fs::remove_file(lado.join(format!("a{i}.txt"))).unwrap();
            }
        }
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        let fora = p.raiz.join("fora");
        fs::rename(p.local.join("fotos"), &fora).unwrap();
        symlink(&fora, p.local.join("fotos")).unwrap();
        if !na_nuvem {
            fs::remove_dir_all(p.nuvem.join("fotos")).unwrap();
        }
        let ressincronizacoes = avisos(&p, "Ressincronização iniciada").await;
        let guardados = if na_nuvem { 5 } else { 0 };
        for vez in 0..3 {
            let previa = super::previa::prever(&p.state, "p").await.unwrap();
            assert_eq!(
                (previa.enviar.quantos, previa.apagar_na_nuvem.quantos),
                (0, 0)
            );
            assert_eq!((previa.barrada, previa.ressincroniza), (None, false));
            super::start_profile_with(&p.state, "p", false, false, true)
                .await
                .unwrap_or_else(|e| panic!("{vez}: {e}"));
            assert!(p.state.pending_jobs().await.is_empty(), "chamou o bisync");
            let pasta = p.state.profiles.lock().await[0].clone();
            assert_eq!((pasta.last_error, pasta.resync_needed), (None, false));
            assert_eq!((walk(&fora).len(), p.na_nuvem()), (5, guardados));
        }
        let titulo = "Links fora da sincronização";
        assert_eq!(avisos(&p, titulo).await, usize::from(na_nuvem));

        // Chegou um arquivo comum: volta a sincronizar sozinha, sem apagar nada.
        assert_eq!(
            avisos(&p, "Ressincronização iniciada").await,
            ressincronizacoes
        );
        // Com a nuvem vazia de tudo, a trava de lado vazio continua valendo: chega por lá.
        let lado = if na_nuvem { &p.local } else { &p.nuvem };
        escrever(lado, "novo.txt", "novo");
        for _ in 0..2 {
            assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
            assert_eq!(ler(&p.nuvem, "novo.txt"), "novo");
            assert_eq!(ler(&p.local, "novo.txt"), "novo");
            assert_eq!((walk(&fora).len(), p.na_nuvem()), (5, guardados + 1));
        }
        fs::remove_file(p.local.join("novo.txt")).unwrap();
        escrever(&p.local, "outro.txt", "outro");
        assert_eq!(rodada_do_app(&p.state, "p", true).await, "");
        assert!(!p.nuvem.join("novo.txt").exists(), "a exclusão valeu");
        p.encerrar().await;
    }
}

/// Pasta sincronizada que ficou só com um link, e já rodou assim.
async fn so_com_link(nome: &str) -> Option<PastaDaFila> {
    let p = PastaDaFila::preparar_na_conta(nome, 3, conta_com_nome_proprio).await?;
    p.state.settings.lock().await.max_exclusoes = 0;
    escrever(&p.raiz.join("fora"), "f.txt", "x");
    for i in 0..3 {
        for lado in [&p.local, &p.nuvem] {
            fs::remove_file(lado.join(format!("a{i}.txt"))).unwrap();
        }
    }
    symlink(p.raiz.join("fora"), p.local.join("atalho")).unwrap();
    super::start_profile(&p.state, "p", false).await.unwrap();
    assert!(p.state.pending_jobs().await.is_empty());
    Some(p)
}

/// Olhar a prévia não gasta a lembrança de que as listas são velhas, nem quando ela
/// ressincroniza por outro motivo.
#[tokio::test]
async fn previa_nao_gasta_a_marca_das_listas_velhas() {
    let Some(p) = so_com_link("linkmarca").await else {
        return;
    };
    let marca = || super::memoria::ler(&p.state.dir, "p").ressincronizar_ao_voltar;
    assert!(marca());
    // A pessoa trouxe os arquivos de volta de um lado só.
    for i in 0..3 {
        escrever(&p.nuvem, &format!("a{i}.txt"), "x");
    }
    p.state.settings.lock().await.ignore_rules = vec!["*.iso".into()];
    let previa = super::previa::prever(&p.state, "p").await.unwrap();
    assert!(previa.ressincroniza);
    assert!(marca(), "a prévia gastou a marca");
    p.state.settings.lock().await.ignore_rules.clear();
    let previa = super::previa::prever(&p.state, "p").await.unwrap();
    assert_eq!((previa.baixar.quantos, previa.barrada), (3, None));
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(!marca());
    assert_eq!(p.na_nuvem(), 3);
    assert_eq!(ler(&p.local, "a0.txt"), "x");
    p.encerrar().await;
}

/// A pessoa editou a pasta enquanto a rodada decidia que não havia nada: a edição fica.
#[tokio::test]
async fn terminar_sem_nada_nao_desfaz_uma_edicao() {
    let Some(p) = so_com_link("linkedicao").await else {
        return;
    };
    let antes = p.state.profiles.lock().await[0].clone();
    let editada = {
        let pasta = &mut p.state.profiles.lock().await[0];
        pasta.remote_path = "outra".into();
        pasta.resync_needed = true;
        pasta.last_sync = None;
        pasta.clone()
    };
    let feito = super::sincronia::terminar_sem_nada(&p.state, &antes, String::new()).await;
    assert!(!feito.unwrap());
    let agora = p.state.profiles.lock().await[0].clone();
    assert_eq!((agora.last_sync, agora.resync_needed), (None, true));
    assert_eq!(agora.filters_applied, editada.filters_applied);
    // Só marcada para ressincronizar, na mesma pasta: também fica.
    let marcada = crate::models::Profile {
        resync_needed: true,
        ..antes.clone()
    };
    p.state.profiles.lock().await[0] = marcada;
    let feito = super::sincronia::terminar_sem_nada(&p.state, &antes, String::new()).await;
    assert!(!feito.unwrap() && p.state.profiles.lock().await[0].resync_needed);
    p.encerrar().await;
}

/// Com a vez na mão, uma nuvem que não responde não segura as outras pastas.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn contagem_na_nuvem_que_nao_responde_desiste() {
    let Some(p) = so_com_link("linklento").await else {
        return;
    };
    let pasta = p.state.profiles.lock().await[0].clone();
    super::teste_motor_preso::sinal(&p.state, "-STOP").await;
    let prazo = std::time::Duration::from_secs(12);
    let decisao = super::links::so_ha_links(&p.state, &pasta, &[]);
    let decisao = tokio::time::timeout(prazo, decisao).await;
    super::teste_motor_preso::sinal(&p.state, "-CONT").await;
    assert_eq!(decisao, Ok(false), "segurou a vez");
    p.encerrar().await;
}

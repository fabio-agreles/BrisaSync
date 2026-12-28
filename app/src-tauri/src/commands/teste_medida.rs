//! Medidas numa pasta de 300 mil arquivos. Fora da rodada comum de testes:
//! `cargo test --release medida_ -- --ignored --nocapture`.

use super::teste_bisync::*;
use std::fs;
use std::time::Instant;

const ARQUIVOS: usize = 300_000;

/// Como `rodada_do_app`, sem o prazo dela.
async fn rodar(p: &PastaDaFila) {
    super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .expect("rodada");
    while !p.state.pending_jobs().await.is_empty() {
        colher_rodadas(&p.state).await;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let pasta = &mut p.state.profiles.lock().await[0];
    pasta.resync_needed = false;
    pasta.last_sync = Some(super::now_ms());
}

#[tokio::test]
#[ignore = "demora minutos"]
async fn medida_com_300_mil_arquivos() {
    let conta = conta_com_nome_proprio;
    let Some(p) = PastaDaFila::preparar_na_conta("medida", 1, conta).await else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    let quando = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    for i in 0..ARQUIVOS {
        for lado in [&p.nuvem, &p.local] {
            let nome = format!("pasta {}/sub{}/arquivo {i}.txt", i % 30, i % 1000);
            escrever(lado, &nome, "x");
            let arquivo = fs::File::options().write(true).open(lado.join(nome));
            arquivo.unwrap().set_modified(quando).unwrap();
        }
    }
    p.state.profiles.lock().await[0].resync_needed = true;
    rodar(&p).await;
    let pasta = p.state.profiles.lock().await[0].clone();
    let medir = |oque: &str, desde: Instant| eprintln!("MEDIDA {oque}: {:?}", desde.elapsed());

    for _ in 0..2 {
        let agora = Instant::now();
        super::listas::guardar_listas(&p.state, &pasta, false)
            .await
            .unwrap();
        medir("copiar as listas", agora);
        let agora = Instant::now();
        super::descartar_guarda(&p.state.dir, "p");
        medir("descartar a cópia", agora);
        let agora = Instant::now();
        super::links::procurar_nos_dois_sentidos(&pasta.local_path, &[])
            .await
            .unwrap();
        medir("procurar links", agora);
        let agora = Instant::now();
        super::listas::esquecer_o_que_fica_de_fora(&p.state, &pasta, &["atalho".to_string()])
            .await
            .unwrap();
        medir("tirar um link das listas", agora);
        let agora = Instant::now();
        rodar(&p).await;
        medir("rodada inteira sem mudança", agora);
    }

    // Restaurar: 20 itens, um a um, como a tela faz.
    let lixeira = p.state.dir.join("lixeira");
    for i in 0..20 {
        escrever(&lixeira.join("p"), &format!("volta {i}.txt"), "x");
    }
    for com_copia in [false, true] {
        if com_copia {
            super::listas::guardar_listas(&p.state, &pasta, false)
                .await
                .unwrap();
        }
        let agora = Instant::now();
        for i in 0..10 {
            let id = format!("p/volta {}.txt", i + if com_copia { 10 } else { 0 });
            let destino = p.local.to_string_lossy().into_owned();
            super::files::restaurar_item(&p.state, id, destino)
                .await
                .unwrap();
        }
        medir(&format!("restaurar 10, cópia pendente {com_copia}"), agora);
    }
    // O pior caso: o arquivo está nas listas, que são regravadas.
    super::descartar_guarda(&p.state.dir, "p");
    for i in 0..5 {
        let nome = format!("pasta {i}/sub{i}/arquivo {i}.txt");
        fs::rename(
            p.local.join(&nome),
            lixeira.join(format!("p/arquivo {i}.txt")),
        )
        .unwrap();
        let destino = p.local.join(format!("pasta {i}/sub{i}"));
        let agora = Instant::now();
        let id = format!("p/arquivo {i}.txt");
        super::files::restaurar_item(&p.state, id, destino.to_string_lossy().into())
            .await
            .unwrap();
        medir("restaurar um que está nas listas", agora);
    }
    p.encerrar().await;
}

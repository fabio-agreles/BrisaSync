//! As sobras de uma cópia interrompida (`nome.<8 hex>.partial`) ficam fora das
//! rodadas, nos três modos, com o rclone real e pelo caminho do app.

use super::teste_backup::Cena;
use super::teste_bisync::*;
use crate::models::Modo;
use std::fs;
use std::path::Path;

const SOBRA: &str = "video.mp4.0ab93514.partial";

async fn ressincronizacoes(p: &PastaDaFila) -> usize {
    let atividade = p.state.activity.lock().await;
    let titulo = "Ressincronização iniciada";
    atividade.iter().filter(|e| e.title == titulo).count()
}

/// A nuvem recebeu a sobra de um download, e o arquivo dela ainda vai descer.
#[tokio::test]
async fn sobra_nao_atravessa_nem_atrapalha_o_proprio_arquivo() {
    let Some(p) = PastaDaFila::preparar("sobras", 5).await else {
        return;
    };
    let antes = ressincronizacoes(&p).await;
    escrever(&p.nuvem, "video.mp4", "inteiro");
    escrever(&p.nuvem, SOBRA, "cor");
    escrever(&p.local, &format!("sub/{SOBRA}"), "cortado");
    // Parecidos, mas de outra coisa: seguem na rodada.
    for nome in ["a.partial", "a.0ab9351.partial", "a.0AB93514.partial"] {
        escrever(&p.local, nome, "da pessoa");
    }
    let previa = super::previa::prever(&p.state, "p").await.unwrap();
    assert_eq!(previa.baixar.nomes, ["video.mp4"]);
    for _ in 0..2 {
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        assert_eq!(fs::read(p.local.join("video.mp4")).unwrap(), b"inteiro");
        assert!(!p.local.join(SOBRA).exists() && !p.nuvem.join("sub").exists());
        assert!(p.nuvem.join(SOBRA).exists() && p.local.join("sub").join(SOBRA).exists());
        assert!(p.nuvem.join("a.0AB93514.partial").exists());
    }
    // Quem vem de antes não ressincroniza: a regra não é da pasta.
    assert_eq!(ressincronizacoes(&p).await, antes);
    let aplicadas = p.state.profiles.lock().await[0].filters_applied.clone();
    assert!(!aplicadas.unwrap().contains("partial"));
    p.encerrar().await;
}

/// Uma versão anterior sincronizou as sobras, e as listas as têm dos dois lados.
#[tokio::test]
async fn sobras_ja_nas_listas_nao_sao_apagadas_nem_contam_no_limite() {
    let conta = conta_com_nome_proprio;
    let Some(p) = PastaDaFila::preparar_na_conta("sobraslista", 12, conta).await else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    let antes = ressincronizacoes(&p).await;
    let trocar = |dir: &Path| {
        for i in 0..9 {
            let sobra = dir.join(format!("a{i}.txt.0ab9351{i}.partial"));
            fs::rename(dir.join(format!("a{i}.txt")), sobra).unwrap();
        }
    };
    trocar(&p.nuvem);
    trocar(&p.local);
    let dir = super::pasta_das_listas(&p.state).await.unwrap();
    let pasta = p.state.profiles.lock().await[0].clone();
    for sessao in super::nomes_possiveis_da_sessao(&pasta.remote(), &pasta.local_path) {
        for lado in ["path1", "path2"] {
            let lista = dir.join(format!("{sessao}.{lado}.lst"));
            let Ok(mut texto) = fs::read_to_string(&lista) else {
                continue;
            };
            for i in 0..9 {
                let (de, para) = (
                    format!("\"a{i}.txt\""),
                    format!("\"a{i}.txt.0ab9351{i}.partial\""),
                );
                texto = texto.replace(&de, &para);
            }
            fs::write(lista, texto).unwrap();
        }
    }
    assert_eq!(
        super::sincronia::itens_da_lista_vigente(&p.state, &pasta.remote(), &pasta.local_path)
            .await,
        Some(12)
    );
    let previa = super::previa::prever(&p.state, "p").await.unwrap();
    assert_eq!(previa.barrada, None);
    for _ in 0..2 {
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        assert_eq!((walk(&p.local).len(), p.na_nuvem()), (12, 12));
    }
    assert!(walk(&p.raiz.join("dados/lixeira")).is_empty());
    assert_eq!(ressincronizacoes(&p).await, antes);
    p.encerrar().await;
}

#[tokio::test]
async fn sobra_fica_fora_dos_backups() {
    for modo in [Modo::ParaNuvem, Modo::DaNuvem] {
        let Some(c) = Cena::nova("sobrasbackup", &modo).await else {
            return;
        };
        escrever(c.origem(), "video.mp4", "inteiro");
        escrever(c.origem(), SOBRA, "cor");
        c.rodar().await.unwrap();
        assert!(c.destino().join("video.mp4").exists(), "{modo:?}");
        assert!(!c.destino().join(SOBRA).exists(), "{modo:?}");
        assert!(c.origem().join(SOBRA).exists(), "{modo:?}");
        c.encerrar().await;
    }
}

//! A lista de subpastas do computador, com o rclone de verdade: o que ela mostra é o
//! que dá para deixar fora do backup, já antes da primeira cópia.

use super::subpastas::listar;
use super::teste_backup::Cena;
use super::teste_bisync::walk;
use crate::models::Modo;
use std::fs;

const NOMES: [&str; 7] = [
    "Vídeos",
    "a{b}*[c]? é 🌊",
    "fim ",
    "dia 10: festa",
    "tab\taqui",
    "＊largo",
    ".oculta",
];

async fn nomes(c: &Cena, sub: &str) -> Vec<String> {
    let mut nomes: Vec<String> = listar(&c.state, "p", sub)
        .await
        .unwrap()
        .into_iter()
        .map(|pasta| pasta.name)
        .collect();
    nomes.sort();
    nomes
}

#[cfg(unix)]
#[tokio::test]
async fn o_que_a_lista_mostra_fica_fora_do_primeiro_backup() {
    let Some(c) = Cena::nova("subpastas", &Modo::ParaNuvem).await else {
        return;
    };
    let pc = c.origem();
    for nome in NOMES {
        fs::create_dir_all(pc.join(nome).join("dentro")).unwrap();
        fs::write(pc.join(nome).join("dentro/x.txt"), b"x").unwrap();
    }
    fs::create_dir_all(pc.join("Fica/Sai")).unwrap();
    fs::write(pc.join("Fica/f.txt"), b"f").unwrap();
    fs::write(pc.join("Fica/Sai/s.txt"), b"s").unwrap();
    std::os::unix::fs::symlink(pc.join("Fica"), pc.join("link")).unwrap();
    // A pasta da nuvem ainda não existe.
    fs::remove_dir(c.destino()).unwrap();

    let vistas = nomes(&c, "").await;
    assert_eq!(vistas.len(), NOMES.len() + 1, "{vistas:?}");
    assert!(!vistas.iter().any(|nome| nome == "link"), "{vistas:?}");
    assert!(!c.destino().exists(), "só leitura: nada criado na nuvem");
    assert_eq!(nomes(&c, "Fica").await, ["Sai"]);
    for nome in vistas.iter().filter(|nome| *nome != "Fica") {
        assert_eq!(nomes(&c, nome).await, ["dentro"], "{nome:?}");
    }

    let mut excluidas = vistas;
    excluidas.retain(|nome| nome != "Fica");
    excluidas.push("Fica/Sai".into());
    c.state.profiles.lock().await[0].excluded_folders = excluidas;
    c.rodar().await.unwrap();
    let copiados: Vec<_> = walk(c.destino())
        .iter()
        .map(|p| p.strip_prefix(c.destino()).unwrap_or(p).to_path_buf())
        .collect();
    assert_eq!(copiados, [std::path::PathBuf::from("Fica/f.txt")]);
    c.encerrar().await;
}

#[tokio::test]
async fn lista_que_nao_da_para_ler_diz_o_motivo() {
    let Some(c) = Cena::nova("subsem", &Modo::ParaNuvem).await else {
        return;
    };
    for fora in ["..", "a/../..", "a/./b"] {
        assert!(listar(&c.state, "p", fora).await.is_err(), "{fora}");
    }
    assert!(listar(&c.state, "outra", "").await.is_err());
    fs::remove_dir_all(c.origem()).unwrap();
    let erro = listar(&c.state, "p", "").await.unwrap_err().to_string();
    assert!(erro.contains("não existe neste computador"), "{erro}");
    assert!(!c.origem().exists(), "a pasta não pode ser criada");
    c.encerrar().await;
}

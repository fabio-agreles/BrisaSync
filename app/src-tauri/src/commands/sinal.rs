//! O arquivo-sinal na raiz da pasta do computador que recebe um backup.
//!
//! Com o disco desconectado, o ponto de montagem (ou outra pasta com o mesmo
//! caminho) aparece no lugar da pasta do backup, vazio ou com sobras. O sinal,
//! oculto e com o id da pasta cadastrada dentro, diz que é ela mesma: sem ele nada
//! é copiado nem devolvido. Nasce com a primeira rodada e sai com o cadastro.
//! Nunca é copiado, contado nem mostrado.

use super::sincronia::{erro_pasta_local_sem_resposta, fora_do_executor, PRAZO_DA_RECONFERENCIA};
use crate::{
    error::{AppError, AppResult},
    models::{Modo, Profile},
};
use std::{
    io::{ErrorKind, Result},
    path::{Path, PathBuf},
};

pub(super) const NOME: &str = ".brisasync-backup";
/// O sinal falta ou é de outra pasta.
pub(crate) const DESTINO_TROCADO: &str = "destino_trocado";

/// Tiram o sinal da rodada; vêm antes das regras da pessoa.
pub(super) fn regras() -> [String; 2] {
    [format!("- /{NOME}"), format!("- /{NOME}/**")]
}

/// `raiz` é mesmo a pasta do backup `id`?
pub(super) fn presente(raiz: &Path, id: &str) -> Result<bool> {
    let sinal = raiz.join(NOME);
    match std::fs::symlink_metadata(&sinal) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Ok(false),
        Err(erro) if erro.kind() == ErrorKind::NotFound => return Ok(false),
        Err(erro) => return Err(erro),
    }
    Ok(std::fs::read(sinal)?.trim_ascii() == id.as_bytes())
}

/// Põe o sinal, se ainda não é o de `id`.
pub(super) fn criar(raiz: &Path, id: &str) -> Result<()> {
    if presente(raiz, id).unwrap_or(false) {
        return Ok(());
    }
    let sinal = raiz.join(NOME);
    // Um link no lugar levaria a gravação para fora; no Windows, um arquivo
    // oculto não se deixa sobrescrever.
    match std::fs::remove_file(&sinal) {
        Err(erro) if erro.kind() != ErrorKind::NotFound => return Err(erro),
        _ => {}
    }
    std::fs::write(&sinal, id)?;
    ocultar(&sinal);
    Ok(())
}

/// Tira o sinal de `id`; o de outra pasta fica.
pub(super) fn tirar(raiz: &Path, id: &str) {
    if presente(raiz, id).unwrap_or(false) {
        if let Err(erro) = std::fs::remove_file(raiz.join(NOME)) {
            eprintln!("backup: não foi possível tirar o sinal da pasta: {erro}");
        }
    }
}

/// `tirar` para o que era a pasta do computador de um backup, sem prender quem
/// chama num disco que não responde.
pub(super) async fn tirar_de(modo: &Modo, pasta: &str, id: &str) {
    if *modo == Modo::DaNuvem {
        let (pasta, id) = (PathBuf::from(pasta), id.to_string());
        let tirar = fora_do_executor(move || tirar(&pasta, &id));
        let _ = tokio::time::timeout(PRAZO_DA_RECONFERENCIA, tirar).await;
    }
}

/// Antes de gravar em `pasta`, que já recebeu o backup `id`.
pub(super) async fn exigir(pasta: &str, id: &str) -> AppResult<()> {
    let (raiz, id) = (PathBuf::from(pasta), id.to_string());
    let conferir = fora_do_executor(move || presente(&raiz, &id));
    let presente = tokio::time::timeout(PRAZO_DA_RECONFERENCIA, conferir)
        .await
        .map_err(|_| erro_pasta_local_sem_resposta(pasta))???;
    if presente {
        Ok(())
    } else {
        Err(erro_destino_trocado(pasta))
    }
}

/// A pasta já deveria ter o sinal? `posto_em` = ver `Memoria::sinal`.
pub(super) fn esperado(profile: &Profile, posto_em: &str) -> bool {
    profile.modo == Modo::DaNuvem && (posto_em == profile.local_path || profile.last_sync.is_some())
}

fn erro_destino_trocado(pasta: &str) -> AppError {
    AppError::com_codigo(
        DESTINO_TROCADO,
        crate::idioma::escolhe(
            format!("a pasta {pasta} não parece ser a que guarda este backup (disco desconectado ou trocado?). Nada foi gravado nela. Reconecte o disco ou, se for a pasta certa, confirme em Pastas."),
            format!("the folder {pasta} does not look like the one that holds this backup (disk unplugged or swapped?). Nothing was written to it. Reconnect the disk or, if it is the right folder, confirm it in Folders."),
        ),
    )
}

pub(super) fn erro_ao_criar(pasta: &str, erro: &std::io::Error) -> AppError {
    AppError::new(crate::idioma::escolhe(
        format!("não foi possível gravar na pasta {pasta}, então a cópia não começou. Confira a permissão e o espaço em disco ({erro})"),
        format!("could not write to the folder {pasta}, so the copy did not start. Check the permission and the disk space ({erro})"),
    ))
}

#[cfg(not(windows))]
fn ocultar(_sinal: &Path) {}

/// O ponto no começo do nome não basta no Windows.
#[cfg(windows)]
fn ocultar(sinal: &Path) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn SetFileAttributesW(caminho: *const u16, atributos: u32) -> i32;
    }
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    let caminho: Vec<u16> = sinal.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: o caminho termina em zero e vive até o fim da chamada.
    unsafe { SetFileAttributesW(caminho.as_ptr(), FILE_ATTRIBUTE_HIDDEN) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_o_sinal_da_propria_pasta_vale() {
        let raiz = std::env::temp_dir().join(format!("brisasync-sinal-{}", std::process::id()));
        std::fs::create_dir_all(&raiz).unwrap();
        assert!(!presente(&raiz, "a").unwrap());
        criar(&raiz, "a").unwrap();
        criar(&raiz, "a").unwrap();
        assert!(presente(&raiz, "a").unwrap() && !presente(&raiz, "b").unwrap());
        tirar(&raiz, "b");
        assert!(presente(&raiz, "a").unwrap());
        criar(&raiz, "b").unwrap();
        assert!(presente(&raiz, "b").unwrap());
        tirar(&raiz, "b");
        assert!(!raiz.join(NOME).exists());
        #[cfg(unix)]
        {
            let fora = raiz.join("fora");
            std::fs::write(&fora, "a").unwrap();
            std::os::unix::fs::symlink(&fora, raiz.join(NOME)).unwrap();
            assert!(!presente(&raiz, "a").unwrap(), "um link não é o sinal");
            criar(&raiz, "c").unwrap();
            assert_eq!(std::fs::read(&fora).unwrap(), b"a");
        }
        let _ = std::fs::remove_dir_all(&raiz);
    }
}

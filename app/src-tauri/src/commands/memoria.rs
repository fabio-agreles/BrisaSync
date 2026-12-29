//! O que o app lembra de uma pasta entre as rodadas, além do cadastro:
//! `<dados>/backups/<id>.json`. Quase tudo é dos backups; dos dois sentidos, só os
//! links. Perder o arquivo só repete um aviso ou uma
//! tentativa.

use super::espera::Falha;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Memoria {
    /// O último aviso de links que ficaram de fora (ver `links`).
    pub links: String,
    /// Dois sentidos: os links da última conferência com a nuvem, e quando ela foi.
    pub links_conferidos: Vec<String>,
    pub links_conferidos_em: u64,
    /// Dois sentidos: a última rodada não teve o que sincronizar (ver
    /// `links::nada_a_sincronizar`), e as listas não servem para a próxima que tiver.
    pub ressincronizar_ao_voltar: bool,
    /// Arquivos que falharam e estão em espera (ver `espera`).
    pub falhas: BTreeMap<String, Falha>,
    /// A pasta inteira em espera.
    pub pasta: Option<Falha>,
    /// Os que ficaram fora da rodada em curso.
    pub fora: Vec<String>,
    /// A última rodada não leu a origem toda (ver `origem`), e as pastas que não
    /// abriram, até onde se sabe.
    pub parcial: bool,
    pub fechadas: Vec<String>,
    /// A pasta do computador em que o arquivo-sinal foi posto (ver `sinal`).
    pub sinal: String,
    /// A última rodada anotada, pela lixeira dela, e o aviso que ela deixou:
    /// `(texto, código)`.
    pub rodada: String,
    pub aviso: Option<(String, String)>,
}

fn arquivo(dados: &Path, id: &str) -> PathBuf {
    dados.join("backups").join(format!("{id}.json"))
}

pub(super) fn ler(dados: &Path, id: &str) -> Memoria {
    std::fs::read(arquivo(dados, id))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Uma mudança por vez. Só E/S curta, na pasta de dados: quem chama pode estar no
/// executor.
static TRAVA: Mutex<()> = Mutex::new(());

/// Muda e grava, se mudou algo. `muda` não pode consultar outro disco nem chamar esta
/// função: seguraria a trava.
pub(super) fn mudar<T>(dados: &Path, id: &str, muda: impl FnOnce(&mut Memoria) -> T) -> T {
    let _trava = TRAVA.lock().unwrap_or_else(|e| e.into_inner());
    let antes = ler(dados, id);
    let mut memoria = ler(dados, id);
    let resultado = muda(&mut memoria);
    if memoria != antes {
        let gravado = std::fs::create_dir_all(dados.join("backups"))
            .and_then(|()| Ok(serde_json::to_vec(&memoria)?))
            .and_then(|bytes| crate::state::write_bytes(&arquivo(dados, id), &bytes));
        if let Err(erro) = gravado {
            eprintln!("backup: não foi possível gravar a memória da pasta {id}: {erro}");
        }
    }
    resultado
}

pub(super) fn esquecer(dados: &Path, id: &str) {
    let _ = std::fs::remove_file(arquivo(dados, id));
}

/// A configuração da pasta mudou, mas ela continua no mesmo lugar: esquece tudo,
/// menos que ali já foi posto o arquivo-sinal. Sem isso, um disco desconectado
/// pareceria uma pasta que ainda não recebeu nada.
pub(super) fn esquecer_rodadas(dados: &Path, id: &str) {
    mudar(dados, id, |memoria| {
        *memoria = Memoria {
            sinal: std::mem::take(&mut memoria.sinal),
            ..Memoria::default()
        };
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O fim da rodada, a preparação da próxima e um aviso podem mudar a mesma pasta
    /// ao mesmo tempo: nenhuma mudança se perde.
    #[test]
    fn mudancas_simultaneas_nao_se_perdem() {
        let dados = std::env::temp_dir().join(format!("brisasync-memoria-{}", std::process::id()));
        std::thread::scope(|escopo| {
            for fio in 0..8 {
                let dados = &dados;
                escopo.spawn(move || {
                    for i in 0..10 {
                        mudar(dados, "p", |memoria| {
                            memoria.fora.push(format!("{fio}-{i}"))
                        });
                    }
                });
            }
        });
        let ficaram = ler(&dados, "p").fora.len();
        let _ = std::fs::remove_dir_all(&dados);
        assert_eq!(ficaram, 80);
    }
}

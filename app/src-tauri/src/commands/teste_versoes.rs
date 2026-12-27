//! Versões anteriores com o rclone de verdade: cada rodada de dois sentidos guarda
//! numa pasta só dela, e o que já estava na lixeira continua como estava.

use super::files::{esvaziar_lixeira_local, restaurar_item, varrer_lixeira};
use super::teste_bisync::{escrever, pasta_temporaria, registro_falso, rodada_do_app, walk};
use super::teste_bisync::{perfil_real, PastaDaFila};
use crate::models::{Modo, TrashItem};
use crate::state::AppState;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn lixeira(state: &AppState) -> PathBuf {
    state.dir.join("lixeira")
}

/// `(caminho mostrado, conteúdo)` de tudo o que a lixeira lista.
fn conteudos(state: &AppState, itens: &[TrashItem]) -> BTreeSet<(String, String)> {
    itens
        .iter()
        .map(|item| {
            let texto = fs::read_to_string(lixeira(state).join(&item.id)).unwrap();
            (item.relative_path.clone(), texto)
        })
        .collect()
}

fn par(caminho: &str, conteudo: &str) -> (String, String) {
    (caminho.into(), conteudo.into())
}

fn pastas_da_lixeira(state: &AppState) -> usize {
    fs::read_dir(lixeira(state).join("p")).map_or(0, |pastas| pastas.count())
}

#[tokio::test]
async fn cada_rodada_de_dois_sentidos_guarda_a_sua_versao() {
    let Some(p) = PastaDaFila::preparar("versoes", 4).await else {
        return;
    };
    let nome = "sub/é - nota: {1} 🌊.txt";
    escrever(&p.nuvem, nome, "v1");
    escrever(&p.nuvem, "2026-12-22T101010/da-pessoa.txt", "d1");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    // Rodada sem nada a guardar: nenhuma pasta.
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(
        pastas_da_lixeira(&p.state),
        0,
        "{:?}",
        walk(&lixeira(&p.state))
    );

    // Já estava na lixeira antes da atualização, sem pasta de rodada.
    escrever(&lixeira(&p.state).join("p"), nome, "antiga");

    escrever(&p.nuvem, nome, "versão 2");
    escrever(&p.nuvem, "2026-12-22T101010/da-pessoa.txt", "dois");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    escrever(&p.nuvem, nome, "a versão 3");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    fs::remove_file(p.nuvem.join(nome)).unwrap();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(!p.local.join(nome).exists());

    let itens = varrer_lixeira(&p.state.dir, super::now_ms());
    let mostrado = format!("p/{nome}");
    assert_eq!(
        conteudos(&p.state, &itens),
        BTreeSet::from([
            par(&mostrado, "antiga"),
            par(&mostrado, "v1"),
            par(&mostrado, "versão 2"),
            par(&mostrado, "a versão 3"),
            // A pasta da pessoa com nome de data continua no caminho.
            par("p/2026-12-22T101010/da-pessoa.txt", "d1"),
        ])
    );

    // Todas voltam, a de antes da atualização também.
    let destino = p.raiz.join("restaurados");
    fs::create_dir(&destino).unwrap();
    for item in &itens {
        let guardado = fs::read(lixeira(&p.state).join(&item.id)).unwrap();
        let voltou = restaurar_item(&p.state, item.id.clone(), destino.to_string_lossy().into())
            .await
            .unwrap();
        assert_eq!(fs::read(voltou).unwrap(), guardado);
    }
    assert_eq!(walk(&destino).len(), 5);
    assert!(varrer_lixeira(&p.state.dir, super::now_ms()).is_empty());
    p.encerrar().await;
}

const MB: u64 = 1000 * 1000;

/// Põe na lixeira uma versão da rodada `ms`, com `tamanho` bytes que não ocupam o
/// disco.
fn guardar(state: &AppState, id: &str, ms: u64, nome: &str, tamanho: u64) -> PathBuf {
    let caminho = lixeira(state)
        .join(id)
        .join(format!(".brisasync-rodada-{ms}-0"))
        .join(nome);
    fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    fs::File::create(&caminho)
        .unwrap()
        .set_len(tamanho)
        .unwrap();
    caminho
}

fn existem(caminhos: &[PathBuf]) -> Vec<usize> {
    let vivos = caminhos.iter().enumerate();
    vivos.filter(|(_, c)| c.exists()).map(|(n, _)| n).collect()
}

async fn estado_com_pastas(raiz: &Path) -> AppState {
    let state = AppState::load(raiz.join("dados"));
    let mut pastas = state.profiles.lock().await;
    for (id, modo) in [("p", Modo::DoisSentidos), ("bk", Modo::DaNuvem)] {
        let mut perfil = perfil_real(id, "conta", &raiz.join(id));
        perfil.modo = modo;
        pastas.push(perfil);
    }
    drop(pastas);
    state
}

async fn varrer(state: &AppState) -> Vec<TrashItem> {
    let guarda = state.lixeira_trava.lock().await;
    super::versoes::varrer(state, &guarda).await.unwrap()
}

/// Vistas na mesma varredura, todas têm a mesma data: vale a ordem das rodadas.
#[tokio::test]
async fn limite_por_arquivo_deixa_as_mais_recentes() {
    let raiz = pasta_temporaria("versoes-limite");
    let state = estado_com_pastas(&raiz).await;
    let ms = |n: u64| 1_700_000_000_000 + n;
    let varias = |id: &str, nome: &str, quantas: u64, tamanho: u64| -> Vec<PathBuf> {
        (0..quantas)
            .map(|n| guardar(&state, id, ms(n), nome, tamanho))
            .collect()
    };
    let pequeno = varias("p", "sub/a.txt", 23, 1);
    let grande = varias("p", "v.mp4", 5, 101 * MB);
    let no_limite = varias("p", "w.mp4", 5, 100 * MB);
    let backup = varias("bk", "a.txt", 23, 1);
    let removida = varias("removida", "a.txt", 23, 1);
    // De antes da atualização: conta como uma, e não sai por empate de data.
    escrever(&lixeira(&state).join("p"), "sub/a.txt", "antiga");
    escrever(&lixeira(&state).join("conflitos/1"), "a.txt", "x");

    let ficaram = varrer(&state).await;

    assert_eq!(existem(&pequeno), (4..23).collect::<Vec<_>>());
    assert!(lixeira(&state).join("p/sub/a.txt").is_file());
    assert_eq!(existem(&grande), [2, 3, 4]);
    assert_eq!(existem(&no_limite).len(), 5);
    assert_eq!(existem(&backup).len(), 23);
    assert_eq!(existem(&removida).len(), 23);
    // A lista e o índice são só do que ficou; a pasta esvaziada saiu.
    assert_eq!(ficaram.len(), 20 + 3 + 5 + 23 + 23 + 1);
    assert_eq!(walk(&lixeira(&state)).len(), ficaram.len());
    let indice = fs::read_to_string(state.dir.join("lixeira-indice.json")).unwrap();
    assert_eq!(indice.matches("\"em\"").count(), ficaram.len());
    assert!(lixeira(&state)
        .join("p/.brisasync-rodada-1700000000000-0/w.mp4")
        .exists());
    assert!(!lixeira(&state)
        .join("p/.brisasync-rodada-1700000000000-0/sub")
        .exists());

    // Mais uma: sai só a mais antiga, e a que acabou de chegar fica.
    let nova = guardar(&state, "p", ms(99), "sub/a.txt", 1);
    varrer(&state).await;
    assert!(nova.exists());
    assert_eq!(existem(&pequeno), (5..23).collect::<Vec<_>>());
    let _ = fs::remove_dir_all(&raiz);
}

#[tokio::test]
async fn limite_espera_a_rodada_e_o_relogio() {
    let raiz = pasta_temporaria("versoes-rodada");
    let state = estado_com_pastas(&raiz).await;
    let versoes: Vec<_> = (0..25)
        .map(|n| guardar(&state, "p", 1_700_000_000_000 + n, "a.txt", 1))
        .collect();
    state.jobs.lock().await.insert(1, registro_falso("p"));
    assert_eq!(varrer(&state).await.len(), 25, "a pasta está em rodada");
    state.jobs.lock().await.clear();
    assert!(state.begin_start("p").await);
    assert_eq!(varrer(&state).await.len(), 25, "a rodada está em preparo");
    state.end_start("p").await;

    // Relógio que voltou: as datas não dizem mais qual é a mais recente.
    let depois = guardar(&state, "p", super::now_ms() + 3_600_000, "a.txt", 1);
    assert_eq!(varrer(&state).await.len(), 26);
    fs::remove_file(depois).unwrap();

    super::limpar_lixeira_local(&state).await;
    assert_eq!(existem(&versoes), (5..25).collect::<Vec<_>>());
    assert!(!lixeira(&state).join(".brisasync-esvaziando").exists());
    // Esvaziar alcança as pastas de rodada.
    esvaziar_lixeira_local(&state).await.unwrap();
    assert!(varrer(&state).await.is_empty());
    let _ = fs::remove_dir_all(&raiz);
}

/// 30 dias valem nos dois formatos, e pasta vazia só sai depois de parada.
#[cfg(unix)]
#[tokio::test]
async fn limpeza_de_30_dias_e_pastas_vazias() {
    let raiz = pasta_temporaria("versoes-30");
    let state = estado_com_pastas(&raiz).await;
    let da_rodada = guardar(&state, "p", 1_700_000_000_000, "sub/a.txt", 1);
    escrever(&lixeira(&state).join("p"), "sub/a.txt", "antiga");
    let agora = super::now_ms();
    assert_eq!(varrer_lixeira(&state.dir, agora).len(), 2);
    assert_eq!(varrer_lixeira(&state.dir, agora + 29 * 86_400_000).len(), 2);
    assert!(varrer_lixeira(&state.dir, agora + 31 * 86_400_000).is_empty());
    assert!(walk(&lixeira(&state)).is_empty());
    // Acabou de mudar: pode ser de uma rodada que ainda vai pôr o arquivo.
    let sub = da_rodada.parent().unwrap();
    assert!(sub.is_dir());
    for pasta in sub.ancestors().take(3) {
        let velha = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
        fs::File::open(pasta).unwrap().set_modified(velha).unwrap();
    }
    varrer_lixeira(&state.dir, agora);
    assert!(!sub.exists());
    let _ = fs::remove_dir_all(&raiz);
}

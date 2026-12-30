//! Versões anteriores com o rclone de verdade: cada rodada de dois sentidos guarda
//! numa pasta só dela, e o que já estava na lixeira continua como estava.

use super::files::{esvaziar_lixeira_local, restaurar_item, varrer_lixeira};
use super::sincronia::dia_da_lixeira;
use super::teste_backup::Cena;
use super::teste_bisync::{escrever, pasta_temporaria, registro_falso, rodada_do_app, walk};
use super::teste_bisync::{perfil_real, PastaDaFila};
use super::versoes::{self, Onde, Versao};
use crate::models::{Modo, TrashItem};
use crate::state::AppState;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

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

const MB: u64 = 1024 * 1024;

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
    varrer_em(state, super::now_ms()).await
}

async fn varrer_em(state: &AppState, agora: u64) -> Vec<TrashItem> {
    let guarda = state.lixeira_trava.lock().await;
    super::versoes::varrer(state, &guarda, agora).await.unwrap()
}

/// O relógio e o índice errados não fazem a mais recente parecer a mais velha.
#[tokio::test]
async fn relogio_e_indice_errados_nao_tiram_a_mais_recente() {
    const HORA: u64 = 3_600_000;
    let agora = super::now_ms();
    for caso in [
        "sem índice",
        "índice ilegível",
        "atrasou ao guardar",
        "estava adiantado",
    ] {
        let raiz = pasta_temporaria("versoes-relogio");
        let state = estado_com_pastas(&raiz).await;
        // Uma a cada 6 minutos, cada uma vista logo depois da rodada dela.
        let mut versoes = Vec::new();
        for n in 0..24 {
            let adianto = if caso == "estava adiantado" {
                2 * HORA
            } else {
                0
            };
            let quando = agora - (25 - n) * HORA / 10 + adianto;
            versoes.push(guardar(&state, "p", quando, "a.txt", 1));
            varrer_lixeira(&state.dir, quando + 1);
        }
        let indice = state.dir.join("lixeira-indice.json");
        match caso {
            "sem índice" => fs::remove_file(&indice).unwrap(),
            "índice ilegível" => fs::write(&indice, "{\"p/a").unwrap(),
            _ => {}
        }
        let ultima = match caso {
            "atrasou ao guardar" => agora - 3 * HORA,
            _ => agora - HORA / 20,
        };
        versoes.push(guardar(&state, "p", ultima, "a.txt", 1));
        varrer_em(&state, ultima + 1).await;
        assert!(versoes[24].exists(), "{caso}: na primeira varredura");
        // Com o relógio certo, inclusive depois de passar a hora adiantada.
        for hora in [0, 1, 3] {
            let itens = varrer_em(&state, agora + hora * HORA).await;
            assert!(versoes[24].exists(), "{caso}: {hora} h depois");
            let topo = itens.iter().find(|item| item.relative_path == "p/a.txt");
            let topo = lixeira(&state).join(&topo.unwrap().id);
            assert_eq!(topo, versoes[24], "{caso}: {hora} h depois");
        }
        assert_eq!(existem(&versoes), (5..25).collect::<Vec<_>>(), "{caso}");
        let _ = fs::remove_dir_all(&raiz);
    }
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
    // Três sempre; daí em diante, só o que couber nos 500 MB.
    let grande = varias("p", "v.mp4", 5, 200 * MB);
    let no_limite = varias("p", "w.mp4", 6, 100 * MB);
    let quase = varias("p", "y.mp4", 20, 99 * MB);
    // As que saem não ocupam o lugar das pequenas, mais antigas.
    let cresceu: Vec<_> = (0..25)
        .map(|n| {
            guardar(
                &state,
                "p",
                ms(n),
                "x.db",
                if n < 15 { 10 } else { 101 * MB },
            )
        })
        .collect();
    let backup = varias("bk", "a.txt", 23, 1);
    let removida = varias("removida", "a.txt", 23, 1);
    // De antes da atualização: conta como uma, e não sai por empate de data.
    escrever(&lixeira(&state).join("p"), "sub/a.txt", "antiga");
    escrever(&lixeira(&state).join("conflitos/1"), "a.txt", "x");

    // O que a varredura vê pela primeira vez não sai nela.
    let vistas = varrer(&state).await.len();
    assert_eq!(walk(&lixeira(&state)).len(), vistas);
    assert_eq!(vistas, 23 + 5 + 6 + 20 + 25 + 23 + 23 + 2);
    let ficaram = varrer(&state).await;

    assert_eq!(existem(&pequeno), (4..23).collect::<Vec<_>>());
    assert!(lixeira(&state).join("p/sub/a.txt").is_file());
    assert_eq!(existem(&grande), [2, 3, 4]);
    assert_eq!(existem(&no_limite), [1, 2, 3, 4, 5]);
    assert_eq!(existem(&quase), (15..20).collect::<Vec<_>>());
    let esperado: Vec<_> = (0..15).chain(21..25).collect();
    assert_eq!(existem(&cresceu), esperado);
    assert_eq!(existem(&backup).len(), 23);
    assert_eq!(existem(&removida).len(), 23);
    let na_ordem: Vec<_> = ficaram
        .iter()
        .filter(|item| item.relative_path == "p/v.mp4")
        .map(|item| lixeira(&state).join(&item.id))
        .collect();
    assert_eq!(
        na_ordem,
        [grande[4].clone(), grande[3].clone(), grande[2].clone()]
    );
    // A lista e o índice são só do que ficou; a pasta esvaziada saiu.
    assert_eq!(ficaram.len(), 20 + 3 + 5 + 5 + 19 + 23 + 23 + 1);
    assert_eq!(walk(&lixeira(&state)).len(), ficaram.len());
    let indice = fs::read_to_string(state.dir.join("lixeira-indice.json")).unwrap();
    assert_eq!(indice.matches("\"em\"").count(), ficaram.len());
    assert!(lixeira(&state)
        .join("p/.brisasync-rodada-1700000000000-0/x.db")
        .exists());
    assert!(!lixeira(&state)
        .join("p/.brisasync-rodada-1700000000000-0/sub")
        .exists());

    // Mais uma: sai só a mais antiga, e a que acabou de chegar fica.
    let nova = guardar(&state, "p", ms(99), "sub/a.txt", 1);
    varrer(&state).await;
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

// ----------------------------------------------------------- listar e restaurar ---

async fn no_computador(state: &AppState, id: &str, caminho: &str) -> Vec<Versao> {
    versoes::no_computador(state, id, &[caminho.into()])
        .await
        .unwrap()
}

async fn na_nuvem(state: &AppState, id: &str, caminho: &str) -> Vec<Versao> {
    versoes::na_nuvem(state, id, &[caminho.into()])
        .await
        .unwrap()
}

/// O que há em `dir` além de `antes`: `(caminho, conteúdo)`.
fn novos(dir: &Path, antes: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut novos: Vec<_> = walk(dir)
        .into_iter()
        .filter(|caminho| !antes.contains(caminho))
        .map(|caminho| (caminho.clone(), fs::read_to_string(caminho).unwrap()))
        .collect();
    novos.sort();
    novos
}

fn nome_de(caminho: &Path) -> String {
    caminho.file_name().unwrap().to_string_lossy().to_string()
}

#[tokio::test]
async fn versoes_dos_dois_lados_voltam_como_copia() {
    let Some(p) = PastaDaFila::preparar("versoeslista", 4).await else {
        return;
    };
    let nome = "sub/é - [nota] {1} *🌊.txt";
    escrever(&p.nuvem, nome, "v1");
    escrever(&p.nuvem, "sub/é - n {1} x🌊.txt", "outro");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(no_computador(&p.state, "p", nome).await.is_empty());
    assert!(
        na_nuvem(&p.state, "p", nome).await.is_empty(),
        "sem lixeira na nuvem ainda"
    );
    for conteudo in ["versão 2", "a versão 3"] {
        escrever(&p.nuvem, nome, conteudo);
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    }
    // Trocada aqui: a versão antiga vai para a lixeira da nuvem.
    escrever(&p.local, nome, "daqui, a quarta");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");

    let daqui = no_computador(&p.state, "p", nome).await;
    let tamanhos: Vec<_> = daqui.iter().map(|v| v.tamanho).collect();
    assert_eq!(
        tamanhos,
        ["versão 2".len() as u64, 2],
        "a mais recente primeiro"
    );
    assert!(daqui
        .iter()
        .all(|v| v.onde == Onde::Computador && !v.so_dia));
    let de_la = na_nuvem(&p.state, "p", nome).await;
    assert_eq!(de_la.len(), 1, "{de_la:?}");
    assert_eq!(de_la[0].tamanho, "a versão 3".len() as u64);
    assert!(de_la[0].so_dia && de_la[0].onde == Onde::Nuvem);
    assert_eq!(
        dia_da_lixeira(de_la[0].quando),
        dia_da_lixeira(super::now_ms())
    );

    // A do computador: ao lado, com o nome da versão, duas vezes sem substituir.
    let (antes, guardadas) = (walk(&p.local), walk(&lixeira(&p.state)));
    let primeira = versoes::restaurar(&p.state, &daqui[1].id).await.unwrap();
    let segunda = versoes::restaurar(&p.state, &daqui[1].id).await.unwrap();
    assert_ne!(primeira, segunda);
    let criados = novos(&p.local, &antes);
    assert_eq!(criados.len(), 2);
    assert!(
        criados.iter().all(|(_, texto)| texto == "v1"),
        "{criados:?}"
    );
    let (primeira, segunda) = (PathBuf::from(primeira), PathBuf::from(segunda));
    assert_eq!(
        primeira.parent(),
        Some(p.local.canonicalize().unwrap().join("sub").as_path())
    );
    let base = nome_de(&primeira);
    assert!(
        base.starts_with("é - [nota] {1} *🌊 (guardada em "),
        "{base}"
    );
    assert_eq!(nome_de(&segunda), base.replace(").txt", ") 2.txt"));
    assert_eq!(
        fs::read_to_string(p.local.join(nome)).unwrap(),
        "daqui, a quarta"
    );
    // Com a data que a versão tinha.
    let data = |caminho: &Path| fs::metadata(caminho).unwrap().modified().unwrap();
    let item = daqui[1].id.strip_prefix("computador:").unwrap();
    assert_eq!(data(&primeira), data(&lixeira(&p.state).join(item)));
    // Cópia, e não a mesma: mexer nela não mexe na versão, que continua guardada.
    fs::write(&primeira, "mexida").unwrap();
    assert_eq!(walk(&lixeira(&p.state)), guardadas);
    assert_eq!(no_computador(&p.state, "p", nome).await, daqui);

    // A da nuvem: na nuvem, na mesma conta.
    let antes = walk(&p.nuvem);
    let la = versoes::restaurar(&p.state, &de_la[0].id).await.unwrap();
    versoes::restaurar(&p.state, &de_la[0].id).await.unwrap();
    let criados = novos(&p.nuvem, &antes);
    assert_eq!(criados.len(), 2, "{criados:?}");
    assert!(criados.iter().all(|(_, texto)| texto == "a versão 3"));
    assert!(la.ends_with(&nome_de(&criados[0].0)) || la.ends_with(&nome_de(&criados[1].0)));
    assert_eq!(na_nuvem(&p.state, "p", nome).await, de_la);
    let sobras = p.raiz.join("base/.brisasync-lixeira/entre-nuvens");
    assert!(walk(&sobras).is_empty(), "o provisório foi para o lugar");

    // A pasta ficou livre e a rodada seguinte leva tudo aos dois lados.
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let nomes = |dir: &Path| -> BTreeSet<PathBuf> {
        let todos = walk(dir).into_iter();
        todos.map(|c| c.strip_prefix(dir).unwrap().into()).collect()
    };
    assert_eq!(nomes(&p.local), nomes(&p.nuvem));
    assert_eq!(nomes(&p.local).len(), 4 + 2 + 4);
    p.encerrar().await;
}

#[tokio::test]
async fn versoes_dos_backups() {
    for modo in [Modo::ParaNuvem, Modo::DaNuvem] {
        let Some(c) = Cena::nova("versoes", &modo).await else {
            return;
        };
        for conteudo in ["v1", "versão 2", "a versão 3"] {
            escrever(c.origem(), "sub/a.txt", conteudo);
            c.rodar().await.unwrap();
        }
        let daqui = no_computador(&c.state, "p", "sub/a.txt").await;
        let de_la = na_nuvem(&c.state, "p", "sub/a.txt").await;
        let (tem, nao_tem) = match modo {
            Modo::ParaNuvem => (de_la, daqui),
            _ => (daqui, de_la),
        };
        assert!(nao_tem.is_empty());
        let tamanhos: Vec<_> = tem.iter().map(|v| (v.tamanho, v.so_dia)).collect();
        // A pasta da rodada diz a hora também na nuvem.
        assert_eq!(tamanhos, [("versão 2".len() as u64, false), (2, false)]);
        let antes = walk(c.destino());
        versoes::restaurar(&c.state, &tem[1].id).await.unwrap();
        let criados = novos(c.destino(), &antes);
        assert_eq!(criados.len(), 1);
        assert_eq!(criados[0].1, "v1");
        // A cópia seguinte não a tira de lá.
        c.rodar().await.unwrap();
        assert!(criados[0].0.is_file());
        c.encerrar().await;
    }
}

/// Uma falha na nuvem é erro só dela; as do computador continuam.
#[tokio::test]
async fn nuvem_que_falha_nao_esconde_as_do_computador() {
    let Some(p) = PastaDaFila::preparar("versoesfalha", 1).await else {
        return;
    };
    guardar(&p.state, "p", 1_700_000_000_000, "a0.txt", 1);
    p.state.profiles.lock().await[0].account = "conta-que-nao-existe".into();
    assert!(versoes::na_nuvem(&p.state, "p", &["a0.txt".into()])
        .await
        .is_err());
    assert_eq!(no_computador(&p.state, "p", "a0.txt").await.len(), 1);
    for ruim in ["", "../p/a0.txt", "sub/../a0.txt", "a//b"] {
        assert!(
            no_computador(&p.state, "p", ruim).await.is_empty(),
            "{ruim}"
        );
        assert!(versoes::na_nuvem(&p.state, "p", &[ruim.into()])
            .await
            .unwrap()
            .is_empty());
    }
    p.encerrar().await;
}

#[cfg(unix)]
#[tokio::test]
async fn so_restaura_o_que_esta_na_lixeira_da_pasta() {
    let Some(p) = PastaDaFila::preparar("versoesid", 1).await else {
        return;
    };
    let rodada = ".brisasync-rodada-1700000000000-0";
    guardar(&p.state, "p", 1_700_000_000_000, "a0.txt", 1);
    guardar(&p.state, "removida", 1_700_000_000_000, "a0.txt", 1);
    escrever(&p.state.dir, "segredo.txt", "x");
    let base = lixeira(&p.state).join("p").join(rodada);
    std::os::unix::fs::symlink(p.state.dir.join("segredo.txt"), base.join("link.txt")).unwrap();
    std::os::unix::fs::symlink(&p.state.dir, base.join("pasta")).unwrap();
    let lixeira_la = p.raiz.join("base/.brisasync-lixeira");
    escrever(&lixeira_la, "p/2026-12-22/a0.txt", "x");
    let (antes_aqui, antes_la) = (walk(&p.local), walk(&p.nuvem));
    for id in [
        String::new(),
        "p/a0.txt".into(),
        "computador:".into(),
        "computador:p".into(),
        format!("computador:p/{rodada}"),
        format!("computador:p/{rodada}/nao-existe.txt"),
        format!("computador:p/{rodada}/link.txt"),
        format!("computador:p/{rodada}/pasta/segredo.txt"),
        "computador:p/../../segredo.txt".into(),
        format!("computador:p/{rodada}/../{rodada}/a0.txt"),
        format!("computador:/p/{rodada}/a0.txt"),
        format!("computador:removida/{rodada}/a0.txt"),
        "nuvem:p/2026-12-22/nao-existe.txt".into(),
        "nuvem:p/2026-12-22".into(),
        "nuvem:p/a0.txt".into(),
        "nuvem:p/2026-12-22/../2026-12-22/a0.txt".into(),
        "nuvem:p/../../nuvem/a0.txt".into(),
        "nuvem:removida/2026-12-22/a0.txt".into(),
    ] {
        assert!(versoes::restaurar(&p.state, &id).await.is_err(), "{id}");
    }
    assert_eq!(walk(&p.local), antes_aqui);
    assert_eq!(walk(&p.nuvem), antes_la);
    // Os mesmos lugares, com o id certo.
    let certo = format!("computador:p/{rodada}/a0.txt");
    versoes::restaurar(&p.state, &certo).await.unwrap();
    versoes::restaurar(&p.state, "nuvem:p/2026-12-22/a0.txt")
        .await
        .unwrap();
    let la = p.nuvem.join("a0 (guardada em 22-12-2026).txt");
    assert_eq!(fs::read_to_string(la).unwrap(), "x");
    p.encerrar().await;
}

#[cfg(unix)]
#[tokio::test]
async fn pasta_original_que_sumiu() {
    let Some(p) = PastaDaFila::preparar("versoespasta", 1).await else {
        return;
    };
    let ms = 1_700_000_000_000;
    guardar(&p.state, "p", ms, "foi/embora/a.txt", 3);
    guardar(&p.state, "p", ms, "a0.txt/dentro/a.txt", 3);
    guardar(&p.state, "p", ms, "saida/a.txt", 3);
    let id = |caminho: &str| format!("computador:p/.brisasync-rodada-{ms}-0/{caminho}");
    // Recriada dentro da pasta sincronizada.
    let voltou = versoes::restaurar(&p.state, &id("foi/embora/a.txt"))
        .await
        .unwrap();
    assert!(Path::new(&voltou).starts_with(p.local.canonicalize().unwrap().join("foi/embora")));
    // Há um arquivo no lugar da pasta, ou um link que leva para fora.
    assert!(versoes::restaurar(&p.state, &id("a0.txt/dentro/a.txt"))
        .await
        .is_err());
    let fora = p.raiz.join("fora");
    fs::create_dir(&fora).unwrap();
    std::os::unix::fs::symlink(&fora, p.local.join("saida")).unwrap();
    assert!(versoes::restaurar(&p.state, &id("saida/a.txt"))
        .await
        .is_err());
    assert!(walk(&fora).is_empty());

    // Em rodada: recusa e não solta a reserva dela.
    assert!(p.state.begin_start("p").await);
    let erro = versoes::restaurar(&p.state, &id("foi/embora/a.txt"))
        .await
        .unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("pasta_sincronizando"));
    assert!(!p.state.begin_start("p").await);
    p.state.end_start("p").await;

    // Disco desconectado: o ponto de montagem vazio, ou nem isso.
    let guardado = p.raiz.join("disco");
    fs::rename(&p.local, &guardado).unwrap();
    assert!(versoes::restaurar(&p.state, &id("foi/embora/a.txt"))
        .await
        .is_err());
    assert!(!p.local.exists());
    fs::create_dir(&p.local).unwrap();
    assert!(versoes::restaurar(&p.state, &id("foi/embora/a.txt"))
        .await
        .is_err());
    assert!(walk(&p.local).is_empty());
    p.encerrar().await;
}

/// Alguém ocupou o lugar entre a consulta e o movimento: nada é trocado.
#[tokio::test]
async fn lugar_ocupado_na_nuvem_nao_e_trocado() {
    let Some(p) = PastaDaFila::preparar("versoesocupado", 1).await else {
        return;
    };
    let fs_da_conta = format!("{}:", p.state.profiles.lock().await[0].account);
    escrever(&p.nuvem, "novo.txt", "da pessoa");
    escrever(&p.raiz.join("base"), "provisorio/x.txt", "versão");
    let mover = |para: &'static str| {
        versoes::mover_sem_substituir(
            &p.state,
            (&fs_da_conta, "provisorio/x.txt"),
            (&fs_da_conta, para),
        )
    };
    assert!(!mover("nuvem/novo.txt").await.unwrap());
    assert_eq!(
        fs::read_to_string(p.nuvem.join("novo.txt")).unwrap(),
        "da pessoa"
    );
    assert!(mover("nuvem/novo 2.txt").await.unwrap());
    assert_eq!(
        fs::read_to_string(p.nuvem.join("novo 2.txt")).unwrap(),
        "versão"
    );
    p.encerrar().await;
}

/// O que o motor deixou pela metade ao morrer não é versão nem item; um arquivo da
/// pessoa com nome parecido, sim.
#[cfg(unix)]
#[tokio::test]
async fn sobra_do_motor_morto_nao_aparece() {
    let Some(p) = PastaDaFila::preparar("versoesparcial", 1).await else {
        return;
    };
    let Some(_disco) = super::teste_volume::OutroDisco::para_a_lixeira(&p.state) else {
        return p.encerrar().await;
    };
    let nome = "sub/é - grande.bin";
    escrever(&p.nuvem, nome, &"v".repeat(8 * MB as usize));
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    escrever(&p.nuvem, nome, "nova");
    p.state.settings.lock().await.bandwidth_up = "1M".into();
    p.state.settings.lock().await.bandwidth_down = "1M".into();
    super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .unwrap();
    let parcial = |c: &PathBuf| c.extension().is_some_and(|e| e == "partial");
    let mut sobras = Vec::new();
    for _ in 0..400 {
        sobras = walk(&lixeira(&p.state).join("p"));
        sobras.retain(parcial);
        if !sobras.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let pid = p.state.rclone.pid().await.unwrap().to_string();
    let morto = std::process::Command::new("kill")
        .args(["-9", &pid])
        .status();
    assert!(morto.unwrap().success());
    assert_eq!(sobras.len(), 1);
    assert!(varrer(&p.state).await.is_empty());
    assert!(sobras[0].is_file(), "só não aparece");

    // Da pessoa: de antes da rodada, ou com um nome que o motor não dá.
    let rodada = sobras[0].ancestors().nth(2).unwrap().to_path_buf();
    let ontem = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400);
    escrever(&rodada, "filme.1a2b3c4d.partial", "x");
    let dela = fs::File::options()
        .write(true)
        .open(rodada.join("filme.1a2b3c4d.partial"));
    dela.unwrap().set_modified(ontem).unwrap();
    for nome in [
        "b.partial",
        "b.1A2B3C4D.partial",
        "b.1a2b3c4.partial",
        ".1a2b3c4d.partial",
    ] {
        escrever(&rodada, nome, "x");
    }
    escrever(&lixeira(&p.state).join("p"), "c.1a2b3c4d.partial", "x");
    assert_eq!(varrer(&p.state).await.len(), 6);

    // Sai como o resto: ao esvaziar ou em 30 dias.
    let depois = super::now_ms() + 31 * 86_400_000;
    varrer_lixeira(&p.state.dir, depois);
    assert!(!sobras[0].exists());
    p.encerrar().await;
}

/// Um link sem destino no lugar da cópia: nada passa por ele, e vale o número seguinte.
#[cfg(unix)]
#[tokio::test]
async fn link_quebrado_no_lugar_da_copia() {
    let Some(p) = PastaDaFila::preparar("versoeslink", 1).await else {
        return;
    };
    guardar(&p.state, "p", 1_700_000_000_000, "a0.txt", 3);
    let versao = no_computador(&p.state, "p", "a0.txt").await.remove(0);
    let primeira = PathBuf::from(versoes::restaurar(&p.state, &versao.id).await.unwrap());
    fs::remove_file(&primeira).unwrap();
    let fora = p.raiz.join("fora.txt");
    std::os::unix::fs::symlink(&fora, &primeira).unwrap();
    let segunda = versoes::restaurar(&p.state, &versao.id).await.unwrap();
    assert!(segunda.ends_with(" 2.txt"), "{segunda}");
    assert!(!fora.exists());
    p.encerrar().await;
}

/// Na nuvem há um arquivo no lugar da pasta: a mensagem diz isso, e nada fica para trás.
#[tokio::test]
async fn arquivo_no_lugar_da_pasta_na_nuvem() {
    let Some(p) = PastaDaFila::preparar("versoeslugar", 1).await else {
        return;
    };
    let la = p.raiz.join("base/.brisasync-lixeira");
    escrever(&la, "p/2026-12-22/a0.txt/dentro/x.txt", "x");
    let versao = "nuvem:p/2026-12-22/a0.txt/dentro/x.txt";
    let erro = versoes::restaurar(&p.state, versao).await.unwrap_err();
    assert!(erro.message.contains("no lugar da pasta"), "{erro}");
    assert!(erro.message.contains("nuvem/a0.txt"), "{erro}");
    assert_eq!(walk(&la).len(), 1);
    p.encerrar().await;
}

/// O mesmo nome escrito de outro jeito num dos lados: acento junto ou separado, e o
/// símbolo que o motor mostra no lugar de um caractere.
#[cfg(unix)]
#[tokio::test]
async fn nome_escrito_de_outro_jeito() {
    let Some(p) = PastaDaFila::preparar("versoesacento", 1).await else {
        return;
    };
    let (junto, separado) = ("Relat\u{f3}rio.txt", "Relato\u{301}rio.txt");
    let ms = 1_700_000_000_000;
    let la = p.raiz.join("base/.brisasync-lixeira/p/2026-12-22");
    guardar(&p.state, "p", ms, separado, 1);
    escrever(&la, junto, "x");
    guardar(&p.state, "p", ms, "tab\tx.txt", 1);
    escrever(&la, "tab\tx.txt", "x");
    escrever(&la, "parecido.txt", "x");
    let quantas = |formas: &[&str]| {
        let formas: Vec<String> = formas.iter().map(|forma| forma.to_string()).collect();
        let state = &p.state;
        async move {
            let aqui = versoes::no_computador(state, "p", &formas).await.unwrap();
            let la = versoes::na_nuvem(state, "p", &formas).await.unwrap();
            (aqui.len(), la.len())
        }
    };
    assert_eq!(quantas(&[junto]).await, (0, 1));
    assert_eq!(quantas(&[junto, separado]).await, (1, 1));
    // Dois arquivos de verdade, um de cada jeito: os dois aparecem.
    guardar(&p.state, "p", ms, junto, 1);
    assert_eq!(quantas(&[junto, separado]).await, (2, 1));
    // Pela aba Arquivos vem como o motor mostra; pela Lixeira, como está no disco.
    assert_eq!(quantas(&["tab\u{2409}x.txt"]).await, (1, 1));
    assert_eq!(quantas(&["tab\tx.txt"]).await, (1, 1));
    assert_eq!(quantas(&["tab x.txt"]).await, (0, 0));
    p.encerrar().await;
}

/// Restaurar um arquivo enorme demora. A lixeira segue utilizável, e nem o Esvaziar
/// nem a limpeza levam o que está sendo copiado.
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn restaurar_enorme_nao_prende_a_lixeira() {
    const ENORME: u64 = 700 * 1024 * 1024;
    let raiz = pasta_temporaria("enorme");
    let state = std::sync::Arc::new(crate::state::AppState::load(raiz.join("dados")));
    let local = raiz.join("local");
    fs::create_dir_all(&local).unwrap();
    escrever(&local, "a.txt", "a");
    let mut pasta = perfil_real("p", "conta", &local);
    pasta.last_sync = Some(1);
    state.profiles.lock().await.push(pasta);
    let guardado = state.dir.join("lixeira/p/.brisasync-rodada-1-0/grande.bin");
    fs::create_dir_all(guardado.parent().unwrap()).unwrap();
    escrever(&state.dir.join("lixeira/outra"), "velho.txt", "sai");
    let arquivo = fs::File::create(&guardado).unwrap();
    arquivo.set_len(ENORME).unwrap();
    varrer_lixeira(&state.dir, super::now_ms());

    let copia = {
        let state = state.clone();
        let id = "computador:p/.brisasync-rodada-1-0/grande.bin";
        tokio::spawn(async move { super::versoes::restaurar(&state, id).await })
    };
    // Os temporários nascem ao lado do destino.
    while fs::read_dir(&local).unwrap().count() < 2 {
        assert!(!copia.is_finished(), "{:?}", copia.await);
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let prazo = Duration::from_secs(30);
    let depois = super::now_ms() + 40 * 86_400_000;
    let limpeza = async {
        let guarda = state.lixeira_trava.lock().await;
        super::versoes::varrer(&state, &guarda, depois).await
    };
    let itens = tokio::time::timeout(prazo, limpeza).await.unwrap().unwrap();
    assert!(
        !copia.is_finished(),
        "a lixeira só ficou livre depois da cópia"
    );
    assert_eq!(itens.len(), 1, "{itens:?}");
    let erro = esvaziar_lixeira_local(&state).await.unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("pasta_sincronizando"));
    assert!(guardado.exists() && !state.dir.join("lixeira/outra").exists());

    let criado = copia.await.unwrap().unwrap();
    assert_eq!(fs::metadata(criado).unwrap().len(), ENORME);
    // Terminada, ela volta a sair como as outras.
    esvaziar_lixeira_local(&state).await.unwrap();
    assert!(!guardado.exists());
    let _ = fs::remove_dir_all(&raiz);
}

/// Pela Lixeira, o mesmo item pedido duas vezes não vira duas cópias.
#[tokio::test]
async fn item_em_restauracao_nao_comeca_de_novo() {
    let raiz = pasta_temporaria("duasvezes");
    let state = crate::state::AppState::load(raiz.join("dados"));
    escrever(&state.dir.join("lixeira/p"), "a.txt", "a");
    let destino = raiz.join("destino");
    fs::create_dir_all(&destino).unwrap();
    let em_copia = state.proteger_na_lixeira("p/a.txt").unwrap();
    let pedir = || restaurar_item(&state, "p/a.txt".into(), destino.to_string_lossy().into());
    assert!(pedir().await.is_err());
    drop(em_copia);
    assert!(pedir().await.is_ok());
    assert_eq!(walk(&destino).len(), 1);
    let _ = fs::remove_dir_all(&raiz);
}

/// Com a pasta de origem fora do ar, a pessoa escolhe onde pôr qualquer versão, das duas
/// lixeiras: um arquivo novo, sem trocar nada, e a versão continua guardada.
#[tokio::test]
async fn versao_vai_para_onde_a_pessoa_escolher() {
    let Some(p) = PastaDaFila::preparar("versoesonde", 3).await else {
        return;
    };
    let nome = "sub/é [nota] {1}.txt";
    for conteudo in ["v1", "versão 2"] {
        escrever(&p.nuvem, nome, conteudo);
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    }
    escrever(&p.local, nome, "daqui, a terceira");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let daqui = no_computador(&p.state, "p", nome).await;
    let de_la = na_nuvem(&p.state, "p", nome).await;
    assert_eq!((daqui.len(), de_la.len()), (1, 1));
    let guardadas = (walk(&lixeira(&p.state)), walk(&p.raiz.join("base")));

    // O disco saiu.
    fs::rename(&p.local, p.raiz.join("disco")).unwrap();
    let erro = versoes::restaurar(&p.state, &daqui[0].id)
        .await
        .unwrap_err();
    assert!(erro.message.contains("“Escolher onde pôr”"), "{erro}");
    let destino = p.raiz.join("escolhida");
    fs::create_dir_all(&destino).unwrap();
    escrever(&destino, "é [nota] {1}.txt", "outra coisa");
    let pasta = destino.to_string_lossy().into_owned();
    for (versao, texto) in [(&daqui[0], "v1"), (&de_la[0], "versão 2")] {
        let mut criados = BTreeSet::new();
        for _ in 0..2 {
            let criado = versoes::restaurar_em(&p.state, &versao.id, &pasta).await;
            let criado = PathBuf::from(criado.unwrap());
            assert_eq!(criado.parent(), Some(destino.as_path()));
            assert_eq!(fs::read_to_string(&criado).unwrap(), texto);
            assert!(nome_de(&criado).starts_with("é [nota] {1} (guardada em "));
            criados.insert(criado);
        }
        assert_eq!(criados.len(), 2);
    }
    let outra = fs::read_to_string(destino.join("é [nota] {1}.txt")).unwrap();
    assert_eq!(outra, "outra coisa");
    assert_eq!(walk(&destino).len(), 5, "nenhum temporário ficou");
    let agora = (walk(&lixeira(&p.state)), walk(&p.raiz.join("base")));
    assert_eq!(agora, guardadas);
    assert!(!p.local.exists());

    for ruim in ["computador:p/../x", "nuvem:p/../../x", "outra:p/x"] {
        assert!(versoes::restaurar_em(&p.state, ruim, &pasta).await.is_err());
    }
    let sem_pasta = p.raiz.join("nao-existe").to_string_lossy().into_owned();
    assert!(versoes::restaurar_em(&p.state, &daqui[0].id, &sem_pasta)
        .await
        .is_err());
    p.encerrar().await;
}

/// Esvaziar a lixeira na nuvem durante o download de uma versão não leva a versão: a
/// pasta dela fica para depois. Também se o destino é a própria pasta.
#[tokio::test]
async fn esvaziar_na_nuvem_nao_leva_a_versao_em_download() {
    let Some(p) = PastaDaFila::preparar("esvaziadown", 2).await else {
        return;
    };
    let grande = "v".repeat(6 * 1024 * 1024);
    escrever(&p.nuvem, "a.txt", &grande);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    escrever(&p.local, "a.txt", "trocada");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let versao = na_nuvem(&p.state, "p", "a.txt").await.remove(0);
    let conta = p.state.profiles.lock().await[0].account.clone();
    let fora = p.raiz.join("escolhida");
    fs::create_dir_all(&fora).unwrap();
    let banda = |taxa: &'static str| {
        p.state.rclone.call(
            "core/bwlimit",
            serde_json::json!({ "rate": taxa }),
            Duration::from_secs(5),
        )
    };
    for destino in [&fora, &p.local] {
        let antes = fs::read_dir(destino).unwrap().count();
        banda("2M").await.unwrap();
        let pasta = destino.to_string_lossy().into_owned();
        let esvaziar = async {
            for _ in 0..2000 {
                if fs::read_dir(destino).unwrap().count() != antes {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            super::files::esvaziar_lixeira_da_nuvem(&p.state, &conta, "alias").await
        };
        let (criado, esvaziada) = tokio::join!(
            versoes::restaurar_em(&p.state, &versao.id, &pasta),
            esvaziar
        );
        assert!(esvaziada.unwrap().adiado, "{pasta}");
        let criado = fs::read_to_string(criado.unwrap()).unwrap();
        assert!(criado == grande, "{pasta}");
        assert_eq!(na_nuvem(&p.state, "p", "a.txt").await.len(), 1);
        assert!(p.state.pastas_rodando().await.is_empty(), "ficou reservada");
    }
    // Sem download em curso, sai.
    banda("off").await.unwrap();
    let esvaziada = super::files::esvaziar_lixeira_da_nuvem(&p.state, &conta, "alias").await;
    assert!(!esvaziada.unwrap().adiado);
    assert!(na_nuvem(&p.state, "p", "a.txt").await.is_empty());
    p.encerrar().await;
}

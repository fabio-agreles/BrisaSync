//! Rodadas paradas no meio, com o rclone real e pelo caminho do app: a rodada
//! seguinte não pode entender o que faltou copiar como arquivo apagado.

#[path = "teste_depois_da_parada.rs"]
mod depois;

use super::teste_bisync::*;
use crate::state::AppState;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Quando parar a rodada.
#[derive(Clone, Copy, Debug)]
enum Momento {
    /// Tantos ms depois de começar (listagem dos dois lados).
    Ms(u64),
    /// Assim que o destino tiver tantos arquivos novos.
    Copiados(usize),
}
use Momento::{Copiados, Ms};

const PARADAS: [Momento; 24] = [
    Ms(20),
    Copiados(1),
    Copiados(40),
    Ms(60),
    Copiados(100),
    Copiados(150),
    Copiados(200),
    Ms(120),
    Copiados(250),
    Copiados(300),
    Copiados(350),
    Copiados(400),
    Ms(200),
    Copiados(450),
    Copiados(500),
    Copiados(550),
    Copiados(600),
    Copiados(650),
    Copiados(700),
    Copiados(750),
    Ms(300),
    Copiados(800),
    Copiados(850),
    Copiados(890),
];
const NOVOS: usize = 900;

fn nomes(dir: &Path) -> BTreeSet<String> {
    walk(dir)
        .into_iter()
        .map(|c| c.strip_prefix(dir).unwrap().to_string_lossy().into_owned())
        .collect()
}

async fn parar(state: &AppState, pela_pausa: bool) {
    let falhas = if pela_pausa {
        state.paused.store(true, Ordering::SeqCst);
        let falhas = super::stop_running_jobs(state).await;
        state.paused.store(false, Ordering::SeqCst);
        falhas
    } else {
        super::stop_profile_jobs(state, "p").await
    };
    assert_eq!(falhas, 0, "a parada precisa ser confirmada");
}

async fn comecar_e_parar(p: &PastaDaFila, momento: Momento, destino: &Path, pela_pausa: bool) {
    super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .expect("rodada");
    match momento {
        Ms(ms) => tokio::time::sleep(Duration::from_millis(ms)).await,
        Copiados(quantos) => {
            let inicio = std::time::Instant::now();
            while fs::read_dir(destino).map_or(0, Iterator::count) < quantos
                && inicio.elapsed() < Duration::from_secs(20)
            {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        }
    }
    parar(&p.state, pela_pausa).await;
}

/// Várias paradas na mesma pasta. Em cada uma: arquivos novos num dos lados, uma
/// exclusão de verdade antes da rodada e uma edição local depois da parada.
async fn paradas_nao_apagam(
    nome: &str,
    conta: fn(&str, &Path) -> String,
    novos_na_nuvem: bool,
    paradas: &[Momento],
) {
    let Some(p) = PastaDaFila::preparar_na_conta(nome, 1000, conta).await else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    let mut esperados = nomes(&p.local);
    let mut ruins = Vec::new();
    for (i, momento) in paradas.iter().copied().enumerate() {
        let (origem, destino) = if novos_na_nuvem {
            (&p.nuvem, &p.local)
        } else {
            (&p.local, &p.nuvem)
        };
        for n in 0..NOVOS {
            let novo = format!("n{i}/novo{n}.txt");
            escrever(origem, &novo, "novo");
            esperados.insert(novo);
        }
        let (apagado, editado) = (format!("a{i}.txt"), format!("a{}.txt", 500 + i));
        fs::remove_file(p.local.join(&apagado)).unwrap();
        esperados.remove(&apagado);

        comecar_e_parar(&p, momento, &destino.join(format!("n{i}")), i % 2 == 0).await;
        escrever(&p.local, &editado, "editado depois da parada");
        let erro = rodada_do_app(&p.state, "p", false).await;

        let na_lixeira = walk(&p.raiz.join("dados/lixeira")).len();
        let (aqui, la) = (nomes(&p.local), nomes(&p.nuvem));
        let ok = |dir: &Path| {
            fs::read_to_string(dir.join(&editado)).is_ok_and(|t| t == "editado depois da parada")
        };
        if !erro.is_empty()
            || na_lixeira > 0
            || aqui != esperados
            || la != esperados
            || !ok(&p.local)
            || !ok(&p.nuvem)
        {
            ruins.push(format!(
                "{momento:?}: erro {erro:?}, {na_lixeira} na lixeira, {} aqui e {} na nuvem de {}",
                aqui.len(),
                la.len(),
                esperados.len()
            ));
            // Segue do que restou, para contar todas as paradas ruins.
            let _ = rodada_do_app(&p.state, "p", true).await;
            esperados = nomes(&p.local);
            let _ = fs::remove_dir_all(p.raiz.join("dados/lixeira"));
        }
    }
    p.encerrar().await;
    assert!(ruins.is_empty(), "{ruins:#?}");
}

#[tokio::test]
async fn paradas_no_envio_nao_apagam_do_computador() {
    paradas_nao_apagam("paraenvio", conta_com_nome_proprio, false, &PARADAS).await;
}

#[tokio::test]
async fn paradas_no_download_nao_apagam_da_nuvem() {
    paradas_nao_apagam("parabaixa", conta_com_nome_proprio, true, &PARADAS).await;
}

/// `alias`: o nome das listas não é o que o app deriva. Só paradas durante a
/// cópia; as da listagem estão em `parada_na_listagem_sem_o_nome_espera_a_pessoa`.
#[tokio::test]
async fn paradas_com_nome_de_sessao_desconhecido_nao_apagam() {
    let na_copia: Vec<Momento> = PARADAS
        .into_iter()
        .filter(|momento| matches!(momento, Copiados(_)))
        .take(12)
        .collect();
    paradas_nao_apagam("paraalias", conta_de_teste, false, &na_copia).await;
}

/// Sem o nome, uma lista intocada ao lado da reserva não se distingue de uma nova
/// gravada com o relógio atrasado: nada é apagado, e a pasta espera a escolha.
#[tokio::test]
async fn parada_na_listagem_sem_o_nome_espera_a_pessoa() {
    let Some(p) = PastaDaFila::preparar_na_conta("paraduvida", 1000, conta_de_teste).await else {
        return;
    };
    // Uma rodada comum deixa a `-old`.
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    novos_no_computador(&p);
    comecar_e_parar(&p, Ms(0), &p.nuvem, true).await;
    let antes = nomes(&p.local);
    match super::start_profile_with(&p.state, "p", false, false, true).await {
        Err(erro) => assert_eq!(erro.code.as_deref(), Some(super::RESSINCRONIZAR_PENDENTE)),
        // A parada pode ter pegado a rodada já adiante, com uma reserva dela.
        Ok(_) => parar(&p.state, true).await,
    }
    assert_eq!(nomes(&p.local), antes);
    assert!(walk(&p.raiz.join("dados/lixeira")).is_empty());
    p.encerrar().await;
}

fn guarda(p: &PastaDaFila) -> std::path::PathBuf {
    p.raiz.join("dados/listas/p")
}

fn tem_copia(p: &PastaDaFila) -> bool {
    guarda(p).join("registro.json").is_file()
}

/// Pasta sincronizada com arquivos novos no computador e uma exclusão de
/// verdade, com a rodada parada no meio do envio.
async fn parada_no_meio(nome: &str, conta: fn(&str, &Path) -> String) -> Option<PastaDaFila> {
    for _ in 0..5 {
        let p = PastaDaFila::preparar_na_conta(nome, 1000, conta).await?;
        p.state.settings.lock().await.max_exclusoes = 0;
        assert!(!tem_copia(&p), "rodada que valeu não deixa cópia");
        novos_no_computador(&p);
        comecar_e_parar(&p, Copiados(150), &p.nuvem.join("n"), false).await;
        if tem_copia(&p) {
            return Some(p);
        }
        // Máquina ocupada: a rodada acabou antes da parada, e o resultado valeu.
        tudo_nos_dois_lados(&p);
        p.encerrar().await;
    }
    panic!("nenhuma parada pegou a rodada no meio");
}

fn novos_no_computador(p: &PastaDaFila) {
    for n in 0..NOVOS {
        escrever(&p.local, &format!("n/novo{n}.txt"), "novo");
    }
    fs::remove_file(p.local.join("a0.txt")).unwrap();
}

fn tudo_nos_dois_lados(p: &PastaDaFila) {
    let (aqui, la) = (nomes(&p.local), nomes(&p.nuvem));
    assert_eq!(aqui.len(), 999 + NOVOS);
    assert_eq!(aqui, la);
    assert!(!aqui.contains("a0.txt"), "a exclusão de verdade vale");
    assert!(walk(&p.raiz.join("dados/lixeira")).is_empty());
    assert!(!tem_copia(p));
}

/// Troca o estado do app por um novo sobre a mesma pasta de dados.
async fn reabrir(p: &mut PastaDaFila) {
    let pastas = p.state.profiles.lock().await.clone();
    p.state.save_profiles(&pastas).unwrap();
    let ajustes = p.state.settings.lock().await.clone();
    p.state.save_settings(&ajustes).unwrap();
    p.state.rclone.stop().await;
    p.state = AppState::load(p.raiz.join("dados"));
}

#[tokio::test]
async fn sair_no_meio_e_reabrir_nao_apaga() {
    let Some(mut p) = PastaDaFila::preparar_na_conta("parasai", 1000, conta_com_nome_proprio).await
    else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    novos_no_computador(&p);
    super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .expect("rodada");
    tokio::time::sleep(Duration::from_millis(100)).await;
    super::parar_ao_sair(&p.state).await;
    reabrir(&mut p).await;
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    tudo_nos_dois_lados(&p);
    p.encerrar().await;
}

/// O app cai sem parar nada: ninguém leu o fim da rodada.
#[tokio::test]
async fn queda_no_meio_e_reabrir_nao_apaga() {
    let Some(mut p) = PastaDaFila::preparar_na_conta("paracai", 1000, conta_com_nome_proprio).await
    else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    novos_no_computador(&p);
    super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .expect("rodada");
    tokio::time::sleep(Duration::from_millis(150)).await;
    reabrir(&mut p).await;
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    tudo_nos_dois_lados(&p);
    p.encerrar().await;
}

/// Nome de sessão desconhecido e fim não lido: nada é apagado, e a pasta espera
/// a escolha do usuário em vez de confiar na lista nova.
#[tokio::test]
async fn sem_saber_as_listas_a_pasta_espera_a_ressincronizacao() {
    let Some(mut p) = PastaDaFila::preparar_na_conta("paranao", 1000, conta_de_teste).await else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    novos_no_computador(&p);
    super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .expect("rodada");
    tokio::time::sleep(Duration::from_millis(150)).await;
    reabrir(&mut p).await;
    let erro = super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .map(|_| ())
        .unwrap_err();
    assert_eq!(erro.code.as_deref(), Some(super::RESSINCRONIZAR_PENDENTE));
    // Já no disco: reabrir de novo não esquece.
    reabrir(&mut p).await;
    assert!(p.state.profiles.lock().await[0].espera_ressincronizar());
    assert_eq!(nomes(&p.local).len(), 999 + NOVOS);
    p.encerrar().await;
}

/// Ressincronização sem listas anteriores, parada no meio: a seguinte também
/// ressincroniza, mesmo que nada mais a tivesse pedido.
#[tokio::test]
async fn ressincronizacao_sem_listas_parada_recomeca() {
    for (nome, conta) in [
        (
            "paraum",
            conta_com_nome_proprio as fn(&str, &Path) -> String,
        ),
        ("paraumalias", conta_de_teste),
    ] {
        let Some(p) = PastaDaFila::preparar_na_conta(nome, 1000, conta).await else {
            return;
        };
        for arquivo in walk(&super::pasta_das_listas(&p.state).await.unwrap()) {
            if arquivo.to_string_lossy().contains(nome) {
                fs::remove_file(arquivo).unwrap();
            }
        }
        for n in 0..NOVOS {
            escrever(&p.local, &format!("n/novo{n}.txt"), "novo");
        }
        super::start_profile_with(&p.state, "p", true, false, true)
            .await
            .expect("rodada");
        tokio::time::sleep(Duration::from_millis(120)).await;
        parar(&p.state, true).await;
        assert!(!p.state.profiles.lock().await[0].resync_needed);

        super::start_profile_with(&p.state, "p", false, false, true)
            .await
            .expect("rodada");
        let (job, record) = p.state.pending_jobs().await.remove(0);
        assert!(record.resync, "{nome}: não parte de listas parciais");
        while !crate::monitor::ler_tarefa(&p.state, job, record.geracao)
            .await
            .is_some_and(|r| r.finished)
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(nomes(&p.local), nomes(&p.nuvem));
        assert_eq!(nomes(&p.local).len(), 1000 + NOVOS);
        p.encerrar().await;
    }
}

/// Editada para outro caminho com a cópia pendente: ela não vale para o novo
/// par, que ressincroniza, e some.
#[tokio::test]
async fn copia_da_pasta_antiga_nao_vale_para_a_editada() {
    let Some(p) = parada_no_meio("paraedita", conta_com_nome_proprio).await else {
        return;
    };
    let nova = p.raiz.join("outra");
    escrever(&nova, "da-outra.txt", "o");
    let dir = super::pasta_das_listas(&p.state).await.unwrap();
    // O nome da raiz é único: os outros testes usam a mesma pasta de listas.
    let marca = p.raiz.file_name().unwrap().to_string_lossy().to_string();
    let foto = || -> Vec<_> {
        let mut listas: Vec<_> = walk(&dir)
            .into_iter()
            .filter(|c| c.to_string_lossy().contains(&marca))
            .filter(|c| !c.to_string_lossy().contains("_outra."))
            .map(|c| (c.clone(), fs::read(c).unwrap()))
            .collect();
        listas.sort();
        listas
    };
    let antes = foto();
    {
        // Sem a marca que `aplicar_edicao` põe: a cópia, sozinha, basta.
        let mut pastas = p.state.profiles.lock().await;
        pastas[0].local_path = nova.to_string_lossy().to_string();
    }
    let erro = super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .map(|_| ())
        .unwrap_err();
    assert_eq!(erro.code.as_deref(), Some(super::RESSINCRONIZAR_PENDENTE));
    assert!(!tem_copia(&p));
    assert_eq!(foto(), antes, "as listas do par antigo ficam como estavam");
    p.encerrar().await;
}

/// O limite de exclusões da rodada que retoma sai da lista restaurada.
#[tokio::test]
async fn limite_de_exclusoes_le_a_lista_restaurada() {
    let Some(p) = parada_no_meio("paralimite", conta_com_nome_proprio).await else {
        return;
    };
    // Os 1000 de antes, menos o que a parada apagou.
    let na_copia = walk(&guarda(&p))
        .into_iter()
        .find(|c| c.to_string_lossy().ends_with(".path1.lst"))
        .and_then(|c| crate::exclusoes::contar_itens_da_lista(&c));
    assert!(matches!(na_copia, Some(999 | 1000)));
    let pasta = p.state.profiles.lock().await[0].clone();
    assert!(
        super::listas::retomar_listas(&p.state, &pasta, false, false)
            .await
            .unwrap()
    );
    let itens = super::itens_da_lista_vigente(&p.state, &pasta.remote(), &pasta.local_path).await;
    assert_eq!(itens, na_copia);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    tudo_nos_dois_lados(&p);
    p.encerrar().await;
}

/// Como a 1.2.1 deixa a pasta ao se atualizar: sem nada em `<dados>/listas`.
async fn vindo_da_1_2_1(p: &mut PastaDaFila) {
    let _ = fs::remove_dir_all(p.raiz.join("dados/listas"));
    reabrir(p).await;
}

/// A 1.2.1 parou uma rodada para se atualizar e as listas ficaram dizendo que
/// tudo subiu. O estado é montado: rodada inteira e parte da nuvem retirada.
#[tokio::test]
async fn atualizacao_depois_de_parada_ruim_nao_apaga() {
    let Some(mut p) =
        PastaDaFila::preparar_na_conta("paravelha", 1000, conta_com_nome_proprio).await
    else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    novos_no_computador(&p);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    for n in 0..NOVOS / 2 {
        fs::remove_file(p.nuvem.join(format!("n/novo{n}.txt"))).unwrap();
    }
    vindo_da_1_2_1(&mut p).await;
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    tudo_nos_dois_lados(&p);
    p.encerrar().await;
}

/// O mesmo com o defeito de verdade: várias paradas sem a cópia da versão nova.
#[tokio::test]
async fn atualizacao_depois_de_paradas_reais_nao_apaga() {
    let Some(mut p) =
        PastaDaFila::preparar_na_conta("paravelhareal", 1000, conta_com_nome_proprio).await
    else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    for (i, quantos) in [40, 100, 150, 200, 300, 400, 500, 600, 700, 800]
        .into_iter()
        .enumerate()
    {
        // Sem mudanças: deixa a `-old`, como em toda pasta em uso.
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        for n in 0..NOVOS {
            escrever(&p.local, &format!("n{i}/novo{n}.txt"), "novo");
        }
        let destino = p.nuvem.join(format!("n{i}"));
        comecar_e_parar(&p, Copiados(quantos), &destino, true).await;
        vindo_da_1_2_1(&mut p).await;
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        assert!(
            walk(&p.raiz.join("dados/lixeira")).is_empty(),
            "parada com {quantos} copiados"
        );
        assert_eq!(nomes(&p.local).len(), 1000 + NOVOS * (i + 1));
        assert_eq!(nomes(&p.local), nomes(&p.nuvem));
    }
    p.encerrar().await;
}

/// Pasta em ordem vinda da 1.2.1: o que foi apagado com o app fechado sai da
/// nuvem, e só a primeira rodada parte das `-old`.
#[tokio::test]
async fn atualizacao_normal_aplica_exclusoes_e_depois_usa_as_listas() {
    let Some(mut p) =
        PastaDaFila::preparar_na_conta("paranormal", 50, conta_com_nome_proprio).await
    else {
        return;
    };
    escrever(&p.local, "ultimo.txt", "da última rodada da 1.2.1");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    vindo_da_1_2_1(&mut p).await;
    fs::remove_file(p.local.join("a5.txt")).unwrap();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(!p.nuvem.join("a5.txt").exists(), "a exclusão vale");
    assert_eq!(nomes(&p.local), nomes(&p.nuvem));

    // A `-old` não tem este arquivo: partindo dela, ele voltaria.
    reabrir(&mut p).await;
    fs::remove_file(p.local.join("ultimo.txt")).unwrap();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(!p.nuvem.join("ultimo.txt").exists());
    assert!(!p.local.join("ultimo.txt").exists());
    p.encerrar().await;
}

/// Um arquivo que já tinha subido e foi editado depois da parada: as duas
/// versões diferem, e a do computador não pode sumir.
#[tokio::test]
async fn edicao_depois_da_parada_nao_se_perde() {
    let Some(p) = parada_no_meio("paraeditado", conta_com_nome_proprio).await else {
        return;
    };
    let subiu = nomes(&p.nuvem)
        .into_iter()
        .find(|nome| nome.starts_with("n/novo"))
        .expect("algum arquivo novo subiu");
    escrever(&p.local, &subiu, "editado depois da parada");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    for lado in [&p.local, &p.nuvem] {
        assert!(
            walk(lado)
                .iter()
                .any(|c| fs::read_to_string(c).unwrap() == "editado depois da parada"),
            "{}",
            lado.display()
        );
    }
    assert!(walk(&p.raiz.join("dados/lixeira")).is_empty());
    p.encerrar().await;
}

/// A prévia depois de uma rodada parada mostra o que falta, e não exclusões nem
/// um conselho de ressincronizar; e a rodada seguinte faz isso mesmo.
#[tokio::test]
async fn previa_depois_da_parada_parte_das_listas_guardadas() {
    for (nome, conta) in [
        (
            "paraprevia",
            conta_com_nome_proprio as fn(&str, &Path) -> String,
        ),
        ("parapreviaalias", conta_de_teste),
    ] {
        let Some(p) = parada_no_meio(nome, conta).await else {
            return;
        };
        let subiram = nomes(&p.nuvem)
            .iter()
            .filter(|nome| nome.starts_with("n/"))
            .count();
        let apagar_la = usize::from(p.nuvem.join("a0.txt").exists());
        let previa = super::previa::prever(&p.state, "p").await.expect("prévia");
        assert!(!previa.ressincroniza && previa.barrada.is_none());
        assert_eq!(previa.enviar.quantos as usize, NOVOS - subiram, "{nome}");
        assert_eq!(previa.baixar.quantos, 0);
        assert_eq!(previa.apagar_aqui.quantos, 0);
        assert_eq!(previa.apagar_na_nuvem.quantos as usize, apagar_la);
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        tudo_nos_dois_lados(&p);
        p.encerrar().await;
    }
}

/// Na primeira rodada depois da 1.2.1, a prévia, o limite de exclusões e a rodada
/// partem da mesma lista, também quando o limite barra.
#[tokio::test]
async fn previa_depois_da_atualizacao_usa_a_base_da_rodada() {
    let Some(mut p) =
        PastaDaFila::preparar_na_conta("paravelhaprevia", 1000, conta_com_nome_proprio).await
    else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 100;
    novos_no_computador(&p);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    for n in 0..NOVOS / 2 {
        fs::remove_file(p.nuvem.join(format!("n/novo{n}.txt"))).unwrap();
    }
    p.apagar_do_computador(1..151);
    vindo_da_1_2_1(&mut p).await;

    let pasta = p.state.profiles.lock().await[0].clone();
    for _ in 0..2 {
        let previa = super::previa::prever(&p.state, "p").await.expect("prévia");
        assert_eq!(previa.enviar.quantos as usize, NOVOS / 2);
        assert_eq!(previa.apagar_aqui.quantos, 0);
        assert_eq!(previa.apagar_na_nuvem.quantos, 150);
        assert_eq!(previa.barrada.as_deref(), Some("exclusoes"));
        let itens =
            super::itens_da_lista_vigente(&p.state, &pasta.remote(), &pasta.local_path).await;
        // Os 1000 de antes da última rodada, menos o `a0.txt`, que ela apagou.
        assert_eq!(itens, Some(999));
    }
    assert_eq!(
        rodada_do_app(&p.state, "p", false).await,
        "too many deletes"
    );
    assert_eq!(rodada_do_app(&p.state, "p", true).await, "");
    assert_eq!(nomes(&p.local), nomes(&p.nuvem));
    assert_eq!(nomes(&p.local).len(), 849 + NOVOS);
    assert!(walk(&p.raiz.join("dados/lixeira")).is_empty());
    p.encerrar().await;
}

/// Queda, prévia aberta e só então a restauração: olhar a prévia não pode gastar a
/// cópia, nem mudar o que a rodada vai fazer.
#[tokio::test]
async fn previa_antes_de_restaurar_nao_apaga_o_restaurado() {
    let Some(mut p) =
        PastaDaFila::preparar_na_conta("previarest", 1000, conta_com_nome_proprio).await
    else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    for n in 0..300 {
        fs::remove_file(p.nuvem.join(format!("a{n}.txt"))).unwrap();
    }
    super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .expect("rodada");
    let lixeira = p.raiz.join("dados/lixeira");
    for _ in 0..2000 {
        if walk(&lixeira).len() == 300 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    reabrir(&mut p).await;
    for _ in 0..2 {
        super::previa::prever(&p.state, "p").await.expect("prévia");
        assert!(tem_copia(&p));
    }
    for item in walk(&lixeira) {
        let id = item.strip_prefix(&lixeira).unwrap().to_string_lossy();
        let destino = p.local.to_string_lossy().into_owned();
        super::files::restaurar_item(&p.state, id.into_owned(), destino)
            .await
            .expect("restaurar");
    }
    let previa = super::previa::prever(&p.state, "p").await.expect("prévia");
    assert_eq!(previa.apagar_aqui.quantos, 0);
    assert_eq!(previa.enviar.quantos, 300);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(nomes(&p.local).len(), 1000);
    assert_eq!(nomes(&p.local), nomes(&p.nuvem));
    assert!(!tem_copia(&p));
    p.encerrar().await;
}

/// Voltar à 1.2.1 e retornar: a marca é das listas que uma rodada desta versão
/// conferiu. Se outra versão as trocou, a primeira rodada volta a desconfiar.
#[tokio::test]
async fn listas_trocadas_por_outra_versao_nao_valem_pela_marca() {
    let conta = conta_com_nome_proprio;
    let Some(p) = PastaDaFila::preparar_na_conta("trocadas", 20, conta).await else {
        return;
    };
    escrever(&p.local, "outra.txt", "x");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(p.na_nuvem(), 21);
    // Uma rodada da 1.2.1, parada: as listas dizem que `mentira.txt` foi copiado, e
    // ele só está no computador.
    escrever(&p.local, "mentira.txt", "x");
    let data = fs::metadata(p.local.join("outra.txt")).unwrap().modified();
    let mentira = fs::File::options()
        .write(true)
        .open(p.local.join("mentira.txt"));
    mentira.unwrap().set_modified(data.unwrap()).unwrap();
    for (caminho, bytes) in guardar_listas_do_par(&p).await {
        let mut velha = caminho.clone().into_os_string();
        velha.push("-old");
        fs::write(velha, &bytes).unwrap();
        let texto = String::from_utf8(bytes).unwrap();
        let linha = texto.lines().find(|l| l.contains("\"outra.txt\"")).unwrap();
        let linha = linha.replace("outra.txt", "mentira.txt");
        fs::write(caminho, format!("{texto}{linha}\n")).unwrap();
    }
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(p.local.join("mentira.txt").exists(), "apagou o único");
    assert!(p.nuvem.join("mentira.txt").exists());

    // O que o próprio app tira das listas não as torna suspeitas: uma exclusão da
    // última rodada continua valendo.
    escrever(&p.local, "ultima.txt", "x");
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let pasta = p.state.profiles.lock().await[0].id.clone();
    let alvo = p.local.join("outra.txt");
    super::listas::esquecer_caminho(&p.state, &[pasta], &alvo).await;
    fs::remove_file(p.local.join("ultima.txt")).unwrap();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(!p.nuvem.join("ultima.txt").exists(), "a exclusão se perdeu");
    p.encerrar().await;
}

/// A pessoa mandou restaurar uma pasta barrada, e a pausa veio no meio: a rodada
/// seguinte termina de restaurar, em vez de apagar da nuvem o que faltou.
#[tokio::test]
async fn ressincronizacao_parada_continua_como_ressincronizacao() {
    let conta = conta_com_nome_proprio;
    for pela_queda in [false, true] {
        let Some(mut p) = PastaDaFila::preparar_na_conta("restaurar", 1000, conta).await else {
            return;
        };
        p.state.settings.lock().await.max_exclusoes = 0;
        p.apagar_do_computador(0..600);
        let erro = rodada_do_app(&p.state, "p", false).await;
        assert_eq!(erro, "too many deletes");
        super::start_profile(&p.state, "p", true).await.unwrap();
        while walk(&p.local).len() < 640 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        if pela_queda {
            reabrir(&mut p).await;
        } else {
            parar(&p.state, true).await;
        }
        let restaurados = walk(&p.local).len();
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        let resumo = format!("{restaurados} no meio, queda {pela_queda}");
        assert_eq!(
            (walk(&p.local).len(), p.na_nuvem()),
            (1000, 1000),
            "{resumo}"
        );
        // Terminada, as exclusões voltam a valer.
        p.apagar_do_computador(0..5);
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        assert_eq!(p.na_nuvem(), 995);
        p.encerrar().await;
    }
}

/// Resolver um conflito numa pasta que espera a confirmação de exclusões não começa
/// uma rodada: a escolha é da pessoa.
#[tokio::test]
async fn resolver_conflito_respeita_a_pasta_barrada() {
    let Some(p) = PastaDaFila::preparar("barradaconf", 10).await else {
        return;
    };
    p.state.profiles.lock().await[0].deletes_blocked = true;
    super::files::rodar_depois_de_resolver(&p.state, "p")
        .await
        .unwrap();
    assert!(p.state.pending_jobs().await.is_empty());
    p.state.profiles.lock().await[0].deletes_blocked = false;
    super::files::rodar_depois_de_resolver(&p.state, "p")
        .await
        .unwrap();
    assert_eq!(p.state.pending_jobs().await.len(), 1);
    p.encerrar().await;
}

/// Durante uma atualização o motor está parado para o arquivo dele ser trocado:
/// restaurar não o religa, e o arquivo sai das listas do mesmo jeito.
#[tokio::test]
async fn restaurar_durante_a_atualizacao_nao_religa_o_motor() {
    let conta = conta_com_nome_proprio;
    let Some(p) = PastaDaFila::preparar_na_conta("manutencao", 20, conta).await else {
        return;
    };
    let antigas = guardar_listas_do_par(&p).await;
    fs::remove_file(p.nuvem.join("a1.txt")).unwrap();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(!p.local.join("a1.txt").exists());
    // Como depois de uma rodada que falhou: as listas de antes voltaram ao lugar.
    for (caminho, bytes) in &antigas {
        fs::write(caminho, bytes).unwrap();
    }
    p.state.em_manutencao.store(true, Ordering::SeqCst);
    p.state.rclone.stop().await;
    let lixeira = p.raiz.join("dados/lixeira");
    let item = walk(&lixeira).pop().unwrap();
    let id = item.strip_prefix(&lixeira).unwrap().to_string_lossy();
    let destino = p.local.to_string_lossy().into_owned();
    super::files::restaurar_item(&p.state, id.into_owned(), destino)
        .await
        .expect("restaurar");
    assert!(!p.state.rclone.is_running().await, "religou o motor");

    // A atualização falhou e o app seguiu.
    p.state.em_manutencao.store(false, Ordering::SeqCst);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(p.local.join("a1.txt").exists(), "apagou o restaurado");
    assert!(p.nuvem.join("a1.txt").exists());
    p.encerrar().await;
}

/// As listas em uso do par, com o conteúdo.
async fn guardar_listas_do_par(p: &PastaDaFila) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let dir = super::pasta_das_listas(&p.state).await.unwrap();
    let pasta = p.state.profiles.lock().await[0].clone();
    super::nomes_possiveis_da_sessao(&pasta.remote(), &pasta.local_path)
        .into_iter()
        .flat_map(|sessao| ["path1", "path2"].map(|lado| format!("{sessao}.{lado}.lst")))
        .map(|nome| dir.join(nome))
        .filter_map(|caminho| Some((caminho.clone(), fs::read(caminho).ok()?)))
        .collect()
}

/// Uma exclusão chegou à nuvem, o app caiu antes de ler o fim, e a pessoa pôs o arquivo
/// de volta, com a mesma data, pela aba Arquivos: enviando, baixando de outra conta ou
/// copiando entre nuvens. A rodada seguinte não o apaga de novo.
#[tokio::test]
async fn o_que_a_pessoa_traz_de_volta_nao_e_apagado() {
    // O motor só conhece as contas que existiam quando subiu.
    let de_fora = pasta_temporaria("devoltab");
    let outra = conta_de_teste("devoltab", &de_fora);
    let conta = conta_com_nome_proprio;
    let Some(p) = PastaDaFila::preparar_na_conta("devolta", 30, conta).await else {
        return;
    };
    let guardados = p.raiz.join("base/guardados");
    for i in 0..30 {
        let nome = format!("a{i}.txt");
        escrever(&guardados.join("pasta"), &nome, "x");
        let data = fs::metadata(p.local.join(&nome)).unwrap().modified();
        let copia = guardados.join("pasta").join(&nome);
        let copia = fs::File::options().write(true).open(copia).unwrap();
        copia.set_modified(data.unwrap()).unwrap();
    }
    let data = fs::metadata(p.local.join("a2.txt")).unwrap().modified();
    escrever(&de_fora, "a2.txt", "x");
    let copia = fs::File::options().write(true).open(de_fora.join("a2.txt"));
    copia.unwrap().set_modified(data.unwrap()).unwrap();
    let antigas = guardar_listas_do_par(&p).await;
    for i in 0..10 {
        fs::remove_file(p.local.join(format!("a{i}.txt"))).unwrap();
    }
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert_eq!(p.na_nuvem(), 20);
    // As listas de antes, como depois da queda.
    for (caminho, bytes) in &antigas {
        fs::write(caminho, bytes).unwrap();
    }
    let conta = p.state.profiles.lock().await[0].account.clone();
    let caminho = |nome: &str| guardados.join("pasta").join(nome);
    let texto = |c: std::path::PathBuf| c.to_string_lossy().into_owned();

    super::files::enviar(&p.state, &conta, "nuvem", &texto(caminho("a0.txt")), None)
        .await
        .unwrap();
    super::files::baixar(
        &p.state,
        &conta,
        "guardados/pasta/a1.txt",
        &texto(p.local.clone()),
    )
    .await
    .unwrap();
    let lugar = |conta: &str, caminho: &str| super::entre_nuvens::Local {
        conta: conta.into(),
        caminho: caminho.into(),
    };
    let pedido = super::entre_nuvens::Pedido {
        origem: lugar(&outra, "a2.txt"),
        destino: lugar(&conta, "nuvem"),
        provedor_origem: "drive".into(),
        provedor_destino: "drive".into(),
    };
    let (aviso, admitida) = tokio::sync::oneshot::channel();
    let copia = super::entre_nuvens::copiar(&p.state, &pedido, aviso).await;
    admitida.await.unwrap().expect("recusada");
    assert_eq!(copia.unwrap().erro, None);
    // Só o que veio saiu das listas: a4.txt ainda não foi trazido.
    let listas = guardar_listas_do_par(&p).await;
    let tem = |nome: &str| {
        let nome = format!("\"{nome}\"");
        listas
            .iter()
            .any(|(_, l)| String::from_utf8_lossy(l).contains(&nome))
    };
    let agora = ["a0.txt", "a1.txt", "a2.txt", "a4.txt"].map(tem);
    assert_eq!(agora, [false, false, false, true]);
    // Uma pasta inteira por cima da sincronizada, com arquivos que já estão lá.
    fs::rename(guardados.join("pasta"), guardados.join("nuvem")).unwrap();
    fs::remove_file(guardados.join("nuvem/a3.txt")).unwrap();
    // Trocado de propósito: não pode virar conflito.
    escrever(&guardados.join("nuvem"), "a20.txt", "versão nova enviada");
    super::files::enviar(
        &p.state,
        &conta,
        "",
        &texto(guardados.join("nuvem")),
        Some(true),
    )
    .await
    .unwrap();

    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let esperados: BTreeSet<String> = (0..30)
        .filter(|i| *i != 3)
        .map(|i| format!("a{i}.txt"))
        .collect();
    assert_eq!(nomes(&p.local), esperados);
    assert_eq!(nomes(&p.nuvem), esperados);
    let trocado = fs::read_to_string(p.local.join("a20.txt")).unwrap();
    assert_eq!(trocado, "versão nova enviada");
    let _ = fs::remove_dir_all(&de_fora);
    p.encerrar().await;
}

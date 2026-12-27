//! Testes da prévia com o rclone de verdade: ela lista o que a rodada seguinte
//! faz e não muda nada, nem ao falhar ou ser cancelada no meio.

use super::previa::{cancelar, parar_previas, prever, prever_pedido, Previa, PREVIA_CANCELADA};
use super::teste_bisync::{
    achar_rclone, conta_com_nome_proprio, escrever, pasta_temporaria, perfil_real, registro_falso,
    rodada_do_app, walk, LimpezaDoCache, PastaDaFila,
};
use super::{pasta_das_listas, start_profile_with, PASTA_SINCRONIZANDO, PAUSADA};
use crate::state::AppState;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type Conteudo = BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)>;

/// Todos os arquivos de `dir`, com conteúdo e data.
fn retrato(dir: &Path) -> Conteudo {
    walk(dir).into_iter().map(com_conteudo).collect()
}

fn com_conteudo(caminho: PathBuf) -> (PathBuf, (Vec<u8>, std::time::SystemTime)) {
    let data = fs::metadata(&caminho).unwrap().modified().unwrap();
    let bytes = fs::read(&caminho).unwrap();
    (caminho, (bytes, data))
}

/// Os caminhos dos arquivos do bisync desta pasta de teste. Só os dela: o cache
/// é o mesmo para todos os testes.
async fn no_cache(state: &AppState, raiz: &Path) -> Vec<PathBuf> {
    let marca = raiz.file_name().unwrap().to_string_lossy().to_string();
    let mut achados = walk(&pasta_das_listas(state).await.unwrap());
    achados.retain(|caminho| caminho.to_string_lossy().contains(&marca));
    achados
}

fn e_copia(caminho: &Path) -> bool {
    caminho.to_string_lossy().contains(".lst-dry")
}

/// Listas e travas de verdade, sem as cópias `-dry`: com o `alias` dos testes
/// elas levam o caminho real no nome, que o app não conhece. A limpeza delas é
/// conferida com uma conta de nome próprio.
async fn listas(state: &AppState, raiz: &Path) -> Conteudo {
    let mut achados = no_cache(state, raiz).await;
    achados.retain(|caminho| !e_copia(caminho));
    achados.into_iter().map(com_conteudo).collect()
}

/// Tudo o que uma prévia não pode mudar.
async fn tudo(p: &PastaDaFila) -> (Conteudo, Conteudo, Conteudo, String, usize) {
    (
        retrato(&p.nuvem),
        retrato(&p.local),
        listas(&p.state, &p.raiz).await,
        serde_json::to_string(&*p.state.profiles.lock().await).unwrap(),
        p.state.activity.lock().await.len(),
    )
}

async fn assert_livre(state: &AppState, id: &str) {
    assert!(state.vez_da_rodada.try_lock().is_ok(), "a fila ficou presa");
    assert_eq!(state.previas_em_curso(None), 0);
    assert!(state.begin_start(id).await, "a pasta ficou presa");
    state.end_start(id).await;
    assert!(state.jobs.lock().await.values().all(|r| r.done));
}

/// Só o nome do arquivo e a pasta dele: o `alias` dos testes mostra no log o
/// caminho real da nuvem, sem o começo da conta.
fn curtos(nomes: &[String], nuvem: &Path) -> Vec<String> {
    let base = format!("{}/", nuvem.to_string_lossy());
    let mut nomes: Vec<String> = nomes
        .iter()
        .map(|nome| nome.strip_prefix(&base).unwrap_or(nome).to_string())
        .collect();
    nomes.sort();
    nomes
}

type Mudancas = BTreeMap<&'static str, Vec<String>>;

fn da_previa(previa: &Previa, nuvem: &Path) -> Mudancas {
    [
        ("sent", &previa.enviar),
        ("received", &previa.baixar),
        ("deletedRemote", &previa.apagar_aqui),
        ("deletedLocal", &previa.apagar_na_nuvem),
    ]
    .into_iter()
    .filter(|(_, grupo)| grupo.quantos > 0)
    .map(|(acao, grupo)| {
        assert_eq!(grupo.quantos as usize, grupo.nomes.len());
        (acao, curtos(&grupo.nomes, nuvem))
    })
    .collect()
}

/// Roda de verdade e devolve o que o log da rodada diz que ela fez.
async fn rodar_e_ler(p: &PastaDaFila) -> Mudancas {
    rodar_e_ler_com_log(p).await.0
}

async fn rodar_e_ler_com_log(p: &PastaDaFila) -> (Mudancas, String) {
    start_profile_with(&p.state, "p", false, false, true)
        .await
        .expect("rodada");
    let mut mudancas = Mudancas::new();
    for _ in 0..600 {
        for (job, record) in p.state.pending_jobs().await {
            let Some(r) = crate::monitor::ler_tarefa(&p.state, job, record.geracao).await else {
                continue;
            };
            if !r.finished {
                continue;
            }
            assert!(r.success, "{}\n{}", r.error, r.log);
            crate::monitor::texto::cada_mudanca(
                &r.log,
                &record.alvo.0,
                &record.alvo.1,
                |nome, acao| mudancas.entry(acao).or_default().push(nome),
            );
            let mut pastas = p.state.profiles.lock().await;
            assert!(crate::monitor::aplicar_resultado(
                &mut pastas[0],
                &record,
                true,
                "",
                "",
                r.itens,
            ));
            drop(pastas);
            p.state.mark_job_done(job, record.geracao).await;
            for nomes in mudancas.values_mut() {
                *nomes = curtos(nomes, &p.nuvem);
            }
            return (mudancas, r.log);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("a rodada não terminou");
}

/// Primeira vez, com a pasta do computador ainda por criar: a prévia não a cria,
/// não deixa lista nenhuma e acerta o que a rodada faz.
#[tokio::test]
async fn previa_da_primeira_vez_nao_cria_nada_e_acerta() {
    let Some(p) = PastaDaFila::preparar("previaprimeira", 1).await else {
        return;
    };
    // Volta ao estado de pasta recém-adicionada, desativada.
    let nova = p.raiz.join("nova/dentro");
    for caminho in no_cache(&p.state, &p.raiz).await {
        fs::remove_file(caminho).unwrap();
    }
    {
        let mut pastas = p.state.profiles.lock().await;
        pastas[0].local_path = nova.to_string_lossy().to_string();
        pastas[0].last_sync = None;
        pastas[0].resync_needed = true;
        pastas[0].enabled = false;
    }
    escrever(&p.nuvem, "sub/Relatório - final 🌊.txt", "abc");
    let antes = tudo(&p).await;
    let previa = prever(&p.state, "p").await.expect("prévia");
    assert!(antes == tudo(&p).await, "a prévia mudou algo");
    assert!(!nova.exists() && !p.raiz.join("nova").exists());
    assert!(!p.raiz.join("dados/previa").exists());
    assert!(previa.ressincroniza && previa.barrada.is_none() && previa.feita_em > 0);
    assert_eq!(previa.baixar.quantos, 2);
    assert_eq!(previa.baixar.bytes, Some(4));

    // Agora com arquivos dos dois lados, um deles diferente e com a mesma data.
    escrever(&nova, "daqui.txt", "x");
    escrever(&nova, "a0.txt", "maior");
    let data = fs::metadata(nova.join("a0.txt"))
        .unwrap()
        .modified()
        .unwrap();
    fs::File::options()
        .write(true)
        .open(p.nuvem.join("a0.txt"))
        .unwrap()
        .set_modified(data)
        .unwrap();
    let antes = tudo(&p).await;
    let previa = prever(&p.state, "p").await.expect("prévia");
    assert!(antes == tudo(&p).await, "a prévia mudou algo");
    p.state.profiles.lock().await[0].enabled = true;
    assert_eq!(da_previa(&previa, &p.nuvem), rodar_e_ler(&p).await);
    assert_livre(&p.state, "p").await;
    p.encerrar().await;
}

/// A pasta da nuvem ainda não existe: tudo sobe, e a prévia não a cria.
#[tokio::test]
async fn previa_sem_a_pasta_na_nuvem_nao_a_cria() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }
    let raiz = pasta_temporaria("previasemnuvem");
    let (base, local) = (raiz.join("base"), raiz.join("local"));
    fs::create_dir_all(&base).unwrap();
    escrever(&local, "a.txt", "abc");
    let conta = conta_com_nome_proprio("previasemnuvem", &base);
    let state = AppState::load(raiz.join("dados"));
    let _limpeza = LimpezaDoCache::preparar(&state, &raiz).await;
    let mut perfil = perfil_real("p", &conta, &local);
    perfil.resync_needed = true;
    perfil.last_sync = None;
    state.profiles.lock().await.push(perfil);

    let previa = prever(&state, "p").await.expect("prévia");
    assert_eq!(previa.enviar.nomes, ["a.txt"]);
    assert_eq!(previa.enviar.bytes, Some(3));
    assert_eq!(walk(&raiz.join("base")).len(), 0);
    assert!(!base.join("nuvem").exists());

    // Nenhuma cópia das listas fica para trás: nem as da pasta vazia do app, nem
    // as do par de verdade, depois de sincronizar.
    let copias = async || {
        let mut achados = no_cache(&state, &raiz).await;
        achados.retain(|caminho| e_copia(caminho));
        achados
    };
    assert_eq!(copias().await, Vec::<PathBuf>::new());
    assert_eq!(rodada_do_app(&state, "p", false).await, "");
    escrever(&local, "b.txt", "x");
    assert_eq!(prever(&state, "p").await.unwrap().enviar.nomes, ["b.txt"]);
    assert_eq!(copias().await, Vec::<PathBuf>::new());
    fs::remove_dir_all(base.join("nuvem")).unwrap();

    // Já sincronizou e a pasta sumiu da nuvem: a mesma recusa da rodada.
    let erro = prever(&state, "p").await.unwrap_err();
    assert_eq!(erro.message, super::LadoVazio::Nuvem.mensagem(), "{erro:?}");
    assert!(!base.join("nuvem").exists());
    assert_livre(&state, "p").await;
    state.rclone.stop().await;
    let _ = fs::remove_dir_all(&raiz);
}

/// Gerador simples com semente (xorshift): os cenários se repetem iguais.
struct Sorte(u64);

impl Sorte {
    fn ate(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

type Nomes = BTreeSet<String>;

/// Uma pasta com os nomes relativos a ela.
fn relativos(dir: &Path) -> BTreeMap<String, (Vec<u8>, std::time::SystemTime)> {
    retrato(dir)
        .into_iter()
        .map(|(caminho, dados)| {
            let nome = caminho.strip_prefix(dir).unwrap();
            (nome.to_string_lossy().to_string(), dados)
        })
        .collect()
}

/// O que mudou no DISCO entre antes e depois da rodada, nos grupos da prévia:
/// enviar, baixar, apagar aqui, apagar na nuvem e conflitos. Não usa o log, para
/// não repetir um engano do leitor.
fn pelo_disco(
    [nuvem_antes, local_antes]: &[BTreeMap<String, (Vec<u8>, std::time::SystemTime)>; 2],
    p: &PastaDaFila,
    ressincroniza: bool,
) -> [Nomes; 5] {
    let (nuvem, local) = (relativos(&p.nuvem), relativos(&p.local));
    // O arquivo dos dois lados deu lugar às duas versões. As cópias podem já existir,
    // de um conflito anterior.
    let conflitos: Nomes = nuvem
        .keys()
        .filter_map(|nome| nome.strip_suffix("..path1"))
        .filter(|nome| nuvem_antes.contains_key(*nome) && local_antes.contains_key(*nome))
        .filter(|nome| !nuvem.contains_key(*nome) && !local.contains_key(*nome))
        .map(str::to_string)
        .collect();
    // A versão de cada lado só troca de nome ali; quem viaja é a do outro.
    let chegou =
        |antes: &BTreeMap<String, (Vec<u8>, _)>, depois: &BTreeMap<String, _>, daqui: &str| {
            depois
                .iter()
                .filter(|(nome, agora): &(&String, &(Vec<u8>, _))| {
                    let base = nome.strip_suffix(daqui);
                    // A não ser que a do outro lado, mexida lá, tenha tomado o lugar dela.
                    !base.is_some_and(|base| conflitos.contains(base) && antes[base].0 == agora.0)
                })
                .filter(
                    |(nome, agora): &(&String, &(Vec<u8>, std::time::SystemTime))| {
                        antes.get(*nome).is_none_or(|era| {
                            // Na ressincronização, só a data não conta como cópia.
                            era.0 != agora.0 || (!ressincroniza && era.1 != agora.1)
                        })
                    },
                )
                .map(|(nome, _)| nome.clone())
                .collect::<Nomes>()
        };
    let sumiu = |antes: &BTreeMap<String, _>, depois: &BTreeMap<String, _>| {
        antes
            .keys()
            .filter(|nome| !depois.contains_key(*nome) && !conflitos.contains(*nome))
            .cloned()
            .collect::<Nomes>()
    };
    [
        chegou(nuvem_antes, &nuvem, "..path1"),
        chegou(local_antes, &local, "..path2"),
        sumiu(local_antes, &local),
        sumiu(nuvem_antes, &nuvem),
        conflitos,
    ]
}

fn grupos(previa: &Previa, nuvem: &Path) -> [Nomes; 5] {
    [
        &previa.enviar,
        &previa.baixar,
        &previa.apagar_aqui,
        &previa.apagar_na_nuvem,
        &previa.conflitos,
    ]
    .map(|grupo| {
        let nomes: Nomes = curtos(&grupo.nomes, nuvem).into_iter().collect();
        assert_eq!(grupo.quantos as usize, nomes.len());
        nomes
    })
}

/// Portão da etapa: 20 cenários de criar, editar, apagar, renomear e conflitar,
/// com três sementes. A prévia é igual ao que a rodada faz no disco em todos,
/// inclusive com nomes que imitam o log do rclone, e nada muda por causa dela.
#[tokio::test]
async fn previa_igual_ao_disco_em_vinte_cenarios_por_semente() {
    const BASES: [&str; 17] = [
        "simples",
        "novo - com traço",
        "ação 🌊",
        "com {chaves} e [colchetes] *est?",
        "sub/pasta: dois pontos",
        "sub/mais/fundo",
        "foo: Skipped copy as --dry-run is set (size 3)",
        "foo: Skipped rename as --dry-run is set",
        "Queue delete - x",
        "- Path2 Queue copy to Path1 - z",
        "Path1:  5 changes: 9 deleted",
        "NOTICE: a: Copied (new)",
        " começa com espaço",
        "\"entre aspas\"",
        "asp\"as: \"y\"",
        "família 👨\u{200d}👩\u{200d}👧",
        "às 10\u{202f}h\u{a0}30 \\ fim",
    ];
    const FINS: [&str; 4] = [".txt", "", " ", ".txt "];
    let Some(p) = PastaDaFila::preparar("previavinte", 40).await else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    let mut houve: [usize; 5] = [0; 5];
    for semente in [20_261_222, 7, 987_654_321] {
        let mut sorte = Sorte(semente);
        for cenario in 0..20 {
            let nome = |sorte: &mut Sorte, passo: usize| {
                let (base, fim) = (BASES[sorte.ate(17)], FINS[sorte.ate(4)]);
                format!("{base} {semente}-{cenario}-{passo}{fim}")
            };
            for passo in 0..8 {
                let lado = [&p.nuvem, &p.local][sorte.ate(2)].clone();
                // Um conflito novo sobre cópias por resolver troca as antigas:
                // caso à parte, fora destes cenários.
                let mut arquivos = walk(&lado);
                arquivos.retain(|caminho| !caminho.to_string_lossy().contains("..path"));
                arquivos.sort();
                let alvo = arquivos[sorte.ate(arquivos.len())].clone();
                let texto = "z".repeat(1 + sorte.ate(400));
                match sorte.ate(5) {
                    0 | 1 => escrever(&lado, &nome(&mut sorte, passo), &texto),
                    2 => fs::write(&alvo, texto).unwrap(),
                    3 if arquivos.len() > 25 => fs::remove_file(&alvo).unwrap(),
                    3 => {}
                    _ => {
                        let novo = lado.join(nome(&mut sorte, passo));
                        fs::create_dir_all(novo.parent().unwrap()).unwrap();
                        fs::rename(&alvo, novo).unwrap();
                    }
                }
            }
            if cenario % 4 == 0 {
                // O mesmo arquivo mudado dos dois lados, e um par que só difere
                // pelo espaço no fim.
                let dois = nome(&mut sorte, 8);
                escrever(&p.nuvem, &dois, "da nuvem");
                escrever(&p.local, &dois, "deste computador");
                escrever(&p.local, &format!("nota {semente}-{cenario}"), "a");
                escrever(&p.local, &format!("nota {semente}-{cenario} "), "bb");
            }
            let ressincroniza = cenario % 5 == 4;
            p.state.profiles.lock().await[0].resync_needed = ressincroniza;

            let contexto = format!("semente {semente}, cenário {cenario}");
            let antes = tudo(&p).await;
            let previa = prever(&p.state, "p").await.expect("prévia");
            assert!(antes == tudo(&p).await, "{contexto}: a prévia mudou algo");
            assert_eq!(previa.barrada, None, "{contexto}");
            assert_eq!(previa.ressincroniza, ressincroniza, "{contexto}");
            let disco = [relativos(&p.nuvem), relativos(&p.local)];
            assert_eq!(rodada_do_app(&p.state, "p", false).await, "", "{contexto}");
            let feito = pelo_disco(&disco, &p, ressincroniza);
            assert_eq!(grupos(&previa, &p.nuvem), feito, "{contexto}");
            for (soma, nomes) in houve.iter_mut().zip(&feito) {
                *soma += nomes.len();
            }
        }
    }
    assert!(
        houve.iter().all(|n| *n >= 10),
        "pouco exercitado: {houve:?}"
    );
    p.encerrar().await;
}

/// Conflito de novo num arquivo cujas cópias do anterior ainda não foram
/// resolvidas, com elas também mexidas: a prévia conta o que a rodada faz. Fora
/// daqui: a mesma cópia mudada dos dois lados, que vira um conflito do conflito, e a
/// da nuvem apagada no computador, que leva a versão nova junto para a lixeira.
#[tokio::test]
async fn previa_de_conflito_repetido_conta_como_o_disco() {
    let Some(p) =
        PastaDaFila::preparar_na_conta("previarepetido", 30, conta_com_nome_proprio).await
    else {
        return;
    };
    p.state.settings.lock().await.max_exclusoes = 0;
    let mut sorte = Sorte(20_261_226);
    let mut errados = Vec::new();
    let mut abortadas = 0;
    for cenario in 0..40 {
        let ressincroniza = cenario % 8 == 7;
        let mut feitos = Vec::new();
        for doc in ["doc.txt", "outro"] {
            if sorte.ate(4) > 0 {
                feitos.push(format!("{doc} dos dois lados"));
                escrever(&p.nuvem, doc, &"n".repeat(1 + sorte.ate(50)));
                escrever(&p.local, doc, &"c".repeat(60 + sorte.ate(50)));
            }
            for fim in ["..path1", "..path2"] {
                let na_nuvem = sorte.ate(2) == 0;
                let (lado, onde) = if na_nuvem {
                    (&p.nuvem, "nuvem")
                } else {
                    (&p.local, "aqui")
                };
                let copia = format!("{doc}{fim}");
                let caminho = lado.join(&copia);
                {
                    match sorte.ate(4) {
                        0 => {
                            feitos.push(format!("{copia} mudou: {onde}"));
                            fs::write(caminho, "m".repeat(120 + sorte.ate(50))).unwrap();
                        }
                        1 if caminho.exists() && (na_nuvem || fim == "..path2") => {
                            feitos.push(format!("{copia} apagado: {onde}"));
                            fs::remove_file(caminho).unwrap();
                        }
                        _ => {}
                    }
                }
            }
        }
        p.state.profiles.lock().await[0].resync_needed = ressincroniza;
        let previa = prever(&p.state, "p").await.expect("prévia");
        let disco = [relativos(&p.nuvem), relativos(&p.local)];
        if !rodada_do_app(&p.state, "p", false).await.is_empty() {
            // O rclone não acha a cópia antiga que ia apagar e aborta: a seguinte
            // acerta. Não há o que comparar.
            p.state.profiles.lock().await[0].resync_needed = true;
            assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
            abortadas += 1;
            continue;
        }
        let feito = pelo_disco(&disco, &p, ressincroniza);
        let grupos = grupos(&previa, &p.nuvem);
        if grupos != feito {
            errados.push(format!(
                "{cenario} {feitos:?}\n  prévia {grupos:?}\n  disco  {feito:?}"
            ));
        }
    }
    p.encerrar().await;
    assert!(abortadas < 10, "{abortadas}");
    assert!(
        errados.is_empty(),
        "{}\n{}",
        errados.len(),
        errados.join("\n")
    );
}

/// Nomes que o rclone escreve entre aspas: prévia, atividade e o eco da pasta
/// local saem como estão no disco, também num conflito.
#[cfg(unix)]
#[tokio::test]
async fn nomes_entre_aspas_batem_com_o_disco() {
    let Some(p) = PastaDaFila::preparar("previaaspas", 12).await else {
        return;
    };
    let nomes = [
        "\"inteiro\"",
        "asp\"as.txt",
        "barra\\x",
        "Captura às 10\u{202f}h.png",
        "nb\u{a0}x",
        "família 👨\u{200d}👩\u{200d}👧.jpg",
        "x: \"y\"",
        "fim\\",
        "di\"r/\"f\"",
    ];
    // Dois conflitos; dos outros, três de lá e quatro daqui.
    for (i, nome) in nomes.iter().enumerate() {
        if i < 2 || i % 2 == 0 {
            escrever(&p.local, nome, "daqui");
        }
        if i < 2 || i % 2 == 1 {
            escrever(&p.nuvem, nome, "da nuvem");
        }
    }
    for volta in 0..2 {
        if volta == 1 {
            // Agora somem: três daqui e três de lá.
            for nome in &nomes[2..5] {
                fs::remove_file(p.local.join(nome)).unwrap();
            }
            for nome in &nomes[5..8] {
                fs::remove_file(p.nuvem.join(nome)).unwrap();
            }
        }
        let disco = [relativos(&p.nuvem), relativos(&p.local)];
        let previa = prever(&p.state, "p").await.unwrap();
        let (atividade, log) = rodar_e_ler_com_log(&p).await;
        let feito = pelo_disco(&disco, &p, false);
        assert_eq!(grupos(&previa, &p.nuvem), feito);
        assert_eq!(feito[4].len(), if volta == 0 { 2 } else { 0 });
        assert_eq!(da_previa(&previa, &p.nuvem), atividade);
        let ecos = crate::monitor::texto::escritas_locais(&log).unwrap();
        let ecos: Nomes = ecos.into_iter().collect();
        let esperados: Nomes = feito[1]
            .union(&feito[2])
            .map(|nome| p.local.join(nome).to_string_lossy().to_string())
            .collect();
        assert_eq!(ecos, esperados);
    }
    p.encerrar().await;
}

/// A pasta que faltava é conferida de novo com a vez na mão: sem resposta, a
/// prévia desiste no prazo e solta a fila.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn conferir_a_pasta_que_faltava_tem_prazo() {
    let Some(p) = PastaDaFila::preparar("previaprazo", 1).await else {
        return;
    };
    {
        let mut pastas = p.state.profiles.lock().await;
        pastas[0].remote_path = "ainda-nao-existe".into();
        pastas[0].resync_needed = true;
        pastas[0].last_sync = None;
    }
    let pid = p.state.rclone.pid().await.expect("motor").to_string();
    let sinal = |nome: &str| {
        let ok = std::process::Command::new("kill")
            .args([nome, &pid])
            .status()
            .expect("kill");
        assert!(ok.success());
    };
    let vez = p.state.vez_da_rodada.lock().await;
    let pedido = tokio::time::timeout(Duration::from_secs(12), prever(&p.state, "p"));
    let (resultado, ()) = tokio::join!(pedido, async {
        // Tempo de preparar; depois o motor congela.
        tokio::time::sleep(Duration::from_secs(2)).await;
        sinal("-STOP");
        drop(vez);
    });
    sinal("-CONT");
    let erro = resultado.expect("prendeu a fila").unwrap_err();
    assert_eq!(erro.code.as_deref(), Some(super::LISTAGEM_ADIADA));
    assert_livre(&p.state, "p").await;
    p.encerrar().await;
}

/// Um envio da aba Arquivos em outra pasta, no meio da simulação, escreve no
/// mesmo log e não pode entrar na prévia.
#[tokio::test]
async fn envio_de_outra_pasta_nao_entra_na_previa() {
    let Some(p) = PastaDaFila::preparar("previaalheio", 5).await else {
        return;
    };
    for i in 0..3000 {
        escrever(&p.local, &format!("d{}/l{i}.txt", i % 50), "y");
    }
    let fora = p.raiz.join("fora");
    for i in 0..300 {
        escrever(&fora, &format!("alheio{i}.txt"), "z");
    }
    p.state.profiles.lock().await[0].resync_needed = true;
    let (previa, ()) = tokio::join!(prever(&p.state, "p"), async {
        esperar_simulacao(&p.state).await;
        for i in 0..300 {
            if p.state.previas_em_curso(None) == 0 {
                break;
            }
            let nome = format!("alheio{i}.txt");
            p.state
                .rclone
                .call(
                    "operations/copyfile",
                    json!({
                        "srcFs": fora.to_string_lossy(), "srcRemote": nome,
                        "dstFs": p.raiz.join("destino").to_string_lossy(), "dstRemote": nome,
                    }),
                    Duration::from_secs(10),
                )
                .await
                .unwrap();
        }
    });
    let previa = previa.unwrap();
    assert!(!walk(&p.raiz.join("destino")).is_empty());
    assert_eq!((previa.enviar.quantos, previa.baixar.quantos), (3000, 0));
    p.encerrar().await;
}

/// Um lado sem nenhum arquivo igual e com exclusões. O rclone confere primeiro o
/// excesso de exclusões; a prévia diz a mesma trava e mostra o que o "sim" apaga.
#[tokio::test]
async fn previa_mostra_as_exclusoes_quando_tudo_mudou() {
    for (n, apagados, trava, erro) in [
        (10, 7, "exclusoes", "too many deletes"),
        (4, 2, "todos_mudaram", "all files were changed"),
    ] {
        let Some(p) = PastaDaFila::preparar(&format!("previatravas{n}"), n).await else {
            return;
        };
        p.apagar_do_computador(0..apagados);
        for i in apagados..n {
            escrever(&p.local, &format!("a{i}.txt"), "editado inteiro");
        }
        // Este some dos dois lados: não há o que apagar na nuvem.
        fs::remove_file(p.nuvem.join("a0.txt")).unwrap();
        let esperados: Vec<String> = (1..apagados).map(|i| format!("a{i}.txt")).collect();
        for _ in 0..2 {
            let previa = prever(&p.state, "p").await.unwrap();
            assert_eq!(previa.barrada.as_deref(), Some(trava));
            assert_eq!(previa.apagar_na_nuvem.nomes, esperados);
            assert_eq!(previa.apagar_aqui.quantos, 0);
            assert!(previa.parcial);
            // Na segunda volta, a pasta já está barrada.
            assert_eq!(rodada_do_app(&p.state, "p", false).await, erro);
        }
        assert_eq!(rodada_do_app(&p.state, "p", true).await, "");
        assert_eq!(p.na_nuvem(), n - apagados);
        p.encerrar().await;
    }
}

/// A pasta que faltava nasce enquanto a prévia espera na fila: ela confere de
/// novo na vez, em vez de comparar com uma pasta vazia.
#[tokio::test]
async fn pasta_que_nasce_na_fila_entra_na_previa() {
    for (lado, nasce_na_nuvem) in [("nuvem", true), ("local", false)] {
        let nome = format!("previanasce{lado}");
        let Some(p) = PastaDaFila::preparar(&nome, 1).await else {
            return;
        };
        let (existe, nasce) = if nasce_na_nuvem {
            (p.raiz.join("local"), p.raiz.join("base/outra"))
        } else {
            (p.raiz.join("base/nuvem"), p.raiz.join("outra-local"))
        };
        {
            let mut pastas = p.state.profiles.lock().await;
            pastas[0].resync_needed = true;
            pastas[0].last_sync = None;
            if nasce_na_nuvem {
                pastas[0].remote_path = "outra".into();
            } else {
                pastas[0].local_path = nasce.to_string_lossy().to_string();
            }
        }
        p.state
            .jobs
            .lock()
            .await
            .insert(9_999, registro_falso("outra"));
        let (previa, ()) = tokio::join!(prever(&p.state, "p"), async {
            esperar_a_vez_ocupada(&p.state).await;
            for i in 0..5 {
                escrever(&nasce, &format!("n{i}.txt"), "x");
            }
            p.state.jobs.lock().await.clear();
        });
        let previa = previa.unwrap();
        let (de_la, daqui) = if nasce_na_nuvem {
            (previa.baixar, previa.enviar)
        } else {
            (previa.enviar, previa.baixar)
        };
        assert_eq!((de_la.quantos, daqui.quantos), (5, 1), "{lado}");
        assert_eq!(walk(&existe).len(), 1);
        assert_livre(&p.state, "p").await;
        p.encerrar().await;
    }
}

/// A prévia tomou a vez (e espera a tarefa pendente acabar).
async fn esperar_a_vez_ocupada(state: &AppState) {
    for _ in 0..1000 {
        if state.vez_da_rodada.try_lock().is_err() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("a prévia não chegou à vez");
}

/// Cancelar vale mesmo que chegue cedo: com a prévia ainda na primeira espera
/// dela, ou antes de o pedido dela chegar. O cancelamento de um pedido antigo não
/// atinge o seguinte.
#[tokio::test]
async fn cancelamento_que_chega_cedo_tambem_vale() {
    let Some(p) = PastaDaFila::preparar("previacedo", 3).await else {
        return;
    };
    let trava = p.state.profiles.lock().await;
    let (resultado, ()) = tokio::join!(prever(&p.state, "p"), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        p.state.pedir_parada_das_previas(Some("p"));
        drop(trava);
    });
    let codigo = |r: Result<Previa, crate::error::AppError>| r.err().and_then(|e| e.code);
    assert_eq!(codigo(resultado).as_deref(), Some(PREVIA_CANCELADA));

    cancelar(&p.state, "p", Some(1)).await;
    let cancelada = prever_pedido(&p.state, "p", Some(1)).await;
    assert_eq!(codigo(cancelada).as_deref(), Some(PREVIA_CANCELADA));
    assert_livre(&p.state, "p").await;

    let (resultado, ()) = tokio::join!(prever_pedido(&p.state, "p", Some(3)), async {
        tokio::time::sleep(Duration::from_millis(5)).await;
        cancelar(&p.state, "p", Some(2)).await;
    });
    assert!(resultado.is_ok(), "{resultado:?}");
    assert_livre(&p.state, "p").await;
    p.encerrar().await;
}

/// O `dryRun` vale só para a prévia: o envio seguinte (a mesma chamada da aba
/// Arquivos) chega à nuvem.
#[tokio::test]
async fn envio_depois_da_previa_envia_de_fato() {
    let Some(p) = PastaDaFila::preparar("previaenvio", 3).await else {
        return;
    };
    escrever(&p.local, "novo.txt", "x");
    assert_eq!(prever(&p.state, "p").await.unwrap().enviar.quantos, 1);
    let opcoes = p
        .state
        .rclone
        .call("options/get", json!({}), Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(opcoes["main"]["DryRun"], json!(false));
    p.state
        .rclone
        .call(
            "operations/copyfile",
            json!({
                "srcFs": p.local.to_string_lossy(), "srcRemote": "novo.txt",
                "dstFs": p.nuvem.to_string_lossy(), "dstRemote": "enviado.txt",
            }),
            Duration::from_secs(10),
        )
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(p.nuvem.join("enviado.txt")).unwrap(),
        "x"
    );
    p.encerrar().await;
}

/// Exclusões acima do limite: a prévia lista todas, avisa que a rodada vai
/// parar, e continua servindo com a pasta já barrada.
#[tokio::test]
async fn previa_mostra_o_que_a_trava_de_exclusoes_barra() {
    let Some(p) = PastaDaFila::preparar("previabarra", 1000).await else {
        return;
    };
    // No limite exato (100 de 1000) ainda passa.
    p.apagar_do_computador(0..100);
    let previa = prever(&p.state, "p").await.unwrap();
    assert_eq!(
        (previa.apagar_na_nuvem.quantos, previa.barrada),
        (100, None)
    );

    p.apagar_do_computador(100..150);
    for barrada_antes in [false, true] {
        assert_eq!(
            p.state.profiles.lock().await[0].deletes_blocked,
            barrada_antes
        );
        let antes = tudo(&p).await;
        let previa = prever(&p.state, "p").await.unwrap();
        assert!(antes == tudo(&p).await, "a prévia mudou algo");
        assert_eq!(previa.apagar_na_nuvem.quantos, 150);
        assert_eq!(previa.apagar_na_nuvem.nomes.len(), 80);
        assert_eq!(previa.barrada.as_deref(), Some("exclusoes"));
        if !barrada_antes {
            assert_eq!(
                rodada_do_app(&p.state, "p", false).await,
                "too many deletes"
            );
        }
    }
    assert_eq!(p.na_nuvem(), 1000);
    assert_eq!(rodada_do_app(&p.state, "p", true).await, "");
    assert_eq!(p.na_nuvem(), 850);
    p.encerrar().await;
}

/// O rclone aborta quando todos os arquivos de um lado mudaram: a prévia explica
/// e as listas de verdade ficam como estavam.
#[tokio::test]
async fn previa_com_todos_mudados_explica_e_preserva_as_listas() {
    let Some(p) = PastaDaFila::preparar("previatodos", 5).await else {
        return;
    };
    for i in 0..5 {
        escrever(&p.nuvem, &format!("a{i}.txt"), "mudou inteiro");
    }
    let antes = tudo(&p).await;
    let previa = prever(&p.state, "p").await.unwrap();
    assert_eq!(previa.barrada.as_deref(), Some("todos_mudaram"));
    assert!(antes == tudo(&p).await, "a prévia mudou algo");
    assert!(antes.2.keys().all(|c| {
        let nome = c.to_string_lossy();
        !nome.contains("-err") && !nome.ends_with(".lck")
    }));
    // Confirmada, a rodada comum funciona sem ressincronizar.
    assert_eq!(
        rodada_do_app(&p.state, "p", false).await,
        "all files were changed"
    );
    assert!(!p.state.profiles.lock().await[0].resync_needed);
    assert_eq!(rodada_do_app(&p.state, "p", true).await, "");
    assert_eq!(
        fs::read_to_string(p.local.join("a0.txt")).unwrap(),
        "mudou inteiro"
    );
    assert_livre(&p.state, "p").await;
    p.encerrar().await;
}

/// Espera a simulação da pasta `p` estar rodando no rclone.
async fn esperar_simulacao(state: &AppState) {
    for _ in 0..4000 {
        let lista = state
            .rclone
            .call("job/list", json!({}), Duration::from_secs(5))
            .await
            .unwrap_or_default();
        for id in lista["runningIds"].as_array().into_iter().flatten() {
            let status = state
                .rclone
                .call("job/status", json!({ "jobid": id }), Duration::from_secs(5))
                .await
                .unwrap_or_default();
            let grupo = status["group"].as_str().unwrap_or_default();
            if grupo.starts_with("brisasync/p/") && status["finished"] == json!(false) {
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    panic!("a simulação não começou");
}

/// Cancelar no meio libera a pasta e a fila em até 5 s, não toca nas listas de
/// verdade nem deixa trava, e a rodada seguinte segue sem ressincronizar.
/// Enquanto ela roda, nenhuma rodada da pasta começa, e a queda do motor a
/// encerra com erro.
#[tokio::test]
async fn cancelar_ou_perder_o_motor_no_meio_nao_estraga_nada() {
    let Some(p) = PastaDaFila::preparar("previacancela", 12_000).await else {
        return;
    };
    escrever(&p.local, "novo.txt", "x");
    let antes = tudo(&p).await;

    let (resultado, prazo) = tokio::join!(prever(&p.state, "p"), async {
        esperar_simulacao(&p.state).await;
        assert!(p.state.pending_jobs().await.is_empty());
        assert!(p.state.pastas_em_andamento().await.contains(&"p".into()));
        assert!(p.state.pastas_sincronizando().await.is_empty());
        let erro = start_profile_with(&p.state, "p", false, false, true)
            .await
            .unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(PASTA_SINCRONIZANDO));
        let inicio = Instant::now();
        assert_eq!(parar_previas(&p.state, Some("p")).await, 0);
        assert_livre(&p.state, "p").await;
        inicio.elapsed()
    });
    assert_eq!(
        resultado.unwrap_err().code.as_deref(),
        Some(PREVIA_CANCELADA)
    );
    assert!(prazo < Duration::from_secs(5), "{prazo:?}");
    assert!(antes == tudo(&p).await, "a prévia mudou algo");

    let (resultado, ()) = tokio::join!(prever(&p.state, "p"), async {
        esperar_simulacao(&p.state).await;
        p.state.rclone.stop().await;
    });
    assert_eq!(resultado.unwrap_err().code.as_deref(), Some("motor_parou"));
    assert_livre(&p.state, "p").await;

    p.state.rclone.ensure().await.unwrap();
    assert!(antes.0 == retrato(&p.nuvem));
    assert!(antes.1 == retrato(&p.local));
    let depois = listas(&p.state, &p.raiz).await;
    for (caminho, conteudo) in &antes.2 {
        assert!(depois.get(caminho) == Some(conteudo));
    }
    assert!(!depois.keys().any(|c| c.extension() == Some("lck".as_ref())));
    assert_eq!(prever(&p.state, "p").await.unwrap().enviar.quantos, 1);
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    assert!(p.nuvem.join("novo.txt").is_file());
    p.encerrar().await;
}

/// Na fila, a prévia espera a rodada da outra pasta; cancelar, pausar, editar ou
/// remover a pasta a tira de lá.
#[tokio::test]
async fn previa_na_fila_para_com_pausa_cancelamento_e_remocao() {
    use std::sync::atomic::Ordering;
    let Some(p) = PastaDaFila::preparar("previafila", 3).await else {
        return;
    };
    p.state
        .jobs
        .lock()
        .await
        .insert(9_999, registro_falso("outra"));
    let na_fila = async || {
        for _ in 0..500 {
            if p.state.vez_da_rodada.try_lock().is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("a prévia não chegou à vez");
    };

    let (resultado, ()) = tokio::join!(prever(&p.state, "p"), async {
        na_fila().await;
        assert_eq!(parar_previas(&p.state, None).await, 0);
    });
    assert_eq!(
        resultado.unwrap_err().code.as_deref(),
        Some(PREVIA_CANCELADA)
    );

    let (resultado, ()) = tokio::join!(prever(&p.state, "p"), async {
        na_fila().await;
        p.state.paused.store(true, Ordering::SeqCst);
    });
    assert_eq!(resultado.unwrap_err().code.as_deref(), Some(PAUSADA));
    // Pausado, nem começa.
    let erro = prever(&p.state, "p").await.unwrap_err();
    assert_eq!(erro.code.as_deref(), Some(PAUSADA));
    p.state.paused.store(false, Ordering::SeqCst);

    let (resultado, ()) = tokio::join!(prever(&p.state, "p"), async {
        na_fila().await;
        // Como `delete_profile`: tira do cadastro e para o que houver dela.
        let removida = p.state.profiles.lock().await.remove(0);
        assert_eq!(super::stop_profile_jobs(&p.state, "p").await, 0);
        assert!(prever(&p.state, "p").await.is_err());
        p.state.profiles.lock().await.push(removida);
    });
    assert!(resultado.is_err());

    // A outra terminou: a prévia segue e a vez fica livre.
    let (resultado, ()) = tokio::join!(prever(&p.state, "p"), async {
        na_fila().await;
        p.state.jobs.lock().await.clear();
    });
    assert_eq!(resultado.unwrap().enviar.quantos, 0);
    assert_livre(&p.state, "p").await;
    p.encerrar().await;
}

/// Regras mudadas numa pasta em dia: a próxima rodada ressincroniza, e a prévia
/// mostra isso; sem as listas do bisync, ela falha sem inventar nada.
#[tokio::test]
async fn previa_segue_o_tipo_da_proxima_rodada() {
    let Some(p) = PastaDaFila::preparar("previatipo", 3).await else {
        return;
    };
    p.apagar_do_computador(0..1);
    let comum = prever(&p.state, "p").await.unwrap();
    assert!(!comum.ressincroniza);
    assert_eq!(comum.apagar_na_nuvem.quantos, 1);

    p.state
        .settings
        .lock()
        .await
        .ignore_rules
        .push("*.iso".into());
    let regras = prever(&p.state, "p").await.unwrap();
    assert!(regras.ressincroniza);
    assert_eq!(regras.apagar_na_nuvem.quantos, 0);
    assert_eq!(regras.baixar.quantos, 1);
    p.state.settings.lock().await.ignore_rules.pop();

    for caminho in no_cache(&p.state, &p.raiz).await {
        fs::remove_file(caminho).unwrap();
    }
    let erro = prever(&p.state, "p").await.unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("ressincronizar"), "{erro:?}");
    assert!(listas(&p.state, &p.raiz).await.is_empty());
    // À espera da confirmação do usuário, mostra a ressincronização.
    {
        let mut pastas = p.state.profiles.lock().await;
        pastas[0].resync_needed = true;
        pastas[0].last_error_code = Some(crate::models::CODIGO_RESSINCRONIZAR.into());
    }
    assert!(prever(&p.state, "p").await.unwrap().ressincroniza);
    p.encerrar().await;
}

/// Uma pasta que nunca rodou, com o lugar dela ocupado ou fechado: a prévia diz o que
/// é, sem o texto cru do sistema.
#[tokio::test]
async fn previa_da_primeira_vez_explica_o_lugar_ocupado() {
    let Some(p) = PastaDaFila::preparar("previaocupada", 1).await else {
        return;
    };
    escrever(&p.raiz, "ocupado", "um arquivo");
    let casos = ["ocupado", "ocupado/dentro"];
    for lugar in casos {
        let caminho = p.raiz.join(lugar);
        {
            let mut pastas = p.state.profiles.lock().await;
            pastas[0].local_path = caminho.to_string_lossy().into_owned();
            pastas[0].last_sync = None;
            pastas[0].resync_needed = true;
        }
        let erro = prever(&p.state, "p").await.expect_err(lugar);
        assert!(erro.message.contains("há um arquivo"), "{lugar}: {erro}");
        assert!(!erro.message.contains("os error"), "{lugar}: {erro}");
        let da_rodada = super::start_profile(&p.state, "p", false).await;
        assert_eq!(da_rodada.err().unwrap().message, erro.message);
    }
    assert_eq!(fs::read(p.raiz.join("ocupado")).unwrap(), b"um arquivo");
    p.encerrar().await;
}

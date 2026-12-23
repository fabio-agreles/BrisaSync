//! Testes da prévia com o rclone de verdade: ela lista o que a rodada seguinte
//! faz e não muda nada, nem ao falhar ou ser cancelada no meio.

use super::previa::{parar_previas, prever, Previa, PREVIA_CANCELADA};
use super::teste_bisync::{
    achar_rclone, conta_com_nome_proprio, escrever, pasta_temporaria, perfil_real, registro_falso,
    rodada_do_app, walk, LimpezaDoCache, PastaDaFila,
};
use super::{pasta_das_listas, start_profile_with, PASTA_SINCRONIZANDO, PAUSADA};
use crate::state::AppState;
use serde_json::json;
use std::collections::BTreeMap;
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
            return mudancas;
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

/// Portão da etapa: 20 cenários de criar, editar, apagar e renomear nos dois
/// lados. A prévia é igual à rodada em todos, e nada muda por causa dela.
#[tokio::test]
async fn previa_igual_a_rodada_em_vinte_cenarios() {
    let Some(p) = PastaDaFila::preparar("previavinte", 40).await else {
        return;
    };
    let mut sorte = Sorte(20_261_222);
    let nomes = [
        "novo - com traço",
        "ação 🌊",
        "com {chaves} e [colchetes]",
        "sub/pasta: dois pontos",
        "sub/mais/fundo",
    ];
    let mut houve = Mudancas::new();
    let mut conflitos = 0;
    for cenario in 0..20 {
        for passo in 0..8 {
            let lado = [&p.nuvem, &p.local][sorte.ate(2)].clone();
            let mut arquivos = walk(&lado);
            arquivos.sort();
            let alvo = arquivos[sorte.ate(arquivos.len())].clone();
            let texto = "z".repeat(1 + sorte.ate(400));
            match sorte.ate(5) {
                0 | 1 => {
                    let nome = nomes[sorte.ate(nomes.len())];
                    escrever(&lado, &format!("{nome} {cenario}-{passo}.txt"), &texto);
                }
                2 => fs::write(&alvo, texto).unwrap(),
                3 if arquivos.len() > 25 => fs::remove_file(&alvo).unwrap(),
                3 => {}
                _ => {
                    let novo = format!("renomeado {cenario}-{passo}.txt");
                    fs::rename(&alvo, lado.join(novo)).unwrap();
                }
            }
        }
        // O mesmo arquivo mudado dos dois lados.
        if cenario % 4 == 0 {
            escrever(&p.nuvem, &format!("dois {cenario}.txt"), "da nuvem");
            escrever(&p.local, &format!("dois {cenario}.txt"), "deste computador");
        }
        let antes = tudo(&p).await;
        let previa = prever(&p.state, "p").await.expect("prévia");
        assert!(
            antes == tudo(&p).await,
            "cenário {cenario}: a prévia mudou algo"
        );
        assert_eq!(previa.barrada, None, "cenário {cenario}");
        let real = rodar_e_ler(&p).await;
        assert_eq!(da_previa(&previa, &p.nuvem), real, "cenário {cenario}");
        // Cada conflito deixa as duas versões na pasta.
        for nome in &previa.conflitos.nomes {
            for fim in ["..path1", "..path2"] {
                assert!(p.local.join(format!("{nome}{fim}")).is_file(), "{nome}");
            }
        }
        conflitos += previa.conflitos.quantos;
        for (acao, nomes) in real {
            houve.entry(acao).or_default().extend(nomes);
        }
        assert_eq!(walk(&p.nuvem).len(), walk(&p.local).len());
    }
    assert_eq!(houve.len(), 4, "faltou exercitar uma ação: {houve:?}");
    assert!(conflitos >= 5, "{conflitos}");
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

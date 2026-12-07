//! Teste de integração do fluxo de sincronização: sobe o daemon do rclone de
//! verdade e roda `sync/bisync` entre duas pastas locais (a "nuvem" é só outra
//! pasta), com exatamente os parâmetros de `parametros_do_bisync`.
//!
//! Precisa do binário do rclone: `BRISASYNC_RCLONE`, a cópia em
//! `src-tauri/resources/` (baixada por `scripts/fetch-rclone.sh`) ou o PATH.
//! Sem rclone o teste é pulado localmente, mas falha no CI (`CI` definido).

use super::files::{
    aplicar_no_disco, collect_conflict_files, espelhar_na_nuvem, plano_de_resolucao, ConflictSlot,
};
use super::parametros_do_bisync;
use crate::rclone::Rclone;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Base das pastas dos testes. Com um `TMPDIR` longo, os dois caminhos juntos
/// passariam do limite do nome da sessão do bisync (ver
/// `validar_tamanho_da_sessao`) e todos os testes falhariam com "prior lock
/// file found"; aí os testes usam o `/tmp`.
fn base_temporaria() -> PathBuf {
    let tmp = std::env::temp_dir();
    if cfg!(unix) && tmp.as_os_str().len() > 40 && Path::new("/tmp").is_dir() {
        PathBuf::from("/tmp")
    } else {
        tmp
    }
}

fn pasta_temporaria(nome: &str) -> PathBuf {
    let dir = base_temporaria().join(format!(
        "brisasync-bisync-{nome}-{}-{}",
        std::process::id(),
        super::new_id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Pasta que faz o papel da lixeira da nuvem (`backupDir1`): como a "nuvem" dos
/// testes é uma pasta local, a lixeira também é, ao lado dela e fora do `path1`.
fn lixeira_da_nuvem_de_teste(nuvem: &Path) -> String {
    format!("{}-lixeira-da-nuvem", nuvem.to_string_lossy())
}

fn achar_rclone() -> bool {
    if std::env::var_os("BRISASYNC_RCLONE").is_none() {
        let embutido = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join(if cfg!(windows) {
                "rclone.exe"
            } else {
                "rclone"
            });
        if embutido.is_file() {
            std::env::set_var("BRISASYNC_RCLONE", embutido);
        }
    }
    Rclone::find_binary().is_some()
}

/// Dispara um bisync assíncrono e espera o fim, como o `monitor` faz.
async fn rodar(rclone: &Rclone, mut params: Value, workdir: &Path) -> Value {
    params["workdir"] = Value::String(workdir.to_string_lossy().to_string());
    let resposta = rclone
        .call("sync/bisync", params, Duration::from_secs(30))
        .await
        .expect("sync/bisync");
    let job = resposta["jobid"].as_u64().expect("jobid");
    for _ in 0..240 {
        let status = rclone
            .call(
                "job/status",
                json!({ "jobid": job }),
                Duration::from_secs(5),
            )
            .await
            .expect("job/status");
        if status["finished"].as_bool() == Some(true) {
            return status;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("o bisync não terminou em 60 s");
}

fn escrever(dir: &Path, nome: &str, conteudo: &str) {
    let caminho = dir.join(nome);
    if let Some(pai) = caminho.parent() {
        fs::create_dir_all(pai).unwrap();
    }
    fs::write(caminho, conteudo).unwrap();
}

#[tokio::test]
async fn bisync_real_aplica_filtros_conflitos_e_lixeira() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI: rode scripts/fetch-rclone.sh"
        );
        eprintln!("rclone não encontrado: teste de integração do bisync pulado");
        return;
    }

    let nuvem = pasta_temporaria("nuvem");
    let local = pasta_temporaria("local");
    let lixeira = pasta_temporaria("lixeira");
    let workdir = pasta_temporaria("work");

    escrever(&nuvem, "nota.txt", "original");
    escrever(&nuvem, "vai-sumir.txt", "apagado na nuvem");
    escrever(&local, "do-computador.txt", "local");
    // Regra de ignorar e pasta excluída: nenhum dos dois pode atravessar.
    escrever(&local, "rascunho.tmp", "ignorar");
    escrever(&local, "Privado/segredo.txt", "pasta excluída");

    let filtros = vec!["- *.tmp".to_string(), "- /Privado/**".to_string()];
    let params = |resync: bool| {
        parametros_do_bisync(
            &nuvem.to_string_lossy(),
            &local.to_string_lossy(),
            resync,
            filtros.clone(),
            &lixeira,
            &lixeira_da_nuvem_de_teste(&nuvem),
            "none",
            false,
        )
    };

    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");

    // 1ª rodada: ressincronização junta os dois lados.
    let status = rodar(&rclone, params(true), &workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");
    assert!(local.join("nota.txt").is_file());
    assert!(local.join("vai-sumir.txt").is_file());
    assert!(nuvem.join("do-computador.txt").is_file());
    assert!(
        !nuvem.join("rascunho.tmp").exists(),
        "a regra de ignorar não foi aplicada"
    );
    assert!(
        !nuvem.join("Privado").exists(),
        "a pasta excluída foi sincronizada"
    );

    // Mesma nota alterada dos dois lados (tamanhos diferentes) + exclusão na nuvem.
    escrever(&nuvem, "nota.txt", "mudou na nuvem");
    escrever(&local, "nota.txt", "mudou neste computador!");
    fs::remove_file(nuvem.join("vai-sumir.txt")).unwrap();

    let status = rodar(&rclone, params(false), &workdir).await;
    assert_eq!(status["success"], true, "bisync falhou: {status}");

    // A exclusão desceu e a cópia local foi para a lixeira do app.
    assert!(!local.join("vai-sumir.txt").exists());
    let na_lixeira: Vec<_> = walk(&lixeira);
    assert!(
        na_lixeira.iter().any(|p| p.ends_with("vai-sumir.txt")),
        "lixeira: {na_lixeira:?}"
    );

    // O conflito sai com os nomes que a aba Conflitos reconhece.
    let mut achados = HashMap::<String, ConflictSlot>::new();
    collect_conflict_files(&local.to_string_lossy(), 0, &mut achados, &mut Vec::new());
    let slot = achados
        .values()
        .find(|slot| slot.base == "nota.txt")
        .unwrap_or_else(|| panic!("conflito não detectado em {:?}", walk(&local)));
    let nuvem_ver = fs::read_to_string(slot.path1.as_ref().expect("versão da nuvem")).unwrap();
    let local_ver = fs::read_to_string(slot.path2.as_ref().expect("versão local")).unwrap();
    assert_eq!(nuvem_ver, "mudou na nuvem");
    assert_eq!(local_ver, "mudou neste computador!");

    rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir] {
        let _ = fs::remove_dir_all(dir);
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut saida = Vec::new();
    if let Ok(entradas) = fs::read_dir(dir) {
        for entrada in entradas.flatten() {
            let caminho = entrada.path();
            if caminho.is_dir() {
                saida.extend(walk(&caminho));
            } else {
                saida.push(caminho);
            }
        }
    }
    saida
}

/// Quem atualiza o app já tem pastas sincronizadas **sem** filtros (o campo
/// antigo era ignorado pelo rclone). Quando as regras passam a valer, os itens
/// que elas excluem não podem ser apagados de nenhum lado nem fazer o bisync
/// abortar por "too many deletes".
#[tokio::test]
async fn filtros_novos_nao_apagam_o_que_ja_estava_sincronizado() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-up");
    let local = pasta_temporaria("local-up");
    let lixeira = pasta_temporaria("lixeira-up");
    let workdir = pasta_temporaria("work-up");

    escrever(&local, "fica.txt", "fica");
    for i in 0..9 {
        escrever(&local, &format!("Grande/arquivo{i}.txt"), "excluído depois");
    }

    let params = |resync: bool, filtros: Vec<String>| {
        parametros_do_bisync(
            &nuvem.to_string_lossy(),
            &local.to_string_lossy(),
            resync,
            filtros,
            &lixeira,
            &lixeira_da_nuvem_de_teste(&nuvem),
            "none",
            false,
        )
    };

    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");

    let status = rodar(&rclone, params(true, vec![]), &workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");
    assert!(nuvem.join("Grande/arquivo0.txt").is_file());

    // Agora a pasta "Grande" (90% dos arquivos) passa a ser excluída. Sem
    // resync, o rclone veria os nove arquivos como apagados e abortaria —
    // é por isso que `precisa_ressincronizar` pede resync quando as regras mudam.
    let filtro = vec!["- /Grande/**".to_string()];
    let aplicados = Some("");
    assert!(super::precisa_ressincronizar(
        false,
        false,
        aplicados,
        &filtro.join("\n")
    ));
    let status = rodar(&rclone, params(false, filtro.clone()), &workdir).await;
    assert_eq!(status["error"], "too many deletes", "{status}");

    let status = rodar(&rclone, params(true, filtro.clone()), &workdir).await;
    assert_eq!(
        status["success"], true,
        "resync com filtro novo falhou: {status}"
    );
    // Depois do resync as rodadas normais seguem, e nada foi apagado.
    escrever(&local, "novo.txt", "novo");
    let status = rodar(&rclone, params(false, filtro), &workdir).await;
    assert_eq!(
        status["success"], true,
        "rodada após o resync falhou: {status}"
    );
    assert!(nuvem.join("novo.txt").is_file());
    for lado in [&nuvem, &local] {
        assert!(
            lado.join("Grande/arquivo0.txt").is_file(),
            "o filtro novo apagou arquivos em {lado:?}"
        );
    }

    rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Apagar a maior parte de uma pasta pequena aciona a trava `maxDelete`. O
/// resync não pode ser a saída automática (ele traria os arquivos de volta);
/// a confirmação do usuário vira uma rodada com `force`, que aplica as
/// exclusões no outro lado.
#[tokio::test]
async fn exclusoes_barradas_so_passam_com_confirmacao() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-del");
    let local = pasta_temporaria("local-del");
    let lixeira = pasta_temporaria("lixeira-del");
    let workdir = pasta_temporaria("work-del");

    for nome in ["a.txt", "b.txt", "c.txt"] {
        escrever(&nuvem, nome, nome);
    }

    let params = |resync: bool, confirmar: bool| {
        parametros_do_bisync(
            &nuvem.to_string_lossy(),
            &local.to_string_lossy(),
            resync,
            vec![],
            &lixeira,
            &lixeira_da_nuvem_de_teste(&nuvem),
            "none",
            confirmar,
        )
    };

    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");

    let status = rodar(&rclone, params(true, false), &workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");

    // O usuário apaga 2 de 3 arquivos (67% > 50%).
    fs::remove_file(local.join("a.txt")).unwrap();
    fs::remove_file(local.join("b.txt")).unwrap();

    let status = rodar(&rclone, params(false, false), &workdir).await;
    assert_eq!(status["error"], "too many deletes", "{status}");
    let erro = status["error"].as_str().unwrap_or_default();
    assert!(!crate::monitor::texto::needs_resync(erro));
    assert!(crate::monitor::texto::barrou_exclusoes(erro));
    // Nada foi apagado na nuvem e nada voltou para o computador.
    assert!(nuvem.join("a.txt").is_file());
    assert!(!local.join("a.txt").exists());

    let status = rodar(&rclone, params(false, true), &workdir).await;
    assert_eq!(
        status["success"], true,
        "rodada confirmada falhou: {status}"
    );
    assert!(
        !nuvem.join("a.txt").exists(),
        "a exclusão não chegou à nuvem"
    );
    assert!(
        !nuvem.join("b.txt").exists(),
        "a exclusão não chegou à nuvem"
    );
    assert!(nuvem.join("c.txt").is_file());
    assert!(!local.join("a.txt").exists(), "o arquivo apagado voltou");

    rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// O resync roda sozinho (o rclone pediu, as regras de ignorar mudaram). Uma
/// edição feita no computador desde a última rodada tem de sobreviver a ele,
/// em vez de ser trocada pela versão antiga da nuvem.
#[tokio::test]
async fn ressincronizacao_mantem_a_versao_mais_nova() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-new");
    let local = pasta_temporaria("local-new");
    let lixeira = pasta_temporaria("lixeira-new");
    let workdir = pasta_temporaria("work-new");

    escrever(&nuvem, "nota.txt", "v1");

    let params = || {
        parametros_do_bisync(
            &nuvem.to_string_lossy(),
            &local.to_string_lossy(),
            true,
            vec![],
            &lixeira,
            &lixeira_da_nuvem_de_teste(&nuvem),
            "none",
            false,
        )
    };

    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");

    let status = rodar(&rclone, params(), &workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");

    // Edição local mais nova que a cópia da nuvem.
    escrever(&local, "nota.txt", "edição local");
    let depois = std::time::SystemTime::now() + Duration::from_secs(120);
    fs::File::options()
        .write(true)
        .open(local.join("nota.txt"))
        .unwrap()
        .set_modified(depois)
        .unwrap();

    let status = rodar(&rclone, params(), &workdir).await;
    assert_eq!(status["success"], true, "segundo resync falhou: {status}");
    assert_eq!(
        fs::read_to_string(local.join("nota.txt")).unwrap(),
        "edição local"
    );
    assert_eq!(
        fs::read_to_string(nuvem.join("nota.txt")).unwrap(),
        "edição local"
    );

    rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Os eventos de inotify que o próprio bisync gera na pasta local (download,
/// exclusão, pasta nova) são todos reconhecidos pelo log da tarefa: sem isso,
/// toda rodada que baixa algo pediria outra em seguida.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn eventos_do_bisync_real_sao_reconhecidos_pelo_log() {
    use notify::{RecursiveMode, Watcher};
    use std::sync::{Arc, Mutex};

    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-ev");
    let local = pasta_temporaria("local-ev");
    let lixeira = pasta_temporaria("lixeira-ev");
    let workdir = pasta_temporaria("work-ev");

    escrever(&nuvem, "vai-sumir.txt", "x");
    escrever(&nuvem, "fica.txt", "fica");
    // Arquivos que não mudam: sem eles o bisync barra com "all files were changed".
    for i in 0..4 {
        escrever(&nuvem, &format!("parado{i}.txt"), "parado");
    }

    let params = |resync: bool| {
        parametros_do_bisync(
            &nuvem.to_string_lossy(),
            &local.to_string_lossy(),
            resync,
            vec![],
            &lixeira,
            &lixeira_da_nuvem_de_teste(&nuvem),
            "none",
            false,
        )
    };

    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");
    let status = rodar(&rclone, params(true), &workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");

    // Mudanças só na nuvem: a próxima rodada escreve na pasta local.
    for i in 0..20 {
        escrever(
            &nuvem,
            &format!("Nova/sub/arquivo{i}.txt"),
            &"conteúdo ".repeat(2000),
        );
    }
    escrever(&nuvem, "fica.txt", "mudou na nuvem, ficou maior");
    fs::remove_file(nuvem.join("vai-sumir.txt")).unwrap();

    let eventos: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
    let coletor = eventos.clone();
    let mut watcher =
        notify::recommended_watcher(move |resultado: notify::Result<notify::Event>| {
            if let Ok(evento) = resultado {
                coletor.lock().unwrap().extend(evento.paths);
            }
        })
        .unwrap();
    watcher.watch(&local, RecursiveMode::Recursive).unwrap();

    let status = rodar(&rclone, params(false), &workdir).await;
    assert_eq!(status["success"], true, "bisync falhou: {status}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    drop(watcher);

    let log = status["output"]["output"].as_str().unwrap_or_default();
    let escritas = crate::monitor::texto::escritas_locais(log).expect("log do bisync");
    assert!(escritas.len() >= 22, "escritas lidas: {escritas:?}");
    let caminhos = eventos.lock().unwrap().clone();
    assert!(!caminhos.is_empty(), "o observador não viu nada");
    let registro = crate::autosync::Durante {
        caminhos: caminhos.clone(),
        transbordou: false,
    };
    assert!(
        !crate::autosync::sobrou_mudanca(&registro, Some(&escritas)),
        "eventos sem explicação: {:?}",
        caminhos
            .iter()
            .filter(|c| !escritas.iter().any(|e| Path::new(e).starts_with(c)))
            .collect::<Vec<_>>()
    );

    // E uma edição do usuário no meio é percebida.
    let mut com_usuario = caminhos;
    com_usuario.push(local.join("relatorio.docx"));
    let registro = crate::autosync::Durante {
        caminhos: com_usuario,
        transbordou: false,
    };
    assert!(crate::autosync::sobrou_mudanca(&registro, Some(&escritas)));

    rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Prepara um conflito de verdade em `nota.txt`: as duas cópias
/// `..path1`/`..path2` ficam nos dois lados, como depois de uma rodada real.
async fn conflito_em_nota(
    rclone: &Rclone,
    nuvem: &Path,
    local: &Path,
    lixeira: &Path,
    workdir: &Path,
) {
    let params = |resync: bool| {
        parametros_do_bisync(
            &nuvem.to_string_lossy(),
            &local.to_string_lossy(),
            resync,
            vec![],
            lixeira,
            &lixeira_da_nuvem_de_teste(nuvem),
            "none",
            false,
        )
    };
    let status = rodar(rclone, params(true), workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");

    escrever(nuvem, "nota.txt", "versão da nuvem");
    escrever(local, "nota.txt", "versão do computador");
    let _ = rodar(rclone, params(false), workdir).await;
    for lado in [nuvem, local] {
        assert!(lado.join("nota.txt..path1").is_file(), "{:?}", walk(lado));
        assert!(lado.join("nota.txt..path2").is_file(), "{:?}", walk(lado));
    }
}

/// Resolver um conflito apaga as cópias `..path1`/`..path2`. Em vez de liberar
/// a trava com `force`, `resolve_conflict` repete na nuvem os mesmos passos
/// que fez no disco; a rodada seguinte é normal e só confirma o que já está
/// igual. (Os arquivos extras mantêm as duas cópias abaixo dos 50% do
/// `maxDelete`; a pasta mínima está em `resolver_conflito_em_pasta_minima_*`.)
#[tokio::test]
async fn resolver_conflito_sem_force_chega_a_nuvem() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-cf");
    let local = pasta_temporaria("local-cf");
    let lixeira = pasta_temporaria("lixeira-cf");
    let workdir = pasta_temporaria("work-cf");
    let estado_dir = pasta_temporaria("estado-cf");
    let state = crate::state::AppState::load(estado_dir.clone());
    state.rclone.ensure().await.expect("daemon do rclone");

    escrever(&nuvem, "nota.txt", "v1");
    escrever(&nuvem, "outro.txt", "outro");
    for i in 0..3 {
        escrever(&nuvem, &format!("parado{i}.txt"), "parado");
    }
    conflito_em_nota(&state.rclone, &nuvem, &local, &lixeira, &workdir).await;

    // "Manter a minha", exatamente como `resolve_conflict`.
    let passos = plano_de_resolucao(
        "local",
        "nota.txt",
        "nota.txt..path1",
        "nota.txt..path2",
        ("nota (nuvem).txt", "nota (local).txt"),
    )
    .unwrap();
    aplicar_no_disco(&local, &passos, &estado_dir.join("lixeira")).unwrap();
    espelhar_na_nuvem(&state, &nuvem.to_string_lossy(), "", &passos)
        .await
        .expect("espelho na nuvem");

    let params = parametros_do_bisync(
        &nuvem.to_string_lossy(),
        &local.to_string_lossy(),
        false,
        vec![],
        &lixeira,
        &lixeira_da_nuvem_de_teste(&nuvem),
        "none",
        false,
    );
    let status = rodar(&state.rclone, params, &workdir).await;
    assert_eq!(status["success"], true, "rodada sem force falhou: {status}");
    for lado in [&nuvem, &local] {
        assert_eq!(
            fs::read_to_string(lado.join("nota.txt")).unwrap(),
            "versão do computador"
        );
        assert!(!lado.join("nota.txt..path1").exists(), "{:?}", walk(lado));
        assert!(!lado.join("nota.txt..path2").exists(), "{:?}", walk(lado));
        assert!(lado.join("outro.txt").is_file());
    }

    state.rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir, &estado_dir] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Achado A1: resolver um conflito não pode, de carona, liberar exclusões que
/// o usuário nunca confirmou. Com 8 de 10 arquivos apagados no computador, a
/// rodada depois da resolução tem de parar na trava, e a nuvem fica intacta.
#[tokio::test]
async fn resolucao_nao_libera_exclusoes_alheias() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-a1");
    let local = pasta_temporaria("local-a1");
    let lixeira = pasta_temporaria("lixeira-a1");
    let workdir = pasta_temporaria("work-a1");
    let estado_dir = pasta_temporaria("estado-a1");
    let state = crate::state::AppState::load(estado_dir.clone());
    state.rclone.ensure().await.expect("daemon do rclone");

    escrever(&nuvem, "nota.txt", "v1");
    for i in 0..10 {
        escrever(&nuvem, &format!("arquivo{i}.txt"), "fica na nuvem");
    }
    conflito_em_nota(&state.rclone, &nuvem, &local, &lixeira, &workdir).await;

    // O usuário apaga 8 arquivos no computador e depois resolve o conflito.
    for i in 0..8 {
        fs::remove_file(local.join(format!("arquivo{i}.txt"))).unwrap();
    }
    let passos = plano_de_resolucao(
        "remote",
        "nota.txt",
        "nota.txt..path1",
        "nota.txt..path2",
        ("nota (nuvem).txt", "nota (local).txt"),
    )
    .unwrap();
    aplicar_no_disco(&local, &passos, &estado_dir.join("lixeira")).unwrap();
    espelhar_na_nuvem(&state, &nuvem.to_string_lossy(), "", &passos)
        .await
        .expect("espelho na nuvem");

    let params = parametros_do_bisync(
        &nuvem.to_string_lossy(),
        &local.to_string_lossy(),
        false,
        vec![],
        &lixeira,
        &lixeira_da_nuvem_de_teste(&nuvem),
        "none",
        false,
    );
    let status = rodar(&state.rclone, params, &workdir).await;
    assert_eq!(status["success"], false, "{status}");
    let erro = status["error"].as_str().unwrap_or_default();
    assert!(erro.contains("too many deletes"), "{status}");
    for i in 0..8 {
        assert!(
            nuvem.join(format!("arquivo{i}.txt")).is_file(),
            "a resolução liberou a exclusão de arquivo{i}.txt"
        );
    }
    // A resolução em si chegou à nuvem pelo espelho.
    assert_eq!(
        fs::read_to_string(nuvem.join("nota.txt")).unwrap(),
        "versão da nuvem"
    );

    state.rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir, &estado_dir] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Limite conhecido do bisync: a trava `maxDelete` conta as exclusões de cada
/// lado contra a listagem anterior, mesmo quando os dois lados mudaram igual.
/// Numa pasta com só `nota.txt` e `outro.txt`, as duas cópias são 2 de 3
/// itens, e a rodada normal para em "too many deletes" mesmo depois do
/// espelho. O que importa aqui: a resolução já está nos dois lados, nada além
/// dela mudou, e a decisão de confirmar fica com o usuário.
#[tokio::test]
async fn resolver_conflito_em_pasta_minima_para_na_trava_ja_resolvido() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-min");
    let local = pasta_temporaria("local-min");
    let lixeira = pasta_temporaria("lixeira-min");
    let workdir = pasta_temporaria("work-min");
    let estado_dir = pasta_temporaria("estado-min");
    let state = crate::state::AppState::load(estado_dir.clone());
    state.rclone.ensure().await.expect("daemon do rclone");

    escrever(&nuvem, "nota.txt", "v1");
    escrever(&nuvem, "outro.txt", "outro");
    conflito_em_nota(&state.rclone, &nuvem, &local, &lixeira, &workdir).await;

    let passos = plano_de_resolucao(
        "local",
        "nota.txt",
        "nota.txt..path1",
        "nota.txt..path2",
        ("nota (nuvem).txt", "nota (local).txt"),
    )
    .unwrap();
    aplicar_no_disco(&local, &passos, &estado_dir.join("lixeira")).unwrap();
    espelhar_na_nuvem(&state, &nuvem.to_string_lossy(), "", &passos)
        .await
        .expect("espelho na nuvem");

    let params = |confirmar: bool| {
        parametros_do_bisync(
            &nuvem.to_string_lossy(),
            &local.to_string_lossy(),
            false,
            vec![],
            &lixeira,
            &lixeira_da_nuvem_de_teste(&nuvem),
            "none",
            confirmar,
        )
    };
    let status = rodar(&state.rclone, params(false), &workdir).await;
    assert_eq!(status["error"], "too many deletes", "{status}");
    for lado in [&nuvem, &local] {
        assert_eq!(
            fs::read_to_string(lado.join("nota.txt")).unwrap(),
            "versão do computador"
        );
        assert!(!lado.join("nota.txt..path1").exists(), "{:?}", walk(lado));
        assert!(!lado.join("nota.txt..path2").exists(), "{:?}", walk(lado));
        assert!(lado.join("outro.txt").is_file());
    }
    // Confirmar (o botão) só acerta as listagens: os lados já estão iguais.
    let status = rodar(&state.rclone, params(true), &workdir).await;
    assert_eq!(
        status["success"], true,
        "rodada confirmada falhou: {status}"
    );
    assert!(nuvem.join("outro.txt").is_file());

    state.rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir, &estado_dir] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// O `movefile` do rclone sobrescreve o destino. Se a nuvem já tem um arquivo
/// com o nome de destino (criado depois do conflito, ainda não baixado), o
/// espelho tem de recusar e não tocar em nada na nuvem.
#[tokio::test]
async fn espelho_nao_sobrescreve_arquivo_da_nuvem() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-ow");
    let local = pasta_temporaria("local-ow");
    let lixeira = pasta_temporaria("lixeira-ow");
    let workdir = pasta_temporaria("work-ow");
    let estado_dir = pasta_temporaria("estado-ow");
    let state = crate::state::AppState::load(estado_dir.clone());
    state.rclone.ensure().await.expect("daemon do rclone");

    escrever(&nuvem, "nota.txt", "v1");
    escrever(&nuvem, "outro.txt", "outro");
    conflito_em_nota(&state.rclone, &nuvem, &local, &lixeira, &workdir).await;

    // Alguém cria `nota.txt` na nuvem depois da rodada do conflito.
    escrever(&nuvem, "nota.txt", "novo na nuvem");

    let passos = plano_de_resolucao(
        "local",
        "nota.txt",
        "nota.txt..path1",
        "nota.txt..path2",
        ("nota (nuvem).txt", "nota (local).txt"),
    )
    .unwrap();
    let resultado = espelhar_na_nuvem(&state, &nuvem.to_string_lossy(), "", &passos).await;
    assert!(
        resultado.is_err(),
        "o espelho devia recusar o destino ocupado"
    );
    assert_eq!(
        fs::read_to_string(nuvem.join("nota.txt")).unwrap(),
        "novo na nuvem"
    );
    // Parou antes de descartar: as duas cópias continuam na nuvem.
    assert!(nuvem.join("nota.txt..path1").is_file());
    assert!(nuvem.join("nota.txt..path2").is_file());

    // O mesmo vale para as variantes de "manter as duas".
    escrever(&nuvem, "nota (nuvem).txt", "variante antiga");
    let passos = plano_de_resolucao(
        "both",
        "nota.txt",
        "nota.txt..path1",
        "nota.txt..path2",
        ("nota (nuvem).txt", "nota (local).txt"),
    )
    .unwrap();
    let resultado = espelhar_na_nuvem(&state, &nuvem.to_string_lossy(), "", &passos).await;
    assert!(resultado.is_err());
    assert_eq!(
        fs::read_to_string(nuvem.join("nota (nuvem).txt")).unwrap(),
        "variante antiga"
    );
    assert!(nuvem.join("nota.txt..path1").is_file());

    state.rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir, &estado_dir] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Achado A2: na ressincronização `newer`, a versão mais velha que perde também
/// do lado da nuvem (`path1`) precisa ficar guardada no `backupDir1`.
#[tokio::test]
async fn ressincronizacao_guarda_a_versao_vencida_da_nuvem() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-a2");
    let local = pasta_temporaria("local-a2");
    let lixeira = pasta_temporaria("lixeira-a2");
    let workdir = pasta_temporaria("work-a2");
    let lixeira_nuvem = PathBuf::from(lixeira_da_nuvem_de_teste(&nuvem));

    escrever(&nuvem, "nota.txt", "versão antiga da nuvem");
    escrever(&local, "nota.txt", "versão nova do computador");
    let depois = std::time::SystemTime::now() + Duration::from_secs(120);
    fs::File::options()
        .write(true)
        .open(local.join("nota.txt"))
        .unwrap()
        .set_modified(depois)
        .unwrap();

    let params = parametros_do_bisync(
        &nuvem.to_string_lossy(),
        &local.to_string_lossy(),
        true,
        vec![],
        &lixeira,
        &lixeira_nuvem.to_string_lossy(),
        "none",
        false,
    );
    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");
    let status = rodar(&rclone, params, &workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");

    assert_eq!(
        fs::read_to_string(nuvem.join("nota.txt")).unwrap(),
        "versão nova do computador"
    );
    let guardadas = walk(&lixeira_nuvem);
    assert!(
        guardadas.iter().any(|caminho| {
            fs::read_to_string(caminho).is_ok_and(|c| c == "versão antiga da nuvem")
        }),
        "a versão vencida da nuvem não foi guardada: {guardadas:?}"
    );

    rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir, &lixeira_nuvem] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Nome de pasta com `[ ]` não pode virar classe de caracteres no filtro: a
/// pasta excluída tem que ficar de fora mesmo assim.
#[tokio::test]
async fn pasta_excluida_com_colchetes_fica_de_fora() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-col");
    let local = pasta_temporaria("local-col");
    let lixeira = pasta_temporaria("lixeira-col");
    let workdir = pasta_temporaria("work-col");

    escrever(&local, "fica.txt", "fica");
    escrever(&local, "Fotos [2020]/a.jpg", "excluída");

    let filtros = vec![format!("- /{}/**", super::escapar_glob("Fotos [2020]"))];
    let params = parametros_do_bisync(
        &nuvem.to_string_lossy(),
        &local.to_string_lossy(),
        true,
        filtros,
        &lixeira,
        &lixeira_da_nuvem_de_teste(&nuvem),
        "none",
        false,
    );

    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");

    let status = rodar(&rclone, params, &workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");
    assert!(nuvem.join("fica.txt").is_file());
    assert!(
        !nuvem.join("Fotos [2020]/a.jpg").exists(),
        "a pasta excluída com colchetes foi sincronizada"
    );

    rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// O limite que `validar_tamanho_da_sessao` aplica cabe de fato no rclone: um
/// par exatamente no limite sincroniza e faz a rodada normal seguinte.
#[cfg(unix)]
#[tokio::test]
async fn par_no_limite_do_nome_da_sessao_sincroniza() {
    use super::{nome_da_sessao_do_bisync, validar_tamanho_da_sessao};
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI: rode scripts/fetch-rclone.sh"
        );
        eprintln!("rclone não encontrado: teste de integração do bisync pulado");
        return;
    }
    // Base curta e fixa (fora do TMPDIR, que pode ser longo).
    let base = PathBuf::from(format!("/tmp/bsl{}", std::process::id()));
    let nuvem = base.join("n");
    let curto = base.join("l");
    let sobra =
        236 - nome_da_sessao_do_bisync(&nuvem.to_string_lossy(), &curto.to_string_lossy()).len();
    let local = base.join(format!("l{}", "x".repeat(sobra)));
    let (nuvem_txt, local_txt) = (nuvem.to_string_lossy(), local.to_string_lossy());
    assert_eq!(nome_da_sessao_do_bisync(&nuvem_txt, &local_txt).len(), 236);
    assert!(validar_tamanho_da_sessao(&nuvem_txt, &local_txt).is_ok());
    let longo = format!("{local_txt}x");
    assert!(validar_tamanho_da_sessao(&nuvem_txt, &longo).is_err());

    fs::create_dir_all(&nuvem).unwrap();
    fs::create_dir_all(&local).unwrap();
    let lixeira = base.join("t");
    let workdir = base.join("w");
    fs::create_dir_all(&workdir).unwrap();
    escrever(&nuvem, "a.txt", "nuvem");
    let params = |resync: bool| {
        parametros_do_bisync(
            &nuvem_txt,
            &local_txt,
            resync,
            vec![],
            &lixeira,
            &format!("{}/c", base.to_string_lossy()),
            "none",
            false,
        )
    };
    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");
    let status = rodar(&rclone, params(true), &workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");
    escrever(&local, "b.txt", "local");
    let status = rodar(&rclone, params(false), &workdir).await;
    assert_eq!(status["success"], true, "rodada normal falhou: {status}");
    assert!(nuvem.join("b.txt").is_file());
    rclone.stop().await;
    let _ = fs::remove_dir_all(&base);
}

/// `Filtro` (a trava de lado vazio) decide igual ao rclone: mesma árvore,
/// mesmas regras, e a lista de arquivos que sobra tem de ser idêntica à do
/// `rclone lsf --filter`.
#[tokio::test]
async fn filtro_da_trava_bate_com_o_rclone() {
    use crate::filtro::Filtro;
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI: rode scripts/fetch-rclone.sh"
        );
        return;
    }
    let raiz = pasta_temporaria("filtro");
    let arquivos = [
        "a.tmp",
        "nota.txt",
        "Docs/b.tmp",
        "Docs/c.txt",
        "Docs/Antigos/2019/x.pdf",
        "Docs/Antigos.txt",
        "proj/node_modules/m/i.js",
        "proj/src/main.rs",
        "Fotos [2020]/f.jpg",
        "Fotos 2021/g.jpg",
        "raiz.log",
        "sub/raiz.log",
        "arquivo1.md",
        "arquivo12.md",
        "Lista/um.txt",
        "Lista/fundo/dois.txt",
        "Cofre Pessoal/s.txt",
        "z/y/fundo.bak",
    ];
    for arquivo in arquivos {
        escrever(&raiz, arquivo, "x");
    }
    let regras: Vec<String> = [
        "- *.tmp",
        "- /Docs/Antigos/**",
        "- node_modules/",
        r"- /Fotos \[2020\]/**",
        "- /raiz.log",
        "- arquivo?.md",
        "- /Lista/*",
        "- /Cofre Pessoal/**",
        "- /Cofre Pessoal",
        "- **/fundo.{bak,old}",
    ]
    .iter()
    .map(|r| r.to_string())
    .collect();

    let binario = crate::rclone::Rclone::find_binary().expect("rclone");
    let mut comando = std::process::Command::new(binario);
    comando.args(["lsf", "-R", "--files-only"]);
    for regra in &regras {
        comando.arg("--filter").arg(regra);
    }
    let saida = comando.arg(&raiz).output().expect("rclone lsf");
    assert!(saida.status.success(), "{saida:?}");
    let mut do_rclone: Vec<String> = String::from_utf8_lossy(&saida.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    do_rclone.sort();

    let filtro = Filtro::novo(&regras);
    let mut do_app: Vec<String> = Vec::new();
    for arquivo in arquivos {
        let mut pasta_fora = false;
        let partes: Vec<&str> = arquivo.split('/').collect();
        for n in 1..partes.len() {
            if filtro.exclui_pasta(&partes[..n].join("/")) {
                pasta_fora = true;
                break;
            }
        }
        if !pasta_fora && !filtro.exclui(arquivo, false) {
            do_app.push(arquivo.to_string());
        }
    }
    do_app.sort();
    assert_eq!(do_app, do_rclone);
    let _ = fs::remove_dir_all(&raiz);
}

/// T1 contra o rclone real: o `job/stop` só cancela o contexto e responde; a
/// parada só pode contar quando o próprio rclone diz que a tarefa terminou.
#[tokio::test]
async fn parar_tarefa_real_so_confirma_com_a_tarefa_terminada() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI: rode scripts/fetch-rclone.sh"
        );
        eprintln!("rclone não encontrado: teste de parada real pulado");
        return;
    }
    let raiz = pasta_temporaria("parada");
    let (origem, destino) = (raiz.join("origem"), raiz.join("destino"));
    fs::create_dir_all(&origem).unwrap();
    fs::create_dir_all(&destino).unwrap();
    // 20 MB a 1 MB/s: a cópia dura bem mais que o teste.
    fs::write(origem.join("grande.bin"), vec![7u8; 20 * 1024 * 1024]).unwrap();

    let state = crate::state::AppState::load(raiz.join("dados"));
    state.rclone.ensure().await.expect("daemon do rclone");
    state
        .rclone
        .call(
            "core/bwlimit",
            json!({ "rate": "1M" }),
            Duration::from_secs(5),
        )
        .await
        .expect("core/bwlimit");
    let resposta = state
        .rclone
        .call(
            "sync/copy",
            json!({
                "srcFs": origem.to_string_lossy(),
                "dstFs": destino.to_string_lossy(),
                "_async": true,
            }),
            Duration::from_secs(10),
        )
        .await
        .expect("sync/copy");
    let job = resposta["jobid"].as_u64().expect("jobid");
    state
        .registrar_job(
            job,
            crate::state::JobRecord {
                profile_id: "p".into(),
                profile_name: "p".into(),
                started_at: 0,
                resync: false,
                done: false,
                misses: 0,
                manual: false,
                filtros: String::new(),
                escritas_locais: None,
                parada_pedida: false,
                geracao: state.rclone.geracao(),
                alvo: ("c:".into(), destino.to_string_lossy().to_string()),
            },
        )
        .await;
    assert!(state.running_job_ids().await.contains(&job));

    assert!(
        super::parar_tarefa_em(
            &state,
            (job, state.rclone.geracao()),
            super::PRAZO_DA_PARADA
        )
        .await,
        "parada não confirmada"
    );
    let status = state
        .rclone
        .call(
            "job/status",
            json!({ "jobid": job }),
            Duration::from_secs(5),
        )
        .await
        .expect("job/status");
    assert_eq!(status["finished"].as_bool(), Some(true), "{status}");
    assert!(!state.running_job_ids().await.contains(&job));
    // Cancelada no meio: o arquivo não chegou inteiro.
    let copiado = fs::metadata(destino.join("grande.bin"))
        .map(|m| m.len())
        .unwrap_or(0);
    assert!(copiado < 20 * 1024 * 1024);

    state.rclone.stop().await;
    let _ = fs::remove_dir_all(&raiz);
}

/// Conta de teste definida só por variáveis de ambiente (`alias` para uma
/// pasta temporária): o `rclone.conf` do usuário não é lido nem alterado
/// para ela. Devolve o nome da conta.
fn conta_de_teste(nome: &str, base: &Path) -> String {
    let conta = format!("brisateste{nome}{}", std::process::id());
    let prefixo = format!("RCLONE_CONFIG_{}", conta.to_uppercase());
    std::env::set_var(format!("{prefixo}_TYPE"), "alias");
    std::env::set_var(format!("{prefixo}_REMOTE"), base);
    conta
}

fn perfil_real(id: &str, conta: &str, local: &Path) -> crate::models::Profile {
    crate::models::Profile {
        id: id.into(),
        account: conta.into(),
        remote_path: "nuvem".into(),
        local_path: local.to_string_lossy().to_string(),
        enabled: true,
        resync_needed: false,
        // Já sincronizou: a conferência de lados sempre roda.
        last_sync: Some(1),
        last_error: None,
        last_error_code: None,
        last_bytes: 0,
        excluded_folders: vec![],
        sync_interval_min: None,
        filters_applied: None,
        deletes_blocked: false,
    }
}

/// Remove do cache do rclone as listas e travas deste teste ao sair do escopo,
/// inclusive se o teste falhar no meio (o fluxo real não passa `workdir`, então
/// o bisync grava no cache padrão). O rclone nomeia a sessão pelo caminho real
/// por trás do `alias`: casa pelo nome único da pasta temporária do teste.
struct LimpezaDoCache {
    dir: PathBuf,
    marca: String,
}

impl LimpezaDoCache {
    async fn preparar(state: &crate::state::AppState, raiz: &Path) -> Self {
        state.rclone.ensure().await.expect("daemon do rclone");
        let caminhos = state
            .rclone
            .call("config/paths", json!({}), Duration::from_secs(5))
            .await
            .expect("config/paths");
        Self {
            dir: Path::new(caminhos["cache"].as_str().expect("cache")).join("bisync"),
            marca: raiz.file_name().unwrap().to_string_lossy().to_string(),
        }
    }
}

impl Drop for LimpezaDoCache {
    fn drop(&mut self) {
        if let Ok(entradas) = fs::read_dir(&self.dir) {
            for entrada in entradas.flatten() {
                if entrada.file_name().to_string_lossy().contains(&self.marca) {
                    let _ = fs::remove_file(entrada.path());
                }
            }
        }
    }
}

// Sem teste de ponta a ponta da T10 aqui: o backend local do rclone 1.75.2
// lista uma pasta sem permissão como **vazia** (HTTP 200, `list: []`), não como
// erro, então não há como simular offline uma listagem que falha. A pasta
// "vazia" cai na trava de lado vazio. A T10 é coberta por
// `listagem_que_falha_adia_a_rodada_e_guarda_o_erro_bruto` (sincronia.rs).

/// Fluxo completo de `start_profile_inner` com rclone real: admissão, `_group`
/// da rodada (para reencontrá-la se a resposta se perder) e registro.
#[tokio::test]
async fn rodada_real_comeca_registrada_e_com_o_grupo_da_rodada() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        eprintln!("rclone não encontrado: teste pulado");
        return;
    }
    let raiz = pasta_temporaria("fluxo");
    let (base, local) = (raiz.join("base"), raiz.join("local"));
    escrever(&base.join("nuvem"), "da-nuvem.txt", "n");
    escrever(&local, "do-computador.txt", "l");

    let conta = conta_de_teste("fluxo", &base);
    let state = crate::state::AppState::load(raiz.join("dados"));
    let _limpeza = LimpezaDoCache::preparar(&state, &raiz).await;
    state
        .profiles
        .lock()
        .await
        .push(perfil_real("p-fluxo", &conta, &local));
    super::start_profile_inner(&state, "p-fluxo", false, false, false)
        .await
        .expect("rodada");

    let ids = state.running_job_ids().await;
    assert_eq!(ids.len(), 1, "a rodada fica registrada");
    let mut status = Value::Null;
    for _ in 0..240 {
        status = state
            .rclone
            .call(
                "job/status",
                json!({ "jobid": ids[0] }),
                Duration::from_secs(5),
            )
            .await
            .expect("job/status");
        if status["finished"].as_bool() == Some(true) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(
        status["group"]
            .as_str()
            .is_some_and(|g| g.starts_with("brisasync/p-fluxo/")),
        "{status}"
    );
    assert_eq!(status["success"].as_bool(), Some(true), "{status}");
    assert!(local.join("da-nuvem.txt").is_file());
    assert!(base.join("nuvem").join("do-computador.txt").is_file());

    state.rclone.stop().await;
    let _ = fs::remove_dir_all(&raiz);
}

//! Teste de integração do fluxo de sincronização: sobe o daemon do rclone de
//! verdade e roda `sync/bisync` entre duas pastas locais (a "nuvem" é só outra
//! pasta), com exatamente os parâmetros de `parametros_do_bisync`.
//!
//! Precisa do binário do rclone: `BRISASYNC_RCLONE`, a cópia em
//! `src-tauri/resources/` (baixada por `scripts/fetch-rclone.sh`) ou o PATH.
//! Sem rclone o teste é pulado localmente, mas falha no CI (`CI` definido).

use super::files::{
    aplicar_no_disco, collect_conflict_files, espelhar_na_nuvem, esvaziar_lixeira_da_nuvem,
    filtro_do_tamanho, fs_do_tamanho, plano_de_resolucao, tamanho_da_lixeira_da_nuvem,
    ConflictSlot,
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

pub(super) fn pasta_temporaria(nome: &str) -> PathBuf {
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

pub(super) fn achar_rclone() -> bool {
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

pub(super) fn escrever(dir: &Path, nome: &str, conteudo: &str) {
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

pub(super) fn walk(dir: &Path) -> Vec<PathBuf> {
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

/// Todos os arquivos de um lado mudaram (horário de verão, pasta copiada de
/// novo por cima): o bisync para com "all files were changed" e só segue com
/// `force` — o mesmo caminho da confirmação das exclusões barradas.
#[tokio::test]
async fn todos_os_arquivos_mudados_so_passam_com_confirmacao() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }

    let nuvem = pasta_temporaria("nuvem-todos");
    let local = pasta_temporaria("local-todos");
    let lixeira = pasta_temporaria("lixeira-todos");
    let workdir = pasta_temporaria("work-todos");

    for nome in ["a.txt", "b.txt"] {
        escrever(&nuvem, nome, nome);
    }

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

    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");

    let mut primeira = params(false);
    primeira["resync"] = json!(true);
    let status = rodar(&rclone, primeira, &workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");

    // O usuário reescreve todos os arquivos no computador.
    std::thread::sleep(Duration::from_millis(1100));
    escrever(&local, "a.txt", "a nova");
    escrever(&local, "b.txt", "b nova");

    let status = rodar(&rclone, params(false), &workdir).await;
    assert_eq!(status["error"], "all files were changed", "{status}");
    let erro = crate::monitor::texto::erro_da_rodada(
        status["error"].as_str().unwrap_or_default(),
        status["output"]["output"].as_str().unwrap_or_default(),
    );
    assert!(crate::monitor::texto::barrou_por_seguranca(&erro));
    assert_eq!(
        crate::monitor::texto::codigo_do_erro(&erro),
        Some("todos_mudaram")
    );
    assert!(!crate::monitor::texto::needs_resync(&erro));
    assert_eq!(fs::read_to_string(nuvem.join("a.txt")).unwrap(), "a.txt");

    let status = rodar(&rclone, params(true), &workdir).await;
    assert_eq!(
        status["success"], true,
        "rodada confirmada falhou: {status}"
    );
    assert_eq!(fs::read_to_string(nuvem.join("a.txt")).unwrap(), "a nova");
    assert_eq!(fs::read_to_string(nuvem.join("b.txt")).unwrap(), "b nova");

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
    espelhar_na_nuvem(
        &state,
        &nuvem.to_string_lossy(),
        "",
        &passos,
        &lixeira_da_nuvem_de_teste(&nuvem),
    )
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
    let lixeira_da_nuvem = PathBuf::from(lixeira_da_nuvem_de_teste(&nuvem));
    for dir in [
        &nuvem,
        &local,
        &lixeira,
        &workdir,
        &estado_dir,
        &lixeira_da_nuvem,
    ] {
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
    espelhar_na_nuvem(
        &state,
        &nuvem.to_string_lossy(),
        "",
        &passos,
        &lixeira_da_nuvem_de_teste(&nuvem),
    )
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
    let lixeira_da_nuvem = PathBuf::from(lixeira_da_nuvem_de_teste(&nuvem));
    for dir in [
        &nuvem,
        &local,
        &lixeira,
        &workdir,
        &estado_dir,
        &lixeira_da_nuvem,
    ] {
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
    espelhar_na_nuvem(
        &state,
        &nuvem.to_string_lossy(),
        "",
        &passos,
        &lixeira_da_nuvem_de_teste(&nuvem),
    )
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
    let lixeira_da_nuvem = PathBuf::from(lixeira_da_nuvem_de_teste(&nuvem));
    for dir in [
        &nuvem,
        &local,
        &lixeira,
        &workdir,
        &estado_dir,
        &lixeira_da_nuvem,
    ] {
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
    let resultado = espelhar_na_nuvem(
        &state,
        &nuvem.to_string_lossy(),
        "",
        &passos,
        &lixeira_da_nuvem_de_teste(&nuvem),
    )
    .await;
    assert!(
        resultado.is_err(),
        "o espelho devia recusar o destino ocupado"
    );
    assert_eq!(
        fs::read_to_string(nuvem.join("nota.txt")).unwrap(),
        "novo na nuvem"
    );
    // As duas cópias saíram do caminho do conflito novo, para a lixeira.
    let guardados = || {
        let lidos = walk(Path::new(&lixeira_da_nuvem_de_teste(&nuvem)));
        let textos = lidos.iter().map(|c| fs::read_to_string(c).unwrap());
        textos.collect::<std::collections::BTreeSet<_>>()
    };
    let duas = ["versão da nuvem", "versão do computador"].map(String::from);
    assert_eq!(guardados(), duas.clone().into());
    assert!(!nuvem.join("nota.txt..path1").exists());
    assert!(!nuvem.join("nota.txt..path2").exists());

    // Em "manter as duas" a variante ocupada também fica, e as cópias também.
    escrever(&nuvem, "nota.txt..path1", "versão da nuvem");
    escrever(&nuvem, "nota.txt..path2", "versão do computador");
    escrever(&nuvem, "nota (nuvem).txt", "variante antiga");
    let passos = plano_de_resolucao(
        "both",
        "nota.txt",
        "nota.txt..path1",
        "nota.txt..path2",
        ("nota (nuvem).txt", "nota (local).txt"),
    )
    .unwrap();
    let resultado = espelhar_na_nuvem(
        &state,
        &nuvem.to_string_lossy(),
        "",
        &passos,
        &lixeira_da_nuvem_de_teste(&nuvem),
    )
    .await;
    assert!(resultado.is_err());
    assert_eq!(
        fs::read_to_string(nuvem.join("nota (nuvem).txt")).unwrap(),
        "variante antiga"
    );
    assert!(nuvem.join("nota.txt..path1").is_file());

    state.rclone.stop().await;
    let lixeira_da_nuvem = PathBuf::from(lixeira_da_nuvem_de_teste(&nuvem));
    for dir in [
        &nuvem,
        &local,
        &lixeira,
        &workdir,
        &estado_dir,
        &lixeira_da_nuvem,
    ] {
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
                modo: Default::default(),
                lixeira: None,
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

/// Tamanho de pasta da aba Arquivos com o rclone real: o pedido mede a pasta
/// aberta, não a conta inteira, e na raiz deixa a lixeira da nuvem de fora.
#[tokio::test]
async fn tamanho_da_pasta_mede_so_a_pasta_aberta() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI: rode scripts/fetch-rclone.sh"
        );
        eprintln!("rclone não encontrado: teste do tamanho de pasta pulado");
        return;
    }
    let raiz = pasta_temporaria("tamanho");
    let nuvem = raiz.join("nuvem");
    escrever(&nuvem, "Docs/Sub/a.txt", "aaaa");
    escrever(&nuvem, "Docs/b.txt", "bb");
    escrever(&nuvem, "raiz.txt", "cccccccc");
    escrever(
        &nuvem,
        ".brisasync-lixeira/p1/2026-12-16/x.txt",
        "xxxxxxxxxxxxxxxx",
    );
    let conta = conta_de_teste("tamanho", &nuvem);

    let state = crate::state::AppState::load(raiz.join("dados"));
    state.rclone.ensure().await.expect("daemon do rclone");
    let medir = |caminho: &'static str| {
        let rclone = &state.rclone;
        let conta = conta.clone();
        async move {
            let saida = rclone
                .call(
                    "operations/size",
                    json!({
                        "fs": fs_do_tamanho(&conta, caminho),
                        "_filter": { "FilterRule": filtro_do_tamanho("drive", caminho) },
                    }),
                    Duration::from_secs(30),
                )
                .await
                .expect("operations/size");
            (
                saida["count"].as_u64().unwrap(),
                saida["bytes"].as_u64().unwrap(),
            )
        }
    };
    assert_eq!(medir("Docs/Sub").await, (1, 4));
    assert_eq!(medir("/Docs/").await, (2, 6));
    // Raiz: tudo menos a lixeira da nuvem.
    assert_eq!(medir("").await, (3, 14));

    state.rclone.stop().await;
    let _ = fs::remove_dir_all(&raiz);
}

/// Conta de teste definida só por variáveis de ambiente (`alias` para uma
/// pasta temporária): o `rclone.conf` do usuário não é lido nem alterado
/// para ela. Devolve o nome da conta.
pub(super) fn conta_de_teste(nome: &str, base: &Path) -> String {
    let conta = format!("brisateste{nome}{}", std::process::id());
    let prefixo = format!("RCLONE_CONFIG_{}", conta.to_uppercase());
    std::env::set_var(format!("{prefixo}_TYPE"), "alias");
    std::env::set_var(format!("{prefixo}_REMOTE"), base);
    conta
}

pub(super) fn perfil_real(id: &str, conta: &str, local: &Path) -> crate::models::Profile {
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
        itens_na_ultima_rodada: None,
        modo: Default::default(),
        vazio_aceito: false,
    }
}

/// Remove do cache do rclone as listas e travas deste teste ao sair do escopo,
/// inclusive se o teste falhar no meio (o fluxo real não passa `workdir`, então
/// o bisync grava no cache padrão). O rclone nomeia a sessão pelo caminho real
/// por trás do `alias`: casa pelo nome único da pasta temporária do teste.
pub(super) struct LimpezaDoCache {
    dir: PathBuf,
    marca: String,
}

impl LimpezaDoCache {
    pub(super) async fn preparar(state: &crate::state::AppState, raiz: &Path) -> Self {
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

// Sem teste de ponta a ponta da T10 aqui: o backend local do rclone 1.76.1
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
    super::start_profile_with(&state, "p-fluxo", false, false, false)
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

/// O nome da sessão que o app calcula (e com o qual reconhece a trava `.lck`
/// órfã do par) é o mesmo que o rclone usa no workdir, inclusive com `{…}`
/// (o rclone tira o primeiro trecho), espaços, acentos e caminho local não
/// normalizado (`..`, barra no fim).
#[cfg(unix)]
#[tokio::test]
async fn nome_da_sessao_bate_com_o_do_rclone_real() {
    use super::nome_da_sessao_do_bisync;
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI: rode scripts/fetch-rclone.sh"
        );
        eprintln!("rclone não encontrado: teste de integração do bisync pulado");
        return;
    }
    let base = PathBuf::from(format!("/tmp/bsn{}", std::process::id()));
    let workdir = base.join("w");
    fs::create_dir_all(&workdir).unwrap();
    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");
    let pares = [
        ("nu {2020} vem", "l {a}b{c} ç é", ""),
        ("x}y{z}", "sp  dois", "/../sp  dois/"),
        ("Ação [1]", "ok", "/"),
    ];
    for (nuvem, local, sufixo) in pares {
        let (nuvem, pasta_local) = (base.join(nuvem), base.join(local));
        escrever(&nuvem, "a.txt", "nuvem");
        fs::create_dir_all(&pasta_local).unwrap();
        let nuvem_txt = nuvem.to_string_lossy().to_string();
        let local_txt = format!("{}{sufixo}", pasta_local.to_string_lossy());
        let params = parametros_do_bisync(
            &nuvem_txt,
            &local_txt,
            true,
            vec![],
            &base.join("t"),
            &format!("{}/c", base.to_string_lossy()),
            "none",
            false,
        );
        let status = rodar(&rclone, params, &workdir).await;
        assert_eq!(status["success"], true, "resync falhou: {status}");
        let nome = nome_da_sessao_do_bisync(&nuvem_txt, &local_txt);
        assert_eq!(status["output"]["session"], nome.as_str(), "{status}");
        assert!(
            workdir.join(format!("{nome}.path1.lst")).is_file(),
            "{nome}.path1.lst não existe; há: {:?}",
            fs::read_dir(&workdir)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect::<Vec<_>>()
        );
    }
    rclone.stop().await;
    let _ = fs::remove_dir_all(&base);
}

/// A limpeza de travas acha a pasta delas pelo `cache` do `config/paths`, mas o
/// bisync usa o workdir padrão, fixado quando o rclone inicia e que ignora o
/// `RCLONE_CACHE_DIR`. Com essa variável no ambiente do usuário os dois
/// divergiam; o daemon do app roda sem ela, e os dois coincidem.
#[cfg(unix)]
#[tokio::test]
async fn pasta_das_travas_e_o_workdir_do_bisync_mesmo_com_rclone_cache_dir() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI: rode scripts/fetch-rclone.sh"
        );
        eprintln!("rclone não encontrado: teste de integração do bisync pulado");
        return;
    }
    let base = pasta_temporaria("cache-dir");
    let (nuvem, local) = (base.join("n"), base.join("l"));
    escrever(&nuvem, "a.txt", "nuvem");
    fs::create_dir_all(&local).unwrap();
    std::env::set_var("RCLONE_CACHE_DIR", base.join("cache-do-usuario"));
    let rclone = Rclone::new();
    let subiu = rclone.ensure().await;
    std::env::remove_var("RCLONE_CACHE_DIR");
    subiu.expect("daemon do rclone");
    let caminhos = rclone
        .call("config/paths", json!({}), Duration::from_secs(5))
        .await
        .expect("config/paths");
    let mut params = parametros_do_bisync(
        &nuvem.to_string_lossy(),
        &local.to_string_lossy(),
        true,
        vec![],
        &base.join("t"),
        &format!("{}/c", base.to_string_lossy()),
        "none",
        false,
    );
    params["_async"] = json!(false);
    let saida = rclone
        .call("sync/bisync", params, Duration::from_secs(60))
        .await
        .expect("sync/bisync");
    // Sem deixar listas no cache real.
    if let Some(base_das_listas) = saida["basePath"].as_str() {
        for sufixo in [".path1.lst", ".path2.lst"] {
            let _ = fs::remove_file(format!("{base_das_listas}{sufixo}"));
        }
    }
    rclone.stop().await;
    let _ = fs::remove_dir_all(&base);
    let das_travas = Path::new(caminhos["cache"].as_str().expect("cache")).join("bisync");
    assert_eq!(
        Path::new(saida["workDir"].as_str().expect("workDir")),
        das_travas,
        "{saida}"
    );
}

/// Bytes, total e transferências do `core/stats` sem grupo — o que
/// `snapshot` mostra na barra de progresso.
async fn estatisticas_globais(rclone: &Rclone) -> (u64, u64, u64) {
    let stats = rclone
        .call("core/stats", json!({}), Duration::from_secs(5))
        .await
        .expect("core/stats");
    (
        stats["bytes"].as_u64().unwrap_or(0),
        stats["totalBytes"].as_u64().unwrap_or(0),
        stats["transfers"].as_u64().unwrap_or(0),
    )
}

/// O `core/stats` sem grupo soma todos os grupos guardados no daemon, e o
/// rclone não apaga o de uma tarefa que terminou: sem o descarte, a próxima
/// rodada já começaria com os bytes das anteriores na barra de progresso.
#[tokio::test]
async fn rodada_concluida_nao_deixa_estatisticas_no_daemon() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        eprintln!("rclone não encontrado: teste pulado");
        return;
    }
    let raiz = pasta_temporaria("stats");
    let (base, local) = (raiz.join("base"), raiz.join("local"));
    escrever(&base.join("nuvem"), "da-nuvem.txt", "conteudo da nuvem");
    escrever(&local, "do-computador.txt", "conteudo local");

    let conta = conta_de_teste("stats", &base);
    let state = crate::state::AppState::load(raiz.join("dados"));
    let _limpeza = LimpezaDoCache::preparar(&state, &raiz).await;
    state
        .profiles
        .lock()
        .await
        .push(perfil_real("p-stats", &conta, &local));
    super::start_profile_with(&state, "p-stats", false, false, false)
        .await
        .expect("rodada");
    let ids = state.running_job_ids().await;
    assert_eq!(ids.len(), 1);
    let geracao = state.rclone.geracao();

    // Como o monitor: lê a tarefa até ela terminar.
    let mut terminou = false;
    for _ in 0..240 {
        if let Some(resultado) = crate::monitor::ler_tarefa(&state, ids[0], geracao).await {
            if resultado.finished {
                assert!(resultado.success, "{}", resultado.error);
                terminou = true;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(terminou, "a rodada não terminou");
    assert!(local.join("da-nuvem.txt").is_file());
    assert_eq!(
        estatisticas_globais(&state.rclone).await,
        (0, 0, 0),
        "o grupo da rodada concluída ficou no daemon"
    );

    // Envio da aba Arquivos: também não fica somado.
    let (envio, stats) = state
        .rclone
        .call_transferencia(
            "operations/copyfile",
            json!({
                "srcFs": local.to_string_lossy(),
                "srcRemote": "do-computador.txt",
                "dstFs": base.to_string_lossy(),
                "dstRemote": "copia.txt",
            }),
            Duration::from_secs(30),
        )
        .await;
    assert!(envio.is_ok(), "{envio:?}");
    assert_eq!(
        stats.expect("core/stats")["bytes"],
        14,
        "lido antes do descarte"
    );
    assert!(base.join("copia.txt").is_file());
    assert_eq!(estatisticas_globais(&state.rclone).await, (0, 0, 0));

    state.rclone.stop().await;
    let _ = fs::remove_dir_all(&raiz);
}

/// A poda da lixeira da nuvem com o `fs` de apagar de vez (`conta,opcao=valor:`,
/// ver `fs_para_apagar_de_vez`) é aceita pela API RC: o `operations/purge` e o
/// `operations/rmdirs` passam e apagam as pastas vencidas, e as recentes ficam.
#[tokio::test]
async fn poda_da_lixeira_apaga_de_vez_com_opcao_na_conexao() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI: rode scripts/fetch-rclone.sh"
        );
        eprintln!("rclone não encontrado: teste da poda da lixeira pulado");
        return;
    }
    let raiz = pasta_temporaria("poda");
    let state = crate::state::AppState::load(raiz.join("dados"));
    let recente = super::dia_da_lixeira(super::now_ms());
    // As contas vêm do ambiente: todas definidas antes de subir o daemon.
    let mut casos = Vec::new();
    for provedor in ["drive", "onedrive", "dropbox", "nextcloud"] {
        let nuvem = raiz.join(format!("nuvem-{provedor}"));
        escrever(&nuvem, ".brisasync-lixeira/p1/2020-01-01/a.txt", "a");
        escrever(&nuvem, ".brisasync-lixeira/envios/2020-01-02/b.txt", "b");
        escrever(
            &nuvem,
            &format!(".brisasync-lixeira/envios/{recente}/c.txt"),
            "c",
        );
        escrever(&nuvem, "solta/2020-01-03/d.txt", "d");
        let conta = conta_de_teste(&format!("poda{provedor}"), &nuvem);
        casos.push((provedor, nuvem, conta));
    }
    state.rclone.ensure().await.expect("daemon do rclone");
    for (provedor, nuvem, conta) in &casos {
        // O pedido cru, como a poda o monta.
        state
            .rclone
            .call(
                "operations/purge",
                super::parametros_da_poda_de_dia(
                    &super::fs_para_apagar_de_vez(conta, provedor),
                    "solta",
                    "2020-01-03",
                ),
                Duration::from_secs(30),
            )
            .await
            .unwrap_or_else(|erro| panic!("operations/purge em {provedor}: {erro}"));
        assert!(!nuvem.join("solta/2020-01-03").exists(), "{provedor}");

        super::podar_lixeiras_da_conta(&state, conta, provedor).await;
        let lixeira = nuvem.join(".brisasync-lixeira");
        // Pasta removida do app e sem nenhum dia: sai inteira (`rmdirs`).
        assert!(!lixeira.join("p1").exists(), "{provedor}");
        assert!(!lixeira.join("envios/2020-01-02").exists(), "{provedor}");
        assert!(
            lixeira.join(format!("envios/{recente}/c.txt")).is_file(),
            "{provedor}"
        );
    }
    state.rclone.stop().await;
    let _ = fs::remove_dir_all(&raiz);
}

/// Lixeira da nuvem pela API real do rclone: mede, esvazia só o que não está em
/// rodada nem em envio (`adiado`), apaga os dias antigos inteiros e, da pasta
/// de hoje, só os arquivos (as pastas ficam: no Drive/OneDrive o `fs` em cache
/// do `backupDir1` guarda o ID delas). Logo depois, uma rodada real do bisync
/// com o `backupDir1` de hoje segue gravando na lixeira.
#[tokio::test]
async fn lixeira_da_nuvem_mede_e_esvazia_sem_tocar_na_pasta_em_rodada() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI: rode scripts/fetch-rclone.sh"
        );
        eprintln!("rclone não encontrado: teste da lixeira da nuvem pulado");
        return;
    }
    let hoje = super::dia_da_lixeira(super::now_ms());
    let raiz = pasta_temporaria("lixeira-nuvem");
    let nuvem = raiz.join("nuvem");
    let local = raiz.join("local");
    fs::create_dir_all(&local).unwrap();
    escrever(&nuvem, "Documentos/fica.txt", "não é lixeira");
    escrever(&nuvem, "Documentos/vai-sumir.txt", "apagado no computador");
    escrever(
        &nuvem,
        &format!(".brisasync-lixeira/p1/{hoje}/Sub/a.txt"),
        "aaaa",
    );
    escrever(&nuvem, ".brisasync-lixeira/p1/2020-01-01/velho.txt", "v");
    escrever(
        &nuvem,
        &format!(".brisasync-lixeira/envios/{hoje}/b.txt"),
        "bb",
    );
    escrever(&nuvem, &format!(".brisasync-lixeira/p2/{hoje}/c.txt"), "c");
    escrever(&nuvem, ".brisasync-lixeira/solto.txt", "ddddd");
    let conta = conta_de_teste("lixeira", &nuvem);
    // As contas vêm do ambiente do daemon: as duas antes de ele subir.
    fs::create_dir_all(raiz.join("vazia")).unwrap();
    let outra = conta_de_teste("semlixeira", &raiz.join("vazia"));

    let state = crate::state::AppState::load(raiz.join("dados"));
    let antes = tamanho_da_lixeira_da_nuvem(&state, &conta, "alias")
        .await
        .expect("tamanho da lixeira");
    assert_eq!((antes.count, antes.bytes), (5, 13));
    // Guardada: um arquivo novo não aparece até a validade passar ou um
    // esvaziar invalidar a medida.
    escrever(&nuvem, &format!(".brisasync-lixeira/p1/{hoje}/z.txt"), "z");
    let guardada = tamanho_da_lixeira_da_nuvem(&state, &conta, "alias")
        .await
        .unwrap();
    assert_eq!((guardada.count, guardada.bytes), (5, 13));

    // p2 em rodada (reservada) e um envio em curso: as duas ficam intactas.
    assert!(state.begin_start("p2").await);
    let envio = state.lixeira_nuvem.comecar_envio(&conta).unwrap();
    let resultado = esvaziar_lixeira_da_nuvem(&state, &conta, "drive")
        .await
        .expect("esvaziar o que não está ocupado");
    assert!(resultado.adiado && resultado.liberou);
    assert!(!resultado.na_lixeira_do_provedor);
    assert_eq!(resultado.erro, None);
    let lixeira = nuvem.join(".brisasync-lixeira");
    // Hoje: arquivos saem, pastas ficam. Dia antigo: sai inteiro.
    assert!(lixeira.join(format!("p1/{hoje}/Sub")).is_dir());
    assert!(!lixeira.join(format!("p1/{hoje}/Sub/a.txt")).exists());
    assert!(!lixeira.join(format!("p1/{hoje}/z.txt")).exists());
    assert!(!lixeira.join("p1/2020-01-01").exists());
    assert!(!lixeira.join("solto.txt").exists());
    assert!(lixeira.join(format!("p2/{hoje}/c.txt")).is_file());
    assert!(lixeira.join(format!("envios/{hoje}/b.txt")).is_file());
    assert!(nuvem.join("Documentos/fica.txt").is_file());
    // A reserva de p2 continua a do teste (a de p1 foi liberada).
    assert!(!state.begin_start("p2").await);
    assert!(state.begin_start("p1").await);
    state.end_start("p1").await;
    assert!(state.lixeira_nuvem.esvaziando().is_empty());

    // Logo depois, uma rodada real com o `backupDir1` de hoje ainda grava nele.
    // O 404 por ID em cache (o `fs` do `backupDir1` guarda o ID da pasta do
    // dia no Drive e no OneDrive) não se reproduz com alias/local, que vão por
    // caminho: a proteção (pastas de dia preservadas) se apoia no fonte do
    // rclone. Aqui fica provado que a pasta de hoje segue utilizável.
    let params = |resync: bool| {
        super::parametros_do_bisync(
            &format!("{conta}:Documentos"),
            &local.to_string_lossy(),
            resync,
            Vec::new(),
            &raiz.join("lixeira-local"),
            &super::lixeira_da_nuvem_do_dia(&conta, "p1", super::now_ms()),
            "none",
            false,
        )
    };
    let workdir = raiz.join("work");
    fs::create_dir_all(&workdir).unwrap();
    let status = rodar(&state.rclone, params(true), &workdir).await;
    assert_eq!(status["success"], true, "resync: {status}");
    fs::remove_file(local.join("vai-sumir.txt")).unwrap();
    let status = rodar(&state.rclone, params(false), &workdir).await;
    assert_eq!(status["success"], true, "bisync: {status}");
    assert!(!nuvem.join("Documentos/vai-sumir.txt").exists());
    assert!(
        lixeira.join(format!("p1/{hoje}/vai-sumir.txt")).is_file(),
        "{:?}",
        walk(&lixeira)
    );

    // Enquanto o `envios/` é apagado, um envio novo na conta é recusado.
    drop(envio);
    {
        let _bloqueio = state.lixeira_nuvem.bloquear_envios(&conta).unwrap();
        let erro = state.lixeira_nuvem.comecar_envio(&conta).err().unwrap();
        assert_eq!(erro.code.as_deref(), Some("lixeira_esvaziando"));
    }

    state.end_start("p2").await;
    let resultado = esvaziar_lixeira_da_nuvem(&state, &conta, "alias")
        .await
        .expect("esvaziar o resto");
    assert!(resultado.liberou && !resultado.adiado && resultado.erro.is_none());
    // Sobram só pastas vazias: o tamanho conta só arquivos, e a tela diz "Vazia".
    let depois = tamanho_da_lixeira_da_nuvem(&state, &conta, "alias")
        .await
        .expect("tamanho depois");
    assert_eq!((depois.count, depois.bytes, depois.sizeless), (0, 0, 0));
    assert!(lixeira.join(format!("envios/{hoje}")).is_dir());
    assert!(nuvem.join("Documentos/fica.txt").is_file());

    // Lixeira que nunca existiu: vazia, sem erro.
    let vazia = tamanho_da_lixeira_da_nuvem(&state, &outra, "alias")
        .await
        .expect("lixeira inexistente");
    assert_eq!((vazia.count, vazia.bytes), (0, 0));
    assert_eq!(
        esvaziar_lixeira_da_nuvem(&state, &outra, "alias")
            .await
            .expect("esvaziar lixeira inexistente"),
        Default::default()
    );

    state.rclone.stop().await;
    let _ = fs::remove_dir_all(&raiz);
}

/// Uma rodada pelo caminho do app, do pedido à gravação na pasta. Devolve o
/// erro que o rclone deu (vazio = sucesso).
pub(super) async fn rodada_do_app(
    state: &crate::state::AppState,
    id: &str,
    confirmar: bool,
) -> String {
    super::start_profile_with(state, id, false, confirmar, true)
        .await
        .expect("rodada");
    for _ in 0..600 {
        for (job, record) in state.pending_jobs().await {
            let Some(r) = crate::monitor::ler_tarefa(state, job, record.geracao).await else {
                continue;
            };
            if !r.finished {
                continue;
            }
            let mut pastas = state.profiles.lock().await;
            assert!(crate::monitor::aplicar_resultado(
                &mut pastas[0],
                &record,
                r.success,
                &r.error,
                &r.error,
                r.itens,
            ));
            state.mark_job_done(job, record.geracao).await;
            return r.error;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("a rodada não terminou");
}

/// Numa pasta grande, o limite por quantidade barra bem antes da metade, e
/// nada some do outro lado até a confirmação.
#[tokio::test]
async fn limite_por_quantidade_barra_antes_da_metade() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        eprintln!("rclone não encontrado: teste pulado");
        return;
    }
    let raiz = pasta_temporaria("quantidade");
    let (base, local) = (raiz.join("base"), raiz.join("local"));
    let nuvem = base.join("nuvem");
    for i in 0..1000 {
        escrever(&nuvem, &format!("a{i}.txt"), "x");
    }
    fs::create_dir_all(&local).unwrap();
    let conta = conta_de_teste("quantidade", &base);
    let state = crate::state::AppState::load(raiz.join("dados"));
    let _limpeza = LimpezaDoCache::preparar(&state, &raiz).await;
    state.settings.lock().await.max_exclusoes = 100;
    let mut perfil = perfil_real("p-qtd", &conta, &local);
    perfil.resync_needed = true;
    perfil.last_sync = None;
    state.profiles.lock().await.push(perfil);
    let itens = || async { state.profiles.lock().await[0].itens_na_ultima_rodada };
    let apagar = |faixa: std::ops::Range<u32>| {
        for i in faixa {
            fs::remove_file(local.join(format!("a{i}.txt"))).unwrap();
        }
    };

    assert_eq!(rodada_do_app(&state, "p-qtd", false).await, "");
    assert_eq!(itens().await, Some(1000));

    apagar(0..90);
    assert_eq!(rodada_do_app(&state, "p-qtd", false).await, "");
    assert_eq!(itens().await, Some(910));

    apagar(90..240);
    assert_eq!(
        rodada_do_app(&state, "p-qtd", false).await,
        "too many deletes"
    );
    assert_eq!(walk(&nuvem).len(), 910, "nada pode sumir da nuvem");
    assert_eq!(itens().await, Some(910));
    assert!(state.profiles.lock().await[0].deletes_blocked);

    assert_eq!(rodada_do_app(&state, "p-qtd", true).await, "");
    assert_eq!(walk(&nuvem).len(), 760);
    assert_eq!(itens().await, Some(760));

    state.rclone.stop().await;
    let _ = fs::remove_dir_all(&raiz);
}

/// Conta que, como o Drive e o OneDrive, dá o próprio nome às listas do bisync
/// (o `alias` de `conta_de_teste` usa o caminho real por baixo).
pub(super) fn conta_com_nome_proprio(nome: &str, base: &Path) -> String {
    let conta = conta_de_teste(nome, base);
    let prefixo = format!("RCLONE_CONFIG_{}", conta.to_uppercase());
    std::env::set_var(format!("{prefixo}_TYPE"), "chunker");
    conta
}

/// O limite sai da lista que o rclone vai usar como base, não do número salvo:
/// sem contagem (pasta vinda da 1.2.1) ou com uma velha, já vale na rodada.
#[tokio::test]
async fn limite_vale_com_contagem_salva_ausente_ou_velha() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        eprintln!("rclone não encontrado: teste pulado");
        return;
    }
    let raiz = pasta_temporaria("vigente");
    let (base, local) = (raiz.join("base"), raiz.join("local"));
    let nuvem = base.join("nuvem");
    for i in 0..1000 {
        escrever(&nuvem, &format!("a{i}.txt"), "x");
    }
    fs::create_dir_all(&local).unwrap();
    let conta = conta_com_nome_proprio("vigente", &base);
    let state = crate::state::AppState::load(raiz.join("dados"));
    let _limpeza = LimpezaDoCache::preparar(&state, &raiz).await;
    state.settings.lock().await.max_exclusoes = 100;
    let mut perfil = perfil_real("p-vig", &conta, &local);
    perfil.resync_needed = true;
    perfil.last_sync = None;
    state.profiles.lock().await.push(perfil);

    assert_eq!(rodada_do_app(&state, "p-vig", false).await, "");
    for i in 0..200 {
        fs::remove_file(local.join(format!("a{i}.txt"))).unwrap();
    }
    // 20% da lista: passaria nos 50% que valeriam sem contagem (ou com a
    // velha, de 100 arquivos).
    for salva in [None, Some(100)] {
        state.profiles.lock().await[0].itens_na_ultima_rodada = salva;
        assert_eq!(
            rodada_do_app(&state, "p-vig", false).await,
            "too many deletes",
            "{salva:?}"
        );
        assert_eq!(walk(&nuvem).len(), 1000, "nada pode sumir da nuvem");
    }
    assert_eq!(rodada_do_app(&state, "p-vig", true).await, "");
    assert_eq!(walk(&nuvem).len(), 800);

    state.rclone.stop().await;
    let _ = fs::remove_dir_all(&raiz);
}

/// Conclui, como o monitor, as tarefas já terminadas: `(pasta, moveu, nomes)`.
pub(super) async fn colher_rodadas(state: &crate::state::AppState) -> Vec<(String, bool, usize)> {
    let mut colhidas = Vec::new();
    for (id, record) in state.pending_jobs().await {
        let Some(resultado) = crate::monitor::ler_tarefa(state, id, record.geracao).await else {
            continue;
        };
        if !resultado.finished {
            continue;
        }
        assert!(resultado.success, "{}\n{}", resultado.error, resultado.log);
        let (alvo, log) = (&record.alvo, &resultado.log);
        let nomes = crate::monitor::texto::total_de_mudancas(log, &alvo.0, &alvo.1);
        state.mark_job_done(id, record.geracao).await;
        colhidas.push((record.profile_id, resultado.moved, nomes));
    }
    colhidas
}

/// O rclone captura o log do bisync num único destino por processo: duas
/// rodadas juntas misturavam os logs, e o "No changes found" de uma pasta
/// parada escondia da atividade os envios da outra. As rodadas vão em fila.
#[tokio::test]
async fn rodadas_de_pastas_diferentes_vao_em_fila_e_registram_os_envios() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        eprintln!("rclone não encontrado: teste pulado");
        return;
    }
    let raiz = pasta_temporaria("fila");
    let state = crate::state::AppState::load(raiz.join("dados"));
    // As contas vêm do ambiente do daemon: as duas antes de ele subir.
    for id in ["fila1", "fila2"] {
        let (base, local) = (raiz.join(id), raiz.join(format!("{id}-local")));
        escrever(&base.join("nuvem"), "da-nuvem.txt", "nuvem");
        escrever(&local, "base.txt", "local");
        let conta = conta_de_teste(id, &base);
        let mut perfil = perfil_real(id, &conta, &local);
        perfil.resync_needed = true;
        state.profiles.lock().await.push(perfil);
    }
    let _limpeza = LimpezaDoCache::preparar(&state, &raiz).await;

    // Primeira rodada (ressincronização) das duas; depois 200 arquivos novos só
    // na fila1, com a fila2 parada.
    for novos in [0, 200] {
        for i in 0..novos {
            escrever(&raiz.join("fila1-local"), &format!("Lote/m{i}.mp3"), "x");
        }
        let colheita = async {
            let mut colhidas = Vec::new();
            for _ in 0..600 {
                assert!(
                    state.running_job_ids().await.len() <= 1,
                    "duas rodadas ao mesmo tempo"
                );
                colhidas.extend(colher_rodadas(&state).await);
                if colhidas.len() == 2 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            colhidas
        };
        let (a, b, mut colhidas) = tokio::join!(
            super::start_profile_auto(&state, "fila1"),
            super::start_profile_auto(&state, "fila2"),
            colheita
        );
        a.expect("fila1");
        b.expect("fila2");
        colhidas.sort();
        let esperado = if novos == 0 {
            // Um arquivo de cada lado: a ressincronização também conta.
            vec![("fila1".into(), true, 2), ("fila2".into(), true, 2)]
        } else {
            vec![("fila1".into(), true, 200), ("fila2".into(), false, 0)]
        };
        assert_eq!(colhidas, esperado);
        for perfil in state.profiles.lock().await.iter_mut() {
            perfil.resync_needed = false;
            perfil.filters_applied = None;
        }
    }
    assert!(raiz.join("fila1/nuvem/Lote/m199.mp3").is_file());

    state.rclone.stop().await;
    let _ = fs::remove_dir_all(&raiz);
}

/// Quem espera a vez desiste em silêncio se o app pausar ou a pasta for
/// desativada, e um segundo pedido da mesma pasta não entra de novo na fila.
#[tokio::test]
async fn espera_na_fila_respeita_pausa_e_pasta_desativada() {
    let raiz = pasta_temporaria("fila-pausa");
    let state = crate::state::AppState::load(raiz.join("dados"));
    let registro = crate::state::JobRecord {
        profile_id: "outra".into(),
        profile_name: "outra".into(),
        started_at: 0,
        resync: false,
        done: false,
        misses: 0,
        manual: false,
        filtros: String::new(),
        escritas_locais: None,
        alvo: (String::new(), String::new()),
        parada_pedida: false,
        geracao: 0,
        modo: Default::default(),
        lixeira: None,
    };
    state.jobs.lock().await.insert(1, registro);
    state
        .profiles
        .lock()
        .await
        .push(perfil_real("p1", "conta", &raiz));

    let na_fila = async {
        for _ in 0..100 {
            if state.esperando_na_fila("p1") {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("p1 não entrou na fila");
    };
    let pausar = async {
        na_fila.await;
        // Ocupada para o agendador, mas não "sincronizando", e livre para envios.
        assert_eq!(state.pastas_em_andamento().await, vec!["outra", "p1"]);
        assert_eq!(state.pastas_sincronizando().await, vec!["outra"]);
        let repetido = super::start_profile(&state, "p1", false).await;
        assert_eq!(
            repetido.unwrap_err().code.as_deref(),
            Some(super::sincronia::PASTA_SINCRONIZANDO)
        );
        state
            .paused
            .store(true, std::sync::atomic::Ordering::SeqCst);
    };
    let (erro, ()) = tokio::join!(super::start_profile_auto(&state, "p1"), pausar);
    assert_eq!(
        erro.unwrap_err().code.as_deref(),
        Some(super::sincronia::PAUSADA)
    );
    assert!(!state.esperando_na_fila("p1"));

    state
        .paused
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let desativar = async {
        for _ in 0..100 {
            if state.esperando_na_fila("p1") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        state.profiles.lock().await[0].enabled = false;
    };
    let (erro, ()) = tokio::join!(super::start_profile_auto(&state, "p1"), desativar);
    assert_eq!(
        erro.unwrap_err().code.as_deref(),
        Some(super::sincronia::PASTA_ALTERADA)
    );
    let _ = fs::remove_dir_all(&raiz);
}

/// A conferência de cota do monitor roda em segundo plano: se o motor parou
/// (atualização, troca de proxy), ela não pode religá-lo.
#[tokio::test]
async fn cota_para_aviso_nao_religa_o_motor_parado() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }
    let dir = std::env::temp_dir().join(format!("brisasync-cota-parado-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("pasta temporária");
    let state = crate::state::AppState::load(dir.clone());
    let conta = crate::models::Account {
        name: "parada".to_string(),
        provider: "drive".to_string(),
        label: "Google Drive".to_string(),
        client_origem: "rclone".to_string(),
    };

    let leitura = crate::commands::cota_para_aviso(&state, &conta).await;
    let religou = state.rclone.is_running().await;
    state.rclone.stop().await;
    let _ = std::fs::remove_dir_all(&dir);

    assert!(leitura.error.is_some());
    assert!(!religou, "a conferência religou o motor");
}

/// Registro de uma tarefa que não existe no daemon: ocupa a vez no teste.
pub(crate) fn registro_falso(id: &str) -> crate::state::JobRecord {
    crate::state::JobRecord {
        profile_id: id.into(),
        profile_name: id.into(),
        started_at: 0,
        resync: false,
        done: false,
        misses: 0,
        manual: false,
        filtros: String::new(),
        escritas_locais: None,
        alvo: (String::new(), String::new()),
        parada_pedida: false,
        geracao: 0,
        modo: Default::default(),
        lixeira: None,
    }
}

async fn esperar_entrar_na_fila(state: &crate::state::AppState, id: &str) {
    for _ in 0..500 {
        if state.esperando_na_fila(id) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{id} não entrou na fila");
}

/// Pasta `p` real, já sincronizada, com `n` arquivos (`a0.txt`…) dos dois lados.
pub(super) struct PastaDaFila {
    pub raiz: PathBuf,
    pub nuvem: PathBuf,
    pub local: PathBuf,
    pub state: crate::state::AppState,
    _limpeza: LimpezaDoCache,
}

impl PastaDaFila {
    /// `None` = sem rclone nesta máquina: o teste é pulado.
    pub(super) async fn preparar(nome: &str, n: usize) -> Option<Self> {
        Self::preparar_na_conta(nome, n, conta_de_teste).await
    }

    /// `preparar` com a conta criada por `criar_conta`.
    pub(super) async fn preparar_na_conta(
        nome: &str,
        n: usize,
        criar_conta: fn(&str, &Path) -> String,
    ) -> Option<Self> {
        if !achar_rclone() {
            assert!(
                std::env::var_os("CI").is_none(),
                "rclone não encontrado no CI"
            );
            eprintln!("rclone não encontrado: teste pulado");
            return None;
        }
        let raiz = pasta_temporaria(nome);
        let (base, local) = (raiz.join("base"), raiz.join("local"));
        let nuvem = base.join("nuvem");
        for i in 0..n {
            escrever(&nuvem, &format!("a{i}.txt"), "x");
        }
        fs::create_dir_all(&local).unwrap();
        let conta = criar_conta(nome, &base);
        let state = crate::state::AppState::load(raiz.join("dados"));
        let limpeza = LimpezaDoCache::preparar(&state, &raiz).await;
        state.settings.lock().await.max_exclusoes = 100;
        let mut perfil = perfil_real("p", &conta, &local);
        perfil.resync_needed = true;
        perfil.last_sync = None;
        state.profiles.lock().await.push(perfil);
        assert_eq!(rodada_do_app(&state, "p", false).await, "");
        Some(Self {
            raiz,
            nuvem,
            local,
            state,
            _limpeza: limpeza,
        })
    }

    pub(super) fn apagar_do_computador(&self, faixa: std::ops::Range<usize>) {
        for i in faixa {
            fs::remove_file(self.local.join(format!("a{i}.txt"))).unwrap();
        }
    }

    pub(super) fn na_nuvem(&self) -> usize {
        walk(&self.nuvem).len()
    }

    async fn bloqueada(&self) -> bool {
        self.state.profiles.lock().await[0].deletes_blocked
    }

    pub(super) async fn encerrar(self) {
        self.state.rclone.stop().await;
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

/// Confirmar vale para o que o usuário viu, não para o que sumir enquanto outra
/// pasta sincroniza: em vez de esperar a vez, é recusada na hora.
#[tokio::test]
async fn confirmacao_de_exclusoes_nao_espera_na_fila() {
    let Some(p) = PastaDaFila::preparar("confirma", 1000).await else {
        return;
    };
    p.apagar_do_computador(0..150);
    assert_eq!(
        rodada_do_app(&p.state, "p", false).await,
        "too many deletes"
    );

    // Outra pasta rodando, e depois outra só com a vez (ainda preparando).
    p.state
        .jobs
        .lock()
        .await
        .insert(999_999, registro_falso("outra"));
    let recusa =
        |r: crate::error::AppResult<_>| r.map(|_: crate::models::Snapshot| ()).unwrap_err();
    let confirmar = || {
        tokio::time::timeout(
            Duration::from_secs(5),
            super::start_profile_confirmando_exclusoes(&p.state, "p"),
        )
    };
    let erro = recusa(confirmar().await.expect("a confirmação ficou esperando"));
    assert_eq!(erro.code.as_deref(), Some("confirmar_depois"));
    p.state.jobs.lock().await.remove(&999_999);
    let vez = p.state.vez_da_rodada.lock().await;
    let erro = recusa(confirmar().await.expect("a confirmação ficou esperando"));
    assert_eq!(erro.code.as_deref(), Some("confirmar_depois"));
    drop(vez);

    // Nada mudou: continua barrada, livre, e com o erro à vista.
    assert!(p.bloqueada().await);
    assert!(p.state.profiles.lock().await[0].last_error.is_some());
    assert!(p.state.pastas_em_andamento().await.is_empty());
    assert_eq!(p.na_nuvem(), 1000);
    assert!(!super::sincronia::falha_manual_conta(&erro, false));

    // Com a vez livre, confirma como antes.
    assert_eq!(rodada_do_app(&p.state, "p", true).await, "");
    assert_eq!(p.na_nuvem(), 850);
    p.encerrar().await;
}

/// Outra pasta tomou a vez enquanto a confirmada se preparava: também recusa,
/// em vez de passar a esperar.
#[tokio::test]
async fn confirmacao_recusa_se_perder_a_vez_no_preparo() {
    let Some(p) = PastaDaFila::preparar("confirmaperde", 300).await else {
        return;
    };
    let tomar = async {
        while p.state.pastas_em_andamento().await.is_empty() {
            tokio::task::yield_now().await;
        }
        let vez = p
            .state
            .vez_da_rodada
            .try_lock()
            .expect("o preparo prende a vez");
        tokio::time::sleep(Duration::from_secs(2)).await;
        drop(vez);
    };
    let (r, ()) = tokio::join!(
        super::start_profile_confirmando_exclusoes(&p.state, "p"),
        tomar
    );
    assert_eq!(r.unwrap_err().code.as_deref(), Some("confirmar_depois"));
    assert!(p.state.pending_jobs().await.is_empty());
    assert!(p.state.pastas_em_andamento().await.is_empty());
    p.encerrar().await;
}

/// A conferência dos lados pode levar minutos: feita fora da vez, não impede a
/// rodada das outras pastas.
#[tokio::test]
async fn preparo_nao_prende_a_vez() {
    let Some(p) = PastaDaFila::preparar("preparolivre", 300).await else {
        return;
    };
    let olhar = async {
        while p.state.pastas_em_andamento().await.is_empty() {
            tokio::task::yield_now().await;
        }
        p.state.vez_da_rodada.try_lock().is_ok()
    };
    let (r, livre) = tokio::join!(super::start_profile_auto(&p.state, "p"), olhar);
    r.expect("rodada");
    assert!(livre, "a preparação segurou a vez");
    p.encerrar().await;
}

/// Quem espera percebe a pausa e a desativação mesmo com a vez nas mãos de
/// outra pasta.
#[tokio::test]
async fn espera_confere_pausa_e_pasta_com_a_vez_ocupada() {
    let Some(p) = PastaDaFila::preparar("vezocupada", 5).await else {
        return;
    };
    let vez = p.state.vez_da_rodada.lock().await;
    for (pausar, codigo) in [
        (true, super::sincronia::PAUSADA),
        (false, super::sincronia::PASTA_ALTERADA),
    ] {
        let mudar = async {
            esperar_entrar_na_fila(&p.state, "p").await;
            tokio::time::sleep(Duration::from_millis(700)).await;
            assert!(p.state.esperando_na_fila("p"));
            if pausar {
                p.state
                    .paused
                    .store(true, std::sync::atomic::Ordering::SeqCst);
            } else {
                p.state.profiles.lock().await[0].enabled = false;
            }
        };
        let pedido = tokio::time::timeout(
            Duration::from_secs(4),
            super::start_profile_auto(&p.state, "p"),
        );
        let (r, ()) = tokio::join!(pedido, mudar);
        let erro = r.expect("continuou na fila").unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(codigo));
        assert!(p.state.pastas_em_andamento().await.is_empty());
        p.state
            .paused
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }
    drop(vez);
    p.encerrar().await;
}

/// A conferência envelhece na fila: se a pasta local esvaziou enquanto outra
/// rodava, a reconferência na vez percebe e a rodada não começa.
#[tokio::test]
async fn espera_longa_reconfere_os_lados_na_vez() {
    let Some(p) = PastaDaFila::preparar("esperalonga", 5).await else {
        return;
    };
    let vez = p.state.vez_da_rodada.lock().await;
    let esvaziar = async {
        esperar_entrar_na_fila(&p.state, "p").await;
        // Já conferida, esperando a vez.
        tokio::time::sleep(Duration::from_secs(1)).await;
        p.apagar_do_computador(0..5);
        // Passa da validade do preparo (curta nos testes).
        tokio::time::sleep(Duration::from_secs(3)).await;
        drop(vez);
    };
    let (r, ()) = tokio::join!(super::start_profile_auto(&p.state, "p"), esvaziar);
    let erro = r.map(|_| ()).unwrap_err();
    assert!(erro.code.is_none(), "{erro:?}");
    assert!(p.state.pending_jobs().await.is_empty());
    assert!(p.state.pastas_em_andamento().await.is_empty());
    assert_eq!(p.na_nuvem(), 5);
    p.encerrar().await;
}

/// O que mudou nos Ajustes ou na pasta durante a espera vale na rodada: o
/// preparo antigo é descartado.
#[tokio::test]
async fn mudanca_durante_a_espera_refaz_o_preparo() {
    let Some(p) = PastaDaFila::preparar("mudanaespera", 5).await else {
        return;
    };
    let vez = p.state.vez_da_rodada.lock().await;
    let mudar = async {
        esperar_entrar_na_fila(&p.state, "p").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        p.state
            .settings
            .lock()
            .await
            .ignore_rules
            .push("*.iso".into());
        p.state.profiles.lock().await[0].excluded_folders = vec!["Fora".into()];
        drop(vez);
    };
    let (r, ()) = tokio::join!(super::start_profile_auto(&p.state, "p"), mudar);
    r.expect("rodada");
    let (_, registro) = p.state.pending_jobs().await[0].clone();
    assert!(registro.filtros.contains("- *.iso"), "{}", registro.filtros);
    assert!(
        registro.filtros.contains("- /Fora/**"),
        "{}",
        registro.filtros
    );
    p.encerrar().await;
}

/// Regras de ignorar mudadas entre a barreira e a confirmação: as exclusões
/// saem primeiro, com as regras antigas; a ressincronização pelas novas fica
/// para a rodada seguinte e não traz nada de volta.
#[tokio::test]
async fn confirmacao_depois_de_mudar_regras_aplica_as_exclusoes() {
    let Some(p) = PastaDaFila::preparar("confirmaregras", 1000).await else {
        return;
    };
    p.apagar_do_computador(0..150);
    assert_eq!(
        rodada_do_app(&p.state, "p", false).await,
        "too many deletes"
    );
    let antigas = p.state.profiles.lock().await[0].filters_applied.clone();
    p.state
        .settings
        .lock()
        .await
        .ignore_rules
        .push("~$*".into());

    assert_eq!(rodada_do_app(&p.state, "p", true).await, "");
    assert_eq!(p.na_nuvem(), 850);
    assert_eq!(walk(&p.local).len(), 850);
    assert!(!p.bloqueada().await);
    assert_eq!(
        p.state.profiles.lock().await[0].filters_applied,
        antigas,
        "a ressincronização pedida pelas regras novas se perdeu"
    );

    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let aplicadas = p.state.profiles.lock().await[0].filters_applied.clone();
    assert!(aplicadas.unwrap().contains("- ~$*"));
    let titulos: Vec<String> = p
        .state
        .activity
        .lock()
        .await
        .iter()
        .map(|a| a.title.clone())
        .collect();
    assert_eq!(
        titulos
            .iter()
            .filter(|t| *t == "Exclusões confirmadas" || *t == "Deletions confirmed")
            .count(),
        1,
        "{titulos:?}"
    );
    assert_eq!(p.na_nuvem(), 850);
    assert_eq!(walk(&p.local).len(), 850);
    p.encerrar().await;
}

/// A pasta que espera a confirmação de ressincronizar responde na hora, sem
/// entrar na fila para falhar em silêncio depois.
#[tokio::test]
async fn ressincronizar_pendente_responde_sem_esperar_a_fila() {
    let raiz = pasta_temporaria("pendente");
    let state = crate::state::AppState::load(raiz.join("dados"));
    let mut perfil = perfil_real("p", "conta", &raiz);
    perfil.resync_needed = true;
    perfil.last_error_code = Some(crate::models::CODIGO_RESSINCRONIZAR.into());
    assert!(perfil.espera_ressincronizar());
    state.profiles.lock().await.push(perfil);
    state.jobs.lock().await.insert(1, registro_falso("outra"));
    let r = tokio::time::timeout(
        Duration::from_millis(250),
        super::start_profile(&state, "p", false),
    )
    .await
    .expect("ficou na fila");
    assert_eq!(
        r.unwrap_err().code.as_deref(),
        Some(super::sincronia::RESSINCRONIZAR_PENDENTE)
    );
    assert_eq!(state.pastas_em_andamento().await, vec!["outra"]);
    let _ = fs::remove_dir_all(&raiz);
}

/// Desligar a sincronização automática tira da fila as rodadas automáticas; a
/// pedida à mão continua, e a automática pedida já com ela desligada (depois de
/// um envio, por exemplo) também.
#[tokio::test]
async fn desligar_o_automatico_tira_da_fila_so_as_automaticas() {
    let Some(p) = PastaDaFila::preparar("semauto", 5).await else {
        return;
    };
    let vez = p.state.vez_da_rodada.lock().await;
    for (manual, ligada_no_pedido, sai) in [
        (false, true, true),
        (true, true, false),
        (false, false, false),
    ] {
        p.state.settings.lock().await.auto_sync = ligada_no_pedido;
        let desligar = async {
            esperar_entrar_na_fila(&p.state, "p").await;
            tokio::time::sleep(Duration::from_millis(500)).await;
            p.state.settings.lock().await.auto_sync = false;
        };
        let pedido = tokio::time::timeout(
            Duration::from_secs(2),
            super::start_profile_with(&p.state, "p", false, false, manual),
        );
        let (r, ()) = tokio::join!(pedido, desligar);
        match r {
            Ok(r) => {
                assert!(sai, "manual={manual} ligada={ligada_no_pedido}");
                let erro = r.unwrap_err();
                assert_eq!(erro.code.as_deref(), Some("automatico_desligado"));
                // Nem erro na pasta, nem aviso.
                assert!(!super::falha_de_retomada(&erro, false));
            }
            Err(_) => assert!(!sai, "a rodada automática continuou na fila"),
        }
        assert!(p.state.pastas_em_andamento().await.is_empty());
    }
    drop(vez);
    p.encerrar().await;
}

/// Pasta só na fila não está sincronizando: a lixeira dela é esvaziada.
#[tokio::test]
async fn esvaziar_a_lixeira_nao_pula_pasta_so_na_fila() {
    let raiz = pasta_temporaria("lixeirafila");
    let state = crate::state::AppState::load(raiz.join("dados"));
    for id in ["espera", "prepara", "roda"] {
        escrever(&state.dir.join("lixeira").join(id), "velho.txt", "x");
    }
    let _lugar = state.entrar_na_fila("espera");
    assert!(state.begin_start("prepara").await);
    state.jobs.lock().await.insert(1, registro_falso("roda"));
    let erro = super::files::esvaziar_lixeira_local(&state)
        .await
        .unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("pasta_sincronizando"));
    let ficou = |id: &str| state.dir.join("lixeira").join(id).exists();
    assert!(!ficou("espera"));
    assert!(ficou("prepara") && ficou("roda"));
    let _ = fs::remove_dir_all(&raiz);
}

/// Com outras pastas ocupando a vez quase sem parar, por mais que a validade do
/// preparo, a pasta de listagem lenta ainda começa quando a vez dela chega.
#[tokio::test]
async fn preparo_vencido_nao_perde_a_vez() {
    let Some(p) = PastaDaFila::preparar("fome", 5).await else {
        return;
    };
    // Só pastas no topo: o preparo leva mais que os 50 ms em que a vez fica livre.
    for i in 0..400 {
        escrever(&p.nuvem, &format!("d{i}/a.txt"), "x");
        escrever(&p.local, &format!("d{i}/a.txt"), "x");
    }
    let turnos = std::sync::atomic::AtomicUsize::new(0);
    let concorrentes = async {
        loop {
            let vez = p.state.vez_da_rodada.lock().await;
            tokio::time::sleep(Duration::from_millis(3500)).await;
            drop(vez);
            turnos.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let pedido = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        tokio::time::timeout(
            Duration::from_secs(15),
            super::start_profile_auto(&p.state, "p"),
        )
        .await
    };
    tokio::select! {
        () = concorrentes => unreachable!(),
        r = pedido => {
            r.expect("não começou: outras passaram na frente").expect("rodada");
        }
    }
    assert_eq!(turnos.load(std::sync::atomic::Ordering::SeqCst), 1);
    p.encerrar().await;
}

/// Disco desmontado logo depois da conferência, com o preparo ainda na
/// validade: a rodada não começa. Numa ressincronização ela baixaria tudo de
/// novo no lugar errado.
#[tokio::test]
async fn lado_local_vazio_na_vez_barra_mesmo_com_preparo_recente() {
    for regras_novas in [false, true] {
        let nome = if regras_novas {
            "vaziores"
        } else {
            "vaziocomum"
        };
        let Some(p) = PastaDaFila::preparar(nome, 20).await else {
            return;
        };
        if regras_novas {
            p.state
                .settings
                .lock()
                .await
                .ignore_rules
                .push("*.iso".into());
        }
        let vez = p.state.vez_da_rodada.lock().await;
        let esvaziar = async {
            esperar_entrar_na_fila(&p.state, "p").await;
            tokio::time::sleep(Duration::from_millis(1500)).await;
            p.apagar_do_computador(0..20);
            drop(vez);
        };
        let (r, ()) = tokio::join!(super::start_profile_auto(&p.state, "p"), esvaziar);
        assert!(r.is_err(), "começou; regras_novas={regras_novas}");
        assert!(p.state.pending_jobs().await.is_empty());
        assert!(walk(&p.local).is_empty());
        assert_eq!(p.na_nuvem(), 20);
        p.encerrar().await;
    }
}

/// A nuvem esvaziou durante uma espera longa: a reconferência na vez percebe.
#[tokio::test]
async fn nuvem_vazia_na_vez_barra_depois_de_espera_longa() {
    let Some(p) = PastaDaFila::preparar("vazionuvem", 5).await else {
        return;
    };
    let vez = p.state.vez_da_rodada.lock().await;
    let esvaziar = async {
        esperar_entrar_na_fila(&p.state, "p").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        for i in 0..5 {
            fs::remove_file(p.nuvem.join(format!("a{i}.txt"))).unwrap();
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        drop(vez);
    };
    let (r, ()) = tokio::join!(super::start_profile_auto(&p.state, "p"), esvaziar);
    assert!(r.is_err());
    assert!(p.state.pending_jobs().await.is_empty());
    assert_eq!(walk(&p.local).len(), 5);
    p.encerrar().await;
}

/// Nuvem que não responde à reconferência: a pasta desiste no prazo, com o erro
/// de listagem adiada, e a vez fica livre para as outras.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn reconferencia_sem_resposta_libera_a_vez() {
    let Some(p) = PastaDaFila::preparar("semresposta", 5).await else {
        return;
    };
    let pid = p.state.rclone.pid().await.expect("motor").to_string();
    let sinal = |nome: &str| {
        let ok = std::process::Command::new("kill")
            .args([nome, &pid])
            .status()
            .expect("kill");
        assert!(ok.success());
    };
    let vez = p.state.vez_da_rodada.lock().await;
    let travar = async {
        esperar_entrar_na_fila(&p.state, "p").await;
        // Preparada; a validade vence com o motor congelado.
        tokio::time::sleep(Duration::from_secs(1)).await;
        sinal("-STOP");
        tokio::time::sleep(Duration::from_secs(3)).await;
        drop(vez);
    };
    let pedido = tokio::time::timeout(
        Duration::from_secs(12),
        super::start_profile_auto(&p.state, "p"),
    );
    let (r, ()) = tokio::join!(pedido, travar);
    sinal("-CONT");
    let erro = r.expect("prendeu a fila").unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("listagem_adiada"));
    assert!(crate::retry::is_transient(&erro.message), "{erro:?}");
    assert!(p.state.vez_da_rodada.try_lock().is_ok());
    assert!(p.state.pastas_em_andamento().await.is_empty());
    p.encerrar().await;
}

/// "Sincronizar agora" numa pasta barrada, depois de mudar as regras, viraria
/// ressincronização e traria de volta o que foi apagado: pede a escolha.
#[tokio::test]
async fn sincronizar_pasta_barrada_com_regras_novas_pede_a_escolha() {
    let Some(p) = PastaDaFila::preparar("escolha", 1000).await else {
        return;
    };
    p.apagar_do_computador(0..150);
    assert_eq!(
        rodada_do_app(&p.state, "p", false).await,
        "too many deletes"
    );
    p.state
        .settings
        .lock()
        .await
        .ignore_rules
        .push("~$*".into());

    for manual in [true, false] {
        let erro = super::start_profile_with(&p.state, "p", false, false, manual)
            .await
            .unwrap_err();
        assert_eq!(erro.code.as_deref(), Some("escolha_pendente"));
        // Nem cartão (que já mostra as exclusões barradas), nem aviso.
        assert!(!super::sincronia::falha_manual_conta(&erro, false));
    }
    assert!(p.bloqueada().await);
    assert!(p.state.pastas_em_andamento().await.is_empty());
    assert_eq!((p.na_nuvem(), walk(&p.local).len()), (1000, 850));

    // Restaurar continua valendo.
    super::start_profile(&p.state, "p", true)
        .await
        .expect("restaurar");
    assert!(p.state.pending_jobs().await[0].1.resync);
    p.encerrar().await;
}

/// O log do motor é um só: uma cópia da aba Arquivos durante a ressincronização de
/// uma pasta não é atividade dela.
#[tokio::test]
async fn copia_da_aba_arquivos_nao_vira_atividade_da_ressincronizacao() {
    let Some(p) = PastaDaFila::preparar("alheias", 5).await else {
        return;
    };
    for i in 0..1500 {
        escrever(&p.nuvem, &format!("novos/n{i}.txt"), "novo");
    }
    let (de, para) = (p.raiz.join("de"), p.raiz.join("para"));
    escrever(&de, "Docs/alheio.txt", "de outra pasta");
    p.state.profiles.lock().await[0].resync_needed = true;
    super::start_profile_with(&p.state, "p", false, false, true)
        .await
        .expect("rodada");
    let (job, record) = p.state.pending_jobs().await.remove(0);
    let mut copias = 0;
    let resultado = loop {
        let envio = crate::state::Transferencia::comecar(&p.state)
            .await
            .unwrap();
        for _ in 0..20 {
            let params = json!({
                "srcFs": de.to_string_lossy(), "srcRemote": "Docs/alheio.txt",
                "dstFs": para.to_string_lossy(), "dstRemote": format!("Docs/alheio{copias}.txt"),
            });
            let prazo = Duration::from_secs(5);
            let copia = p.state.rclone.call("operations/copyfile", params, prazo);
            copia.await.expect("cópia");
            copias += 1;
        }
        drop(envio);
        let lido = crate::monitor::ler_tarefa(&p.state, job, record.geracao).await;
        if let Some(lido) = lido.filter(|lido| lido.finished) {
            break lido;
        }
    };
    assert!(resultado.success, "{}", resultado.error);
    let mut nomes = Vec::new();
    let (nuvem, local) = &record.alvo;
    crate::monitor::texto::cada_mudanca(&resultado.log, nuvem, local, |nome, _| nomes.push(nome));
    let alheias = nomes.iter().filter(|nome| nome.contains("alheio")).count();
    assert_eq!((alheias, nomes.len()), (0, 1500), "{copias} cópias");
    p.state.mark_job_done(job, record.geracao).await;
    p.encerrar().await;
}

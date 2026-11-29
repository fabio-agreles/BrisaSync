//! Teste de integração do fluxo de sincronização: sobe o daemon do rclone de
//! verdade e roda `sync/bisync` entre duas pastas locais (a "nuvem" é só outra
//! pasta), com exatamente os parâmetros de `parametros_do_bisync`.
//!
//! Precisa do binário do rclone: `BRISASYNC_RCLONE`, a cópia em
//! `src-tauri/resources/` (baixada por `scripts/fetch-rclone.sh`) ou o PATH.
//! Sem rclone o teste é pulado localmente, mas falha no CI (`CI` definido).

use super::files::{collect_conflict_files, ConflictSlot};
use super::parametros_do_bisync;
use crate::rclone::Rclone;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn pasta_temporaria(nome: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "brisasync-bisync-{nome}-{}-{}",
        std::process::id(),
        super::new_id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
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
            "none",
            None,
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
    collect_conflict_files(&local.to_string_lossy(), 0, &mut achados);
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
            "none",
            None,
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
            "none",
            None,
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
            "none",
            None,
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
            "none",
            None,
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

/// Resolver um conflito apaga as cópias `..path1`/`..path2`. Numa pasta
/// pequena isso passa do `maxDelete` e a rodada seguinte parava com "too many
/// deletes"; por isso `resolve_conflict` sincroniza com `force`. O resultado
/// na nuvem tem de ser a versão escolhida, sem as cópias.
#[tokio::test]
async fn resolver_conflito_em_pasta_pequena_chega_a_nuvem() {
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

    escrever(&nuvem, "nota.txt", "v1");
    escrever(&nuvem, "outro.txt", "outro");

    let params = |resync: bool, confirmar: bool| {
        parametros_do_bisync(
            &nuvem.to_string_lossy(),
            &local.to_string_lossy(),
            resync,
            vec![],
            &lixeira,
            "none",
            None,
            confirmar,
        )
    };

    let rclone = Rclone::new();
    rclone.ensure().await.expect("daemon do rclone");
    let status = rodar(&rclone, params(true, false), &workdir).await;
    assert_eq!(status["success"], true, "resync falhou: {status}");

    // Os dois lados mudam: conflito, com as duas cópias nos dois lados.
    escrever(&nuvem, "nota.txt", "versão da nuvem");
    escrever(&local, "nota.txt", "versão do computador");
    let _ = rodar(&rclone, params(false, false), &workdir).await;
    assert!(local.join("nota.txt..path2").is_file());
    assert!(nuvem.join("nota.txt..path1").is_file());

    // "Manter a minha", como `resolve_conflict` faz no disco.
    fs::rename(local.join("nota.txt..path2"), local.join("nota.txt")).unwrap();
    fs::remove_file(local.join("nota.txt..path1")).unwrap();

    let status = rodar(&rclone, params(false, false), &workdir).await;
    assert_eq!(
        status["error"], "too many deletes",
        "sem force a resolução esbarra na trava: {status}"
    );
    let status = rodar(&rclone, params(false, true), &workdir).await;
    assert_eq!(status["success"], true, "rodada com force falhou: {status}");
    assert_eq!(
        fs::read_to_string(nuvem.join("nota.txt")).unwrap(),
        "versão do computador"
    );
    assert!(!nuvem.join("nota.txt..path1").exists());
    assert!(!nuvem.join("nota.txt..path2").exists());
    assert!(nuvem.join("outro.txt").is_file());

    rclone.stop().await;
    for dir in [&nuvem, &local, &lixeira, &workdir] {
        let _ = fs::remove_dir_all(dir);
    }
}

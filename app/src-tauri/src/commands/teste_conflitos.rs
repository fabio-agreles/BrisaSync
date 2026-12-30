//! Resolver um conflito contra o rclone de verdade: nenhuma versão some da nuvem, nem
//! a que alguém salvou lá depois da última rodada.

use super::files::{esvaziar_lixeira_da_nuvem, resolver_com_a_pasta_reservada};
use super::teste_bisync::*;
use super::teste_entre_nuvens::{conta_do_tipo, servir_webdav_com};
use super::teste_motor_preso::sinal;
use crate::error::AppResult;
use crate::state::AppState;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const ACOES: [&str; 3] = ["local", "remote", "both"];

/// Os dois lados de um conflito em `nome`, pelo caminho do app.
async fn resolver(
    state: &AppState,
    (local, remoto): (&Path, &str),
    nome: &str,
    acao: &str,
) -> AppResult<()> {
    let raiz = fs::canonicalize(local).unwrap();
    let (pasta, base) = match nome.rsplit_once('/') {
        Some((pasta, base)) => (raiz.join(pasta), base),
        None => (raiz.clone(), nome),
    };
    let copia = |lado: &str| Some(format!("{}/{base}..{lado}", pasta.display()));
    resolver_com_a_pasta_reservada(
        state,
        acao,
        base,
        &pasta,
        ("p", &raiz, remoto),
        (copia("path1"), copia("path2")),
    )
    .await
}

async fn remoto_de(p: &PastaDaFila) -> String {
    p.state.profiles.lock().await[0].remote()
}

/// Todo conteúdo que ainda existe em algum lugar: dos dois lados e nas lixeiras.
fn textos(raiz: &Path) -> BTreeSet<String> {
    let ler = |c: PathBuf| fs::read_to_string(c).unwrap_or_default();
    walk(raiz).into_iter().map(ler).collect()
}

fn na_lixeira_da_nuvem(p: &PastaDaFila) -> BTreeSet<String> {
    textos(&p.raiz.join("base/.brisasync-lixeira"))
}

/// Uma rodada deixa `nome` em conflito e, depois dela, as duas cópias são salvas de
/// novo na nuvem. Devolve tudo o que não pode sumir.
async fn conflito(p: &PastaDaFila, nome: &str, serie: &str) -> Vec<String> {
    let texto = |o_que: &str| format!("{serie}: {o_que}");
    escrever(&p.nuvem, nome, &texto("da nuvem"));
    escrever(&p.local, nome, &texto("deste computador"));
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    for lado in ["path1", "path2"] {
        let copia = format!("{nome}..{lado}");
        assert!(p.local.join(&copia).is_file(), "{:?}", walk(&p.local));
        escrever(&p.nuvem, &copia, &texto(&format!("nova na nuvem, {lado}")));
    }
    [
        "da nuvem",
        "deste computador",
        "nova na nuvem, path1",
        "nova na nuvem, path2",
    ]
    .map(texto)
    .to_vec()
}

#[tokio::test]
async fn versao_salva_na_nuvem_antes_de_resolver_nao_some() {
    for acao in ACOES {
        let Some(p) = PastaDaFila::preparar(&format!("conf{acao}"), 12).await else {
            return;
        };
        let remoto = remoto_de(&p).await;
        let esperadas = conflito(&p, "sub/doc.txt", acao).await;
        resolver(&p.state, (&p.local, &remoto), "sub/doc.txt", acao)
            .await
            .unwrap();
        let perdedora = match acao {
            "local" => Some("path1"),
            "remote" => Some("path2"),
            _ => None,
        };
        if let Some(lado) = perdedora {
            let nova = format!("{acao}: nova na nuvem, {lado}");
            assert_eq!(na_lixeira_da_nuvem(&p), [nova].into(), "{acao}");
            assert!(!p.nuvem.join(format!("sub/doc.txt..{lado}")).exists());
            // A lista de versões sabe ler onde ela ficou, com a hora.
            let formas = [format!("sub/doc.txt..{lado}")];
            let versoes = super::versoes::na_nuvem(&p.state, "p", &formas)
                .await
                .unwrap();
            assert_eq!(versoes.len(), 1, "{acao}");
            assert!(!versoes[0].so_dia);
        }
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "", "{acao}");
        let ha = textos(&p.raiz);
        for texto in &esperadas {
            assert!(ha.contains(texto), "{acao}: sumiu {texto:?}");
        }
        // E o Esvaziar a alcança.
        let conta = remoto.split(':').next().unwrap();
        esvaziar_lixeira_da_nuvem(&p.state, conta, "nextcloud")
            .await
            .unwrap();
        assert_eq!(na_lixeira_da_nuvem(&p), BTreeSet::new(), "{acao}");
        p.encerrar().await;
    }
}

#[tokio::test]
async fn dois_conflitos_do_mesmo_arquivo_no_mesmo_dia_guardam_os_dois() {
    for acao in ["local", "remote"] {
        let Some(p) = PastaDaFila::preparar(&format!("confdois{acao}"), 12).await else {
            return;
        };
        let remoto = remoto_de(&p).await;
        let mut esperadas = Vec::new();
        for (i, nome) in ["um.txt", "dois.txt", "um.txt"].into_iter().enumerate() {
            esperadas.extend(conflito(&p, nome, &format!("vez {i}")).await);
            resolver(&p.state, (&p.local, &remoto), nome, acao)
                .await
                .unwrap();
            // A versão nova da vencedora na nuvem abre outro conflito: resolvido igual.
            for _ in 0..3 {
                assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
                if !p.local.join(format!("{nome}..path1")).exists() {
                    break;
                }
                resolver(&p.state, (&p.local, &remoto), nome, acao)
                    .await
                    .unwrap();
            }
            let ha = textos(&p.raiz);
            for texto in &esperadas {
                assert!(ha.contains(texto), "{acao}, vez {i}: sumiu {texto:?}");
            }
            // Esta, a pessoa mesma troca na vez seguinte.
            let ficou = fs::read_to_string(p.local.join(nome)).unwrap();
            assert_eq!(fs::read_to_string(p.nuvem.join(nome)).unwrap(), ficou);
            esperadas.retain(|texto| *texto != ficou);
        }
        p.encerrar().await;
    }
}

/// Sem conseguir guardar, nada é apagado; a rodada seguinte trata.
#[tokio::test]
async fn sem_conseguir_guardar_a_versao_fica_na_nuvem() {
    let Some(p) = PastaDaFila::preparar("confsemlugar", 12).await else {
        return;
    };
    let remoto = remoto_de(&p).await;
    let esperadas = conflito(&p, "doc.txt", "x").await;
    // Um arquivo no lugar da pasta da lixeira.
    let lixeira = p.raiz.join("base/.brisasync-lixeira");
    let _ = fs::remove_dir_all(&lixeira);
    fs::create_dir_all(lixeira.parent().unwrap()).unwrap();
    fs::write(&lixeira, "no lugar").unwrap();
    resolver(&p.state, (&p.local, &remoto), "doc.txt", "local")
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(p.nuvem.join("doc.txt..path1")).unwrap(),
        "x: nova na nuvem, path1"
    );
    let avisos = p.state.activity.lock().await.clone();
    assert!(
        avisos
            .iter()
            .any(|a| a.title == "Resolução ainda não chegou à nuvem"),
        "{avisos:?}"
    );
    fs::remove_file(&lixeira).unwrap();
    assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
    let ha = textos(&p.raiz);
    for texto in &esperadas {
        assert!(ha.contains(texto), "sumiu {texto:?}");
    }
    p.encerrar().await;
}

#[tokio::test]
async fn motor_morto_no_meio_da_resolucao_nao_perde_versao() {
    let Some(p) = PastaDaFila::preparar("confmorto", 60).await else {
        return;
    };
    let remoto = remoto_de(&p).await;
    let mut esperadas = Vec::new();
    for i in 0..15_usize {
        let (nome, acao) = (format!("doc{i}.txt"), ACOES[i % 3]);
        esperadas.extend(conflito(&p, &nome, &format!("caso {i}")).await);
        let matar = async {
            tokio::time::sleep(Duration::from_millis(i as u64)).await;
            sinal(&p.state, "-KILL").await;
        };
        let (feito, ()) = tokio::join!(resolver(&p.state, (&p.local, &remoto), &nome, acao), matar);
        feito.unwrap();
        let ha = textos(&p.raiz);
        for texto in &esperadas {
            assert!(ha.contains(texto), "{acao} em {i} ms: sumiu {texto:?}");
        }
        p.state.rclone.stop().await;
        assert_eq!(rodada_do_app(&p.state, "p", false).await, "");
        let ha = textos(&p.raiz);
        for texto in &esperadas {
            assert!(ha.contains(texto), "{acao} em {i} ms, depois: {texto:?}");
        }
    }
    p.encerrar().await;
}

/// Num provedor em que `NOTA.txt` e `nota.txt` são o mesmo arquivo, o que já está
/// guardado e o que está no lugar da escolhida continuam como estavam.
#[tokio::test]
async fn sem_diferenca_de_maiusculas_nada_e_trocado() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }
    let raiz = pasta_temporaria("confcaixa");
    let (nuvem, local) = (raiz.join("base/nuvem"), raiz.join("local"));
    fs::create_dir_all(&nuvem).unwrap();
    fs::create_dir_all(&local).unwrap();
    let (mut servidor, porta) =
        servir_webdav_com(&raiz.join("base"), "1s", &["--vfs-case-insensitive"]).await;
    let conta = conta_do_tipo("confcaixa", "webdav", &format!("http://127.0.0.1:{porta}"));
    let remoto = format!("{conta}:nuvem");
    // Pelo servidor, como numa nuvem: mexer direto no disco confunde o cache dele.
    let cliente = reqwest::Client::builder().no_proxy().build().unwrap();
    let pedir = |metodo: reqwest::Method, nome: String, texto: String| {
        let url = format!("http://127.0.0.1:{porta}/nuvem/{nome}");
        let envio = cliente.request(metodo, url).body(texto).send();
        async move { assert!(envio.await.unwrap().status().is_success()) }
    };
    let gravar = |nome: String, texto: String| pedir(reqwest::Method::PUT, nome, texto);
    let state = AppState::load(raiz.join("dados"));
    for (i, nome) in ["Nota.txt", "nota.txt", "NOTA.txt"].into_iter().enumerate() {
        for lado in ["path1", "path2"] {
            let copia = format!("{nome}..{lado}");
            escrever(&local, &copia, &format!("aqui {lado} {i}"));
            gravar(copia, format!("lá {lado} {i}")).await;
        }
        resolver(&state, (&local, &remoto), nome, "local")
            .await
            .unwrap();
        assert_eq!(fs::read_dir(&nuvem).unwrap().count(), 1, "vez {i}");
        pedir(reqwest::Method::DELETE, nome.into(), String::new()).await;
        fs::remove_file(local.join(nome)).unwrap();
    }
    let guardados = textos(&raiz.join("base/.brisasync-lixeira"));
    assert_eq!(
        guardados,
        ["lá path1 0", "lá path1 1", "lá path1 2"]
            .map(String::from)
            .into()
    );

    // O lugar da escolhida ocupado com outra caixa: a nuvem fica como está.
    gravar("DOC.txt".into(), "de outra pessoa".into()).await;
    for lado in ["path1", "path2"] {
        let copia = format!("doc.txt..{lado}");
        escrever(&local, &copia, lado);
        gravar(copia, format!("lá {lado}")).await;
    }
    resolver(&state, (&local, &remoto), "doc.txt", "local")
        .await
        .unwrap();
    assert_eq!(textos(&nuvem), ["de outra pessoa".to_string()].into());
    let guardados = textos(&raiz.join("base/.brisasync-lixeira"));
    assert!(guardados.contains("lá path1") && guardados.contains("lá path2"));
    state.rclone.stop().await;
    let _ = servidor.kill();
    let _ = servidor.wait();
    let _ = fs::remove_dir_all(&raiz);
}

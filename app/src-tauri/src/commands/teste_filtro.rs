//! A leitura das regras de ignorar pelo app, comparada com a do rclone real.

use super::teste_bisync::*;
use crate::filtro::{validar_regra, Filtro};
use serde_json::json;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

const ARQUIVOS: [&str; 38] = [
    "z/a",
    "x/y",
    "xay",
    "xby",
    "B",
    "z/b",
    "z/!",
    "a.txt",
    "ab.txt",
    "b.txt",
    "!a.txt",
    "é",
    "7",
    "a7",
    "x.tmp",
    "nota 1.txt",
    "~$nota.docx",
    "Fotos/a.jpg",
    "Fotos/b",
    "Fotos/8",
    "Fotos/2020/a.jpg",
    "Fotos/2020/ab",
    "Fotos/2020/x.tmp",
    "a/a",
    "a/c",
    "a/ab/b",
    "a/b/a",
    "b/a",
    "b/b/b",
    "b/!",
    "!/a",
    "!/b/ab",
    "ab/a/b",
    "ab/ab/a.txt",
    "c/c.txt",
    "c/!/c",
    "c/node_modules/x/y.js",
    "c/build/node_modules",
];

/// O que o app leva: desce pelas pastas e confere cada arquivo, como as varreduras.
fn pelo_app(filtro: &Filtro) -> BTreeSet<String> {
    let entra = |arquivo: &&&str| {
        let mut pastas = arquivo.match_indices('/').map(|(i, _)| &arquivo[..i]);
        !pastas.any(|pasta| filtro.exclui_pasta(pasta)) && !filtro.exclui(arquivo, false)
    };
    ARQUIVOS
        .iter()
        .filter(entra)
        .map(|a| a.to_string())
        .collect()
}

async fn pelo_rclone(
    rclone: &crate::rclone::Rclone,
    raiz: &Path,
    regras: &[String],
) -> Result<BTreeSet<String>, String> {
    let params = json!({
        "fs": raiz.to_string_lossy(),
        "remote": "",
        "opt": { "recurse": true, "filesOnly": true, "noModTime": true, "noMimeType": true },
        "_filter": { "FilterRule": regras },
    });
    let resposta = rclone
        .call("operations/list", params, Duration::from_secs(20))
        .await
        .map_err(|erro| erro.message)?;
    let itens = resposta["list"].as_array().cloned().unwrap_or_default();
    let nome = |item: &serde_json::Value| item["Path"].as_str().unwrap().to_string();
    Ok(itens.iter().map(nome).collect())
}

/// A 1.2.1 já trazia o motor que nega com `[!a]`: as regras gravadas por ela abrem como
/// estão, a pasta não ressincroniza, e o app deixa de fora o mesmo que o motor.
#[tokio::test]
async fn classes_negadas_da_1_2_1_abrem_como_estavam() {
    const REGRAS: [&str; 3] = ["[!a]*", "[^-a]", "x[^a]y"];
    let raiz = pasta_temporaria("negadas121");
    std::fs::create_dir_all(&raiz).unwrap();
    let ler = |texto: &str| serde_json::from_str::<serde_json::Value>(texto).unwrap();
    let mut ajustes = ler(include_str!("../../tests/fixtures/v1.2.1/settings.json"));
    let mut pastas = ler(include_str!("../../tests/fixtures/v1.2.1/profiles.json"));
    let aplicadas = REGRAS.map(|regra| format!("- {regra}")).join("\n");
    ajustes["ignoreRules"] = json!(REGRAS);
    pastas[0]["filtersApplied"] = json!(aplicadas);
    std::fs::write(raiz.join("settings.json"), ajustes.to_string()).unwrap();
    std::fs::write(raiz.join("profiles.json"), pastas.to_string()).unwrap();

    let state = crate::state::AppState::load(raiz.clone());
    assert_eq!(state.settings.lock().await.ignore_rules, REGRAS);
    let pasta = state.profiles.lock().await[0].clone();
    assert_eq!(pasta.filters_applied.as_deref(), Some(aplicadas.as_str()));
    let regras = super::sincronia::regras_de_filtro(&state, &pasta)
        .await
        .unwrap();
    assert!(!super::sincronia::precisa_ressincronizar(
        false,
        pasta.resync_needed,
        pasta.filters_applied.as_deref(),
        &super::sincronia::texto_das_regras(&regras),
    ));
    let _ = std::fs::remove_dir_all(&raiz);

    let mut casos: Vec<Vec<String>> = REGRAS.map(|regra| vec![format!("- {regra}")]).into();
    casos.push(regras);
    comparar(casos).await;
}

async fn comparar(casos: Vec<Vec<String>>) {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }
    let raiz = pasta_temporaria("filtro");
    for arquivo in ARQUIVOS {
        escrever(&raiz, arquivo, "x");
    }
    let rclone = crate::rclone::Rclone::new();
    rclone.ensure().await.expect("motor");
    let mut errados = Vec::new();
    for regras in casos {
        let do_app = pelo_app(&Filtro::novo(&regras));
        match pelo_rclone(&rclone, &raiz, &regras).await {
            Ok(certo) if certo == do_app => {}
            Ok(certo) => errados.push(format!(
                "{regras:?}: só o app exclui {:?}, só o rclone exclui {:?}",
                certo.difference(&do_app).collect::<Vec<_>>(),
                do_app.difference(&certo).collect::<Vec<_>>(),
            )),
            Err(erro) => errados.push(format!("{regras:?}: {erro}")),
        }
    }
    rclone.stop().await;
    let _ = std::fs::remove_dir_all(&raiz);
    assert!(
        errados.is_empty(),
        "{} diferentes\n{}",
        errados.len(),
        errados.join("\n")
    );
}

#[tokio::test]
async fn regras_comuns_como_no_rclone() {
    let regras = [
        "*.tmp",
        "node_modules/",
        "/Fotos/**",
        "/Fotos/*",
        "Fotos/",
        "/a/**",
        "a/**",
        "a",
        "?",
        "/?",
        "??",
        "[!a]",
        "[!a]*",
        "[^a]",
        "[^a]*",
        "/[^a]*",
        "[!a]/",
        "[^a]/",
        "[^a]/**",
        "?/**",
        "?/",
        "*",
        "**",
        "/**",
        "/*",
        "*/",
        "{a,b}",
        "{a,b}/**",
        "{*,*/**}",
        "~$*",
        "*/a",
        "**/a",
        "a*",
        "*b*",
        "\\d",
        "[\\d]",
        "\\w*",
        "\\!",
        "[a-c]",
        "[^a-c]",
        "[^/]",
        "[!a-c]",
        "[!!]",
        "[!^a]",
        "[^!a]",
        "[^-]",
        "[^-Z]",
        "[!-Z]*",
        "[\\!a]*",
        "a[!x]b",
        "a[!x]b/**",
        "*[^x]a",
        "{[!a],7}",
        "{*[!x],7}/**",
        "a[/]b",
        "a[^x]b",
        "/a/*/**",
        "*.{txt,jpg}",
        "\\a",
        "c/**/x",
        "/c/!/",
        "**.txt",
        "a,b",
        "(a|b)",
        "a.txt$",
        "^a",
        "a+",
        ".",
    ];
    let mut casos: Vec<Vec<String>> = regras.iter().map(|r| vec![format!("- {r}")]).collect();
    casos.push(vec!["- ?".into(), "- /Fotos/**".into()]);
    casos.push(vec!["- [^a]*".into(), "- *.txt".into()]);
    comparar(casos).await;
}

#[tokio::test]
async fn regras_ao_acaso_como_no_rclone() {
    const PEDACOS: [&str; 28] = [
        "a", "b", "ab", "!", ".txt", ".", "/", "/", "*", "*", "**", "?", "[ab]", "[!a]", "[^a]",
        "[^ab]", "[a-c]", "[^!]", "{a,b}", "{a,*}", "{?,b/a}", "\\*", "7", "{[^a],c}", "{[!a],7}",
        "[!b]", "Fotos", "\\d",
    ];
    let mut semente = 20_261_227_u64;
    let mut ate = |n: usize| {
        semente = semente
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (semente >> 33) as usize % n
    };
    let mut casos = Vec::new();
    while casos.len() < 1500 {
        let regras: Vec<String> = (0..1 + ate(3))
            .map(|_| {
                (0..1 + ate(4))
                    .map(|_| PEDACOS[ate(PEDACOS.len())])
                    .collect::<String>()
            })
            .filter(|regra| validar_regra(regra).is_ok())
            .filter(|regra| !regra.contains("***"))
            .map(|regra| format!("- {regra}"))
            .collect();
        if !regras.is_empty() {
            casos.push(regras);
        }
    }
    comparar(casos).await;
}

/// Uma expressão errada pararia todas as pastas: a nova é recusada antes de gravar.
#[tokio::test]
async fn expressao_que_o_rclone_recusa_nao_entra() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }
    let raiz = pasta_temporaria("expressao");
    let state = crate::state::AppState::load(raiz.join("dados"));
    let conferir = |regra: &str| {
        let (state, regras) = (&state, vec![regra.to_string()]);
        async move { super::system::conferir_expressoes(state, &regras).await }
    };
    for boa in ["{{ok.*}}", "{{(?i)foto}}/**", "a{{b|c}}.txt", "*.tmp"] {
        assert!(conferir(boa).await.is_ok(), "{boa}");
    }
    for ruim in ["{{a(b}}", "{{[}}", "{{a+*}}"] {
        assert!(crate::filtro::validar_regra(ruim).is_ok() || ruim == "{{[}}");
        let erro = conferir(ruim).await.expect_err(ruim);
        assert!(erro.message.contains(ruim), "{erro}");
    }
    // Uma que já estava gravada não impede de mexer no resto.
    state.settings.lock().await.ignore_rules = vec!["{{a(b}}".into()];
    assert!(conferir("{{a(b}}").await.is_ok());
    // O motor parado para a atualização continua parado.
    state.rclone.stop().await;
    let em_manutencao = &state.em_manutencao;
    em_manutencao.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(conferir("{{[}}").await.is_ok());
    assert!(!state.rclone.is_running().await);
    let _ = std::fs::remove_dir_all(&raiz);
}

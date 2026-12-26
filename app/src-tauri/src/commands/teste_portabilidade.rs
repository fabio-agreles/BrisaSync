//! O arquivo de configurações: nenhum segredo sai, nenhuma pasta existente muda e
//! nenhum arquivo estranho prende o app.

use super::perfis::{editar_pasta, pasta_nova};
use super::portabilidade::*;
use super::sincronia::start_profile;
use super::teste_bisync::{
    achar_rclone, conta_de_teste, escrever, pasta_temporaria, walk, LimpezaDoCache,
};
use crate::models::{Account, Modo, NewProfile, Profile, Settings};
use crate::state::AppState;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Com prazo de sobra: só o teste do prazo o encurta.
fn avaliar(bytes: &[u8], pc: &Computador) -> crate::error::AppResult<Avaliacao> {
    super::portabilidade::avaliar(bytes, pc, Instant::now() + Duration::from_secs(60))
}

fn conta(nome: &str, provedor: &str) -> Account {
    Account {
        name: nome.into(),
        provider: provedor.into(),
        label: provedor.into(),
        client_origem: "rclone".into(),
    }
}

fn pasta(conta: &str, nuvem: &str, local: &Path, modo: Modo) -> Profile {
    pasta_nova(NewProfile {
        account: conta.into(),
        remote_path: nuvem.into(),
        local_path: local.to_string_lossy().into_owned(),
        enabled: true,
        excluded_folders: vec![],
        modo,
    })
}

fn computador(home: &Path) -> Computador {
    Computador {
        contas: vec![conta("Drive 1", "drive"), conta("Trabalho", "onedrive")],
        perfis: vec![],
        ajustes: Settings::default(),
        protegidas: vec![home.join(".config/brisasync")],
        home: Some(home.to_path_buf()),
    }
}

fn arquivo(extra: Value) -> Vec<u8> {
    let mut base = json!({ "app": "BrisaSync", "formato": 1 });
    let extra = extra.as_object().unwrap().clone();
    base.as_object_mut().unwrap().extend(extra);
    base.to_string().into_bytes()
}

fn no_arquivo(nuvem: &str, local: &str) -> Value {
    json!({ "conta": "Drive 1", "provedor": "drive", "nuvem": nuvem, "local": local,
            "modo": "doisSentidos" })
}

fn motivo_de(pc: &Computador, item: Value) -> Option<String> {
    let avaliacao = avaliar(&arquivo(json!({ "pastas": [item] })), pc).unwrap();
    assert_eq!(
        avaliacao.pastas.len(),
        usize::from(avaliacao.resumo.pastas[0].motivo.is_none())
    );
    avaliacao.resumo.pastas[0].motivo.clone()
}

/// Um segredo em cada campo que pode guardar um.
fn cheio_de_segredos(home: &Path) -> (Settings, Vec<Profile>) {
    let ajustes = Settings {
        theme: "dark".into(),
        bandwidth_up: "5M".into(),
        bandwidth_down: "800k".into(),
        notifications: false,
        ignore_rules: vec!["*.tmp".into(), "~$*".into()],
        proxy: "http://ana:SEGREDO-1@proxy.empresa:3128".into(),
        auto_retry: false,
        auto_sync: false,
        sync_interval_min: 15,
        drive_client_id: "SEGREDO-2".into(),
        drive_client_secret: "SEGREDO-3".into(),
        drive_secret_salvo: true,
        dropbox_client_id: "SEGREDO-4".into(),
        dropbox_client_secret: "SEGREDO-5".into(),
        dropbox_secret_salvo: true,
        language: "en".into(),
        close_quits: true,
        conflict_policy: "newer".into(),
        check_updates: false,
        max_exclusoes: 100,
        janela_inicio: Some(1320),
        janela_fim: Some(360),
        pausar_na_bateria: Some(30),
        pausar_em_rede_limitada: true,
    };
    let mut fotos = pasta("Drive 1", "Fotos", &home.join("Fotos"), Modo::ParaNuvem);
    fotos.id = "SEGREDO-6".into();
    fotos.last_error = Some("{\"access_token\":\"SEGREDO-7\"}".into());
    fotos.last_error_code = Some("SEGREDO-8".into());
    fotos.filters_applied = Some("SEGREDO-9".into());
    fotos.last_sync = Some(987_654_321);
    fotos.last_bytes = 987_654_321;
    fotos.itens_na_ultima_rodada = Some(987_654_321);
    fotos.vazio_aceito = true;
    let mut docs = pasta(
        "Trabalho",
        "Docs/Ação",
        &home.join("Docs"),
        Modo::DoisSentidos,
    );
    docs.excluded_folders = vec!["Cópias [2020]".into()];
    docs.sync_interval_min = Some(30);
    let contratos = pasta("Drive 1", "Contratos", &home.join("C"), Modo::DaNuvem);
    (ajustes, vec![fotos, docs, contratos])
}

#[test]
fn o_arquivo_nao_leva_segredos() {
    let home = Path::new("/home/ana");
    let (ajustes, perfis) = cheio_de_segredos(home);
    let pc = computador(home);
    let bytes = montar_arquivo(&ajustes, &perfis, &pc.contas, Some(home)).unwrap();
    let texto = String::from_utf8(bytes).unwrap();
    for proibido in [
        "secret",
        "token",
        "client_id",
        "clientid",
        "segredo",
        "ana",
        "987654321",
        "vazio",
        "erro",
    ] {
        assert!(
            !texto.to_lowercase().contains(proibido),
            "{proibido}: {texto}"
        );
    }
    assert!(texto.contains("http://proxy.empresa:3128"));
    assert!(texto.contains("~/Fotos"));
}

/// Quebra quando alguém acrescenta um campo: decida se ele vai para o arquivo
/// (`portabilidade::montar_arquivo`) e ponha o nome na lista certa.
#[test]
fn todo_campo_foi_decidido() {
    let campos =
        |valor: Value| -> BTreeSet<String> { valor.as_object().unwrap().keys().cloned().collect() };
    let lista = |nomes: &[&str]| -> BTreeSet<String> {
        nomes.iter().map(|nome| nome.to_string()).collect()
    };
    let ajustes_que_vao = [
        "theme",
        "language",
        "bandwidthUp",
        "bandwidthDown",
        "notifications",
        "autoRetry",
        "autoSync",
        "syncIntervalMin",
        "conflictPolicy",
        "closeQuits",
        "checkUpdates",
        "maxExclusoes",
        "janelaInicio",
        "janelaFim",
        "pausarNaBateria",
        "pausarEmRedeLimitada",
        "proxy",
    ];
    let mut todos = lista(&ajustes_que_vao);
    todos.extend(lista(&[
        // Vai em `regras`.
        "ignoreRules",
        // Nunca vão.
        "driveClientId",
        "driveClientSecret",
        "driveSecretSalvo",
        "dropboxClientId",
        "dropboxClientSecret",
        "dropboxSecretSalvo",
    ]));
    assert_eq!(campos(json!(Settings::default())), todos);

    let mut perfil = pasta("Drive 1", "a", Path::new("/x/a"), Modo::DoisSentidos);
    perfil.last_error_code = Some("x".into());
    perfil.filters_applied = Some("x".into());
    perfil.itens_na_ultima_rodada = Some(1);
    let que_vao = [
        "account",
        "remotePath",
        "localPath",
        "excludedFolders",
        "syncIntervalMin",
        "modo",
    ];
    let mut todos = lista(&que_vao);
    todos.extend(lista(&[
        "id",
        "enabled",
        "resyncNeeded",
        "lastSync",
        "lastError",
        "lastErrorCode",
        "lastBytes",
        "filtersApplied",
        "deletesBlocked",
        "itensNaUltimaRodada",
        "vazioAceito",
    ]));
    assert_eq!(campos(json!(perfil)), todos);

    let bytes = montar_arquivo(&Settings::default(), &[perfil], &[], None).unwrap();
    let feito: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(campos(feito["ajustes"].clone()), lista(&ajustes_que_vao));
    assert_eq!(
        campos(feito["pastas"][0].clone()),
        lista(&[
            "conta",
            "provedor",
            "nuvem",
            "local",
            "excluidas",
            "intervaloMin",
            "modo"
        ])
    );
    assert_eq!(
        campos(feito),
        lista(&["app", "formato", "versao", "ajustes", "regras", "pastas"])
    );
}

#[test]
fn proxy_so_sai_sem_usuario_e_senha() {
    use crate::rede::proxy_sem_credenciais;
    for (guardado, esperado) in [
        ("", Some("")),
        ("  ", Some("")),
        ("proxy.empresa:3128", Some("http://proxy.empresa:3128")),
        ("http://ana:s@proxy:3128", Some("http://proxy:3128")),
        ("ana:s@proxy:3128", Some("http://proxy:3128")),
        ("https://ana@proxy:8443/", Some("https://proxy:8443")),
        ("http://ana:s%40x@[::1]:3128", Some("http://[::1]:3128")),
        // Na dúvida, sem proxy.
        ("http://ana:80/s@proxy:3128", None),
        ("http://ana:80?s@proxy:3128", None),
        ("http://ana:80#s@proxy:3128", None),
        ("http://ana\\s@proxy:3128", None),
        ("http://ana:s/x@proxy:3128", None),
        ("http://proxy:3128/?senha=s", None),
        ("socks5://ana:s@proxy:1080", None),
        ("http://", None),
        ("ana s@@", None),
    ] {
        assert_eq!(
            proxy_sem_credenciais(guardado).as_deref(),
            esperado,
            "{guardado}"
        );
    }
}

#[test]
fn ida_e_volta_preserva_ajustes_regras_e_modos() {
    let _guarda = crate::idioma::TRAVA
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let home = pasta_temporaria("port-volta");
    let antiga = Path::new("/home/ana");
    let (ajustes, perfis) = cheio_de_segredos(antiga);
    let pc = computador(&home);
    let bytes = montar_arquivo(&ajustes, &perfis, &pc.contas, Some(antiga)).unwrap();

    let feita = avaliar(&bytes, &pc).unwrap();
    assert!(feita.resumo.ajustes_recusados.is_empty() && feita.resumo.regras_recusadas.is_empty());
    assert_eq!(feita.resumo.ajustes.len(), 17, "{:?}", feita.resumo.ajustes);
    let proxy = feita
        .resumo
        .ajustes
        .iter()
        .find(|m| m.campo == "proxy")
        .unwrap();
    assert_eq!(
        (&proxy.de, &proxy.para),
        (&json!(""), &json!("http://proxy.empresa:3128"))
    );
    // "*.tmp" já existia.
    assert_eq!(feita.resumo.regras, ["~$*"]);
    assert_eq!(feita.pastas.len(), 3);
    for (nova, antes) in feita.pastas.iter().zip(&perfis) {
        assert_eq!(nova.modo, antes.modo);
        assert_eq!(nova.account, antes.account);
        assert_eq!(nova.remote_path, antes.remote_path);
        assert_eq!(nova.excluded_folders, antes.excluded_folders);
        assert_eq!(nova.sync_interval_min, antes.sync_interval_min);
        let resto = Path::new(&antes.local_path).strip_prefix(antiga).unwrap();
        assert_eq!(Path::new(&nova.local_path), home.join(resto));
        assert!(!nova.enabled);
        assert_ne!(nova.id, antes.id);
        assert_eq!(nova.resync_needed, !antes.modo.e_backup());
        assert!(nova.last_sync.is_none() && nova.last_error.is_none() && !nova.vazio_aceito);
    }
    // Conferir não cria nada no disco.
    assert!(walk(&home).is_empty() && std::fs::read_dir(&home).unwrap().next().is_none());

    // No mesmo computador, nada a mudar: o proxy com senha não vira o sem senha.
    let mesmo = Computador {
        ajustes,
        perfis,
        home: Some(antiga.into()),
        ..pc
    };
    let feita = avaliar(&bytes, &mesmo).unwrap();
    assert!(feita.resumo.ajustes.is_empty() && feita.resumo.ajustes_recusados.is_empty());
    assert!(feita.resumo.regras.is_empty() && feita.pastas.is_empty());
    assert!(feita.resumo.pastas.iter().all(|p| p.motivo.is_some()));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn arquivo_estranho_e_recusado() {
    let pc = computador(Path::new("/home/ana"));
    let recusa = |bytes: &[u8]| avaliar(bytes, &pc).map(|_| ()).unwrap_err().message;
    let versao = recusa(br#"{"app":"BrisaSync","formato":2,"pastas":"outra coisa"}"#);
    assert!(
        versao.contains("mais nova") || versao.contains("newer"),
        "{versao}"
    );
    let fundo = format!(
        r#"{{"app":"BrisaSync","formato":1,"x":{}{}}}"#,
        "[".repeat(100_000),
        "]".repeat(100_000)
    );
    let fundo_no_modo = format!(
        r#"{{"app":"BrisaSync","formato":1,"pastas":[{{"conta":"a","provedor":"drive","nuvem":"b","local":"/c","modo":{}{}}}]}}"#,
        "[".repeat(100_000),
        "]".repeat(100_000)
    );
    let muitas = arquivo(json!({
        "pastas": vec![no_arquivo("a", "~/a"); MAXIMO_DE_PASTAS + 1]
    }));
    for bytes in [
        &b""[..],
        b"{",
        b"null",
        b"[]",
        b"\xff\xfe\x00",
        br#"{"app":"Outro","formato":1}"#,
        br#"{"formato":1}"#,
        br#"{"app":"BrisaSync"}"#,
        br#"{"app":"BrisaSync","formato":0}"#,
        br#"{"app":"BrisaSync","formato":-1}"#,
        br#"{"app":"BrisaSync","formato":"1"}"#,
        br#"{"app":"BrisaSync","formato":1,"pastas":[{}]}"#,
        br#"{"app":"BrisaSync","formato":1,"ajustes":{"syncIntervalMin":-5}}"#,
        br#"{"app":"BrisaSync","formato":1} lixo"#,
        fundo_no_modo.as_bytes(),
        &muitas,
    ] {
        assert!(!recusa(bytes).is_empty());
    }
    // Um campo a mais é ignorado; o que importa é não derrubar o app.
    let _ = avaliar(fundo.as_bytes(), &pc);
}

#[test]
fn ajuste_com_valor_ruim_fica_como_esta() {
    let mut pc = computador(Path::new("/home/ana"));
    let ruins = json!({ "ajustes": {
        "theme": "neon", "language": "xx", "bandwidthUp": "rápido",
        "bandwidthDown": "9".repeat(5000), "syncIntervalMin": u64::MAX, "conflictPolicy": "tudo",
        "maxExclusoes": 7, "proxy": "http://ana:s@proxy:3128", "autoSync": false
    }});
    let feita = avaliar(&arquivo(ruins), &pc).unwrap();
    assert_eq!(
        feita.resumo.ajustes_recusados,
        [
            "theme",
            "language",
            "bandwidthUp",
            "bandwidthDown",
            "syncIntervalMin",
            "conflictPolicy",
            "maxExclusoes",
            "proxy"
        ]
    );
    assert_eq!(feita.resumo.ajustes.len(), 1);
    assert_eq!(feita.resumo.ajustes[0].campo, "autoSync");
    // O proxy daqui tem senha: fica, e a senha não aparece no resumo.
    pc.ajustes.proxy = "http://ana:SEGREDO@velho:3128".into();
    for proxy in ["", "http://novo:3128"] {
        let feita = avaliar(&arquivo(json!({ "ajustes": { "proxy": proxy } })), &pc).unwrap();
        assert_eq!(feita.resumo.ajustes_recusados, ["proxy"]);
        assert!(!json!(feita.resumo).to_string().contains("SEGREDO"));
    }
}

/// Os quatro ajustes de quando sincronizar sozinho: desligado também viaja, e um
/// horário pela metade não entra.
#[test]
fn quando_sincronizar_sozinho_vai_e_volta() {
    let mut pc = computador(Path::new("/home/ana"));
    let desligado = montar_arquivo(&Settings::default(), &[], &[], None).unwrap();
    pc.ajustes.janela_inicio = Some(1320);
    pc.ajustes.janela_fim = Some(360);
    pc.ajustes.pausar_na_bateria = Some(30);
    let feita = avaliar(&desligado, &pc).unwrap();
    let mudancas: Vec<_> = feita.resumo.ajustes.iter().map(|m| json!(m)).collect();
    assert_eq!(
        mudancas,
        [
            json!({ "campo": "janelaInicio", "de": 1320, "para": null }),
            json!({ "campo": "janelaFim", "de": 360, "para": null }),
            json!({ "campo": "pausarNaBateria", "de": 30, "para": null }),
        ]
    );
    // Um arquivo sem os campos não mexe neles.
    let feita = avaliar(&arquivo(json!({ "ajustes": {} })), &pc).unwrap();
    assert!(feita.resumo.ajustes.is_empty() && feita.resumo.ajustes_recusados.is_empty());

    let pc = computador(Path::new("/home/ana"));
    for (ajustes, recusados) in [
        (
            json!({ "janelaInicio": 1440, "janelaFim": 60 }),
            &["janelaInicio", "janelaFim"][..],
        ),
        (json!({ "janelaInicio": 60 }), &["janelaInicio"]),
        (json!({ "pausarNaBateria": 0 }), &["pausarNaBateria"]),
        (json!({ "pausarNaBateria": 101 }), &["pausarNaBateria"]),
    ] {
        let feita = avaliar(&arquivo(json!({ "ajustes": ajustes })), &pc).unwrap();
        assert!(feita.resumo.ajustes.is_empty(), "{ajustes}");
        assert_eq!(feita.resumo.ajustes_recusados, recusados, "{ajustes}");
    }
}

#[test]
fn regras_so_somam_e_as_ruins_ficam_de_fora() {
    let pc = computador(Path::new("/home/ana"));
    let comprida = "a".repeat(100_000);
    let feita = avaliar(
        &arquivo(json!({ "regras": [
            "*.iso", " *.iso ", "*.tmp", "", "  ", "[a", "{a", "a\n+ **", "{{(}}", "{".repeat(400),
            comprida
        ]})),
        &pc,
    )
    .unwrap();
    assert_eq!(feita.resumo.regras, ["*.iso"]);
    assert_eq!(feita.resumo.regras_recusadas.len(), 6);
    assert!(feita
        .resumo
        .regras_recusadas
        .iter()
        .all(|r| r.chars().count() < 300));
}

#[test]
fn pasta_que_nao_pode_entrar_fica_de_fora_com_motivo() {
    let home = pasta_temporaria("port-motivos");
    let mut pc = computador(&home);
    escrever(&home, "um-arquivo", "x");
    std::fs::create_dir_all(home.join(".config/brisasync")).unwrap();
    pc.perfis = vec![pasta(
        "Drive 1",
        "Docs",
        &home.join("Docs"),
        Modo::DoisSentidos,
    )];

    assert_eq!(motivo_de(&pc, no_arquivo("Fotos", "~/Fotos")), None);
    let com = |campo: &str, valor: Value| {
        let mut item = no_arquivo("Fotos", "~/Fotos");
        item[campo] = valor;
        item
    };
    let longo = "x".repeat(5000);
    let casos = vec![
        ("conta desconectada", com("conta", json!("Outra"))),
        (
            "mesmo nome, outro provedor",
            com("provedor", json!("dropbox")),
        ),
        ("sem provedor", com("provedor", json!(""))),
        ("modo desconhecido", com("modo", json!("espelho"))),
        ("modo que não é texto", com("modo", json!({ "a": [1] }))),
        ("duplicata exata", no_arquivo("/Docs/", "~/Docs")),
        ("local sobreposto", no_arquivo("Fotos", "~/Docs/Sub")),
        ("nuvem sobreposta", no_arquivo("Docs/Sub", "~/Fotos")),
        (
            "lixeira do app",
            no_arquivo(".brisasync-lixeira/x", "~/Fotos"),
        ),
        ("nuvem que sobe", no_arquivo("a/../Docs", "~/Fotos")),
        ("nuvem com controle", no_arquivo("a\nb", "~/Fotos")),
        ("nuvem enorme", no_arquivo(&longo, "~/Fotos")),
        ("pasta pessoal", no_arquivo("Fotos", "~/")),
        ("pasta pessoal sem barra", no_arquivo("Fotos", "~")),
        ("dados do app", no_arquivo("Fotos", "~/.config/brisasync/x")),
        ("contém os dados do app", no_arquivo("Fotos", "~/.config")),
        ("raiz do disco", no_arquivo("Fotos", "/")),
        ("local que sobe", no_arquivo("Fotos", "~/../outra")),
        ("local com controle", no_arquivo("Fotos", "~/a\u{0}b")),
        ("local vazio", no_arquivo("Fotos", "")),
        ("local relativo", no_arquivo("Fotos", "Fotos")),
        ("local enorme", no_arquivo("Fotos", &format!("~/{longo}"))),
        ("local que é arquivo", no_arquivo("Fotos", "~/um-arquivo")),
        (
            "subpasta excluída com controle",
            com("excluidas", json!(["a\n+ **"])),
        ),
        (
            "caminhos longos demais juntos",
            no_arquivo(&"y".repeat(240), "~/Fotos"),
        ),
    ];
    for (nome, item) in casos {
        let motivo = motivo_de(&pc, item);
        assert!(motivo.is_some_and(|m| !m.trim().is_empty()), "{nome}");
    }

    // Entre si: a primeira entra, a que se sobrepõe a ela não.
    let feita = avaliar(
        &arquivo(json!({ "pastas": [
            no_arquivo("A", "~/A"), no_arquivo("B", "~/A/B"), no_arquivo("A/x", "~/C"),
            no_arquivo("A", "~/A"), no_arquivo("D", "~/D")
        ]})),
        &pc,
    )
    .unwrap();
    let entram: Vec<bool> = feita
        .resumo
        .pastas
        .iter()
        .map(|p| p.motivo.is_none())
        .collect();
    assert_eq!(entram, [true, false, false, false, true]);

    // Intervalo fora da faixa não estoura a conta do agendador.
    let feita = avaliar(
        &arquivo(json!({ "pastas": [com("intervaloMin", json!(u64::MAX))] })),
        &pc,
    )
    .unwrap();
    assert_eq!(feita.pastas[0].sync_interval_min, Some(1440));
    let _ = std::fs::remove_dir_all(&home);
}

#[cfg(unix)]
#[test]
fn link_para_a_pasta_pessoal_nao_engana_a_protecao() {
    let home = pasta_temporaria("port-link");
    std::os::unix::fs::symlink(&home, home.join("atalho")).unwrap();
    let pc = computador(&home);
    assert!(motivo_de(&pc, no_arquivo("Fotos", "~/atalho")).is_some());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn caminho_de_outro_sistema_fica_de_fora() {
    let linux = |t: &str| resolver_local(t, Some("/home/ana"), false);
    let windows = |t: &str| resolver_local(t, Some(r"C:\Users\ana"), true);
    assert_eq!(linux("~/Meus docs/x").unwrap(), "/home/ana/Meus docs/x");
    assert_eq!(linux("/mnt/disco/").unwrap(), "/mnt/disco");
    assert_eq!(
        windows("~/Meus docs/x").unwrap(),
        r"C:\Users\ana\Meus docs\x"
    );
    assert_eq!(windows(r"D:\Fotos").unwrap(), r"D:\Fotos");
    let outro = linux(r"C:\Users\ana\Docs").unwrap_err();
    assert_eq!(windows("/home/ana/Docs").unwrap_err(), outro);
    for ruim in [
        r"~/a\..\..\b",
        "~/a:b",
        r"\\.\pipe\x",
        r"\\?\C:\x",
        "D:x",
        r"D:\a\..\b",
        r"D:\a:b",
    ] {
        assert!(windows(ruim).is_err(), "{ruim}");
    }
    assert!(resolver_local("~/x", None, false).is_err());
}

#[test]
fn so_le_arquivo_comum_e_ate_o_limite() {
    let dir = pasta_temporaria("port-ler");
    escrever(&dir, "bom.json", "{}");
    assert_eq!(ler_arquivo(&dir.join("bom.json")).unwrap(), b"{}");
    assert!(ler_arquivo(&dir).is_err());
    assert!(ler_arquivo(&dir.join("nada.json")).is_err());
    // Esparso: não ocupa disco, e o tamanho já basta para recusar.
    let grande = std::fs::File::create(dir.join("grande.json")).unwrap();
    grande.set_len(TAMANHO_MAXIMO + 1).unwrap();
    assert!(ler_arquivo(&dir.join("grande.json")).is_err());
    grande.set_len(TAMANHO_MAXIMO).unwrap();
    assert!(ler_arquivo(&dir.join("grande.json")).is_ok());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.join("bom.json"), dir.join("link.json")).unwrap();
        let fifo = dir.join("fifo.json");
        assert!(std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success());
        for ruim in [dir.join("link.json"), fifo, PathBuf::from("/dev/zero")] {
            assert!(ler_arquivo(&ruim).is_err(), "{}", ruim.display());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn exportacao_fica_fora_dos_dados_do_app_e_so_para_o_dono() {
    let dir = pasta_temporaria("port-gravar");
    let dados = dir.join("dados");
    std::fs::create_dir_all(&dados).unwrap();
    let protegidas = [super::sincronia::canonico_com_ancestral(&dados)];
    let destino = dir.join("BrisaSync.json");
    escrever(&dir, "BrisaSync.json", "velho");
    gravar_exportacao(&destino, b"{}", &protegidas).unwrap();
    assert_eq!(std::fs::read(&destino).unwrap(), b"{}");
    assert!(gravar_exportacao(&dados.join("x.json"), b"{}", &protegidas).is_err());
    assert!(gravar_exportacao(&dir.join("nao-existe/x.json"), b"{}", &protegidas).is_err());
    assert!(gravar_exportacao(Path::new("x.json"), b"{}", &protegidas).is_err());
    assert!(gravar_exportacao(&dir, b"{}", &protegidas).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo = std::fs::metadata(&destino).unwrap().permissions().mode();
        assert_eq!(modo & 0o777, 0o600);
        std::os::unix::fs::symlink(&dados, dir.join("atalho")).unwrap();
        assert!(gravar_exportacao(&dir.join("atalho/x.json"), b"{}", &protegidas).is_err());
    }
    // Nenhum temporário para trás.
    assert_eq!(walk(&dir).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Um estado em disco com uma pasta e segredos gravados, e o arquivo a importar.
async fn cenario(nome: &str) -> (PathBuf, AppState, Computador, Vec<u8>) {
    let home = pasta_temporaria(nome);
    let state = AppState::load(home.join("dados"));
    std::fs::create_dir_all(home.join("dados")).unwrap();
    let existente = pasta("Drive 1", "Docs", &home.join("Docs"), Modo::DoisSentidos);
    state
        .save_profiles(std::slice::from_ref(&existente))
        .unwrap();
    *state.profiles.lock().await = vec![existente];
    let ajustes = Settings {
        drive_client_id: "id".into(),
        drive_client_secret: "GUARDADO".into(),
        drive_secret_salvo: true,
        ..Settings::default()
    };
    state.save_settings(&ajustes).unwrap();
    *state.settings.lock().await = ajustes.clone();
    let pc = Computador {
        perfis: state.profiles.lock().await.clone(),
        ajustes,
        ..computador(&home)
    };
    let bytes = arquivo(json!({
        "ajustes": { "autoSync": false, "syncIntervalMin": 30 },
        "regras": ["*.iso"],
        "pastas": [no_arquivo("Fotos", "~/Fotos"), no_arquivo("Docs", "~/Docs")]
    }));
    (home, state, pc, bytes)
}

fn retrato(home: &Path) -> Vec<Vec<u8>> {
    ["profiles.json", "settings.json"]
        .map(|nome| std::fs::read(home.join("dados").join(nome)).unwrap())
        .to_vec()
}

const TUDO: (bool, bool, bool) = (true, true, true);

fn escolhas(
    (ajustes, regras, pastas): (bool, bool, bool),
    feita: &Avaliacao,
) -> EscolhasDaImportacao {
    EscolhasDaImportacao {
        ajustes,
        regras,
        pastas,
        conferencia: feita.resumo.conferencia.clone(),
    }
}

#[tokio::test]
async fn importar_acrescenta_e_nao_mexe_no_que_existe() {
    let (home, state, pc, bytes) = cenario("port-aplicar").await;
    let feita = avaliar(&bytes, &pc).unwrap();
    let pedido = escolhas(TUDO, &feita);
    let contas = pc.contas.clone();
    let resultado = aplicar(&state, feita, &pc, &pedido, || async { Ok(contas) })
        .await
        .unwrap();
    assert_eq!(
        (resultado.ajustes, resultado.regras, resultado.pastas),
        (2, 1, 1)
    );
    assert_eq!(resultado.falha, None);

    // O mesmo na memória e no disco.
    let relido = AppState::load(home.join("dados"));
    for estado in [&state, &relido] {
        let perfis = estado.profiles.lock().await.clone();
        assert_eq!(perfis.len(), 2);
        assert_eq!(json!(perfis[0]), json!(pc.perfis[0]));
        assert_eq!(perfis[1].remote_path, "Fotos");
        assert!(!perfis[1].enabled);
        let ajustes = estado.settings.lock().await.clone();
        assert_eq!((ajustes.auto_sync, ajustes.sync_interval_min), (false, 30));
        assert_eq!(ajustes.drive_client_secret, "GUARDADO");
        let mut regras = pc.ajustes.ignore_rules.clone();
        regras.push("*.iso".into());
        assert_eq!(ajustes.ignore_rules, regras);
    }
    assert!(!home.join("Fotos").exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn so_entra_o_que_a_pessoa_marcou() {
    for marcadas in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let (home, state, pc, bytes) = cenario("port-marcadas").await;
        let feita = avaliar(&bytes, &pc).unwrap();
        let pedido = escolhas(marcadas, &feita);
        let contas = pc.contas.clone();
        aplicar(&state, feita, &pc, &pedido, || async { Ok(contas) })
            .await
            .unwrap();
        let ajustes = state.settings.lock().await.clone();
        assert_eq!(!ajustes.auto_sync, marcadas.0);
        assert_eq!(
            ajustes.ignore_rules.contains(&"*.iso".to_string()),
            marcadas.1
        );
        assert_eq!(state.profiles.lock().await.len() == 2, marcadas.2);
        let _ = std::fs::remove_dir_all(&home);
    }
}

#[tokio::test]
async fn resumo_velho_e_recusado_sem_mudar_nada() {
    let (home, state, pc, bytes) = cenario("port-velho").await;
    let antes = retrato(&home);
    let recusado = |resultado: crate::error::AppResult<ResultadoDaImportacao>| {
        assert_eq!(
            resultado.unwrap_err().code.as_deref(),
            Some(CONFERIR_DE_NOVO)
        );
    };
    let contas = || {
        let contas = pc.contas.clone();
        || async { Ok(contas) }
    };

    // O arquivo mudou desde o resumo, mesmo que só num detalhe que não aparece.
    let vista = avaliar(&bytes, &pc).unwrap();
    let mut outro = bytes.clone();
    outro.push(b' ');
    let feita = avaliar(&outro, &pc).unwrap();
    recusado(aplicar(&state, feita, &pc, &escolhas(TUDO, &vista), contas()).await);

    // A conta sumiu entre a conferência e a gravação.
    let feita = avaliar(&bytes, &pc).unwrap();
    let pedido = escolhas(TUDO, &feita);
    recusado(aplicar(&state, feita, &pc, &pedido, || async { Ok(vec![]) }).await);
    assert_eq!(retrato(&home), antes);
    assert_eq!(state.profiles.lock().await.len(), 1);

    // Uma pasta foi adicionada enquanto a janela estava aberta.
    state.profiles.lock().await.push(pasta(
        "Drive 1",
        "Fotos",
        &home.join("F"),
        Modo::DoisSentidos,
    ));
    let feita = avaliar(&bytes, &pc).unwrap();
    recusado(aplicar(&state, feita, &pc, &pedido, contas()).await);
    assert!(state.settings.lock().await.auto_sync);
    state.profiles.lock().await.pop();

    // Um ajuste mudou enquanto a janela estava aberta.
    state.settings.lock().await.sync_interval_min = 60;
    let feita = avaliar(&bytes, &pc).unwrap();
    recusado(aplicar(&state, feita, &pc, &pedido, contas()).await);
    assert_eq!(state.profiles.lock().await.len(), 1);
    assert_eq!(retrato(&home), antes);
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn falha_ao_gravar_nao_muda_a_memoria() {
    let (home, state, pc, bytes) = cenario("port-falha").await;
    let antes = retrato(&home);
    state.somente_leitura.store(true, Ordering::SeqCst);
    for marcadas in [TUDO, (true, true, false), (false, false, true)] {
        let feita = avaliar(&bytes, &pc).unwrap();
        let pedido = escolhas(marcadas, &feita);
        let contas = pc.contas.clone();
        assert!(
            aplicar(&state, feita, &pc, &pedido, || async { Ok(contas) })
                .await
                .is_err()
        );
        assert_eq!(state.profiles.lock().await.len(), 1);
        assert!(state.settings.lock().await.auto_sync);
        assert_eq!(retrato(&home), antes);
    }
    state.somente_leitura.store(false, Ordering::SeqCst);

    // As pastas entram e os ajustes não: a resposta diz as duas coisas.
    let ajustes = home.join("dados/settings.json");
    std::fs::remove_file(&ajustes).unwrap();
    std::fs::create_dir_all(ajustes.join("x")).unwrap();
    let feita = avaliar(&bytes, &pc).unwrap();
    let pedido = escolhas(TUDO, &feita);
    let contas = pc.contas.clone();
    let resultado = aplicar(&state, feita, &pc, &pedido, || async { Ok(contas) })
        .await
        .unwrap();
    assert_eq!(
        (resultado.ajustes, resultado.regras, resultado.pastas),
        (0, 0, 1)
    );
    assert!(resultado.falha.is_some());
    assert!(state.settings.lock().await.auto_sync);
    let _ = std::fs::remove_dir_all(&home);
}

/// No Windows, abrir um caminho de rede já entrega a senha da sessão ao servidor:
/// quem decide é o texto, antes de qualquer olhada no disco.
#[test]
fn caminho_de_rede_fica_de_fora_pelo_texto() {
    let home = pasta_temporaria("port-rede");
    let pc = computador(&home);
    let motivo = resolver_local(r"\\servidor\fotos", None, true).unwrap_err();
    assert!(
        motivo.contains("rede") || motivo.contains("network"),
        "{motivo}"
    );
    for caminho in [
        r"\\servidor\fotos",
        "//servidor/fotos",
        r"/\servidor\fotos",
        r"\/servidor/fotos",
        r"\\?\UNC\servidor\fotos",
        r"\\?\C:\fotos",
        r"\\.\pipe\x",
        "//./pipe/x",
    ] {
        for windows in [false, true] {
            let visto = resolver_local(caminho, Some("/home/ana"), windows);
            assert_eq!(visto, Err(motivo.clone()), "{caminho} {windows}");
        }
        assert_eq!(
            motivo_de(&pc, no_arquivo("Fotos", caminho)),
            Some(motivo.clone())
        );
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn texto_que_se_inverte_e_recusado_e_nao_chega_a_tela() {
    let home = pasta_temporaria("port-bidi");
    let pc = computador(&home);
    for c in [
        '\u{202e}', '\u{202a}', '\u{2066}', '\u{2069}', '\u{200f}', '\u{61c}',
    ] {
        let sujo = format!("a{c}gpj");
        let mut excluida = no_arquivo("Fotos", "~/Fotos");
        excluida["excluidas"] = json!([sujo]);
        let mut conta = no_arquivo("Fotos", "~/Fotos");
        conta["conta"] = json!(sujo);
        let bytes = arquivo(json!({ "regras": [sujo], "pastas": [
            no_arquivo(&sujo, "~/Fotos"), no_arquivo("Fotos", &format!("~/{sujo}")), excluida, conta
        ]}));
        let feita = avaliar(&bytes, &pc).unwrap();
        assert!(feita.pastas.is_empty() && feita.regras.is_empty(), "{c:?}");
        assert_eq!(feita.resumo.regras_recusadas.len(), 1);
        assert!(!json!(feita.resumo).to_string().contains(c), "{c:?}");
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn resumo_mostra_subpastas_intervalo_e_o_caminho_inteiro() {
    let home = pasta_temporaria("port-resumo");
    let pc = computador(&home);
    let longo = format!("{}/fim", "pasta comprida/".repeat(40));
    let mut item = no_arquivo("Fotos", &format!("~/{longo}"));
    item["modo"] = json!("paraNuvem");
    item["excluidas"] = json!(["Contratos", "", "/", " /Velhas/ "]);
    item["intervaloMin"] = json!(30);
    let feita = avaliar(&arquivo(json!({ "pastas": [item] })), &pc).unwrap();
    let vista = &feita.resumo.pastas[0];
    assert_eq!(vista.motivo, None);
    assert_eq!(vista.excluidas, ["Contratos", "Velhas"]);
    assert_eq!(vista.intervalo_min, Some(30));
    assert_eq!(Path::new(&vista.local), home.join(&longo));
    // O que a tela mostra é o que entra.
    assert_eq!(feita.pastas[0].excluded_folders, vista.excluidas);
    assert_eq!(feita.pastas[0].sync_interval_min, vista.intervalo_min);

    let demais = json!({ "pastas": [{ "conta": "Drive 1", "provedor": "drive", "nuvem": "a",
        "local": "~/a", "modo": "doisSentidos", "excluidas": vec!["x"; 100_000] }]});
    assert!(avaliar(&arquivo(demais), &pc).is_err());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn regras_hostis_tem_limite() {
    let pc = computador(Path::new("/home/ana"));
    let entram = |regras: Vec<String>| {
        avaliar(&arquivo(json!({ "regras": regras })), &pc).map(|feita| feita.regras.len())
    };
    let aninhada = |n: usize| format!("{}b{}", "{a,".repeat(n), "}".repeat(n));
    assert_eq!(entram(vec![aninhada(3)]).unwrap(), 1);
    assert_eq!(entram(vec![aninhada(12)]).unwrap(), 0);
    // Muitas regras compridas: recusa o arquivo.
    let compridas = |n: usize| (0..n).map(|i| format!("{i}{}", "{[".repeat(240))).collect();
    assert!(entram(compridas(1000)).is_err());
    let inicio = Instant::now();
    assert_eq!(entram(compridas(100)).unwrap(), 0);
    assert!(inicio.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_conferencia_para_no_prazo() {
    let pc = computador(Path::new("/home/ana"));
    let ja = Instant::now();
    for extra in [
        json!({ "regras": ["*.iso"] }),
        json!({ "pastas": [no_arquivo("a", "~/a")] }),
    ] {
        assert!(super::portabilidade::avaliar(&arquivo(extra), &pc, ja).is_err());
    }
}

#[test]
fn proxy_que_o_app_nao_entende_aparece_como_esta() {
    let mut pc = computador(Path::new("/home/ana"));
    let bytes = arquivo(json!({ "ajustes": { "proxy": "http://novo:3128" } }));
    pc.ajustes.proxy = "socks5://127.0.0.1:1080".into();
    let feita = avaliar(&bytes, &pc).unwrap();
    assert_eq!(feita.resumo.ajustes[0].de, json!("socks5://127.0.0.1:1080"));
    pc.ajustes.proxy = "http://velho:1/?senha=SEGREDO".into();
    let feita = avaliar(&bytes, &pc).unwrap();
    let de = feita.resumo.ajustes[0].de.as_str().unwrap();
    assert!(!de.is_empty() && !de.contains("SEGREDO"), "{de}");
}

async fn rodar(state: &AppState, id: &str) -> crate::error::AppResult<()> {
    start_profile(state, id, false).await?;
    for _ in 0..600 {
        let pendentes = state.pending_jobs().await;
        if pendentes.is_empty() {
            return Ok(());
        }
        for (job, registro) in pendentes {
            if !crate::monitor::aplicar_se_terminou(state, job, registro.geracao).await {
                crate::monitor::ler_tarefa(state, job, registro.geracao).await;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("a rodada não terminou");
}

/// O caso principal: exportar num computador, importar em outro, ligar e rodar.
#[tokio::test]
async fn pasta_importada_roda_no_computador_novo() {
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }
    for (modo, nome) in [
        (Modo::DoisSentidos, "port2s"),
        (Modo::DaNuvem, "portdesce"),
        (Modo::ParaNuvem, "portsobe"),
    ] {
        let raiz = pasta_temporaria(nome);
        let base = raiz.join("base");
        escrever(&base.join("nuvem"), "a.txt", "a");
        let nome_da_conta = conta_de_teste(nome, &base);
        let state = AppState::load(raiz.join("dados"));
        let _limpeza = LimpezaDoCache::preparar(&state, &raiz).await;
        let velho = Path::new("/home/ana");
        let antiga = pasta(
            &nome_da_conta,
            "nuvem",
            &velho.join("Fotos/2026"),
            modo.clone(),
        );
        let contas = vec![conta(&nome_da_conta, "alias")];
        let ajustes = state.settings.lock().await.clone();
        let bytes = montar_arquivo(&ajustes, &[antiga], &contas, Some(velho)).unwrap();
        let pc = Computador {
            contas: contas.clone(),
            perfis: vec![],
            ajustes,
            protegidas: vec![],
            home: Some(raiz.clone()),
        };
        let feita = avaliar(&bytes, &pc).unwrap();
        let pedido = escolhas((false, false, true), &feita);
        let ler = || {
            let contas = contas.clone();
            || async { Ok(contas) }
        };
        aplicar(&state, feita, &pc, &pedido, ler()).await.unwrap();
        let local = raiz.join("Fotos/2026");
        assert!(!local.exists());

        let mut perfil = state.profiles.lock().await[0].clone();
        // Olhar antes de ligar é natural: a que ainda vai nascer não é um disco
        // desconectado.
        if modo == Modo::DaNuvem {
            let erro = super::previa::prever(&state, &perfil.id).await.unwrap_err();
            assert_eq!(erro.code.as_deref(), Some("pasta_a_criar"), "{erro}");
            assert!(!local.exists());
        }
        perfil.enabled = true;
        let ligada = editar_pasta(&state, perfil, ler()).await.unwrap();
        // Só a que recebe da nuvem: num backup daqui a pasta é a origem.
        assert_eq!(local.exists(), modo == Modo::DaNuvem);
        let rodou = rodar(&state, &ligada.id).await;
        if modo == Modo::ParaNuvem {
            assert!(rodou.is_err(), "sem a origem não há o que copiar");
            assert!(!local.exists());
        } else {
            rodou.unwrap();
            assert_eq!(
                std::fs::read(local.join("a.txt")).unwrap(),
                b"a",
                "{modo:?}"
            );
        }
        state.rclone.stop().await;
        let _ = std::fs::remove_dir_all(&raiz);
    }
}

/// Fora da primeira vez, a pasta que falta é um disco desconectado.
#[tokio::test]
async fn ligar_so_cria_a_pasta_que_nunca_rodou() {
    let raiz = pasta_temporaria("port-ligar");
    let state = AppState::load(raiz.join("dados"));
    std::fs::create_dir_all(raiz.join("dados")).unwrap();
    let nova = |nome: &str| {
        let mut nova = pasta("Drive 1", nome, &raiz.join(nome), Modo::DaNuvem);
        nova.enabled = false;
        nova
    };
    let contas = || async { Ok(vec![conta("Drive 1", "drive")]) };
    let ligar = |pasta: &Profile| Profile {
        enabled: true,
        ..pasta.clone()
    };

    let mut rodou = nova("rodou");
    rodou.last_sync = Some(1);
    let interrompida = nova("interrompida");
    super::memoria::mudar(&state.dir, &interrompida.id, |m| {
        m.sinal = interrompida.local_path.clone();
    });
    let pela_metade = nova("pela-metade");
    let dentro = nova("pela-metade/dentro");
    let boa = nova("boa");
    *state.profiles.lock().await = vec![
        rodou.clone(),
        interrompida.clone(),
        pela_metade,
        dentro.clone(),
        boa.clone(),
    ];
    for pasta in [&rodou, &interrompida] {
        assert!(editar_pasta(&state, ligar(pasta), contas).await.is_ok());
        assert!(
            !Path::new(&pasta.local_path).exists(),
            "{}",
            pasta.local_path
        );
    }
    // Mudar outra coisa não faz esquecer que a pasta já recebeu arquivos.
    let mut editada = interrompida.clone();
    editada.excluded_folders = vec!["x".into()];
    let editada = editar_pasta(&state, editada, contas).await.unwrap();
    assert!(!editada.enabled);
    editar_pasta(&state, ligar(&editada), contas).await.unwrap();
    assert!(!Path::new(&editada.local_path).exists());
    // Noutro lugar, é uma pasta que ainda não recebeu nada.
    let mut mudada = editada.clone();
    mudada.enabled = false;
    mudada.local_path = raiz.join("outro").to_string_lossy().into_owned();
    let mudada = editar_pasta(&state, mudada, contas).await.unwrap();
    editar_pasta(&state, ligar(&mudada), contas).await.unwrap();
    assert!(Path::new(&mudada.local_path).is_dir());

    // As mesmas recusas do cadastro, também contra as desativadas.
    assert!(editar_pasta(&state, ligar(&dentro), contas).await.is_err());
    assert!(!Path::new(&dentro.local_path).exists());
    let mut proibida = nova("x");
    proibida.local_path = state.dir.join("x").to_string_lossy().into_owned();
    state.profiles.lock().await.push(proibida.clone());
    assert!(editar_pasta(&state, ligar(&proibida), contas)
        .await
        .is_err());
    assert!(!Path::new(&proibida.local_path).exists());

    // Editar sem ligar não cria.
    let mut intervalo = boa.clone();
    intervalo.sync_interval_min = Some(5);
    editar_pasta(&state, intervalo, contas).await.unwrap();
    assert!(!Path::new(&boa.local_path).exists());
    editar_pasta(&state, ligar(&boa), contas).await.unwrap();
    assert!(Path::new(&boa.local_path).is_dir());
    state.rclone.stop().await;
    let _ = std::fs::remove_dir_all(&raiz);
}

/// As listas de regras de `filtro::testes` contra o rclone de verdade.
#[test]
fn as_listas_de_regras_sao_as_do_rclone() {
    use crate::filtro::testes::{ACEITAS, RECUSADAS};
    if !achar_rclone() {
        assert!(
            std::env::var_os("CI").is_none(),
            "rclone não encontrado no CI"
        );
        return;
    }
    let rclone = crate::rclone::Rclone::find_binary().unwrap();
    let dir = pasta_temporaria("regras");
    std::fs::create_dir_all(dir.join("vazia")).unwrap();
    let casos = RECUSADAS.iter().map(|regra| (regra, false));
    for (regra, vale) in casos.chain(ACEITAS.iter().map(|regra| (regra, true))) {
        std::fs::write(dir.join("filtro"), format!("- {regra}\n")).unwrap();
        let saida = std::process::Command::new(&rclone)
            .arg("lsf")
            .arg(dir.join("vazia"))
            .arg("--filter-from")
            .arg(dir.join("filtro"))
            .output()
            .unwrap();
        assert_eq!(saida.status.success(), vale, "{regra:?}: {saida:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

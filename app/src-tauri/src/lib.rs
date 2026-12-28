#[cfg(target_os = "linux")]
mod appimage;
// O autostart do Linux fala D-Bus com o portal do Flatpak; no Windows quem cuida
// disso é o plugin do Tauri (chave `Run` do registro), então o módulo é outro.
mod atualizacao;
#[cfg(unix)]
#[path = "autostart.rs"]
mod autostart;
#[cfg(not(unix))]
#[path = "autostart_outro.rs"]
mod autostart;
mod autosync;
mod commands;
mod condicoes;
mod cota;
mod error;
mod exclusoes;
mod filtro;
mod idioma;
mod login_comum;
mod login_dropbox;
mod login_google;
mod login_microsoft;
mod models;
mod monitor;
mod motor_orfao;
mod oauth;
mod rclone;
mod redacao;
mod rede;
mod remote_changes;
mod retry;
mod state;
mod tray;
mod volume;

use state::AppState;
use tauri::{Emitter, Manager};

pub fn run() {
    #[cfg(target_os = "linux")]
    definir_id_da_janela();
    // Antes de a janela abrir: o atalho precisa existir quando o KDE ou o GNOME
    // procurarem o ícone dela.
    #[cfg(target_os = "linux")]
    appimage::integrar();

    tauri::Builder::default()
        // Primeiro plugin da lista: se já existe um BrisaSync rodando, esta instância
        // avisa a outra e termina em vez de abrir um segundo motor de sincronização.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // Início automático com o app já aberto não deve trazer a janela à frente.
            if args.iter().any(|arg| arg == "--minimized") {
                return;
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            std::fs::create_dir_all(&dir)?;
            let estado = AppState::load(dir);
            // Um arquivo de pastas ou de ajustes ilegível não pode passar em
            // silêncio: vira uma entrada na atividade (com o caminho da cópia).
            let recuperacao = estado.recuperacao.clone();
            // A bandeja é montada aqui, antes de a interface ler os ajustes: o
            // idioma salvo precisa entrar antes dela.
            let idioma_salvo = estado
                .settings
                .try_lock()
                .map(|guardado| guardado.language.clone())
                .unwrap_or_else(|_| "pt".to_string());
            idioma::definir(&idioma_salvo);
            app.manage(estado);

            if !recuperacao.is_empty() {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let estado = handle.state::<AppState>();
                    for aviso in recuperacao {
                        estado
                            .push_activity(
                                "error",
                                idioma::texto("Configuração recuperada", "Configuration recovered"),
                                &aviso,
                                None,
                            )
                            .await;
                    }
                    let _ = handle.emit("sync://changed", ());
                });
            }

            // Já na abertura; `Rclone::ensure` repete, para quem chegar antes.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let estado = handle.state::<AppState>();
                let resultado = estado.rclone.encerrar_anterior().await;
                // Só o backup espera: sem nenhum, não há o que avisar.
                let ha_backup = {
                    let perfis = estado.profiles.lock().await;
                    perfis.iter().any(|p| p.modo.e_backup())
                };
                if let (Err(erro), true) = (resultado, ha_backup) {
                    let titulo = idioma::texto(
                        "Cópia anterior ainda em andamento",
                        "Previous copy still running",
                    );
                    estado
                        .push_activity("error", titulo, &erro.message, None)
                        .await;
                    let _ = handle.emit("sync://changed", ());
                }
            });

            tray::init(app)?;
            monitor::spawn(app.handle().clone());
            autosync::spawn(app.handle().clone());
            atualizacao::spawn(app.handle().clone());

            if std::env::args().any(|argument| argument == "--minimized") {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                // Ajuste "fechar a janela encerra o app": fecha de verdade e o
                // motor para junto (o `RunEvent::ExitRequested` desliga o rclone).
                // Com tarefa rodando, `pedir_saida` pergunta antes (e sem tarefa
                // encerra na hora); a decisão pura fica em `tray::decidir_fechamento`.
                // `ha_tarefa = true` de propósito: quem sabe se há tarefa é `pedir_saida`.
                if tray::decidir_fechamento(app.state::<AppState>().encerra_ao_fechar(), true)
                    != tray::Fechamento::Esconder
                {
                    api.prevent_close();
                    tray::pedir_saida(app);
                    return;
                }
                // O app continua sincronizando na bandeja.
                api.prevent_close();
                let _ = window.hide();
                // Explica para onde a janela foi — uma vez por instalação.
                tray::avisar_bandeja(app);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::engine_status,
            commands::list_accounts,
            commands::connect_account,
            commands::list_profiles,
            commands::create_profile,
            commands::update_profile,
            commands::delete_profile,
            commands::delete_account,
            commands::start_sync,
            commands::preview_sync,
            commands::cancel_preview,
            commands::set_paused,
            commands::stop_all,
            commands::sync_status,
            commands::list_remote,
            commands::list_local_subfolders,
            commands::folder_size,
            commands::upload_file,
            commands::copy_between_clouds,
            commands::cloud_copy_status,
            commands::cancel_cloud_copy,
            commands::skip_cloud_copy_check,
            commands::dismiss_cloud_copy,
            commands::download_file,
            commands::scan_conflicts,
            commands::resolve_conflict,
            commands::list_trash,
            commands::restore_trash_item,
            commands::empty_trash,
            commands::list_versions,
            commands::list_cloud_versions,
            commands::restore_version,
            commands::restore_version_to,
            commands::cloud_trash_usage,
            commands::empty_cloud_trash,
            commands::cancel_cloud_trash_usage,
            commands::cloud_trash_emptying,
            commands::cancel_authorization,
            commands::account_emails,
            commands::account_usage,
            volume::volume_history,
            commands::recent_activity,
            commands::clear_activity,
            commands::set_tray_theme,
            commands::get_settings,
            commands::save_settings,
            commands::broken_rules,
            commands::metered_supported,
            commands::set_autostart,
            commands::autostart_enabled,
            commands::reveal_path,
            commands::open_config_folder,
            commands::save_diagnostics,
            commands::export_config,
            commands::inspect_config,
            commands::import_config,
            commands::check_update,
            commands::pending_update,
            commands::install_update,
            commands::open_url,
            commands::oauth_info,
            commands::quit_app,
            commands::request_quit,
            commands::hide_window,
        ])
        .build(tauri::generate_context!())
        .expect("falha ao iniciar o BrisaSync")
        .run(|app_handle, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                let state = app_handle.state::<AppState>();
                // Com o rclone travado (ou ainda subindo), sair não pode ficar
                // preso: a parada tem prazos (5 s + 3 s).
                tauri::async_runtime::block_on(commands::parar_ao_sair(&state));
            }
        });
}

/// No Wayland, o KDE e o GNOME acham o ícone e o nome da janela pelo `app_id`,
/// que o GTK tira do nome do programa. Sem isto ele seguia o nome do
/// executável (`brisasync`) e não batia com o atalho instalado
/// (`BrisaSync.desktop` no .deb, .rpm e Arch; `app.brisasync.BrisaSync.desktop`
/// no Flatpak): a janela ficava com o ícone genérico do Wayland. Tem de vir antes
/// de o Tauri iniciar o GTK, que só define o nome quando ninguém definiu. O
/// `StartupWMClass` dos dois .desktop acompanha este nome (X11).
#[cfg(target_os = "linux")]
fn definir_id_da_janela() {
    let flatpak_id = std::env::var("FLATPAK_ID").ok();
    glib::set_prgname(Some(nome_do_programa(flatpak_id.as_deref())));
}

/// Dentro do Flatpak, o id do app (o nome do .desktop de lá); fora dele, o
/// `productName`, que o empacotador do Tauri usa como nome do .desktop.
#[cfg(target_os = "linux")]
fn nome_do_programa(flatpak_id: Option<&str>) -> &str {
    match flatpak_id {
        Some(id) if !id.trim().is_empty() => id,
        _ => "BrisaSync",
    }
}

#[cfg(all(test, target_os = "linux"))]
mod testes_do_id_da_janela {
    use super::nome_do_programa;

    #[test]
    fn fora_do_flatpak_usa_o_nome_do_desktop_dos_pacotes() {
        assert_eq!(nome_do_programa(None), "BrisaSync");
        assert_eq!(nome_do_programa(Some("")), "BrisaSync");
        // O .desktop dos pacotes leva o `productName`: se ele mudar, o ícone
        // da janela volta a sumir no Wayland.
        let conf = include_str!("../tauri.conf.json");
        assert!(conf.contains("\"productName\": \"BrisaSync\""));
        let deb = include_str!("../deb/brisasync.desktop");
        assert!(deb.lines().any(|l| l == "StartupWMClass=BrisaSync"));
    }

    #[test]
    fn no_flatpak_usa_o_id_do_app() {
        assert_eq!(
            nome_do_programa(Some("app.brisasync.BrisaSync")),
            "app.brisasync.BrisaSync"
        );
        let flatpak = include_str!("../../flatpak/app.brisasync.BrisaSync.desktop");
        assert!(flatpak
            .lines()
            .any(|l| l == "StartupWMClass=app.brisasync.BrisaSync"));
    }
}

#[cfg(test)]
mod testes_dos_plugins {
    /// A documentação do `tauri-plugin-single-instance` pede que ele seja o
    /// primeiro plugin: assim a segunda instância avisa a primeira e sai antes
    /// de qualquer outro plugin iniciar.
    #[test]
    fn instancia_unica_e_o_primeiro_plugin() {
        let fonte = include_str!("lib.rs");
        let primeiro = fonte.find(".plugin(").expect("lista de plugins no Builder");
        assert!(
            fonte[primeiro..].starts_with(".plugin(tauri_plugin_single_instance::init"),
            "o primeiro `.plugin(` precisa ser o do single-instance"
        );
    }
}

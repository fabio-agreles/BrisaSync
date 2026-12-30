mod backup;
mod contas;
mod devolucao;
mod entre_nuvens;
mod espera;
mod files;
mod linhas;
mod links;
mod listas;
mod memoria;
mod motivos;
mod origem;
mod perfis;
mod portabilidade;
mod previa;
mod provisorio;
mod sinal;
mod sincronia;
mod subpastas;
mod system;
mod versoes;

pub(crate) use backup::{anotar_tarefa, aviso_da_rodada, em_espera, tirar_copia, Copia};
pub use contas::*;
pub(crate) use devolucao::{devolver_em_segundo_plano, ha_devolucao_a_tentar};
pub use entre_nuvens::*;
pub(crate) use espera::{sem_caminhos, EM_ESPERA};
pub use files::*;
#[cfg(test)]
pub(crate) use listas::prender_listas;
pub(crate) use listas::{completar_guarda, confirmar_listas, descartar_guarda};
pub use perfis::*;
pub use portabilidade::*;
pub use previa::*;
pub use sincronia::*;
pub use subpastas::*;
pub use system::*;
pub use versoes::*;

use crate::{
    error::{AppError, AppResult},
    models::*,
    oauth,
    rclone::{Rclone, SemConsole},
    state::{AppState, JobRecord},
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, State};
use tokio::time::sleep;

pub(super) fn provider_label(provider: &str) -> &str {
    match provider {
        "drive" => "Google Drive",
        "onedrive" => "OneDrive",
        "dropbox" => "Dropbox",
        "nextcloud" => "Nextcloud",
        other => other,
    }
}

/// Garante que a conta existe na configuração do rclone antes de falar com ela.
pub(super) async fn require_account(state: &AppState, account: &str) -> AppResult<()> {
    let known = list_accounts_inner(state)
        .await?
        .iter()
        .any(|item| item.name == account);
    if known {
        Ok(())
    } else {
        Err(AppError::new(crate::idioma::texto(
            "conta não encontrada",
            "account not found",
        )))
    }
}

/// Separa "Pasta/Sub/arquivo.zip" em ("Pasta/Sub", "arquivo.zip"); ver
/// `separar_remoto`.
pub(super) fn split_remote(remote_path: &str) -> AppResult<(String, String)> {
    separar_remoto(remote_path, cfg!(windows))
}

/// O trabalho de `split_remote`, com a plataforma como parâmetro para os dois
/// casos serem testados em qualquer sistema. Em todo sistema recusa nome vazio
/// e componentes `.`/`..`. No Windows recusa também `\` (ele vira separador ao
/// chegar ao disco: `a/..\x` sairia da pasta) e nome com letra de unidade
/// (`C:x`, `C:\x`, absoluto ou relativo à unidade). Fora do Windows `\` é um
/// caractere comum de nome de arquivo (Drive e S3 aceitam), e o download
/// precisa funcionar.
pub(super) fn separar_remoto(remote_path: &str, eh_windows: bool) -> AppResult<(String, String)> {
    let invalido = || {
        AppError::new(crate::idioma::texto(
            "caminho na nuvem inválido",
            "invalid cloud path",
        ))
    };
    let letra_de_unidade = |parte: &str| {
        let mut letras = parte.chars();
        matches!(
            (letras.next(), letras.next()),
            (Some(letra), Some(':')) if letra.is_ascii_alphabetic()
        )
    };
    if eh_windows && (remote_path.contains('\\') || remote_path.split('/').any(letra_de_unidade)) {
        return Err(invalido());
    }
    if remote_path
        .split('/')
        .any(|parte| parte == ".." || parte == ".")
    {
        return Err(invalido());
    }
    let trimmed = remote_path.trim_end_matches('/');
    let name = trimmed
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .ok_or_else(invalido)?;
    let parent = trimmed
        .rsplit_once('/')
        .map(|(dir, _)| dir.to_string())
        .unwrap_or_default();
    Ok((parent, name.to_string()))
}

/// Monta "conta:pastas" sem deixar "conta:/" nem barras duplas.
pub(super) fn remote_fs(account: &str, dir: &str) -> String {
    let clean = dir.trim_matches('/');
    if clean.is_empty() {
        format!("{account}:")
    } else {
        format!("{account}:{clean}")
    }
}

pub(super) fn new_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    format!("{}-{}", now_ms(), COUNTER.fetch_add(1, Ordering::Relaxed))
}

const PRAZO_DO_DUMP: std::time::Duration = std::time::Duration::from_secs(15);

/// `rclone config dump` — a configuração inteira, com os tokens.
pub(crate) async fn dump_da_configuracao(state: &AppState) -> AppResult<HashMap<String, Value>> {
    let binary = state.rclone.binary().await?;
    // Roda a cada tela que lista contas: sem `sem_console` seria uma janela de
    // console piscando a cada navegação no Windows.
    let mut command = tokio::process::Command::new(binary);
    command
        .args(["config", "dump"])
        .sem_console()
        .kill_on_drop(true);
    // Com prazo: quem chama pode estar segurando a trava das pastas
    // (`delete_account`, `create_profile`), e um rclone travado pararia o
    // monitor e o autosync junto.
    let output = tokio::time::timeout(PRAZO_DO_DUMP, command.output())
        .await
        .map_err(|_| {
            AppError::new(crate::idioma::escolhe(
                "a leitura das contas demorou demais".to_string(),
                "reading the accounts took too long".to_string(),
            ))
        })?
        .map_err(|error| {
            AppError::new(crate::idioma::escolhe(
                format!("não foi possível ler as contas deste computador: {error}"),
                format!("could not read this computer's accounts: {error}"),
            ))
        })?;

    if !output.status.success() {
        return Err(AppError::new(crate::idioma::escolhe(
            format!(
                "a leitura das contas falhou: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
            format!(
                "reading the accounts failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        )));
    }

    Ok(serde_json::from_slice(&output.stdout)?)
}

pub async fn list_accounts_inner(state: &AppState) -> AppResult<Vec<Account>> {
    let contas = contas_do_dump(dump_da_configuracao(state).await?);
    *state.provedores.lock().await = contas
        .iter()
        .map(|conta| (conta.name.clone(), conta.provider.clone()))
        .collect();
    Ok(contas)
}

/// Provedor da conta (`drive`, `onedrive`…): a última leitura em memória e,
/// sem ela, uma leitura nova do `rclone config dump`. `None` se nem assim.
/// Não segura nenhuma trava durante o subprocesso.
pub(crate) async fn provedor_da_conta(state: &AppState, conta: &str) -> Option<String> {
    let memoria = state.provedores.lock().await.get(conta).cloned();
    match memoria {
        Some(provedor) => Some(provedor),
        None => list_accounts_inner(state)
            .await
            .ok()
            .and_then(|contas| contas.into_iter().find(|c| c.name == conta))
            .map(|c| c.provider),
    }
}

/// O rclone.conf é da pessoa e pode ter remotes que o app não sabe operar
/// (s3, crypt…). Só entram os provedores do app: Drive, OneDrive, Dropbox e
/// WebDAV do tipo Nextcloud. Assim as telas e `require_account` nunca os veem.
pub(crate) fn contas_do_dump(dump: HashMap<String, Value>) -> Vec<Account> {
    let mut accounts: Vec<Account> = dump
        .into_iter()
        .filter_map(|(name, config)| {
            let raw_type = config
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("desconhecido");
            let vendor = config
                .get("vendor")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let provider = match (raw_type, vendor) {
                ("webdav", "nextcloud") => "nextcloud",
                ("drive" | "onedrive" | "dropbox", _) => raw_type,
                _ => return None,
            }
            .to_string();
            // Quem autorizou a conta: sem `client_id` é o projeto compartilhado
            // do rclone; igual ao do build é o projeto do BrisaSync; qualquer outro
            // é o par que a pessoa colou em Ajustes → Avançado.
            // O Dropbox compara com o app dele embutido no build, não com o do Google.
            let do_build = if provider == "dropbox" {
                crate::login_dropbox::credenciais_do_build()
            } else {
                oauth::do_build()
            };
            let client_origem = oauth::fonte_da_conta(
                config.get("client_id").and_then(Value::as_str),
                do_build.as_ref().map(|par| par.0.as_str()),
            )
            .id()
            .to_string();
            Some(Account {
                name,
                label: provider_label(&provider).to_string(),
                provider,
                client_origem,
            })
        })
        .collect();
    accounts.sort_by(|left, right| left.name.cmp(&right.name));
    accounts
}

pub async fn snapshot(state: &AppState) -> Snapshot {
    let paused = state.paused.load(Ordering::SeqCst);
    let until = state.pause_until.load(Ordering::SeqCst);
    let pause_until = if paused && until > 0 {
        Some(until)
    } else {
        None
    };
    let (esperando, esperando_pastas) = match paused {
        true => (None, None),
        false => state.condicoes.espera(),
    };
    if !state.rclone.provavelmente_rodando() {
        return Snapshot {
            pause_until,
            esperando,
            esperando_pastas,
            ..Snapshot::stopped(paused)
        };
    }

    // O estado de execução vem apenas das tarefas que o app disparou. `job/list`
    // do rclone não serve: a própria chamada vira uma tarefa e se reporta como em
    // execução, então a lista nunca fica vazia.
    let running_ids = state.running_job_ids().await;
    let running = !running_ids.is_empty() && !paused;
    // Em pausa nada está andando, mesmo que haja job registrado.
    let running_profiles = if paused {
        Vec::new()
    } else {
        state.pastas_sincronizando().await
    };
    let queued_profiles = if paused {
        Vec::new()
    } else {
        state.pastas_na_fila()
    };

    if !running {
        // Nada em andamento: não há progresso a mostrar, e pular o `core/stats`
        // também evita criar tarefas inúteis dentro do rclone.
        return Snapshot {
            engine_ready: true,
            pause_until,
            jobs: 0,
            running_profiles,
            queued_profiles,
            esperando,
            esperando_pastas,
            ..Snapshot::stopped(paused)
        };
    }

    let stats = match state
        .rclone
        .call("core/stats", json!({}), Duration::from_secs(4))
        .await
    {
        Ok(stats) => stats,
        Err(_) => {
            return Snapshot {
                running_profiles,
                queued_profiles,
                esperando,
                esperando_pastas,
                ..Snapshot::stopped(paused)
            }
        }
    };

    let transfers: Vec<Transfer> = stats
        .get("transferring")
        .and_then(Value::as_array)
        .map(|items| items.iter().map(transfer_from).collect())
        .unwrap_or_default();

    Snapshot {
        engine_ready: true,
        paused,
        pause_until,
        running: true,
        speed: stats.get("speed").and_then(Value::as_f64).unwrap_or(0.0),
        bytes: stats.get("bytes").and_then(Value::as_u64).unwrap_or(0),
        total_bytes: stats.get("totalBytes").and_then(Value::as_u64).unwrap_or(0),
        errors: stats.get("errors").and_then(Value::as_u64).unwrap_or(0),
        transfers,
        jobs: running_ids.len(),
        running_profiles,
        queued_profiles,
        esperando,
        esperando_pastas,
    }
}

fn transfer_from(value: &Value) -> Transfer {
    let size = value.get("size").and_then(Value::as_u64).unwrap_or(0);
    let bytes = value.get("bytes").and_then(Value::as_u64).unwrap_or(0);
    let percent = value
        .get("percentage")
        .and_then(Value::as_f64)
        .unwrap_or_else(|| {
            if size > 0 {
                bytes as f64 / size as f64 * 100.0
            } else {
                0.0
            }
        });

    Transfer {
        name: value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("arquivo")
            .to_string(),
        size,
        bytes,
        percent,
        speed: value.get("speed").and_then(Value::as_f64).unwrap_or(0.0),
        eta: value.get("eta").and_then(Value::as_f64),
    }
}

#[tauri::command]
pub async fn engine_status(state: State<'_, AppState>) -> AppResult<EngineStatus> {
    let binary = Rclone::find_binary();
    let version = match &binary {
        Some(path) => state.rclone.version(path).await,
        None => None,
    };
    let accounts = list_accounts_inner(&state)
        .await
        .map(|list| list.len())
        .unwrap_or(0);

    Ok(EngineStatus {
        available: binary.is_some(),
        version,
        binary: binary.map(|path| path.display().to_string()),
        accounts,
    })
}

#[cfg(test)]
mod teste_backup;

#[cfg(test)]
mod teste_bisync;
#[cfg(test)]
pub(crate) use teste_bisync::registro_falso as registro_de_tarefa;

#[cfg(test)]
mod teste_condicoes;

#[cfg(test)]
mod teste_conflitos;
#[cfg(test)]
mod teste_entre_nuvens;

#[cfg(all(test, unix))]
mod teste_filtro;
#[cfg(all(test, unix))]
mod teste_links;

#[cfg(test)]
mod teste_listas;

#[cfg(test)]
mod teste_medida;

#[cfg(test)]
mod teste_modo;
#[cfg(all(test, unix))]
mod teste_motor_preso;

#[cfg(test)]
mod teste_portabilidade;

#[cfg(test)]
mod teste_previa;

#[cfg(all(test, target_os = "linux"))]
mod teste_resistencia;

#[cfg(test)]
mod teste_subpastas;

#[cfg(test)]
mod teste_sobras;
#[cfg(test)]
mod teste_versoes;
#[cfg(test)]
mod teste_volume;

#[cfg(test)]
mod tests {
    use super::{
        contar_itens_locais, contas_do_dump, email_do_dono, email_do_usuario, montar_relatorio,
        resposta_para, risco_de_apagar_tudo, risco_parcial_de_apagar, versao_mais_nova,
        ContextoRelatorio, LadoVazio,
    };
    use crate::models::{Account, ActivityEntry, Profile, Settings};
    use serde_json::json;

    #[test]
    fn contas_nao_suportadas_ficam_de_fora() {
        let dump = std::collections::HashMap::from([
            ("Nuvem".to_string(), json!({"type": "s3"})),
            ("Cofre".to_string(), json!({"type": "crypt"})),
            ("Drive".to_string(), json!({"type": "drive"})),
            (
                "Casa".to_string(),
                json!({"type": "webdav", "vendor": "nextcloud"}),
            ),
            (
                "Outro".to_string(),
                json!({"type": "webdav", "vendor": "other"}),
            ),
        ]);
        let contas = contas_do_dump(dump);
        let nomes: Vec<&str> = contas.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(nomes, vec!["Casa", "Drive"]);
        assert_eq!(contas[0].provider, "nextcloud");
    }

    #[test]
    fn comparacao_de_versao_ignora_prefixo_e_complemento() {
        assert!(versao_mais_nova("1.0.0", "v1.0.1"));
        assert!(versao_mais_nova("1.0.0", "1.1"));
        assert!(versao_mais_nova("1.9.9", "2.0.0"));
        // O quarto componente não conta (semver tem três).
        assert!(!versao_mais_nova("1.0", "1.0.0.1"));
        assert!(!versao_mais_nova("1.0.0", "1.0.0"));
        assert!(!versao_mais_nova("2.0.0", "1.9.9"));
        // Beta: quem está na pré-release é avisado da versão final, e a
        // versão estável mais antiga não aparece como atualização.
        assert!(versao_mais_nova("1.2.0-beta.1", "v1.2.0"));
        assert!(!versao_mais_nova("1.2.0-beta.1", "v1.1.0"));
        assert!(!versao_mais_nova("1.2.0", "1.2.0-beta.1"));
        assert!(versao_mais_nova("1.1.0", "1.2.0-beta.1"));
        assert!(versao_mais_nova("1.2.0-beta.1", "1.2.0-beta.2"));
        // Beta → candidata (RC) → final: quem tem a beta recebe a RC.
        assert!(versao_mais_nova("1.2.0-beta.6", "v1.2.0-rc.1"));
        assert!(!versao_mais_nova("1.2.0-rc.1", "1.2.0-beta.6"));
        assert!(versao_mais_nova("1.2.0-rc.1", "1.2.0"));
        // Uma candidata para a seguinte: quem tem a rc.1 recebe a rc.2.
        assert!(versao_mais_nova("1.2.0-rc.1", "v1.2.0-rc.2"));
        assert!(!versao_mais_nova("1.2.0-rc.2", "1.2.0-rc.1"));
        assert!(versao_mais_nova("1.2.0-rc.2", "v1.2.0-rc.3"));
        assert!(!versao_mais_nova("1.2.0-rc.3", "1.2.0-rc.2"));
        assert!(versao_mais_nova("1.2.0-rc.3", "v1.2.0-rc.4"));
        assert!(!versao_mais_nova("1.2.0-rc.4", "1.2.0-rc.3"));
        assert!(versao_mais_nova("1.2.0-beta.2", "1.2.0-beta.10"));
        assert!(versao_mais_nova("1.2.0-beta.9", "1.2.0-rc.1"));
        assert!(!versao_mais_nova("1.2.0+build.5", "1.2.0"));
    }

    #[test]
    fn relatorio_nao_leva_o_segredo_do_cliente_oauth() {
        let settings = Settings {
            drive_client_id: "1234-abc.apps.googleusercontent.com".to_string(),
            drive_client_secret: "GOCSPX-nao-pode-vazar".to_string(),
            dropbox_client_id: "chave_dropbox_publica".to_string(),
            dropbox_client_secret: "dropbox-secret-nao-pode-vazar".to_string(),
            ..Settings::default()
        };

        let contas = [Account {
            name: "pessoal".to_string(),
            provider: "drive".to_string(),
            label: "Google Drive".to_string(),
            client_origem: "usuario".to_string(),
        }];
        let texto = montar_relatorio(&ContextoRelatorio {
            versao_app: "1.0.0",
            sistema: "linux x86_64 · Teste",
            rclone: Some(("v1.75.2", "/usr/bin/rclone")),
            contas: &contas,
            profiles: &[],
            settings: &settings,
            atividade: &[],
            recuperacao: &[],
            home: None,
        });

        assert!(
            !texto.contains("GOCSPX-nao-pode-vazar"),
            "segredo no relatório"
        );
        assert!(
            texto.contains("credenciais OAuth: credenciais próprias do usuário"),
            "origem das credenciais não aparece no relatório"
        );
        // O relatório pode dizer a origem e o client_id (público), nunca o segredo.
        assert!(!texto.contains("GOCSPX"), "segredo do cliente no relatório");
        assert!(
            texto.contains("client_id: 1234-abc.apps.googleusercontent.com"),
            "client_id (público) deveria aparecer para o suporte"
        );
        assert!(
            !texto.contains("dropbox-secret-nao-pode-vazar"),
            "secret do Dropbox no relatório"
        );
        assert!(
            texto.contains("app key do Dropbox: chave_dropbox_publica"),
            "app key (pública) do Dropbox deveria aparecer para o suporte"
        );
        assert!(texto.contains("BrisaSync 1.0.0"));
        assert!(texto.contains("pessoal (Google Drive)"));
    }

    #[test]
    fn regras_de_filtro_novas_pedem_ressincronizacao() {
        use super::precisa_ressincronizar;
        // Perfil antigo, sem regras: segue normal (o rclone nunca recebeu filtro).
        assert!(!precisa_ressincronizar(false, false, None, ""));
        // Perfil antigo com regras: a primeira rodada com `_filter` ressincroniza.
        assert!(precisa_ressincronizar(false, false, None, "- *.tmp"));
        // Regras iguais às da última rodada: sem resync.
        assert!(!precisa_ressincronizar(
            false,
            false,
            Some("- *.tmp"),
            "- *.tmp"
        ));
        // Regra removida ou trocada: resync.
        assert!(precisa_ressincronizar(false, false, Some("- *.tmp"), ""));
        assert!(precisa_ressincronizar(true, false, Some(""), ""));
        assert!(precisa_ressincronizar(false, true, Some(""), ""));
    }

    #[test]
    fn regra_da_lixeira_da_nuvem_nao_pede_ressincronizacao_uma_vez() {
        use super::precisa_ressincronizar;
        let antes = "- *.tmp\n- /Fotos/**\n- /Cofre Pessoal/**";
        let agora = "- *.tmp\n- /Fotos/**\n- /.brisasync-lixeira/**\n- /Cofre Pessoal/**";
        // Pasta da raiz salva antes da regra da lixeira: a regra nova sozinha não
        // vale um resync (a lixeira é nova e o app nunca a sincronizou).
        assert!(!precisa_ressincronizar(false, false, Some(antes), agora));
        assert!(!precisa_ressincronizar(
            false,
            false,
            Some("- *.tmp"),
            "- *.tmp\n- /.brisasync-lixeira/**"
        ));
        // Qualquer outra diferença junto continua pedindo resync.
        assert!(precisa_ressincronizar(
            false,
            false,
            Some("- *.tmp"),
            "- *.bak\n- /.brisasync-lixeira/**"
        ));
        // Tirar a regra (pasta deixou a raiz) também.
        assert!(precisa_ressincronizar(false, false, Some(agora), antes));
        // Pedido explícito ou marcado vence a migração.
        assert!(precisa_ressincronizar(false, true, Some(antes), agora));
        // A mudança de escape das excluídas continua pedindo resync.
        assert!(precisa_ressincronizar(
            false,
            false,
            Some("- /Fotos [2020]/**"),
            "- /Fotos \\[2020\\]/**\n- /.brisasync-lixeira/**"
        ));
    }

    #[test]
    fn relatorio_resume_erros_e_atividade() {
        let perfil = Profile {
            id: "p1".to_string(),
            account: "pessoal".to_string(),
            remote_path: "Documentos".to_string(),
            local_path: "/home/alguem/Documentos".to_string(),
            enabled: true,
            resync_needed: false,
            last_sync: None,
            last_error: Some("x".repeat(500)),
            last_error_code: None,
            last_bytes: 0,
            excluded_folders: Vec::new(),
            sync_interval_min: None,
            filters_applied: None,
            deletes_blocked: false,
            itens_na_ultima_rodada: None,
            modo: Default::default(),
            vazio_aceito: false,
        };

        let entrada = ActivityEntry {
            id: "1".to_string(),
            kind: "error".to_string(),
            title: "Falha".to_string(),
            detail: "y".repeat(500),
            at: 1_700_000_000_000,
            profile: None,
            files: Vec::new(),
            files_omitted: Default::default(),
        };

        let texto = montar_relatorio(&ContextoRelatorio {
            versao_app: "1.0.0",
            sistema: "linux",
            rclone: None,
            contas: &[],
            profiles: &[perfil],
            settings: &Settings::default(),
            atividade: &[entrada],
            recuperacao: &["profiles.json estava ilegível".to_string()],
            home: None,
        });

        assert!(texto.contains("rclone: não encontrado"));
        assert!(texto.contains("Recuperação na inicialização"));
        // Nada de linha de 500 caracteres: cada detalhe é resumido.
        assert!(texto.lines().all(|linha| linha.chars().count() < 260));
    }

    /// O endereço do login (com `state` e desafio PKCE) só vai à janela. O que
    /// sobra de um login que falhou, e que poderia ir para a atividade ou para
    /// o último erro, é a mensagem: ela e o relatório não podem contê-lo.
    #[tokio::test]
    async fn endereco_do_login_nao_chega_ao_relatorio_nem_a_atividade() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let endereco =
            "https://endereco-marcado.invalid/?state=estado-marcado&code_challenge=desafio-marcado";
        let ouvinte = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let navegador = tokio::spawn(async move {
            let mut fluxo = tokio::net::TcpStream::connect(("127.0.0.1", porta))
                .await
                .unwrap();
            fluxo
                .write_all(b"GET /?error=access_denied&state=estado-marcado HTTP/1.1\r\n\r\n")
                .await
                .unwrap();
            let mut resposta = String::new();
            let _ = fluxo.read_to_string(&mut resposta).await;
        });
        let erro = crate::login_google::esperar_no_navegador(
            ouvinte,
            "estado-marcado",
            endereco,
            Err(std::io::ErrorKind::NotFound.into()),
            &|_, _| {},
        )
        .await
        .unwrap_err()
        .to_string();
        navegador.await.unwrap();

        let entrada = ActivityEntry {
            id: "1".to_string(),
            kind: "error".to_string(),
            title: "Falha".to_string(),
            detail: erro.clone(),
            at: 1_700_000_000_000,
            profile: None,
            files: Vec::new(),
            files_omitted: Default::default(),
        };
        let texto = montar_relatorio(&ContextoRelatorio {
            versao_app: "1.0.0",
            sistema: "linux",
            rclone: None,
            contas: &[],
            profiles: &[],
            settings: &Settings::default(),
            atividade: &[entrada],
            recuperacao: &[],
            home: None,
        });
        for marca in ["endereco-marcado", "estado-marcado", "desafio-marcado"] {
            assert!(!erro.contains(marca), "{erro}");
            assert!(!texto.contains(marca), "{texto}");
        }
    }

    #[test]
    fn relatorio_nao_leva_token_de_erro() {
        let perfil = Profile {
            id: "p1".to_string(),
            account: "a".to_string(),
            remote_path: "d".to_string(),
            local_path: "/home/ana/Docs".to_string(),
            enabled: true,
            resync_needed: false,
            last_sync: None,
            last_error: Some("token expired: {\"access_token\":\"seg\"}".to_string()),
            last_error_code: None,
            last_bytes: 0,
            excluded_folders: Vec::new(),
            sync_interval_min: None,
            filters_applied: None,
            deletes_blocked: false,
            itens_na_ultima_rodada: None,
            modo: Default::default(),
            vazio_aceito: false,
        };
        let entrada = ActivityEntry {
            id: "1".to_string(),
            kind: "error".to_string(),
            title: "Falha".to_string(),
            detail: "Authorization: Bearer seg".to_string(),
            at: 1_700_000_000_000,
            profile: None,
            files: Vec::new(),
            files_omitted: Default::default(),
        };
        let texto = montar_relatorio(&ContextoRelatorio {
            versao_app: "1.0.0",
            sistema: "linux",
            rclone: Some(("v1", "/home/ana/.local/bin/rclone")),
            contas: &[],
            profiles: &[perfil],
            settings: &Settings::default(),
            atividade: &[entrada],
            recuperacao: &[],
            home: Some("/home/ana"),
        });
        assert!(!texto.contains("seg"), "{texto}");
        assert!(!texto.contains("/home/ana"), "{texto}");
        assert!(texto.contains("~/Docs"));
        assert!(texto.contains("[ligada, dois sentidos]"), "{texto}");
        assert!(texto.contains("Binário do rclone: ~/.local/bin/rclone"));
    }

    #[test]
    fn relatorio_diz_o_modo_de_cada_pasta() {
        let pasta = |modo: crate::models::Modo| {
            let mut perfil = super::perfis::pasta_nova(crate::models::NewProfile {
                account: "a".into(),
                remote_path: "d".into(),
                local_path: "/tmp/x".into(),
                enabled: false,
                excluded_folders: vec![],
                modo,
            });
            perfil.id = "p".into();
            perfil
        };
        let texto = montar_relatorio(&ContextoRelatorio {
            versao_app: "1.0.0",
            sistema: "linux",
            rclone: None,
            contas: &[],
            profiles: &[
                pasta(crate::models::Modo::DoisSentidos),
                pasta(crate::models::Modo::ParaNuvem),
                pasta(crate::models::Modo::DaNuvem),
                pasta(crate::models::Modo::Desconhecido(json!("espelho"))),
            ],
            settings: &Settings::default(),
            atividade: &[],
            recuperacao: &[],
            home: None,
        });
        for modo in [
            "dois sentidos",
            "backup do computador na nuvem",
            "backup da nuvem no computador",
            "modo desconhecido",
        ] {
            assert!(texto.contains(&format!("[desligada, {modo}]")), "{texto}");
        }
    }

    #[test]
    fn nao_refaz_a_autorizacao_quando_ja_existe_token() {
        let pergunta = json!({
            "Name": "config_refresh_token",
            "DefaultStr": "true",
            "Type": "bool"
        });
        assert_eq!(resposta_para(&pergunta), Some("false".to_string()));
    }

    #[test]
    fn usa_o_padrao_quando_nao_ha_regra_especial() {
        let pergunta = json!({ "Name": "config_type", "DefaultStr": "onedrive" });
        assert_eq!(resposta_para(&pergunta), Some("onedrive".to_string()));
    }

    #[test]
    fn escolhe_o_drive_onedrive_e_nao_o_arquivo_de_metadados() {
        let pergunta = json!({
            "Name": "config_driveid",
            "DefaultStr": "b!arquivo-de-metadados",
            "Examples": [
                { "Value": "b!arquivo-de-metadados", "Help": "ODCMetadataArchive (personal)" },
                { "Value": "7669343D0F52E211", "Help": "OneDrive (personal)" },
                { "Value": "b!outro", "Help": "C022FB8E (personal)" }
            ]
        });
        assert_eq!(
            resposta_para(&pergunta),
            Some("7669343D0F52E211".to_string())
        );
    }

    #[test]
    fn sem_drive_chamado_onedrive_fica_com_o_padrao() {
        let pergunta = json!({
            "Name": "config_driveid",
            "DefaultStr": "b!documents",
            "Examples": [
                { "Value": "b!documents", "Help": "Documents (business)" }
            ]
        });
        assert_eq!(resposta_para(&pergunta), Some("b!documents".to_string()));
    }

    #[test]
    fn trava_recente_e_respeitada() {
        use std::collections::HashSet;
        use std::time::Duration;

        let dir = std::env::temp_dir().join(format!("brisasync-travas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("pasta temporária");
        let trava = dir.join("conta_Documentos..home_Documentos.lck");
        std::fs::write(&trava, r#"{"PID":"999999"}"#).expect("trava");
        std::fs::write(dir.join("lista.path1.lst"), "x").expect("lista");
        let nossas = HashSet::from(["conta_Documentos..home_Documentos".to_string()]);
        let morto = |_: u32| false;

        // Recém-criada: pode ser uma sincronização de verdade rodando agora.
        assert_eq!(
            super::remover_travas_antigas(
                &dir,
                Duration::from_secs(60),
                &nossas,
                None,
                false,
                morto
            ),
            0
        );
        assert!(trava.exists());

        // Sem idade mínima, a trava antiga e morta sai — e só ela.
        assert_eq!(
            super::remover_travas_antigas(
                &dir,
                Duration::from_secs(0),
                &nossas,
                None,
                false,
                morto
            ),
            1
        );
        assert!(!trava.exists());
        assert!(dir.join("lista.path1.lst").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trava_sem_pid_fica_enquanto_o_daemon_trabalha() {
        use std::collections::HashSet;
        use std::time::Duration;
        let dir =
            std::env::temp_dir().join(format!("brisasync-travas-sem-pid-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("pasta temporária");
        let trava = dir.join("conta_Docs..home_Docs.lck");
        std::fs::write(&trava, "").expect("trava");
        let nossas = HashSet::from(["conta_Docs..home_Docs".to_string()]);
        let morto = |_: u32| false;
        // Daemon com tarefa: a trava sem PID pode estar sendo escrita.
        assert_eq!(
            super::remover_travas_antigas(&dir, Duration::ZERO, &nossas, None, true, morto),
            0
        );
        assert!(trava.exists());
        // Daemon ocioso: é sobra de uma escrita interrompida.
        assert_eq!(
            super::remover_travas_antigas(&dir, Duration::ZERO, &nossas, None, false, morto),
            1
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trava_de_outro_rclone_fica() {
        use super::trava_pode_sair;
        use std::collections::HashSet;
        let nossas = HashSet::from(["gd_Docs..home_a".to_string()]);
        let trava = |pid: &str| format!(r#"{{"Session":"/c/gd_Docs..home_a","PID":"{pid}"}}"#);
        let vivo = |pid: u32| pid == 4242;

        // Par que o app não cadastrou: é de um `rclone bisync` de fora.
        assert!(!trava_pode_sair(
            "gd_Outra..home_b",
            &trava("1"),
            &nossas,
            None,
            vivo
        ));
        // Par nosso, mas outro processo vivo segura a trava.
        assert!(!trava_pode_sair(
            "gd_Docs..home_a",
            &trava("4242"),
            &nossas,
            Some(7),
            vivo
        ));
        // O dono é o nosso daemon (sem tarefa) ou já morreu: resto.
        assert!(trava_pode_sair(
            "gd_Docs..home_a",
            &trava("7"),
            &nossas,
            Some(7),
            vivo
        ));
        assert!(trava_pode_sair(
            "gd_Docs..home_a",
            &trava("5"),
            &nossas,
            Some(7),
            vivo
        ));
        // Conteúdo ilegível num par nosso: escrita interrompida.
        assert!(trava_pode_sair("gd_Docs..home_a", "", &nossas, None, vivo));
    }

    #[test]
    fn trava_barra_a_nuvem_vazia_com_a_pasta_local_cheia() {
        // O caso real de 30/10: `Documentos` esvaziada na nuvem (foi para a
        // lixeira) e os arquivos intactos no computador.
        let lado = risco_de_apagar_tudo(false, true, false).expect("devia barrar");
        assert_eq!(lado, LadoVazio::Nuvem);
        let texto = lado.mensagem();
        assert!(texto.contains("nuvem está vazia"));
        assert!(texto.contains("Nada foi apagado"));
        assert!(texto.contains("Ressincronizar"));
    }

    #[test]
    fn trava_barra_a_pasta_local_vazia_com_a_nuvem_cheia() {
        let lado = risco_de_apagar_tudo(false, false, true).expect("devia barrar");
        assert_eq!(lado, LadoVazio::Local);
        assert!(lado.mensagem().contains("pasta local está vazia"));
    }

    #[test]
    fn ressincronizar_e_o_jeito_de_aceitar_o_estado_atual() {
        // Ressincronizar é o pedido explícito do usuário: a trava não opina.
        assert_eq!(risco_de_apagar_tudo(true, true, false), None);
        assert_eq!(risco_de_apagar_tudo(true, false, true), None);
        assert_eq!(risco_de_apagar_tudo(true, true, true), None);
    }

    #[test]
    fn pasta_nova_ou_em_dia_segue_sem_trava() {
        // Pasta recém-criada, vazia dos dois lados: nada a perder.
        assert_eq!(risco_de_apagar_tudo(false, true, true), None);
        // Caso normal: os dois lados com conteúdo.
        assert_eq!(risco_de_apagar_tudo(false, false, false), None);
    }

    #[test]
    fn risco_parcial_detecta_queda_acima_de_50_por_cento() {
        assert_eq!(
            risco_parcial_de_apagar(false, 2, 10),
            Some(LadoVazio::Nuvem)
        );
        assert_eq!(
            risco_parcial_de_apagar(false, 10, 2),
            Some(LadoVazio::Local)
        );
        assert_eq!(risco_parcial_de_apagar(false, 5, 10), None);
        assert_eq!(risco_parcial_de_apagar(true, 2, 10), None);
        assert_eq!(risco_parcial_de_apagar(false, 0, 10), None);
    }

    #[test]
    fn email_do_onedrive_vem_do_usuario_ou_do_dono_do_drive() {
        // Caminho direto: `/me` (User.Read).
        let pessoal = json!({ "mail": "ana@outlook.com", "userPrincipalName": "ana@outlook.com" });
        assert_eq!(
            email_do_usuario(&pessoal),
            Some("ana@outlook.com".to_string())
        );
        // Conta de empresa costuma trazer só `userPrincipalName`.
        let empresa = json!({ "mail": null, "userPrincipalName": "ana@contoso.com" });
        assert_eq!(
            email_do_usuario(&empresa),
            Some("ana@contoso.com".to_string())
        );

        // Plano B: dono do drive (Files.ReadWrite.All).
        let dono = json!({ "owner": { "user": { "email": "ana@outlook.com" } } });
        assert_eq!(email_do_dono(&dono), Some("ana@outlook.com".to_string()));
        let dono_empresa = json!({
            "owner": { "user": { "email": "", "userPrincipalName": "ana@contoso.com" } }
        });
        assert_eq!(
            email_do_dono(&dono_empresa),
            Some("ana@contoso.com".to_string())
        );

        // Sem nada legível: o cartão segue com o nome do provedor.
        assert_eq!(email_do_usuario(&json!({})), None);
        assert_eq!(email_do_dono(&json!({ "owner": {} })), None);
        assert_eq!(email_do_dono(&json!({})), None);
    }

    #[test]
    fn sentinela_de_pasta_vazia_le_um_unico_item() {
        let dir = std::env::temp_dir().join(format!("brisasync-vazia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("pasta temporária");

        assert_eq!(
            contar_itens_locais(&dir, &crate::filtro::Filtro::default()),
            0
        );
        std::fs::write(dir.join("TABELA CLIENTES IPTV.xlsx"), b"x").expect("arquivo");
        assert_eq!(
            contar_itens_locais(&dir, &crate::filtro::Filtro::default()),
            1
        );
        // Pasta que não existe não é "vazia": evita barrar por engano uma
        // pasta que ainda vai ser criada.
        assert!(
            contar_itens_locais(&dir.join("nao-existe"), &crate::filtro::Filtro::default()) > 0
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detector_de_conflitos_reconhece_o_sufixo_que_o_app_pede_ao_rclone() {
        use super::{collect_conflict_files, ConflictSlot};
        use std::collections::HashMap;

        let dir = std::env::temp_dir().join(format!("brisasync-conflitos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sub = dir.join("Documentos");
        std::fs::create_dir_all(&sub).expect("pasta temporária");

        // `start_sync` manda `conflictSuffix: ".path1,.path2"`; foi isso que o
        // rclone 1.75.2 gravou no teste de campo.
        std::fs::write(sub.join("nota.txt..path1"), "da nuvem").expect("nuvem");
        std::fs::write(sub.join("nota.txt..path2"), "daqui").expect("local");
        // Sobra de uma versão anterior do app (padrão `--conflict-loser num`).
        std::fs::write(dir.join("foto.jpg.conflict1"), "da nuvem").expect("nuvem");
        std::fs::write(dir.join("foto.jpg.conflict2"), "daqui").expect("local");
        // Arquivo comum não vira conflito.
        std::fs::write(dir.join("outra.txt"), "comum").expect("comum");

        let mut encontrados = HashMap::<String, ConflictSlot>::new();
        collect_conflict_files(&dir.to_string_lossy(), 0, &mut encontrados, &mut Vec::new());
        assert_eq!(encontrados.len(), 2);

        let mut bases: Vec<String> = encontrados.values().map(|slot| slot.base.clone()).collect();
        bases.sort();
        assert_eq!(bases, vec!["foto.jpg".to_string(), "nota.txt".to_string()]);

        for slot in encontrados.values() {
            let nuvem = slot.path1.as_deref().expect("versão da nuvem");
            let local = slot.path2.as_deref().expect("versão local");
            assert!(nuvem.contains(&slot.base), "{nuvem}");
            assert!(local.contains(&slot.base), "{local}");
            assert!(
                nuvem.ends_with("..path1") || nuvem.ends_with(".conflict1"),
                "{nuvem}"
            );
            assert!(
                local.ends_with("..path2") || local.ends_with(".conflict2"),
                "{local}"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detector_de_conflitos_nao_confunde_arquivo_comum_com_sufixo() {
        use super::{collect_conflict_files, ConflictSlot};
        use std::collections::HashMap;

        let dir =
            std::env::temp_dir().join(format!("brisasync-sem-conflito-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("pasta temporária");
        std::fs::write(dir.join("relatorio..path1.bak"), "x").expect("arquivo");
        std::fs::write(dir.join("anotacoes.conflict1.txt"), "x").expect("arquivo");

        let mut encontrados = HashMap::<String, ConflictSlot>::new();
        collect_conflict_files(&dir.to_string_lossy(), 0, &mut encontrados, &mut Vec::new());
        assert!(encontrados.is_empty(), "{:?}", encontrados.len());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn credenciais_do_drive_precisam_vir_em_par() {
        let dir =
            std::env::temp_dir().join(format!("brisasync-credenciais-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("pasta temporária");
        let state = crate::state::AppState::load(dir.clone());

        // Nada configurado: o rclone usa o projeto compartilhado.
        let vazio = super::parametros_do_provedor(&state, "drive")
            .await
            .expect("sem credenciais");
        assert!(vazio
            .as_object()
            .map(|mapa| mapa.is_empty())
            .unwrap_or(false));

        {
            let mut settings = state.settings.lock().await;
            settings.drive_client_id = "123-abc.apps.googleusercontent.com".to_string();
        }
        assert!(super::parametros_do_provedor(&state, "drive")
            .await
            .is_err());

        {
            let mut settings = state.settings.lock().await;
            settings.drive_client_secret = "GOCSPX-segredo".to_string();
        }
        let parametros = super::parametros_do_provedor(&state, "drive")
            .await
            .expect("credenciais completas");
        assert_eq!(
            parametros
                .get("client_id")
                .and_then(serde_json::Value::as_str),
            Some("123-abc.apps.googleusercontent.com")
        );
        assert_eq!(
            parametros
                .get("client_secret")
                .and_then(serde_json::Value::as_str),
            Some("GOCSPX-segredo")
        );

        // OneDrive não usa essas credenciais.
        let onedrive = super::parametros_do_provedor(&state, "onedrive")
            .await
            .expect("onedrive");
        assert!(onedrive
            .as_object()
            .map(|mapa| mapa.is_empty())
            .unwrap_or(false));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn app_proprio_do_dropbox_vai_para_o_config_create() {
        let dir =
            std::env::temp_dir().join(format!("brisasync-dropbox-app-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("pasta temporária");
        let state = crate::state::AppState::load(dir.clone());

        // Só a app key, sem o secret: erro (começou a preencher e parou no meio).
        {
            let mut settings = state.settings.lock().await;
            settings.dropbox_client_id = "minha_chave".to_string();
        }
        assert!(super::parametros_do_provedor(&state, "dropbox")
            .await
            .is_err());

        // Espaço no meio (colou o rótulo junto): erro.
        {
            let mut settings = state.settings.lock().await;
            settings.dropbox_client_secret = "App secret meu_segredo".to_string();
        }
        assert!(super::parametros_do_provedor(&state, "dropbox")
            .await
            .is_err());

        // Par completo: vira o app usado na autorização.
        {
            let mut settings = state.settings.lock().await;
            settings.dropbox_client_secret = " meu_segredo ".to_string();
        }
        let parametros = super::parametros_do_provedor(&state, "dropbox")
            .await
            .expect("par completo");
        assert_eq!(
            parametros
                .get("client_id")
                .and_then(serde_json::Value::as_str),
            Some("minha_chave")
        );
        assert_eq!(
            parametros
                .get("client_secret")
                .and_then(serde_json::Value::as_str),
            Some("meu_segredo")
        );

        // O par do Dropbox não vaza para o Google Drive.
        let drive = super::parametros_do_provedor(&state, "drive")
            .await
            .expect("drive");
        assert_ne!(
            drive.get("client_id").and_then(serde_json::Value::as_str),
            Some("minha_chave")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn client_id_com_formato_errado_e_recusado() {
        let dir =
            std::env::temp_dir().join(format!("brisasync-credenciais-id-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("pasta temporária");
        let state = crate::state::AppState::load(dir.clone());
        {
            let mut settings = state.settings.lock().await;
            settings.drive_client_id = "colei-errado".to_string();
            settings.drive_client_secret = "GOCSPX-segredo".to_string();
        }
        assert!(super::parametros_do_provedor(&state, "drive")
            .await
            .is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

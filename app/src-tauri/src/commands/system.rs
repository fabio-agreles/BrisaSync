use super::{list_accounts_inner, provider_label};
use crate::{
    autostart,
    error::{AppError, AppResult},
    models::*,
    oauth,
    rclone::{Rclone, SemConsole},
    state::AppState,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

#[tauri::command]
pub async fn recent_activity(state: State<'_, AppState>) -> AppResult<Vec<ActivityEntry>> {
    Ok(state.activity.lock().await.clone())
}

/// O tema do app manda no ícone da bandeja: o painel não recolore ícones.
#[tauri::command]
pub fn set_tray_theme(app: AppHandle, dark: bool) {
    crate::tray::apply_theme(&app, dark);
}

/// Apaga todo o histórico de atividade (memória + `activity.json`).
#[tauri::command]
pub async fn clear_activity(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    state.clear_activity().await;
    let _ = app.emit("sync://changed", ());
    Ok(())
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<Settings> {
    Ok(mascarar(&*state.settings.lock().await))
}

/// Cópia dos ajustes para o webview: os segredos OAuth ficam no Rust, e a
/// interface só descobre, pelas flags, que existe um gravado.
fn mascarar(ajustes: &Settings) -> Settings {
    let mut visto = ajustes.clone();
    visto.drive_secret_salvo = !visto.drive_client_secret.is_empty();
    visto.dropbox_secret_salvo = !visto.dropbox_client_secret.is_empty();
    visto.drive_client_secret.clear();
    visto.dropbox_client_secret.clear();
    visto
}

/// Inverso de `mascarar` ao salvar: segredo vazio com a flag ligada significa
/// "não mexi" e mantém o gravado; com a flag desligada, a pessoa o apagou.
/// Um segredo digitado vale sempre. As flags guardadas refletem o resultado.
/// Trocar o client_id sem informar o secret recusa: o secret antigo era de
/// outro app e não pode ir junto com o id novo.
fn mesclar_segredos(novo: &mut Settings, gravado: &Settings) -> AppResult<()> {
    let drive_trocado = novo.drive_client_id.trim() != gravado.drive_client_id.trim();
    if drive_trocado && novo.drive_client_secret.is_empty() && novo.drive_secret_salvo {
        return Err(AppError::com_codigo(
            "secret_obrigatorio",
            crate::idioma::texto(
                "o client_id mudou: informe o client_secret correspondente",
                "the client_id changed: enter the matching client_secret",
            ),
        ));
    }
    let dropbox_trocado = novo.dropbox_client_id.trim() != gravado.dropbox_client_id.trim();
    if dropbox_trocado && novo.dropbox_client_secret.is_empty() && novo.dropbox_secret_salvo {
        return Err(AppError::com_codigo(
            "secret_obrigatorio",
            crate::idioma::texto(
                "o app key do Dropbox mudou: informe o app secret correspondente",
                "the Dropbox app key changed: enter the matching app secret",
            ),
        ));
    }
    if novo.drive_client_secret.is_empty() && novo.drive_secret_salvo {
        novo.drive_client_secret = gravado.drive_client_secret.clone();
    }
    if novo.dropbox_client_secret.is_empty() && novo.dropbox_secret_salvo {
        novo.dropbox_client_secret = gravado.dropbox_client_secret.clone();
    }
    novo.drive_secret_salvo = !novo.drive_client_secret.is_empty();
    novo.dropbox_secret_salvo = !novo.dropbox_client_secret.is_empty();
    Ok(())
}

/// Recusa regras de ignorar que o rclone rejeitaria (e aí nenhuma pasta
/// sincroniza). Só as que não estavam na lista gravada: uma antiga que hoje não
/// passaria não pode impedir de mexer nas outras, nem de ser apagada.
fn validar_regras_novas(atual: &Settings, novo: &Settings) -> AppResult<()> {
    for regra in &novo.ignore_rules {
        // Linhas em branco são descartadas na hora de montar o filtro.
        if regra.trim().is_empty() || atual.ignore_rules.contains(regra) {
            continue;
        }
        crate::filtro::validar_regra(regra).map_err(AppError::new)?;
    }
    Ok(())
}

/// Uma regra com `{{…}}` é uma expressão regular, que só o rclone sabe conferir:
/// pergunta a ele, só das que ainda não estavam gravadas. Sem resposta (motor
/// parado por uma atualização, por exemplo), a regra passa, como antes.
pub(super) async fn conferir_expressoes(state: &AppState, regras: &[String]) -> AppResult<()> {
    let gravadas = state.settings.lock().await.ignore_rules.clone();
    let novas = regras
        .iter()
        .filter(|regra| regra.contains("{{") && !gravadas.contains(regra));
    for regra in novas {
        if state.em_manutencao.load(Ordering::SeqCst) || state.rclone.ensure().await.is_err() {
            return Ok(());
        }
        // Toda chamada lê o `_filter`, e esta não faz mais nada.
        let pedido =
            serde_json::json!({ "_filter": { "FilterRule": [format!("- {}", regra.trim())] } });
        let resposta = state
            .rclone
            .call("rc/noop", pedido, Duration::from_secs(5))
            .await;
        let recusada = resposta
            .is_err_and(|erro| erro.code.as_deref() == Some(crate::rclone::RECUSADO_PELO_RC));
        if recusada {
            return Err(AppError::new(crate::idioma::escolhe(
                format!("regra inválida \"{regra}\": a expressão entre '{{{{' e '}}}}' tem um erro"),
                format!("invalid rule \"{regra}\": the expression between '{{{{' and '}}}}' has an error"),
            )));
        }
    }
    Ok(())
}

/// Regras gravadas que o rclone não deve aceitar: com uma delas na lista nenhuma
/// pasta sincroniza. A tela pede para apagá-las.
fn regras_recusadas(ajustes: &Settings) -> Vec<String> {
    let recusada =
        |regra: &&String| !regra.trim().is_empty() && crate::filtro::recusada_pelo_rclone(regra);
    ajustes
        .ignore_rules
        .iter()
        .filter(recusada)
        .cloned()
        .collect()
}

#[tauri::command]
pub async fn broken_rules(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    Ok(regras_recusadas(&*state.settings.lock().await))
}

/// O sistema sabe dizer se a rede é limitada? Sem isso a opção não aparece.
#[tauri::command]
pub async fn metered_supported(state: State<'_, AppState>) -> AppResult<bool> {
    Ok(state.condicoes.sabe_da_rede().await)
}

/// As opções da tela para `Settings::max_exclusoes`.
pub(super) const LIMITES_DE_EXCLUSOES: [u64; 4] = [0, 100, 500, 1000];

/// Recusa um limite de banda inválido, mas só quando o campo mudou: versões
/// antigas aceitavam texto livre, e um valor velho já gravado não pode
/// impedir de salvar tema, idioma etc.
fn validar_limites(atual: &Settings, novo: &Settings) -> AppResult<()> {
    let campos = [
        (&atual.bandwidth_up, &novo.bandwidth_up),
        (&atual.bandwidth_down, &novo.bandwidth_down),
    ];
    for (antigo, valor) in campos {
        if antigo.trim() != valor.trim() && !super::sincronia::bwlimit_valido(valor) {
            return Err(AppError::new(crate::idioma::texto(
                "limite de banda inválido: use números como 5M ou 800k",
                "invalid bandwidth limit: use numbers like 5M or 800k",
            )));
        }
    }
    if atual.max_exclusoes != novo.max_exclusoes
        && !LIMITES_DE_EXCLUSOES.contains(&novo.max_exclusoes)
    {
        return Err(AppError::new(crate::idioma::texto(
            "limite de exclusões inválido: escolha uma das opções",
            "invalid deletion limit: pick one of the options",
        )));
    }
    let janela = |ajustes: &Settings| (ajustes.janela_inicio, ajustes.janela_fim);
    if janela(atual) != janela(novo)
        && !crate::condicoes::janela_vale(novo.janela_inicio, novo.janela_fim)
    {
        return Err(AppError::new(crate::idioma::texto(
            "horário inválido: escolha o início e o fim",
            "invalid schedule: pick the start and the end",
        )));
    }
    if atual.pausar_na_bateria != novo.pausar_na_bateria
        && !crate::condicoes::limite_da_bateria_vale(novo.pausar_na_bateria)
    {
        return Err(AppError::new(crate::idioma::texto(
            "limite de bateria inválido: escolha de 1% a 100%",
            "invalid battery limit: pick from 1% to 100%",
        )));
    }
    Ok(())
}

/// Trocar o proxy só reinicia o rclone quando nada está em andamento: parar o
/// processo no meio de uma rodada a interromperia.
pub(crate) fn reiniciar_por_proxy(mudou: bool, pendentes: usize) -> bool {
    mudou && pendentes == 0
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: Settings,
) -> AppResult<Settings> {
    conferir_expressoes(&state, &settings.ignore_rules).await?;
    let gravado = gravar_ajustes(&state, |atual| {
        mesclar_segredos(&mut settings, atual)?;
        Ok(settings)
    })
    .await?;
    anunciar_ajustes(&app, &gravado);
    Ok(mascarar(&gravado))
}

/// Confere, grava e põe em vigor os ajustes que `montar` devolve a partir dos
/// atuais. Uma recusa ou uma falha do disco não muda nada.
pub(super) async fn gravar_ajustes(
    state: &AppState,
    montar: impl FnOnce(&Settings) -> AppResult<Settings>,
) -> AppResult<Settings> {
    // Sob a admissão: uma rodada em admissão confere as regras de ignorar com
    // que se preparou (`conferir_admissao`), e o reinício por proxy não corta
    // uma rodada ainda sem registro.
    let _admissao = state.admissao.lock().await;
    let settings = {
        let mut stored = state.settings.lock().await;
        let settings = montar(&stored)?;
        conferir_novos_ajustes(&stored, &settings)?;
        // Grava antes de trocar a memória: se o disco recusar, o agendador
        // continua com os ajustes que de fato estão salvos.
        state.save_settings(&settings)?;
        *stored = settings.clone();
        settings
    };
    // Cópia atômica para o fechamento da janela, que não pode esperar o Mutex.
    state.guardar_close_quits(settings.close_quits);
    // Com envio/download em curso não reinicia (cortaria a transferência): a
    // próxima rodada com tudo parado reinicia (`start_profile_inner`).
    if reiniciar_por_proxy(
        state.rclone.set_proxy(&settings.proxy),
        state.pending_jobs().await.len()
            + state.previas_em_curso(None)
            + state.transferencias.load(Ordering::SeqCst),
    ) {
        state.rclone.stop().await;
    }
    Ok(settings)
}

/// As recusas de `save_settings`. Só olha o que mudou: um valor antigo inválido,
/// já gravado, não pode impedir de salvar os outros ajustes.
pub(super) fn conferir_novos_ajustes(atual: &Settings, novo: &Settings) -> AppResult<()> {
    validar_limites(atual, novo)?;
    validar_regras_novas(atual, novo)?;
    if atual.proxy.trim() != novo.proxy.trim() {
        crate::rede::validar_proxy(&novo.proxy).map_err(AppError::new)?;
    }
    Ok(())
}

/// O idioma vale também para o que nasce no Rust: o menu da bandeja e as
/// notificações do sistema.
pub(super) fn anunciar_ajustes(app: &AppHandle, settings: &Settings) {
    crate::idioma::definir(&settings.language);
    crate::tray::aplicar_idioma(app);
    let _ = app.emit("settings://changed", ());
}

#[tauri::command]
pub async fn set_autostart(app: AppHandle, enabled: bool) -> AppResult<bool> {
    // Dentro do Flatpak o plugin escreveria no `~/.config/autostart` do sandbox,
    // que a sessão gráfica não lê: o pedido tem de ir pelo portal.
    if autostart::in_flatpak() {
        return autostart::request(enabled).await;
    }

    let autolaunch = app.autolaunch();
    let result = if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    result.map_err(|error| AppError::new(error.to_string()))?;
    Ok(enabled)
}

#[tauri::command]
pub async fn autostart_enabled(app: AppHandle) -> AppResult<bool> {
    if autostart::in_flatpak() {
        return Ok(autostart::enabled());
    }

    app.autolaunch()
        .is_enabled()
        .map_err(|error| AppError::new(error.to_string()))
}

/// Abre uma pasta/arquivo no gerenciador do sistema.
///
/// `xdg-open` no Linux, `explorer` no Windows (o WSL usa `wslview`; aqui não
/// interessa). O erro importa: no Flatpak sem portal de arquivos o comando
/// falha e a interface precisa dizer isso em vez de fingir que abriu.
pub(crate) fn abrir_no_sistema<P: AsRef<std::path::Path>>(path: P) -> std::io::Result<()> {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(not(windows))]
    let program = "xdg-open";
    let mut command = std::process::Command::new(program);
    #[cfg(target_os = "linux")]
    command
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LD_PRELOAD");
    command.arg(path.as_ref()).sem_console();
    command.spawn().map(|_| ())
}

/// Abre um **endereço** no navegador padrão.
///
/// No Windows não serve o `explorer`: ele abre (ou só traz para a frente) a
/// janela do Explorer em vez do navegador — era o bug de "conectar conta →
/// Google Drive" na versão do Windows. Quem entrega um endereço ao navegador
/// padrão é o `ShellExecute`. Também não serve `cmd /C start`: o endereço de
/// autorização tem vários `&`, que o `cmd` interpretaria como separador de
/// comandos e cortaria a URL no primeiro deles.
///
/// No Linux e no macOS o `xdg-open`/`open` resolvem os dois casos (pasta ou
/// endereço), então a função só delega.
pub(crate) fn abrir_endereco(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        shell_do_windows::abrir(url)
    }
    #[cfg(not(windows))]
    {
        abrir_no_sistema(url)
    }
}

/// Quanto tempo o `xdg-open` tem para acusar erro; passado isso, o navegador
/// conta como aberto (há `xdg-open` que só termina quando o navegador fecha).
#[cfg(not(windows))]
const PRAZO_DA_ABERTURA: Duration = Duration::from_secs(3);

/// Navegador já disparado, cujo resultado ainda dá para conferir.
pub(crate) struct Abertura(Option<(tokio::task::JoinHandle<bool>, Duration)>);

impl Abertura {
    /// `false` só quando o programa terminou com erro dentro do prazo.
    pub(crate) async fn abriu(self) -> bool {
        let Some((fim, prazo)) = self.0 else {
            return true;
        };
        // Estourar o prazo não cancela a tarefa: ela continua esperando o
        // programa terminar e recolhe o processo.
        !matches!(tokio::time::timeout(prazo, fim).await, Ok(Ok(false)))
    }

    #[cfg(test)]
    pub(crate) fn de_teste(abriu: bool) -> Self {
        Self(Some((
            tokio::spawn(async move { abriu }),
            Duration::from_secs(3),
        )))
    }
}

/// Como `abrir_endereco`, mas permite saber se o navegador abriu mesmo (usado
/// no login, em que a pessoa precisa do endereço quando ele não abre).
pub(crate) fn abrir_endereco_e_acompanhar(url: &str) -> std::io::Result<Abertura> {
    #[cfg(windows)]
    {
        // O `ShellExecute` já responde na hora se deu certo.
        shell_do_windows::abrir(url).map(|()| Abertura(None))
    }
    #[cfg(not(windows))]
    {
        acompanhar_com(std::path::Path::new("xdg-open"), url, PRAZO_DA_ABERTURA)
    }
}

#[cfg(not(windows))]
fn acompanhar_com(
    programa: &std::path::Path,
    url: &str,
    prazo: Duration,
) -> std::io::Result<Abertura> {
    let mut comando = tokio::process::Command::new(programa);
    #[cfg(target_os = "linux")]
    comando
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LD_PRELOAD");
    // Saídas descartadas: o `xdg-open` que falha repete o endereço (com o
    // `state`) na mensagem de erro.
    let mut filho = comando
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let fim = tokio::spawn(async move { filho.wait().await.map_or(true, |saida| saida.success()) });
    Ok(Abertura(Some((fim, prazo))))
}

/// Chamada direta à `shell32` — o mesmo caminho que o menu "Abrir com" usa.
#[cfg(windows)]
mod shell_do_windows {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            janela: *mut core::ffi::c_void,
            operacao: *const u16,
            arquivo: *const u16,
            parametros: *const u16,
            pasta: *const u16,
            mostrar: i32,
        ) -> isize;
    }

    pub fn abrir(url: &str) -> std::io::Result<()> {
        let largo = |texto: &str| {
            std::ffi::OsStr::new(texto)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>()
        };
        let operacao = largo("open");
        let arquivo = largo(url);
        // SW_SHOWNORMAL = 1: o navegador abre na frente, do tamanho normal.
        let resultado = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operacao.as_ptr(),
                arquivo.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        // A API devolve um valor maior que 32 quando começou bem.
        if resultado > 32 {
            Ok(())
        } else {
            Err(std::io::Error::other(crate::idioma::escolhe(
                format!("o Windows não conseguiu abrir o endereço (código {resultado})"),
                format!("Windows could not open the address (code {resultado})"),
            )))
        }
    }
}

/// Alvo de "revelar": só pasta existente, por caminho absoluto. O `xdg-open`
/// (e o `explorer`) abririam um endereço ou entenderiam `-algo` como opção.
pub(crate) fn alvo_de_revelar(path: &str) -> AppResult<PathBuf> {
    let alvo = PathBuf::from(path);
    if !alvo.is_absolute() || !alvo.is_dir() {
        return Err(AppError::new(crate::idioma::escolhe(
            format!("caminho local inválido: {path}"),
            format!("invalid local path: {path}"),
        )));
    }
    Ok(alvo)
}

#[tauri::command]
pub fn reveal_path(path: String) -> AppResult<()> {
    let alvo = alvo_de_revelar(&path)?;
    abrir_no_sistema(&alvo).map_err(|error| {
        AppError::new(crate::idioma::escolhe(
            format!("não foi possível abrir {path}: {error}"),
            format!("could not open {path}: {error}"),
        ))
    })?;
    Ok(())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// "Sair" pedido pela interface (Ajustes e busca rápida). Mesma regra da
/// bandeja: com sincronização em andamento, pergunta antes de encerrar.
#[tauri::command]
pub fn request_quit(app: AppHandle) {
    crate::tray::pedir_saida(&app);
}

/// Leva a janela para a bandeja sem encerrar nada — o "Continuar em segundo
/// plano" da pergunta de saída.
#[tauri::command]
pub fn hide_window(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
pub async fn open_config_folder(state: State<'_, AppState>) -> AppResult<String> {
    let path = state.dir.display().to_string();
    abrir_no_sistema(&state.dir).map_err(|error| {
        AppError::new(crate::idioma::escolhe(
            format!("não foi possível abrir {path}: {error}"),
            format!("could not open {path}: {error}"),
        ))
    })?;
    Ok(path)
}

pub(super) fn versao_mais_nova(atual: &str, remota: &str) -> bool {
    chave_de_versao(remota) > chave_de_versao(atual)
}

/// Ordem do semver: os três números; depois, sem sufixo vem *depois* de
/// qualquer pré-release (1.2.0-beta.1 < 1.2.0); entre pré-releases, campo a
/// campo, números antes de texto (beta.2 < beta.10 < rc.1).
fn chave_de_versao(versao: &str) -> ([u64; 3], bool, Vec<(u8, u64, String)>) {
    let limpo = versao.trim().trim_start_matches('v');
    let sem_build = limpo.split('+').next().unwrap_or_default();
    let (nucleo, pre) = match sem_build.split_once('-') {
        Some((nucleo, pre)) => (nucleo, Some(pre)),
        None => (sem_build, None),
    };
    let mut numeros = [0u64; 3];
    for (i, pedaco) in nucleo.split('.').take(3).enumerate() {
        numeros[i] = pedaco
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .unwrap_or(0);
    }
    let campos = pre
        .unwrap_or_default()
        .split('.')
        .filter(|campo| !campo.is_empty())
        .map(|campo| match campo.parse::<u64>() {
            Ok(n) => (0, n, String::new()),
            Err(_) => (1, 0, campo.to_string()),
        })
        .collect();
    (numeros, pre.is_none(), campos)
}

/// Monta o texto do relatório. Função pura (sem Tauri) para poder testar que
/// nenhum segredo escapa — `client_secret` e tokens nunca entram aqui.
pub(super) struct ContextoRelatorio<'a> {
    pub(super) versao_app: &'a str,
    pub(super) sistema: &'a str,
    /// Versão e caminho do rclone, quando encontrado.
    pub(super) rclone: Option<(&'a str, &'a str)>,
    pub(super) contas: &'a [Account],
    pub(super) profiles: &'a [Profile],
    pub(super) settings: &'a Settings,
    pub(super) atividade: &'a [ActivityEntry],
    pub(super) recuperacao: &'a [String],
    /// Pasta pessoal, para aparecer como `~` no relatório.
    pub(super) home: Option<&'a str>,
}

pub(super) fn montar_relatorio(ctx: &ContextoRelatorio<'_>) -> String {
    let ContextoRelatorio {
        versao_app,
        sistema,
        rclone,
        contas,
        profiles,
        settings,
        atividade,
        recuperacao,
        home,
    } = *ctx;
    let red = |t: &str| crate::redacao::redigir(t, home);
    let mut texto = String::new();
    texto.push_str(&format!("BrisaSync {versao_app}\n"));
    texto.push_str(&format!("Sistema: {sistema}\n"));
    match rclone {
        Some((versao, caminho)) => {
            texto.push_str(&format!("rclone: {versao}\n"));
            texto.push_str(&format!("Binário do rclone: {}\n", red(caminho)));
        }
        None => texto.push_str("rclone: não encontrado\n"),
    }
    texto.push_str(&format!("\nContas ({})\n", contas.len()));
    for conta in contas {
        texto.push_str(&format!(
            "- {} ({})\n",
            conta.name,
            provider_label(&conta.provider)
        ));
    }
    texto.push_str(&format!("\nPastas ({})\n", profiles.len()));
    for perfil in profiles {
        let estado = if perfil.enabled {
            "ligada"
        } else {
            "desligada"
        };
        let modo = match perfil.modo {
            Modo::DoisSentidos => "dois sentidos",
            Modo::ParaNuvem => "backup do computador na nuvem",
            Modo::DaNuvem => "backup da nuvem no computador",
            Modo::Desconhecido(_) => "modo desconhecido",
        };
        texto.push_str(&format!(
            "- {}:{} -> {} [{estado}, {modo}]\n",
            perfil.account,
            perfil.remote_path,
            red(&perfil.local_path)
        ));
        if let Some(erro) = &perfil.last_error {
            texto.push_str(&format!("  último erro: {}\n", resumir(&red(erro), 200)));
        }
    }
    texto.push_str("\nAjustes\n");
    texto.push_str(&format!("- tema: {}\n", settings.theme));
    texto.push_str(&format!(
        "- sincronização automática: {} (a cada {} min)\n",
        if settings.auto_sync { "sim" } else { "não" },
        settings.sync_interval_min
    ));
    texto.push_str(&format!(
        "- só sincroniza sozinho: {}\n",
        crate::condicoes::para_o_diagnostico(settings)
    ));
    texto.push_str(&format!(
        "- tentar de novo sozinho: {}\n",
        if settings.auto_retry { "sim" } else { "não" }
    ));
    texto.push_str(&format!(
        "- notificações: {}\n",
        if settings.notifications {
            "sim"
        } else {
            "não"
        }
    ));
    texto.push_str(&format!(
        "- banda: subir '{}', descer '{}'\n",
        settings.bandwidth_up, settings.bandwidth_down
    ));
    // O proxy pode trazer usuário e senha (`http://ana:segredo@host`): o
    // relatório é para colar em público, então a senha sai.
    texto.push_str(&format!(
        "- proxy: '{}'\n",
        crate::rede::proxy_sem_senha(&settings.proxy).unwrap_or_else(|| "(inválido)".to_string())
    ));
    texto.push_str(&format!(
        "- fechar a janela: {}\n",
        if settings.close_quits {
            "encerra o app"
        } else {
            "continua na bandeja"
        }
    ));
    texto.push_str(&format!(
        "- regras de ignorar: {}\n",
        settings.ignore_rules.len()
    ));
    let credenciais = oauth::efetivas((&settings.drive_client_id, &settings.drive_client_secret));
    texto.push_str(&format!(
        "- credenciais OAuth: {}\n",
        credenciais.fonte.descricao()
    ));
    if let Some(id) = &credenciais.client_id {
        // Público por natureza (vai na URL de autorização); ajuda no suporte.
        texto.push_str(&format!("- client_id: {id}\n"));
    }
    let dropbox = crate::login_dropbox::efetivas((
        &settings.dropbox_client_id,
        &settings.dropbox_client_secret,
    ));
    texto.push_str(&format!(
        "- app do Dropbox: {}\n",
        dropbox.fonte.descricao()
    ));
    if let Some(id) = &dropbox.client_id {
        // A app key é pública (vai na URL de autorização); o secret, nunca.
        texto.push_str(&format!("- app key do Dropbox: {id}\n"));
    }

    if !recuperacao.is_empty() {
        texto.push_str("\nRecuperação na inicialização\n");
        for aviso in recuperacao {
            texto.push_str(&format!("- {}\n", resumir(&red(aviso), 200)));
        }
    }

    texto.push_str(&format!("\nAtividade recente ({})\n", atividade.len()));
    for entrada in atividade.iter().take(20) {
        let quando = crate::state::formatar_quando(entrada.at).unwrap_or_default();
        texto.push_str(&format!(
            "- [{}] {} — {} ({quando})\n",
            entrada.kind,
            red(&entrada.title),
            resumir(&red(&entrada.detail), 200)
        ));
    }
    texto
}

fn resumir(texto: &str, limite: usize) -> String {
    let linha = texto.replace(['\r', '\n'], " ");
    if linha.chars().count() <= limite {
        return linha;
    }
    let cortado: String = linha.chars().take(limite).collect();
    format!("{cortado}…")
}

/// Grava um relatório de diagnóstico ao lado dos arquivos de estado e devolve o
/// caminho. A pasta abre no gerenciador: é o que a pessoa anexa ao abrir um
/// problema, com contas, pastas e últimos erros já no lugar.
#[tauri::command]
pub async fn save_diagnostics(app: AppHandle, state: State<'_, AppState>) -> AppResult<String> {
    let binary = Rclone::find_binary();
    let versao_rclone = match &binary {
        Some(path) => state.rclone.version(path).await,
        None => None,
    };
    let contas = list_accounts_inner(&state).await.unwrap_or_default();
    let profiles = state.profiles.lock().await.clone();
    let settings = state.settings.lock().await.clone();
    let atividade = state.activity.lock().await.clone();
    let sistema = format!(
        "{} {} · {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        sistema_legivel()
    );

    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok();
    let rclone = binary
        .as_ref()
        .zip(versao_rclone.as_ref())
        .map(|(caminho, versao)| (versao.clone(), caminho.display().to_string()));
    let texto = montar_relatorio(&ContextoRelatorio {
        versao_app: env!("CARGO_PKG_VERSION"),
        sistema: &sistema,
        rclone: rclone
            .as_ref()
            .map(|(versao, caminho)| (versao.as_str(), caminho.as_str())),
        contas: &contas,
        profiles: &profiles,
        settings: &settings,
        atividade: &atividade,
        recuperacao: &state.recuperacao,
        home: home.as_deref(),
    });

    let quando = crate::state::agora_legivel();
    let arquivo = state.dir.join(format!("diagnostico-{quando}.txt"));
    crate::state::write_text(&arquivo, &texto)?;
    let caminho = arquivo.display().to_string();
    let _ = abrir_no_sistema(&state.dir);
    let _ = app.emit("sync://changed", ());
    Ok(caminho)
}

/// Nome da distro, quando dá para ler (`PRETTY_NAME` do `/etc/os-release`).
fn sistema_legivel() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|texto| {
            texto.lines().find_map(|linha| {
                linha
                    .strip_prefix("PRETTY_NAME=")
                    .map(|valor| valor.trim_matches('"').to_string())
            })
        })
        .unwrap_or_else(|| "sistema desconhecido".to_string())
}

/// Consulta a última Release pública do repositório. `None` só quando a
/// resposta veio e a versão publicada não é mais nova que a instalada. Rede
/// fora ou resposta HTTP de erro (limite da API, 403, 503…) viram erro: dizer
/// "você está na versão mais nova" nesses casos seria afirmar o que não se sabe.
#[tauri::command]
pub async fn check_update() -> AppResult<Option<UpdateInfo>> {
    const URL: &str = "https://api.github.com/repos/fabio-agreles/BrisaSync/releases/latest";
    let cliente = crate::rede::construtor()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|erro| AppError::new(erro.to_string()))?;
    let resposta = cliente
        .get(URL)
        // A API do GitHub recusa requisição sem User-Agent.
        .header(
            "User-Agent",
            format!("BrisaSync/{}", env!("CARGO_PKG_VERSION")),
        )
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|erro| {
            AppError::new(crate::idioma::escolhe(
                format!("não foi possível consultar a atualização: {erro}"),
                format!("could not check for the update: {erro}"),
            ))
        })?;

    if !resposta.status().is_success() {
        return Err(erro_http_da_atualizacao(resposta.status().as_u16()));
    }
    let corpo: Value = resposta
        .json()
        .await
        .map_err(|erro| AppError::new(erro.to_string()))?;
    let remota = corpo
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let url = corpo
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if url.is_empty() || !versao_mais_nova(env!("CARGO_PKG_VERSION"), remota) {
        return Ok(None);
    }
    let assets = corpo
        .get("assets")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let inst = instalacao_atual();
    let comando = comando_de_atualizacao(inst, assets);
    // Instalação por pacote: sem "Atualizar agora", só o comando (ou o link).
    let (asset_url, asset_name) = match escolher_asset_da_release(assets, inst) {
        Some((u, n)) => (Some(u), Some(n)),
        None => (None, None),
    };
    Ok(Some(UpdateInfo {
        version: remota.trim_start_matches('v').to_string(),
        url: url.to_string(),
        asset_url,
        asset_name,
        comando,
    }))
}

/// Como o app foi instalado: por gerenciador de pacotes (que o app não deve
/// atualizar sozinho) ou de outro jeito (AppImage, Flatpak, `.deb`, Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Instalacao {
    Pacman,
    Rpm,
    Outra,
}

pub(crate) fn instalacao_em(
    db_pacman: &Path,
    exe: &Path,
    tipo: Option<tauri::utils::config::BundleType>,
) -> Instalacao {
    use tauri::utils::config::BundleType;
    if !exe.starts_with("/usr/") {
        return Instalacao::Outra;
    }
    // O binário do pacote Arch vem do `.deb` e se diz "deb": só o banco do
    // pacman revela a origem.
    let no_pacman = std::fs::read_dir(db_pacman).is_ok_and(|mut pastas| {
        pastas.any(|p| p.is_ok_and(|p| p.file_name().to_string_lossy().starts_with("brisasync-")))
    });
    if no_pacman {
        Instalacao::Pacman
    } else if tipo == Some(BundleType::Rpm) {
        Instalacao::Rpm
    } else {
        Instalacao::Outra
    }
}

fn instalacao_atual() -> Instalacao {
    match std::env::current_exe() {
        Ok(exe) => instalacao_em(
            Path::new("/var/lib/pacman/local"),
            &exe,
            tauri::utils::platform::bundle_type(),
        ),
        Err(_) => Instalacao::Outra,
    }
}

/// Comando do terminal para quem instalou pelo pacman ou pelo dnf: baixa o
/// pacote em /tmp e instala o arquivo local. Instalando direto da URL, o pacman
/// aplica o `SigLevel` do pacman.conf (`Required` por padrão), procura um
/// `.sig` que o release não tem e recusa o pacote; arquivo local segue o
/// `LocalFileSigLevel` (`Optional`). O dnf faz o mesmo nos dois formatos.
/// Nome e URL vão para o shell, então só passam com caracteres seguros.
pub(crate) fn comando_de_atualizacao(inst: Instalacao, assets: &[Value]) -> Option<String> {
    let (gerenciador, sufixo) = match inst {
        Instalacao::Pacman => ("sudo pacman -U", ".pkg.tar.zst"),
        Instalacao::Rpm => ("sudo dnf install", ".rpm"),
        Instalacao::Outra => return None,
    };
    let (url, nome) = escolher_asset_por_sufixo(assets, sufixo)?;
    let seguro = |texto: &str, extras: &str| {
        !texto.is_empty()
            && texto
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c) || extras.contains(c))
    };
    if !seguro(&nome, "") || !seguro(&url, ":/~%") {
        return None;
    }
    Some(format!(
        "cd /tmp && curl -fL -o {nome} {url} && {gerenciador} ./{nome}"
    ))
}

/// Mensagem para uma resposta HTTP de erro da API de releases.
pub(crate) fn erro_http_da_atualizacao(status: u16) -> AppError {
    let motivo = match status {
        403 | 429 => crate::idioma::texto(
            "o GitHub limitou as consultas por enquanto; tente de novo mais tarde",
            "GitHub is rate-limiting requests for now; try again later",
        ),
        500..=599 => crate::idioma::texto(
            "o GitHub está indisponível no momento",
            "GitHub is unavailable right now",
        ),
        _ => crate::idioma::texto(
            "resposta inesperada do GitHub",
            "unexpected response from GitHub",
        ),
    };
    AppError::com_codigo(
        "atualizacao_indisponivel",
        crate::idioma::escolhe(
            format!("não foi possível verificar atualizações (HTTP {status}): {motivo}"),
            format!("could not check for updates (HTTP {status}): {motivo}"),
        ),
    )
}

fn escolher_asset_da_release(assets: &[Value], inst: Instalacao) -> Option<(String, String)> {
    let sufixo = if inst != Instalacao::Outra {
        return None;
    } else if cfg!(target_os = "windows") {
        ".exe"
    } else if std::path::Path::new("/.flatpak-info").exists() {
        return None;
    } else if std::env::var_os("APPIMAGE").is_some() {
        ".AppImage"
    } else {
        ".deb"
    };
    escolher_asset_por_sufixo(assets, sufixo)
}

fn escolher_asset_por_sufixo(assets: &[Value], sufixo: &str) -> Option<(String, String)> {
    for asset in assets {
        let name = asset
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let url = asset
            .get("browser_download_url")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if name.ends_with(sufixo) && url.starts_with("https://") {
            return Some((url.to_string(), name.to_string()));
        }
    }
    None
}

/// Chave pública minisign das versões do BrisaSync (a mesma de `tauri.conf.json`,
/// aqui só a linha da chave). Usada para conferir o pacote baixado pelo caminho
/// alternativo do atualizador.
const CHAVE_PUBLICA_ATUALIZACAO: &str = "RWSkOn2zvPsJYgaoW+YJISdbSbcz32y7Z6VBDZYVDRSjwxOFRkN3wEe4";

/// Baixa a assinatura minisign do pacote (`<url>.sig`) e confere os bytes contra
/// a chave pública embutida. Qualquer falha — assinatura ausente, ilegível ou que
/// não confere — cancela a instalação, para o caminho alternativo não rodar um
/// instalador sem verificação.
async fn verificar_assinatura(url: &str, file_name: &str, bytes: &[u8]) -> AppResult<()> {
    use minisign_verify::{PublicKey, Signature};

    let sig_url = format!("{url}.sig");
    if !url_de_atualizacao_valida(&sig_url) {
        return Err(AppError::new(crate::idioma::texto(
            "endereço de assinatura não permitido",
            "signature address not allowed",
        )));
    }
    let cliente = crate::rede::construtor()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|erro| AppError::new(erro.to_string()))?;
    let resposta = cliente
        .get(&sig_url)
        .header(
            "User-Agent",
            format!("BrisaSync/{}", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
        .map_err(|erro| {
            AppError::new(crate::idioma::escolhe(
                format!("não foi possível baixar a assinatura: {erro}"),
                format!("could not download the signature: {erro}"),
            ))
        })?;
    if !resposta.status().is_success() {
        return Err(AppError::new(crate::idioma::texto(
            "esta versão não tem assinatura publicada; instale pela página de versões",
            "this version has no published signature; install from the releases page",
        )));
    }
    let assinatura_texto = resposta.text().await.map_err(|erro| {
        AppError::new(crate::idioma::escolhe(
            format!("erro ao ler a assinatura: {erro}"),
            format!("error reading the signature: {erro}"),
        ))
    })?;

    let chave = PublicKey::from_base64(CHAVE_PUBLICA_ATUALIZACAO).map_err(|erro| {
        AppError::new(crate::idioma::escolhe(
            format!("chave pública inválida: {erro}"),
            format!("invalid public key: {erro}"),
        ))
    })?;
    // O `.sig` publicado é o texto minisign em base64 (como o updater do Tauri lê).
    let assinatura_texto = decodificar_assinatura(&assinatura_texto).map_err(|erro| {
        AppError::new(crate::idioma::escolhe(
            format!("assinatura ilegível: {erro}"),
            format!("unreadable signature: {erro}"),
        ))
    })?;
    let assinatura = Signature::decode(&assinatura_texto).map_err(|erro| {
        AppError::new(crate::idioma::escolhe(
            format!("assinatura ilegível: {erro}"),
            format!("unreadable signature: {erro}"),
        ))
    })?;
    chave.verify(bytes, &assinatura, false).map_err(|_| {
        AppError::new(crate::idioma::texto(
            "a assinatura da atualização não confere; instalação cancelada",
            "the update signature does not match; installation cancelled",
        ))
    })?;
    // A assinatura vale para os bytes, mas não diz sozinha qual pacote é: sem esta
    // conferência, um pacote antigo (com assinatura válida) poderia ser trocado
    // pelo pedido. O comentário confiável é coberto pela assinatura.
    let comentario = assinatura.trusted_comment();
    if !comentario_confere(comentario, file_name) {
        return Err(AppError::new(crate::idioma::texto(
            "a assinatura não é deste pacote; instalação cancelada",
            "the signature is not for this package; installation cancelled",
        )));
    }
    // Sem isto, url e file_name (vindos do front) poderiam apontar para uma versão
    // antiga com assinatura válida (rebaixamento). O `version:` assinado precisa
    // ser mais novo que o instalado, como o `verify_signed_version` do Tauri.
    if !versao_do_comentario_e_nova(comentario, env!("CARGO_PKG_VERSION")) {
        return Err(AppError::new(crate::idioma::texto(
            "a versão assinada não é mais nova que a instalada; instalação cancelada",
            "the signed version is not newer than the installed one; installation cancelled",
        )));
    }
    Ok(())
}

/// Valor do token `<chave>` (p.ex. `file:`) no comentário confiável, que separa
/// os campos por espaço ou tab.
fn campo_do_comentario<'a>(comentario: &'a str, chave: &str) -> Option<&'a str> {
    comentario
        .split_whitespace()
        .find_map(|parte| parte.strip_prefix(chave))
}

/// O `version:` assinado existe e é mais novo que `instalada`.
pub(crate) fn versao_do_comentario_e_nova(comentario: &str, instalada: &str) -> bool {
    campo_do_comentario(comentario, "version:")
        .is_some_and(|versao| !versao.is_empty() && versao_mais_nova(instalada, versao))
}

/// Texto da assinatura a partir do corpo do `.sig`: o publicado é base64 do
/// texto minisign; o texto puro (`untrusted comment:`) também é aceito.
pub(crate) fn decodificar_assinatura(corpo: &str) -> Result<String, String> {
    let corpo = corpo.trim();
    if corpo.starts_with("untrusted comment:") {
        return Ok(corpo.to_string());
    }
    let bytes = base64_padrao(corpo)?;
    String::from_utf8(bytes).map_err(|_| "texto da assinatura inválido".to_string())
}

/// Base64 padrão (com `=`), ignorando espaços e quebras de linha. Feito à mão
/// porque o projeto não tem dependência de base64 para o alfabeto padrão.
fn base64_padrao(entrada: &str) -> Result<Vec<u8>, String> {
    let limpo: Vec<u8> = entrada
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if limpo.is_empty() || !limpo.len().is_multiple_of(4) {
        return Err("base64 inválido".into());
    }
    let valor = |b: u8| -> Result<u32, String> {
        match b {
            b'A'..=b'Z' => Ok(u32::from(b - b'A')),
            b'a'..=b'z' => Ok(u32::from(b - b'a') + 26),
            b'0'..=b'9' => Ok(u32::from(b - b'0') + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("base64 inválido".to_string()),
        }
    };
    let blocos = limpo.len() / 4;
    let mut saida = Vec::with_capacity(blocos * 3);
    for (i, bloco) in limpo.chunks(4).enumerate() {
        let ultimo = i + 1 == blocos;
        let pads = bloco.iter().rev().take_while(|&&b| b == b'=').count();
        if pads > 2 || (pads > 0 && !ultimo) {
            return Err("base64 inválido".into());
        }
        let mut acumulado = 0u32;
        for &b in &bloco[..4 - pads] {
            acumulado = (acumulado << 6) | valor(b)?;
        }
        acumulado <<= 6 * pads as u32;
        let tres = acumulado.to_be_bytes();
        saida.extend_from_slice(&tres[1..4 - pads]);
    }
    Ok(saida)
}

/// O comentário confiável gerado pelo Tauri traz `timestamp:<n>` e `file:<nome>`
/// separados por espaço ou tab. O `file:` precisa ser igual ao pacote pedido.
pub(crate) fn comentario_confere(comentario_confiavel: &str, file_name: &str) -> bool {
    !file_name.is_empty()
        && comentario_confiavel
            .split_whitespace()
            .filter_map(|parte| parte.strip_prefix("file:"))
            .any(|nome| nome == file_name)
}

/// Só aceita o caminho de releases do próprio repositório, por https. A URL é
/// interpretada (e normalizada, resolvendo `..`) antes de olhar o caminho. O
/// redirecionamento para `objects.githubusercontent.com` é seguido pelo próprio
/// cliente, então só o endereço inicial precisa ser validado.
fn url_de_atualizacao_valida(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    url.scheme() == "https"
        && url.query().is_none()
        && url.fragment().is_none()
        && url.host_str() == Some("github.com")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url
            .path()
            .starts_with("/fabio-agreles/BrisaSync/releases/download/")
}

/// Cria uma pasta nova e privada (0700 no Unix) para o pacote baixado. Um nome
/// previsível em `/tmp` deixaria outro usuário da máquina criar ou trocar o
/// arquivo antes de ele ser aberto; aqui o nome é aleatório e `create_dir` falha
/// se já existir.
pub(crate) fn pasta_privada_de_download() -> std::io::Result<PathBuf> {
    let mut sorteio = [0u8; 16];
    getrandom::fill(&mut sorteio).map_err(|erro| std::io::Error::other(erro.to_string()))?;
    let sufixo: String = sorteio.iter().map(|byte| format!("{byte:02x}")).collect();
    let pasta = std::env::temp_dir().join(format!("brisasync-update-{sufixo}"));
    // `mut` só é preciso no Unix (onde ajusta o modo); evita aviso no Windows.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut construtor = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        construtor.mode(0o700);
    }
    construtor.create(&pasta)?;
    Ok(pasta)
}

/// Baixa o pacote da nova versão e inicia a instalação (ou abre o instalador).
/// Código do erro devolvido quando há sincronização em andamento e quem pediu
/// a atualização ainda não confirmou que ela pode ser interrompida.
pub(crate) const SINCRONIZACAO_ATIVA: &str = "sincronizacao_ativa";

/// A pausa de antes da atualização, para devolver se ela falhar.
pub(crate) struct PausaAnterior {
    pausado: bool,
    ate: u64,
}

impl PausaAnterior {
    /// Sai da manutenção e devolve a pausa (e o prazo) de antes. Se o prazo já
    /// venceu nesse meio-tempo, o monitor retoma no próximo tique, como faria
    /// sem a atualização.
    pub(crate) fn restaurar(&self, state: &AppState) {
        // A saída tem precedência: o app vai fechar, nada volta a rodar.
        if state.saindo.load(Ordering::SeqCst) {
            return;
        }
        state.pause_until.store(self.ate, Ordering::SeqCst);
        state.paused.store(self.pausado, Ordering::SeqCst);
        state.em_manutencao.store(false, Ordering::SeqCst);
        // A saída pode ter começado entre a conferência e as gravações acima:
        // reconfere e devolve as marcas dela. (SeqCst: se não vê `saindo`
        // aqui, as gravações da saída vêm depois destas e prevalecem.)
        if state.saindo.load(Ordering::SeqCst) {
            state.paused.store(true, Ordering::SeqCst);
            state.em_manutencao.store(true, Ordering::SeqCst);
        }
    }
}

/// Antes de reiniciar ou fechar para atualizar: entra em manutenção (nenhuma
/// rodada nova começa, a pausa não vence nem pode ser desfeita) e para as
/// rodadas em andamento. Se alguma não confirmar a parada, devolve o estado
/// anterior e recusa — fechar o app com o rclone escrevendo é o que deixaria
/// uma trava `.lck` e listas pela metade. No sucesso a manutenção fica ligada:
/// o app vai reiniciar ou sair.
async fn parar_tudo_para_atualizar(
    state: &AppState,
    ja_instalada: bool,
) -> AppResult<PausaAnterior> {
    // Sob a admissão: a rodada em admissão registra a tarefa antes (e é parada
    // abaixo), e `set_paused`/monitor não intercalam checagem e gravação.
    let admissao = state.admissao.lock().await;
    // Exclusiva: uma segunda atualização (ou a saída) já em curso é dona da
    // manutenção; a restauração desta liberaria a daquela antes da hora.
    if state
        .em_manutencao
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(AppError::new(crate::idioma::texto(
            "uma atualização já está em andamento (ou o app está fechando)",
            "an update is already in progress (or the app is closing)",
        )));
    }
    let anterior = PausaAnterior {
        pausado: state.paused.swap(true, Ordering::SeqCst),
        ate: state.pause_until.swap(0, Ordering::SeqCst),
    };
    drop(admissao);
    // Envio/download da aba Arquivos não é tarefa do bisync: a parada não o
    // cancela, e reiniciar no meio o cortaria. Já não começa outro (manutenção).
    if state.transferencias.load(Ordering::SeqCst) > 0 {
        anterior.restaurar(state);
        return Err(AppError::new(crate::idioma::texto(
            "há um envio ou download em andamento; tente atualizar quando ele terminar",
            "an upload or download is in progress; try updating when it finishes",
        )));
    }
    let falhas = super::sincronia::stop_running_jobs(state).await;
    if falhas > 0 {
        anterior.restaurar(state);
        return Err(AppError::new(if ja_instalada {
            crate::idioma::texto(
                "uma sincronização não parou; a atualização foi instalada e vale na próxima vez que o app abrir",
                "a sync did not stop; the update was installed and takes effect the next time the app starts",
            )
        } else {
            crate::idioma::texto(
                "uma sincronização não parou; tente atualizar de novo em instantes",
                "a sync did not stop; try updating again in a moment",
            )
        }));
    }
    Ok(anterior)
}

/// A atualização não foi adiante, com a pausa anterior já devolvida: as rodadas
/// que ela parou ou tirou da fila voltam agora, em vez de no próximo intervalo.
/// Não faz nada se o app estava pausado ou está fechando.
fn retomar_o_que_parou(app: &AppHandle, state: &AppState) {
    super::disparar_retomada(app, state);
}

/// Endereço do proxy de Ajustes como `Url` para o updater; sem esquema vale
/// `http://`, como no resto do app. Vazio ou ilegível = sem proxy próprio.
fn url_do_proxy(proxy: &str) -> Option<tauri::Url> {
    let proxy = proxy.trim();
    if proxy.is_empty() {
        return None;
    }
    let endereco = if proxy.contains("://") {
        proxy.to_string()
    } else {
        format!("http://{proxy}")
    };
    tauri::Url::parse(&endereco).ok()
}

/// Antes de o app sair: para as tarefas que ele disparou (prazo de 5 s, para
/// não prender a saída com o rclone travado) e depois o rclone, com 3 s para
/// ele terminar de gravar o estado do bisync.
pub async fn parar_ao_sair(state: &AppState) {
    // Saindo: nenhuma rodada nova começa (o app não volta deste estado, nem
    // por uma atualização que falhe agora: ver `PausaAnterior::restaurar`).
    state.saindo.store(true, Ordering::SeqCst);
    state.em_manutencao.store(true, Ordering::SeqCst);
    state.paused.store(true, Ordering::SeqCst);
    // Uma subida do daemon em curso segura a trava dele: interrompe-a.
    state.rclone.encerrar();
    // A espera da admissão entra no mesmo teto de 5 s: com o rclone travado
    // no `sync/bisync`, a saída não pode ficar presa pelo prazo dele.
    let _ = tokio::time::timeout(Duration::from_secs(5), async {
        drop(state.admissao.lock().await);
        super::sincronia::stop_running_jobs(state).await
    })
    .await;
    // Teto também para a parada do daemon: sair durante uma subida lenta não
    // pode passar do limite antigo de 5 s.
    let _ = tokio::time::timeout(
        Duration::from_secs(5),
        state.rclone.stop_gracioso(Duration::from_secs(3)),
    )
    .await;
    // O volume da rodada parada agora pode ainda não estar no disco.
    let volume = state.volume.clone();
    let gravado = tokio::task::spawn_blocking(move || volume.gravar());
    let _ = tokio::time::timeout(Duration::from_secs(1), gravado).await;
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    file_name: String,
    interromper: Option<bool>,
) -> AppResult<String> {
    // Pacman e rpm: quem atualiza é o gerenciador de pacotes, pelo terminal.
    if instalacao_atual() != Instalacao::Outra {
        return Err(AppError::com_codigo(
            "atualizar_pelo_terminal",
            crate::idioma::texto(
                "instalado pelo gerenciador de pacotes: atualize pelo terminal",
                "installed by the package manager: update from the terminal",
            ),
        ));
    }
    // Como o "Sair" da bandeja: com sincronização em andamento, pergunta antes.
    // No Flatpak o pacote só é aberto no instalador do sistema; o app não
    // reinicia e não há o que interromper.
    let vai_reiniciar = !autostart::in_flatpak();
    if vai_reiniciar
        && !state.pastas_em_andamento().await.is_empty()
        && !interromper.unwrap_or(false)
    {
        return Err(AppError::com_codigo(
            SINCRONIZACAO_ATIVA,
            crate::idioma::texto("há uma sincronização em andamento", "a sync is in progress"),
        ));
    }
    if !url_de_atualizacao_valida(&url) {
        return Err(AppError::new(crate::idioma::texto(
            "endereço de atualização não permitido",
            "update address not allowed",
        )));
    }
    if file_name.is_empty()
        || file_name == "."
        || file_name == ".."
        || file_name.contains(['/', '\\'])
    {
        return Err(AppError::new(crate::idioma::texto(
            "nome de arquivo inválido",
            "invalid file name",
        )));
    }

    if !autostart::in_flatpak() {
        use tauri_plugin_updater::UpdaterExt as _;
        // Com proxy em Ajustes, o updater (que tem o próprio cliente HTTP) o usa.
        let proxy = state.settings.lock().await.proxy.trim().to_string();
        let mut construtor = app.updater_builder();
        if let Some(url) = url_do_proxy(&proxy) {
            construtor = construtor.proxy(url);
        }
        if let Ok(updater) = construtor.build() {
            if let Ok(Some(update)) = updater.check().await {
                // Para as rodadas antes de baixar e instalar: o instalador
                // substitui o app, e um bisync no meio deixaria trava e listas
                // pela metade.
                let anterior = parar_tudo_para_atualizar(&state, false)
                    .await
                    .inspect_err(|_| retomar_o_que_parou(&app, &state))?;
                let falha = |anterior: &PausaAnterior, erro| {
                    anterior.restaurar(&state);
                    retomar_o_que_parou(&app, &state);
                    AppError::new(crate::idioma::escolhe(
                        format!("falha ao instalar atualização: {erro}"),
                        format!("failed to install the update: {erro}"),
                    ))
                };
                // Baixa antes de parar o motor: se o download falhar, ele segue intacto.
                let pacote = match update.download(|_, _| {}, || {}).await {
                    Ok(pacote) => pacote,
                    Err(erro) => return Err(falha(&anterior, erro.to_string())),
                };
                // No Windows o plugin chama `process::exit` depois de abrir o
                // instalador, o que pula o `RunEvent::ExitRequested`: sem parar o
                // rclone aqui, o `rclone.exe` ficaria preso na pasta que o NSIS
                // precisa sobrescrever. Se a instalação falhar, o motor volta
                // sozinho no próximo uso (`Rclone::ensure`).
                state.rclone.stop_gracioso(Duration::from_secs(5)).await;
                if let Err(erro) = update.install(pacote) {
                    return Err(falha(&anterior, erro.to_string()));
                }
                app.restart();
            }
        }
    }

    let cliente = crate::rede::construtor()
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|erro| AppError::new(erro.to_string()))?;

    let resposta = cliente
        .get(&url)
        .header(
            "User-Agent",
            format!("BrisaSync/{}", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
        .map_err(|erro| {
            AppError::new(crate::idioma::escolhe(
                format!("não foi possível baixar a atualização: {erro}"),
                format!("could not download the update: {erro}"),
            ))
        })?;

    if !resposta.status().is_success() {
        return Err(AppError::new(crate::idioma::escolhe(
            format!("falha ao baixar atualização (HTTP {})", resposta.status()),
            format!("failed to download the update (HTTP {})", resposta.status()),
        )));
    }

    let bytes = resposta.bytes().await.map_err(|erro| {
        AppError::new(crate::idioma::escolhe(
            format!("erro ao ler pacote baixado: {erro}"),
            format!("error reading the downloaded package: {erro}"),
        ))
    })?;

    // Caminho alternativo (updater do Tauri indisponível — p.ex. no Flatpak, ou
    // quando o manifesto não respondeu): antes de gravar e abrir o pacote, exigir
    // a mesma assinatura minisign que o updater confere no caminho normal. Sem
    // assinatura válida nada é gravado nem executado.
    verificar_assinatura(&url, &file_name, bytes.as_ref()).await?;

    let pasta = pasta_privada_de_download().map_err(|erro| {
        AppError::new(crate::idioma::escolhe(
            format!("não foi possível criar a pasta do instalador: {erro}"),
            format!("could not create the installer folder: {erro}"),
        ))
    })?;
    let dest = pasta.join(&file_name);
    {
        use std::io::Write as _;
        let erro_ao_salvar = |erro: std::io::Error| {
            AppError::new(crate::idioma::escolhe(
                format!("não foi possível salvar o instalador: {erro}"),
                format!("could not save the installer: {erro}"),
            ))
        };
        // `create_new`: nunca reaproveita nem segue um arquivo que já exista.
        let mut arquivo = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
            .map_err(erro_ao_salvar)?;
        arquivo.write_all(&bytes).map_err(erro_ao_salvar)?;
    }

    #[cfg(unix)]
    if file_name.ends_with(".AppImage") {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
    }

    let dest_str = dest.to_string_lossy().to_string();

    #[cfg(target_os = "windows")]
    {
        // O instalador fecha o app: as rodadas param antes, não no meio.
        let anterior = parar_tudo_para_atualizar(&state, false)
            .await
            .inspect_err(|_| retomar_o_que_parou(&app, &state))?;
        // O rclone.exe preso na pasta de instalação impediria o NSIS de sobrescrevê-lo.
        state.rclone.stop_gracioso(Duration::from_secs(5)).await;
        std::process::Command::new(&dest).spawn().map_err(|erro| {
            anterior.restaurar(&state);
            retomar_o_que_parou(&app, &state);
            AppError::new(crate::idioma::escolhe(
                format!("não foi possível abrir o instalador: {erro}"),
                format!("could not open the installer: {erro}"),
            ))
        })?;
        app.exit(0);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        abrir_endereco(&dest_str).map_err(|erro| {
            AppError::new(crate::idioma::escolhe(
                format!("não foi possível abrir o pacote: {erro}"),
                format!("could not open the package: {erro}"),
            ))
        })?;
    }

    Ok(dest_str)
}

/// Versão nova que a procura automática já achou (ou nada). A interface pede
/// ao abrir, porque o evento `update://available` pode ter saído antes.
#[tauri::command]
pub async fn pending_update(state: State<'_, AppState>) -> AppResult<Option<UpdateInfo>> {
    Ok(state.atualizacao.lock().await.clone())
}

/// Abre um endereço no navegador (o `xdg-open` também serve para URLs).
#[tauri::command]
pub fn open_url(url: String) -> AppResult<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(AppError::new(crate::idioma::texto(
            "só abro endereços http(s)",
            "only http(s) addresses can be opened",
        )));
    }
    abrir_endereco(&url).map_err(|erro| {
        AppError::new(crate::idioma::escolhe(
            format!("não foi possível abrir {url}: {erro}"),
            format!("could not open {url}: {erro}"),
        ))
    })?;
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod testes_abertura {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let pasta =
            std::env::temp_dir().join(format!("brisasync-abrir-{}-{nome}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        pasta
    }

    /// Grava um `xdg-open` de mentira. Os testes rodam em paralelo: um `fork`
    /// de outro teste pode herdar o arquivo ainda aberto para escrita ("Text
    /// file busy"), então só devolve depois de conseguir executá-lo.
    fn programa(pasta: &Path, corpo: &str) -> PathBuf {
        let caminho = pasta.join("xdg-open");
        std::fs::write(
            &caminho,
            format!("#!/bin/sh\n[ \"$1\" = --pronto ] && exit 0\n{corpo}\n"),
        )
        .unwrap();
        std::fs::set_permissions(&caminho, std::fs::Permissions::from_mode(0o755)).unwrap();
        while std::process::Command::new(&caminho)
            .arg("--pronto")
            .status()
            .is_err()
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        caminho
    }

    const URL: &str = "https://exemplo.invalid/?state=segredo";

    #[tokio::test]
    async fn programa_ausente_falha_na_hora() {
        let pasta = pasta_de_teste("ausente-falha-na-hora");
        assert!(acompanhar_com(&pasta.join("nao-existe"), URL, PRAZO_DA_ABERTURA).is_err());
    }

    #[tokio::test]
    async fn programa_que_termina_com_erro_nao_abriu() {
        let pasta = pasta_de_teste("que-termina-com-erro-nao-abriu");
        let falho = programa(&pasta, "exit 3");
        let abertura = acompanhar_com(&falho, URL, PRAZO_DA_ABERTURA).unwrap();
        assert!(!abertura.abriu().await);
    }

    #[tokio::test]
    async fn programa_que_termina_bem_abriu() {
        let pasta = pasta_de_teste("que-termina-bem-abriu");
        let bom = programa(&pasta, "exit 0");
        let abertura = acompanhar_com(&bom, URL, PRAZO_DA_ABERTURA).unwrap();
        assert!(abertura.abriu().await);
    }

    #[tokio::test]
    async fn programa_que_segue_aberto_abriu() {
        let pasta = pasta_de_teste("que-segue-aberto-abriu");
        let vivo = programa(&pasta, "exec sleep 2");
        let abertura = acompanhar_com(&vivo, URL, Duration::from_millis(200)).unwrap();
        assert!(abertura.abriu().await);
    }

    /// O `xdg-open` que falha costuma repetir o endereço na saída de erro, que
    /// cairia no log do app com o `state` junto.
    #[tokio::test]
    async fn saida_do_programa_e_descartada() {
        let pasta = pasta_de_teste("do-programa-e-descartada");
        let conferidor = programa(
            &pasta,
            "[ \"$(readlink /proc/$$/fd/1)\" = /dev/null ] && \
             [ \"$(readlink /proc/$$/fd/2)\" = /dev/null ]",
        );
        // `$$` é o shell do script, mesmo dentro de `$(…)`.
        let abertura = acompanhar_com(&conferidor, URL, PRAZO_DA_ABERTURA).unwrap();
        assert!(abertura.abriu().await);
    }

    #[tokio::test]
    async fn processo_encerrado_nao_fica_zumbi() {
        let pasta = pasta_de_teste("encerrado-nao-fica-zumbi");
        let anotado = &pasta.join("pid");
        let falho = programa(
            &pasta,
            &format!("echo $$ > '{}'\nexit 1", anotado.display()),
        );
        let abertura = acompanhar_com(&falho, URL, PRAZO_DA_ABERTURA).unwrap();
        assert!(!abertura.abriu().await);
        let pid = std::fs::read_to_string(anotado).unwrap();
        assert!(!Path::new(&format!("/proc/{}", pid.trim())).exists());
    }
}

#[cfg(test)]
mod testes_limites {
    use super::*;

    #[test]
    fn proxy_so_reinicia_sem_tarefas_pendentes() {
        assert!(reiniciar_por_proxy(true, 0));
        assert!(!reiniciar_por_proxy(true, 1));
        assert!(!reiniciar_por_proxy(false, 0));
    }

    #[test]
    fn limite_de_exclusoes_so_aceita_as_opcoes_da_tela() {
        let atual = Settings::default();
        let com = |max_exclusoes| Settings {
            max_exclusoes,
            ..Settings::default()
        };
        for valor in [0, 100, 500, 1000] {
            assert!(validar_limites(&atual, &com(valor)).is_ok(), "{valor}");
        }
        for valor in [1, 999, u64::MAX] {
            assert!(validar_limites(&atual, &com(valor)).is_err(), "{valor}");
        }
        // Um valor já gravado não impede de salvar os outros ajustes.
        assert!(validar_limites(&com(7), &com(7)).is_ok());
    }

    #[test]
    fn horario_e_bateria_impossiveis_sao_recusados() {
        let atual = Settings::default();
        let com = |janela_inicio, janela_fim, pausar_na_bateria| Settings {
            janela_inicio,
            janela_fim,
            pausar_na_bateria,
            ..Settings::default()
        };
        for novo in [
            com(Some(1320), Some(360), Some(30)),
            com(Some(480), Some(480), None),
            com(None, None, Some(100)),
        ] {
            assert!(validar_limites(&atual, &novo).is_ok(), "{novo:?}");
        }
        for novo in [
            com(Some(1440), Some(0), None),
            com(Some(0), Some(u16::MAX), None),
            com(Some(0), None, None),
            com(None, None, Some(0)),
            com(None, None, Some(101)),
        ] {
            assert!(validar_limites(&atual, &novo).is_err(), "{novo:?}");
            // Um valor já gravado não impede de salvar os outros ajustes.
            assert!(validar_limites(&novo, &novo).is_ok(), "{novo:?}");
        }
    }

    #[test]
    fn limite_antigo_invalido_nao_trava_outros_ajustes() {
        let atual = Settings {
            bandwidth_up: "5 MB/s".into(),
            ..Default::default()
        };
        let mut novo = atual.clone();
        novo.auto_retry = !novo.auto_retry;
        assert!(validar_limites(&atual, &novo).is_ok());
        novo.bandwidth_up = "abc".into();
        assert!(validar_limites(&atual, &novo).is_err());
        novo.bandwidth_up = "5M".into();
        novo.bandwidth_down = "x y".into();
        assert!(validar_limites(&atual, &novo).is_err());
        novo.bandwidth_down = "".into();
        assert!(validar_limites(&atual, &novo).is_ok());
    }
}

#[cfg(test)]
mod testes_atualizador {
    use super::*;

    #[test]
    fn url_de_atualizacao_e_estrita() {
        assert!(url_de_atualizacao_valida(
            "https://github.com/fabio-agreles/BrisaSync/releases/download/v1.2.0/a.deb"
        ));
        assert!(url_de_atualizacao_valida(
            "https://github.com/fabio-agreles/BrisaSync/releases/download/v1.2.0/a.deb.sig"
        ));
        // `..` é normalizado pelo parser antes da checagem do caminho.
        assert!(!url_de_atualizacao_valida(
            "https://github.com/fabio-agreles/BrisaSync/../../outro/x/releases/download/a.deb"
        ));
        assert!(!url_de_atualizacao_valida(
            "https://github.com/fabio-agreles/BrisaSync/releases/download/../../../../outro/a.deb"
        ));
        assert!(!url_de_atualizacao_valida(
            "https://objects.githubusercontent.com/x"
        ));
        assert!(!url_de_atualizacao_valida(
            "http://github.com/fabio-agreles/BrisaSync/releases/download/v1/a.deb"
        ));
        // Host enganoso (usuário@host) e subdomínio.
        assert!(!url_de_atualizacao_valida(
            "https://github.com@evil.com/fabio-agreles/BrisaSync/releases/download/v1/a.deb"
        ));
        assert!(!url_de_atualizacao_valida(
            "https://evil.github.com/fabio-agreles/BrisaSync/releases/download/v1/a.deb"
        ));
        assert!(!url_de_atualizacao_valida("lixo"));
    }

    #[test]
    fn comentario_confere_amarra_o_nome_do_pacote() {
        assert!(comentario_confere(
            "timestamp:1 file:BrisaSync_1.2.0_amd64.deb",
            "BrisaSync_1.2.0_amd64.deb"
        ));
        assert!(comentario_confere(
            "timestamp:1\tfile:BrisaSync_1.2.0_amd64.deb",
            "BrisaSync_1.2.0_amd64.deb"
        ));
        assert!(!comentario_confere(
            "timestamp:1 file:BrisaSync_1.1.0_amd64.deb",
            "BrisaSync_1.2.0_amd64.deb"
        ));
        assert!(!comentario_confere(
            "timestamp:1 file:BrisaSync_1.2.0_amd64.deb.old",
            "BrisaSync_1.2.0_amd64.deb"
        ));
        assert!(!comentario_confere("timestamp:1", "a.deb"));
        assert!(!comentario_confere("", ""));
    }

    #[test]
    fn pasta_privada_e_unica_e_so_do_dono() {
        let (a, b) = (
            pasta_privada_de_download().unwrap(),
            pasta_privada_de_download().unwrap(),
        );
        assert_ne!(a, b);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let modo = std::fs::metadata(&a).unwrap().permissions().mode() & 0o777;
            assert_eq!(modo, 0o700);
        }
        let _ = std::fs::remove_dir(&a);
        let _ = std::fs::remove_dir(&b);
    }

    /// Corpo exato do `.sig` publicado na v1.2.0-beta.3 (base64 do texto minisign).
    const SIG_REAL: &str =
        "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTa09uMnp2UHNKWXA0VlR5Ym1nZFRzQ2RzSklGWkN5OXlhcXhlR05pRm5kQjNVQ1BMdWYyd0dsNFFSRTlMZXFUd3NmUi9XWkd3ZElYdysveVlKdE51aTdtSm1SK1gxZXdvPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk1OTkzMTc4CWZpbGU6QnJpc2FTeW5jXzEuMi4wLWJldGEuM19hbWQ2NC5BcHBJbWFnZQl2ZXJzaW9uOjEuMi4wLWJldGEuMwpsMTNIZ1FjVXE1dURCWHJ4UnQ4eHdYb2ZnejFWaG9OQjFYMHR2dCtXRmVtNnVaRnh6WVlONzBiRXIwY3RxdWVwaFJIVUF0a1grZ2R4YWRnNDZPeHZBZz09Cg==";

    #[test]
    fn assinatura_publicada_em_base64_e_decodificada() {
        let texto = decodificar_assinatura(SIG_REAL).unwrap();
        assert!(texto.starts_with("untrusted comment:"));
        let assinatura = minisign_verify::Signature::decode(&texto).unwrap();
        let comentario = assinatura.trusted_comment();
        assert!(comentario_confere(
            comentario,
            "BrisaSync_1.2.0-beta.3_amd64.AppImage"
        ));
        assert!(!comentario_confere(
            comentario,
            "BrisaSync_1.2.0-beta.2_amd64.AppImage"
        ));
        assert!(versao_do_comentario_e_nova(comentario, "1.2.0-beta.2"));
        assert!(!versao_do_comentario_e_nova(comentario, "1.2.0-beta.3"));
    }

    #[test]
    fn decodificar_assinatura_tolera_espacos_texto_puro_e_rejeita_lixo() {
        let com_quebras = format!("{}\n  {}\r\n", &SIG_REAL[..10], &SIG_REAL[10..]);
        assert_eq!(
            decodificar_assinatura(&com_quebras).unwrap(),
            decodificar_assinatura(SIG_REAL).unwrap()
        );
        assert_eq!(decodificar_assinatura("YQ==").unwrap(), "a");
        assert_eq!(decodificar_assinatura("YWI=").unwrap(), "ab");
        assert_eq!(decodificar_assinatura("YWJj").unwrap(), "abc");
        assert_eq!(decodificar_assinatura("YWJj\n").unwrap(), "abc");
        assert_eq!(
            decodificar_assinatura("untrusted comment: x\nAAA").unwrap(),
            "untrusted comment: x\nAAA"
        );
        assert!(decodificar_assinatura("@@@@").is_err());
        assert!(decodificar_assinatura("YWJ").is_err());
        assert!(decodificar_assinatura("YQ=a").is_err());
        assert!(decodificar_assinatura("/w==").is_err()); // bytes que não são UTF-8
    }

    #[test]
    fn versao_assinada_precisa_ser_mais_nova_que_a_instalada() {
        assert!(versao_do_comentario_e_nova(
            "timestamp:1\tfile:a\tversion:1.3.0",
            "1.2.0"
        ));
        assert!(!versao_do_comentario_e_nova(
            "timestamp:1 file:a version:1.2.0",
            "1.2.0"
        ));
        assert!(!versao_do_comentario_e_nova(
            "timestamp:1 file:a version:1.1.0",
            "1.2.0"
        ));
        assert!(!versao_do_comentario_e_nova("timestamp:1 file:a", "1.2.0"));
        assert!(!versao_do_comentario_e_nova(
            "timestamp:1 file:a version:",
            "1.2.0"
        ));
    }

    #[test]
    fn url_com_consulta_ou_fragmento_e_recusada() {
        let base = "https://github.com/fabio-agreles/BrisaSync/releases/download/v1/a.deb";
        assert!(url_de_atualizacao_valida(base));
        assert!(!url_de_atualizacao_valida(&format!("{base}?x=1")));
        assert!(!url_de_atualizacao_valida(&format!("{base}#frag")));
    }
}

#[cfg(test)]
mod testes_verificacao {
    use super::erro_http_da_atualizacao;

    #[test]
    fn erro_http_nao_vira_versao_em_dia() {
        for status in [403, 429, 503, 404] {
            let erro = erro_http_da_atualizacao(status);
            assert_eq!(erro.code.as_deref(), Some("atualizacao_indisponivel"));
            assert!(erro.message.contains(&status.to_string()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        comando_de_atualizacao, conferir_novos_ajustes, gravar_ajustes, instalacao_em, mascarar,
        mesclar_segredos, regras_recusadas, url_do_proxy, Instalacao,
    };
    use crate::models::Settings;
    use serde_json::json;
    use std::path::Path;
    use tauri::utils::config::BundleType;

    #[test]
    fn instalacao_por_pacote_reconhecida() {
        let base = std::env::temp_dir().join(format!("brisasync-inst-{}", std::process::id()));
        let db = base.join("db");
        let vazio = base.join("vazio");
        std::fs::create_dir_all(db.join("brisasync-1.2.0rc1-1")).unwrap();
        std::fs::create_dir_all(&vazio).unwrap();
        let exe = Path::new("/usr/bin/brisasync");
        assert_eq!(
            instalacao_em(&db, exe, Some(BundleType::Deb)),
            Instalacao::Pacman
        );
        assert_eq!(
            instalacao_em(&vazio, exe, Some(BundleType::Rpm)),
            Instalacao::Rpm
        );
        assert_eq!(
            instalacao_em(
                &db,
                Path::new("/home/x/BrisaSync.AppImage"),
                Some(BundleType::AppImage)
            ),
            Instalacao::Outra
        );
        assert_eq!(
            instalacao_em(&vazio, exe, Some(BundleType::Deb)),
            Instalacao::Outra
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn comando_do_terminal_por_formato() {
        let assets = json!([
            {"name":"BrisaSync_1.2.0-rc.4_amd64.deb","browser_download_url":"https://github.com/x/a.deb"},
            {"name":"BrisaSync-1.2.0-0.rc.4.x86_64.rpm","browser_download_url":"https://github.com/x/b.rpm"},
            {"name":"brisasync-1.2.0rc4-1-x86_64.pkg.tar.zst","browser_download_url":"https://github.com/x/c.zst"}]);
        let a = assets.as_array().unwrap();
        assert_eq!(
            comando_de_atualizacao(Instalacao::Pacman, a).as_deref(),
            Some(
                "cd /tmp && curl -fL -o brisasync-1.2.0rc4-1-x86_64.pkg.tar.zst \
                 https://github.com/x/c.zst && sudo pacman -U ./brisasync-1.2.0rc4-1-x86_64.pkg.tar.zst"
            )
        );
        assert_eq!(
            comando_de_atualizacao(Instalacao::Rpm, a).as_deref(),
            Some(
                "cd /tmp && curl -fL -o BrisaSync-1.2.0-0.rc.4.x86_64.rpm \
                 https://github.com/x/b.rpm && sudo dnf install ./BrisaSync-1.2.0-0.rc.4.x86_64.rpm"
            )
        );
        // Nada que o shell interprete passa para o comando.
        let ruim =
            json!([{"name":"x;rm -rf ~.rpm","browser_download_url":"https://github.com/x/b.rpm"}]);
        assert_eq!(
            comando_de_atualizacao(Instalacao::Rpm, ruim.as_array().unwrap()),
            None
        );
        assert_eq!(comando_de_atualizacao(Instalacao::Outra, a), None);
        assert_eq!(comando_de_atualizacao(Instalacao::Pacman, &[]), None);
    }

    #[test]
    fn segredos_mascarados() {
        let ajustes = Settings {
            drive_client_secret: "gs".into(),
            dropbox_client_secret: "ds".into(),
            ..Settings::default()
        };
        let visto = mascarar(&ajustes);
        assert!(visto.drive_client_secret.is_empty());
        assert!(visto.dropbox_client_secret.is_empty());
        assert!(visto.drive_secret_salvo && visto.dropbox_secret_salvo);
        // O JSON que vai ao webview não carrega o segredo.
        let json = serde_json::to_string(&visto).unwrap();
        assert!(!json.contains("\"gs\"") && !json.contains("\"ds\""));
        assert!(json.contains("driveSecretSalvo\":true"));
        assert!(json.contains("dropboxSecretSalvo\":true"));

        // Vazio com a flag ligada: mantém o gravado.
        let mut novo = visto.clone();
        mesclar_segredos(&mut novo, &ajustes).unwrap();
        assert_eq!(novo.drive_client_secret, "gs");
        assert_eq!(novo.dropbox_client_secret, "ds");

        // Flag desligada: a pessoa apagou o segredo.
        let mut novo = visto.clone();
        novo.drive_secret_salvo = false;
        novo.dropbox_secret_salvo = false;
        mesclar_segredos(&mut novo, &ajustes).unwrap();
        assert!(novo.drive_client_secret.is_empty());
        assert!(novo.dropbox_client_secret.is_empty());

        // Segredo novo digitado vale, com ou sem flag.
        let mut novo = visto.clone();
        novo.drive_client_secret = "outro".into();
        mesclar_segredos(&mut novo, &ajustes).unwrap();
        assert_eq!(novo.drive_client_secret, "outro");
    }

    #[test]
    fn trocar_client_id_sem_secret_recusa() {
        let gravado = Settings {
            drive_client_id: "a.apps.googleusercontent.com".into(),
            drive_client_secret: "s".into(),
            dropbox_client_id: "ka".into(),
            dropbox_client_secret: "ks".into(),
            ..Settings::default()
        };
        // Drive: id trocado sem o secret novo não herda o secret antigo.
        let mut novo = mascarar(&gravado);
        novo.drive_client_id = "b.apps.googleusercontent.com".into();
        let erro = mesclar_segredos(&mut novo, &gravado).unwrap_err();
        assert_eq!(erro.code.as_deref(), Some("secret_obrigatorio"));
        // Mesmo id (com espaços à volta): mantém o secret gravado.
        let mut igual = mascarar(&gravado);
        igual.drive_client_id = " a.apps.googleusercontent.com ".into();
        mesclar_segredos(&mut igual, &gravado).unwrap();
        assert_eq!(igual.drive_client_secret, "s");

        // Dropbox: mesma regra para o app key.
        let mut novo = mascarar(&gravado);
        novo.dropbox_client_id = "outra".into();
        let erro = mesclar_segredos(&mut novo, &gravado).unwrap_err();
        assert_eq!(erro.code.as_deref(), Some("secret_obrigatorio"));
        let mut igual = mascarar(&gravado);
        mesclar_segredos(&mut igual, &gravado).unwrap();
        assert_eq!(igual.dropbox_client_secret, "ks");
    }

    #[test]
    fn regras_invalidas_nao_salvam() {
        let ruim = Settings {
            ignore_rules: vec!["[".into()],
            ..Settings::default()
        };
        assert!(conferir_novos_ajustes(&Settings::default(), &ruim).is_err());
        assert!(conferir_novos_ajustes(&ruim, &Settings::default()).is_ok());
    }

    /// Com regras antigas ruins gravadas, a pessoa apaga uma por vez: nenhuma
    /// pode impedir de tirar a outra, nem de mudar o resto da lista.
    #[tokio::test]
    async fn regra_antiga_ruim_nao_tranca_a_lista() {
        let (state, dir) = estado_de_teste("regras-antigas");
        let gravar = |regras: &[&str]| {
            let regras: Vec<String> = regras.iter().map(|r| r.to_string()).collect();
            gravar_ajustes(&state, |atual| {
                Ok(Settings {
                    ignore_rules: regras,
                    ..atual.clone()
                })
            })
        };
        let ruim = "C:\\pasta\\*.x";
        state.settings.lock().await.ignore_rules =
            ["*.tmp", "***", ruim, "[!a]*"].map(String::from).to_vec();
        assert_eq!(
            regras_recusadas(&*state.settings.lock().await),
            ["***", ruim]
        );

        gravar(&[ruim, "*.tmp", "***", "[!a]*"]).await.unwrap();
        gravar(&[ruim, "*.tmp", "***", "[!a]*", "*.iso"])
            .await
            .unwrap();
        // Uma nova ruim continua recusada, e nada muda.
        assert!(gravar(&[ruim, "***", "[z-a]"]).await.is_err());
        assert!(gravar(&[ruim, "***", "[!b]*"]).await.is_err());
        assert_eq!(state.settings.lock().await.ignore_rules.len(), 5);
        gravar(&[ruim, "*.tmp", "[!a]*", "*.iso"]).await.unwrap();
        gravar(&["*.tmp", "[!a]*", "*.iso"]).await.unwrap();
        assert!(regras_recusadas(&*state.settings.lock().await).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_antigo_com_campos_removidos_ainda_le() {
        let antigo =
            r#"{"theme":"dark","docsConversion":true,"symlinks":true,"driveClientSecret":"x"}"#;
        let ajustes: Settings = serde_json::from_str(antigo).expect("json antigo");
        assert_eq!(ajustes.theme, "dark");
        assert_eq!(ajustes.drive_client_secret, "x");
        assert!(!ajustes.drive_secret_salvo && !ajustes.dropbox_secret_salvo);
    }

    #[test]
    fn proxy_do_updater() {
        assert_eq!(
            url_do_proxy("host:3128").map(|u| u.to_string()),
            Some("http://host:3128/".to_string())
        );
        assert!(url_do_proxy("").is_none());
        assert!(url_do_proxy("   ").is_none());
        assert!(url_do_proxy("http://[").is_none());
        let u = url_do_proxy("http://user:pw@h:1").expect("url");
        assert_eq!(u.username(), "user");
        assert_eq!(u.password(), Some("pw"));
        assert_eq!(u.host_str(), Some("h"));
    }

    fn estado_de_teste(nome: &str) -> (crate::state::AppState, std::path::PathBuf) {
        let carimbo = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|tempo| tempo.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "brisasync-teste-{nome}-{}-{carimbo}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        (crate::state::AppState::load(dir.clone()), dir)
    }

    #[tokio::test]
    async fn atualizar_zera_o_prazo_da_pausa_temporizada() {
        use std::sync::atomic::Ordering;
        let (state, dir) = estado_de_teste("atualizar-prazo");
        let prazo = crate::models::now_ms() + 60_000;
        state.paused.store(true, Ordering::SeqCst);
        state.pause_until.store(prazo, Ordering::SeqCst);
        let anterior = super::parar_tudo_para_atualizar(&state, false)
            .await
            .unwrap();
        assert!(state.paused.load(Ordering::SeqCst));
        assert_eq!(state.pause_until.load(Ordering::SeqCst), 0);
        assert!(state.em_manutencao.load(Ordering::SeqCst));
        anterior.restaurar(&state);
        assert!(state.paused.load(Ordering::SeqCst));
        assert_eq!(state.pause_until.load(Ordering::SeqCst), prazo);
        assert!(!state.em_manutencao.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn atualizacao_recusa_com_transferencia_e_transferencia_nova_recusa_na_manutencao() {
        use std::sync::atomic::Ordering;
        let (state, dir) = estado_de_teste("atualizar-transferencia");
        let envio = crate::state::Transferencia::comecar(&state).await.unwrap();
        assert!(super::parar_tudo_para_atualizar(&state, false)
            .await
            .is_err());
        // Recusada: tudo volta ao estado anterior.
        assert!(!state.paused.load(Ordering::SeqCst));
        assert!(!state.em_manutencao.load(Ordering::SeqCst));
        drop(envio);
        assert_eq!(state.transferencias.load(Ordering::SeqCst), 0);
        let anterior = super::parar_tudo_para_atualizar(&state, false)
            .await
            .unwrap();
        // Em manutenção, nenhuma transferência começa (e a contagem não vaza).
        assert!(crate::state::Transferencia::comecar(&state).await.is_err());
        assert_eq!(state.transferencias.load(Ordering::SeqCst), 0);
        anterior.restaurar(&state);
        assert!(crate::state::Transferencia::comecar(&state).await.is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn manutencao_e_exclusiva_e_a_saida_tem_precedencia() {
        use std::sync::atomic::Ordering;
        let (state, dir) = estado_de_teste("manutencao-exclusiva");
        let primeira = super::parar_tudo_para_atualizar(&state, false)
            .await
            .unwrap();
        // Segunda atualização concorrente: recusada, sem mexer no estado.
        assert!(super::parar_tudo_para_atualizar(&state, false)
            .await
            .is_err());
        assert!(state.em_manutencao.load(Ordering::SeqCst));
        // A saída começa e a primeira atualização falha: nada volta a rodar.
        state.saindo.store(true, Ordering::SeqCst);
        primeira.restaurar(&state);
        assert!(state.em_manutencao.load(Ordering::SeqCst));
        assert!(state.paused.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn restaurar_desfaz_a_pausa_que_nao_existia() {
        use std::sync::atomic::Ordering;
        let (state, dir) = estado_de_teste("restaurar-pausa");
        let anterior = super::parar_tudo_para_atualizar(&state, false)
            .await
            .unwrap();
        assert!(state.paused.load(Ordering::SeqCst));
        anterior.restaurar(&state);
        assert!(!state.paused.load(Ordering::SeqCst));
        assert_eq!(state.pause_until.load(Ordering::SeqCst), 0);
        assert!(!state.em_manutencao.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod testes_de_revelar {
    use super::alvo_de_revelar;

    #[test]
    fn revelar_so_aceita_pasta() {
        let arquivo = std::env::temp_dir().join("brisasync-revelar.txt");
        std::fs::write(&arquivo, b"x").unwrap();
        assert!(alvo_de_revelar(arquivo.to_str().unwrap()).is_err());
        assert!(alvo_de_revelar(std::env::temp_dir().to_str().unwrap()).is_ok());
        assert!(alvo_de_revelar("tmp").is_err());
        let _ = std::fs::remove_file(&arquivo);
    }
}

use crate::error::{AppError, AppResult};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, ChildStderr, Command},
    sync::{oneshot, Mutex},
    time::sleep,
};

struct Daemon {
    child: Child,
    port: u16,
    /// Usuário e senha do painel RC (HTTP Basic), sorteados nesta execução.
    usuario: String,
    senha: String,
    /// Proxy com que o processo foi iniciado (vai por variável de ambiente, então
    /// só muda reiniciando).
    proxy: String,
}

impl Daemon {
    fn credenciais(&self) -> (String, String) {
        (self.usuario.clone(), self.senha.clone())
    }
}

/// Sorteia usuário e senha do painel RC.
///
/// O daemon escuta em `127.0.0.1`, mas isso não isola nada: em máquina
/// multiusuário qualquer processo local alcança a porta — e `config/dump`
/// devolve os tokens OAuth em texto puro. Sem autenticação (`--rc-no-auth`), um
/// `curl` de outro usuário leria as credenciais das contas. Agora cada execução
/// sorteia uma senha nova (48 caracteres hex de 24 bytes do gerador do sistema),
/// que só vive na memória deste processo.
fn credenciais() -> AppResult<(String, String)> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|error| {
        AppError::new(crate::idioma::escolhe(
            format!("não foi possível sortear a senha do motor de sincronização: {error}"),
            format!("could not generate the sync engine password: {error}"),
        ))
    })?;
    let senha = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(("brisasync".to_string(), senha))
}

/// Nome do executável do rclone. No Windows o sufixo `.exe` faz parte do nome —
/// sem ele o `Command::new` não encontra o binário embutido no pacote.
#[cfg(windows)]
const RCLONE: &str = "rclone.exe";
#[cfg(not(windows))]
const RCLONE: &str = "rclone";

/// `CREATE_NO_WINDOW`: o rclone é um processo de linha de comando; sem a flag o
/// Windows abriria uma janela de console preta piscando a cada sincronização.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Esconde a janela de console do subprocesso no Windows.
///
/// O `rclone.exe` é um programa de console: todo `Command::new` no Windows
/// **abre uma janela preta** por um instante, mesmo quando a saída é capturada
/// com `.output()`. Isso rendeu reclamação real — "ficam piscando umas janelas
/// do MS-DOS, inclusive ao navegar pelo programa", porque `list_accounts_inner`
/// (`config dump`) roda a cada tela que lista contas e `version()` roda no
/// status do motor. A flag foi aplicada no daemon e ficou faltando no resto.
///
/// No Linux/macOS não existe janela a esconder: os métodos viram no-op, então o
/// mesmo código de chamada serve para os três sistemas.
pub trait SemConsole {
    fn sem_console(&mut self) -> &mut Self;
}

#[cfg(windows)]
impl SemConsole for Command {
    fn sem_console(&mut self) -> &mut Self {
        self.creation_flags(CREATE_NO_WINDOW)
    }
}

#[cfg(windows)]
impl SemConsole for std::process::Command {
    fn sem_console(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt as _;
        self.creation_flags(CREATE_NO_WINDOW)
    }
}

#[cfg(not(windows))]
impl SemConsole for Command {
    fn sem_console(&mut self) -> &mut Self {
        self
    }
}

#[cfg(not(windows))]
impl SemConsole for std::process::Command {
    fn sem_console(&mut self) -> &mut Self {
        self
    }
}

#[derive(Clone)]
pub struct Rclone {
    inner: Arc<Inner>,
}

struct Inner {
    daemon: Mutex<Option<Daemon>>,
    client: reqwest::Client,
    proxy: std::sync::Mutex<String>,
    /// Quantos daemons já subiram nesta execução. Quem guarda estado ligado a um
    /// daemon (jobs, conexões) compara a geração para saber se ele foi trocado.
    geracao: AtomicU64,
    /// O app está saindo: nenhum daemon novo sobe, e a subida em curso (que
    /// segura a trava do daemon por até ~20 s) é interrompida pelo `fim`.
    encerrando: AtomicBool,
    /// Espelho de `daemon.is_some()` que se lê sem a trava (a subida a segura
    /// por até ~20 s). Só serve a exibição; quem decide algo usa `is_running`.
    rodando: AtomicBool,
    fim: tokio::sync::Notify,
    /// Onde o motor em uso fica anotado (ver `motor_orfao`).
    registro: Option<PathBuf>,
    /// Motores de antes que talvez ainda estejam vivos.
    duvidas: std::sync::Mutex<Vec<crate::motor_orfao::Registro>>,
    /// Quando se tentou encerrar um deles pela última vez.
    tentou_encerrar: std::sync::Mutex<Option<std::time::Instant>>,
    repetidos: Repetidos,
}

/// O que o log do motor disse ter deixado de fora por haver outro com o mesmo nome:
/// quando (epoch ms) e qual. Só os últimos.
type Repetidos = Arc<std::sync::Mutex<VecDeque<(u64, String)>>>;
const LIMITE_DE_REPETIDOS: usize = 500;

impl Rclone {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::montar(None)
    }

    /// O motor do app: anotado em `registro`, para a execução seguinte encerrar
    /// o que sobrar dele.
    pub fn com_registro(registro: PathBuf) -> Self {
        Self::montar(Some(registro))
    }

    fn montar(registro: Option<PathBuf>) -> Self {
        let client = reqwest::Client::builder()
            // O daemon é sempre loopback: nunca deve passar por um proxy do ambiente.
            .no_proxy()
            .build()
            .expect("cliente HTTP local");
        Self {
            inner: Arc::new(Inner {
                daemon: Mutex::new(None),
                client,
                proxy: std::sync::Mutex::new(String::new()),
                encerrando: AtomicBool::new(false),
                rodando: AtomicBool::new(false),
                fim: tokio::sync::Notify::new(),
                geracao: AtomicU64::new(0),
                registro,
                duvidas: Default::default(),
                tentou_encerrar: Default::default(),
                repetidos: Default::default(),
            }),
        }
    }

    /// Os nomes que o motor deixou de fora desde `desde` por haver outro igual (ver
    /// `repetido_na_origem`). O log é um só: podem ser de outra cópia.
    pub fn repetidos_desde(&self, desde: u64) -> Vec<String> {
        let repetidos = self.inner.repetidos.lock();
        let repetidos = repetidos.unwrap_or_else(|e| e.into_inner());
        let mut nomes: Vec<String> = Vec::new();
        for (_, nome) in repetidos.iter().filter(|(quando, _)| *quando >= desde) {
            if !nomes.contains(nome) {
                nomes.push(nome.clone());
            }
        }
        nomes
    }

    #[cfg(test)]
    pub fn anotar_repetido(&self, quando: u64, nome: &str) {
        let mut repetidos = self.inner.repetidos.lock().unwrap();
        repetidos.push_back((quando, nome.to_string()));
    }

    /// Atualiza o proxy usado pelo daemon `rclone rcd`. Devolve `true` se o valor mudou.
    pub fn set_proxy(&self, proxy: &str) -> bool {
        let normalized = proxy.trim().to_string();
        // Os pedidos HTTP do próprio app seguem o mesmo proxy (ver `rede`).
        crate::rede::definir_proxy(&normalized);
        let mut guard = self.inner.proxy.lock().expect("proxy mutex");
        if *guard == normalized {
            return false;
        }
        *guard = normalized;
        true
    }

    fn current_proxy(&self) -> String {
        self.inner.proxy.lock().expect("proxy mutex").clone()
    }

    /// Verifica se o candidato é um executável válido e seguro (arquivo regular,
    /// não vazio e, no Unix, executável e não gravável por estranhos — ver
    /// `permissoes_seguras`).
    fn is_valid_binary(candidate: &Path) -> bool {
        let Ok(meta) = std::fs::metadata(candidate) else {
            return false;
        };
        if !meta.is_file() || meta.len() == 0 {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            if !permissoes_seguras(meta.mode(), meta.gid(), gid_do_usuario()) {
                return false;
            }
        }
        true
    }

    /// Localiza o rclone: variável de ambiente, cópia embutida no pacote, PATH e
    /// caminhos do Flatpak/usuário.
    pub fn find_binary() -> Option<PathBuf> {
        if let Ok(configured) = std::env::var("BRISASYNC_RCLONE") {
            let candidate = PathBuf::from(configured);
            if Self::is_valid_binary(&candidate) {
                return Some(candidate);
            }
        }

        let mut candidates: Vec<PathBuf> = Vec::new();
        // Cópia embutida: ao lado do executável (sidecar) ou em lib/<produto>
        // (resources do .deb/AppImage). É o caminho preferido: não depende do sistema.
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join(RCLONE));
                // `resources` em lista (o que o pacote do Windows usa) mantém a
                // pasta de origem ao lado do executável.
                candidates.push(dir.join("resources").join(RCLONE));
                if let Some(prefix) = dir.parent() {
                    for product in ["BrisaSync", "brisasync"] {
                        candidates.push(prefix.join("lib").join(product).join(RCLONE));
                    }
                }
            }
        }
        if let Some(path) = std::env::var_os("PATH") {
            candidates.extend(std::env::split_paths(&path).map(|dir| dir.join(RCLONE)));
        }
        #[cfg(unix)]
        {
            candidates.push(PathBuf::from("/app/bin/rclone"));
            candidates.push(PathBuf::from("/usr/bin/rclone"));
            candidates.push(PathBuf::from("/usr/local/bin/rclone"));
            if let Some(home) = std::env::var_os("HOME") {
                candidates.push(PathBuf::from(home).join(".local/bin/rclone"));
            }
        }
        #[cfg(windows)]
        {
            // O instalador do Windows põe o `rclone.exe` ao lado do `BrisaSync.exe`
            // (resources do NSIS).
            if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                for produto in ["BrisaSync"] {
                    candidates.push(PathBuf::from(&local).join(produto).join(RCLONE));
                    candidates.push(
                        PathBuf::from(&local)
                            .join("Programs")
                            .join(produto)
                            .join(RCLONE),
                    );
                }
            }
        }

        candidates
            .into_iter()
            .find(|candidate| Self::is_valid_binary(candidate))
    }

    pub async fn binary(&self) -> AppResult<PathBuf> {
        Self::find_binary().ok_or_else(|| {
            AppError::new(crate::idioma::texto(
                "falta uma parte do BrisaSync, e sem ela nada sincroniza. Reinstale o aplicativo.",
                "part of BrisaSync is missing, and nothing syncs without it. Reinstall the app.",
            ))
        })
    }

    pub async fn version(&self, binary: &Path) -> Option<String> {
        // `rclone version` roda a cada consulta de status: no Windows tem de sair
        // sem console, senão a janela preta pisca ao navegar.
        let mut command = Command::new(binary);
        command.arg("version").sem_console();
        let output = command.output().await.ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        text.lines().find_map(|line| {
            line.strip_prefix("rclone v")
                .map(|rest| format!("v{}", rest.trim()))
        })
    }

    /// PID do daemon em execução, se houver.
    pub async fn pid(&self) -> Option<u32> {
        self.inner
            .daemon
            .lock()
            .await
            .as_ref()
            .and_then(|daemon| daemon.child.id())
    }

    pub async fn is_running(&self) -> bool {
        let mut guard = self.inner.daemon.lock().await;
        match guard.as_mut() {
            Some(daemon) => match daemon.child.try_wait() {
                Ok(None) => true,
                _ => {
                    *guard = None;
                    self.inner.rodando.store(false, Ordering::SeqCst);
                    self.anotar_saida();
                    false
                }
            },
            None => false,
        }
    }

    /// Há um daemon publicado? Lê sem a trava, então não espera a subida do
    /// rclone; pode atrasar até a próxima `is_running` se o processo morreu.
    pub fn provavelmente_rodando(&self) -> bool {
        self.inner.rodando.load(Ordering::SeqCst)
    }

    /// Geração do daemon atual: começa em 0 e sobe a cada daemon novo que fica
    /// pronto. Um valor diferente do guardado antes indica que o rclone foi
    /// reiniciado (e os jobs/estado do daemon anterior não existem mais).
    pub fn geracao(&self) -> u64 {
        self.inner.geracao.load(Ordering::SeqCst)
    }

    fn duvidas(&self) -> Vec<crate::motor_orfao::Registro> {
        let duvidas = self.inner.duvidas.lock();
        duvidas.unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn tentou_encerrar(&self) -> Option<std::time::Instant> {
        let tentou = self.inner.tentou_encerrar.lock();
        *tentou.unwrap_or_else(|e| e.into_inner())
    }

    fn anotar_tentativa(&self, quando: Option<std::time::Instant>) {
        let tentou = self.inner.tentou_encerrar.lock();
        *tentou.unwrap_or_else(|e| e.into_inner()) = quando;
    }

    /// O motor deste app saiu com certeza: o registro dele não serve mais.
    fn anotar_saida(&self) {
        if let Some(registro) = &self.inner.registro {
            crate::motor_orfao::saiu(registro, &self.duvidas());
        }
    }

    /// Encerra os motores que sobraram de execuções anteriores. Só com a trava do
    /// daemon e nenhum em uso.
    async fn resolver_anteriores(&self) {
        if let Some(registro) = &self.inner.registro {
            let mut tentou = self.tentou_encerrar();
            let ficaram =
                crate::motor_orfao::resolver(registro, &self.duvidas(), &mut tentou).await;
            self.anotar_tentativa(tentou);
            *self.inner.duvidas.lock().unwrap_or_else(|e| e.into_inner()) = ficaram;
            self.anotar_saida();
        }
    }

    /// Encerra o motor que sobrou de uma execução anterior, se nenhum subiu
    /// ainda. Erro = pode haver um vivo, e os backups vão esperar.
    pub async fn encerrar_anterior(&self) -> AppResult<()> {
        let guard = self.inner.daemon.lock().await;
        if guard.is_none() {
            self.resolver_anteriores().await;
        }
        drop(guard);
        self.sem_motor_anterior().await
    }

    /// Erro enquanto um motor de antes talvez esteja vivo: o que ele ainda grava
    /// passaria por cima do que um backup confere. Chamada antes de cada um.
    pub async fn sem_motor_anterior(&self) -> AppResult<()> {
        let guard = self.inner.daemon.lock().await;
        let antes = self.duvidas();
        if antes.is_empty() {
            return Ok(());
        }
        let mut tentou = self.tentou_encerrar();
        let ficaram = crate::motor_orfao::resolver_estes(antes.clone(), &mut tentou).await;
        self.anotar_tentativa(tentou);
        let resultado = match ficaram.is_empty() {
            true => Ok(()),
            false => Err(crate::motor_orfao::erro_da_duvida()),
        };
        if ficaram != antes {
            *self.inner.duvidas.lock().unwrap_or_else(|e| e.into_inner()) = ficaram;
            match guard.as_ref().and_then(|daemon| daemon.child.id()) {
                Some(pid) => {
                    if let Ok(binario) = self.binary().await {
                        self.registrar_motor(pid, &binario);
                    }
                }
                None => self.anotar_saida(),
            }
        }
        resultado
    }

    /// Sem espaço ou sem permissão, o motor segue sem registro: uma queda do app
    /// o deixaria solto, mas o app funciona.
    fn registrar_motor(&self, pid: u32, binario: &Path) {
        if let Some(registro) = &self.inner.registro {
            let duvidas = self.duvidas();
            if let Err(erro) = crate::motor_orfao::registrar(registro, pid, binario, &duvidas) {
                eprintln!("registro do motor: {erro}");
            }
        }
    }

    /// Sobe (ou reaproveita) o daemon `rclone rcd` em uma porta loopback livre.
    ///
    /// A porta é escolhida pelo próprio rclone (`--rc-addr 127.0.0.1:0`) e lida
    /// da linha `Serving remote control on http://127.0.0.1:<porta>/` do stderr.
    /// Reservar a porta aqui e soltá-la antes do spawn deixava uma janela em que
    /// outro processo local podia ocupá-la — e receber a senha do painel.
    /// Saída do app: impede novas subidas e interrompe a que estiver em curso
    /// (o filho é morto), para `stop_gracioso` alcançar a trava a tempo.
    pub fn encerrar(&self) {
        self.inner.encerrando.store(true, Ordering::SeqCst);
        self.inner.fim.notify_waiters();
    }

    pub async fn ensure(&self) -> AppResult<u16> {
        let mut guard = self.inner.daemon.lock().await;
        // Registrado antes de conferir a marca: um `encerrar` entre os dois
        // não se perde.
        let encerramento = self.inner.fim.notified();
        tokio::pin!(encerramento);
        encerramento.as_mut().enable();
        if self.inner.encerrando.load(Ordering::SeqCst) {
            return Err(AppError::new(crate::idioma::texto(
                "o app está fechando",
                "the app is closing",
            )));
        }
        if let Some(daemon) = guard.as_mut() {
            match daemon.child.try_wait() {
                Ok(None) => return Ok(daemon.port),
                _ => {
                    *guard = None;
                    self.inner.rodando.store(false, Ordering::SeqCst);
                    self.anotar_saida();
                }
            }
        }

        let binary = self.binary().await?;
        self.resolver_anteriores().await;

        let (usuario, senha) = credenciais()?;
        let proxy = self.current_proxy();
        let mut command = comando_do_daemon(&binary, &usuario, &senha, &proxy);
        let mut child = command.spawn().map_err(|error| {
            AppError::new(crate::idioma::escolhe(
                format!("não foi possível iniciar o motor de sincronização: {error}"),
                format!("could not start the sync engine: {error}"),
            ))
        })?;

        if let Some(pid) = child.id() {
            self.registrar_motor(pid, &binary);
        }

        let Some(stderr) = child.stderr.take() else {
            let _ = child.start_kill();
            return Err(AppError::new(crate::idioma::texto(
                "não foi possível ler a saída do motor de sincronização",
                "could not read the sync engine output",
            )));
        };
        let (aviso_porta, porta_lida) = oneshot::channel();
        let repetidos = self.inner.repetidos.clone();
        tokio::spawn(drenar_stderr(stderr, aviso_porta, repetidos));

        let prontidao = async {
            let port = match tokio::time::timeout(Duration::from_secs(10), porta_lida).await {
                Ok(Ok(port)) => port,
                // Remetente largado: o stderr fechou sem a linha (o rclone saiu ou
                // não é uma versão que a imprime).
                Ok(Err(_)) => {
                    let erro = match child.try_wait() {
                        Ok(Some(status)) => AppError::new(crate::idioma::escolhe(format!(
                            "o motor de sincronização fechou ao iniciar ({status})"
                        ), format!(
                            "the sync engine exited during startup ({status})"
                        ))),
                        _ => AppError::new(
                            crate::idioma::texto("o motor de sincronização não informou a porta. Reinicie o BrisaSync; se continuar, reinstale-o.", "the sync engine did not report its port. Restart BrisaSync; if it continues, reinstall it."),
                        ),
                    };
                    let _ = child.start_kill();
                    return Err(erro);
                }
                Err(_) => {
                    let _ = child.start_kill();
                    return Err(AppError::new(crate::idioma::texto(
                        "o motor de sincronização não respondeu. Reinicie o BrisaSync; se continuar, reinstale-o.",
                        "the sync engine did not respond. Restart BrisaSync; if it continues, reinstall it.",
                    )));
                }
            };

            let mut ready = false;
            for _ in 0..40 {
                let resposta = self
                    .call_at(
                        port,
                        &usuario,
                        &senha,
                        "core/version",
                        json!({}),
                        Duration::from_secs(2),
                    )
                    .await;
                // O processo tem de estar vivo *e* a resposta tem de ser do rclone:
                // outro serviço que atenda na porta não conta como pronto.
                if let Ok(Some(status)) = child.try_wait() {
                    return Err(AppError::new(crate::idioma::escolhe(
                        format!("o motor de sincronização fechou ao iniciar ({status})"),
                        format!("the sync engine exited during startup ({status})"),
                    )));
                }
                if resposta.is_ok_and(|versao| resposta_de_versao_valida(&versao)) {
                    ready = true;
                    break;
                }
                sleep(Duration::from_millis(250)).await;
            }

            if !ready {
                let _ = child.start_kill();
                return Err(AppError::new(crate::idioma::texto(
                    "o motor de sincronização não respondeu. Reinicie o BrisaSync; se continuar, reinstale-o.",
                    "the sync engine did not respond. Restart BrisaSync; if it continues, reinstall it.",
                )));
            }
            Ok(port)
        };
        // `biased`: com prontidão e encerramento ambos prontos, vence o
        // encerramento; e a marca é reconferida antes de publicar o daemon.
        let resultado = tokio::select! {
            biased;
            _ = &mut encerramento => None,
            resultado = prontidao => Some(resultado),
        };
        let port = match resultado
            .filter(|_| !self.inner.encerrando.load(Ordering::SeqCst))
            .unwrap_or_else(|| {
                Err(AppError::new(crate::idioma::texto(
                    "o app está fechando",
                    "the app is closing",
                )))
            }) {
            Ok(port) => port,
            Err(erro) => {
                let _ = child.start_kill();
                return Err(erro);
            }
        };

        self.inner.geracao.fetch_add(1, Ordering::SeqCst);
        *guard = Some(Daemon {
            child,
            port,
            usuario,
            senha,
            proxy,
        });
        self.inner.rodando.store(true, Ordering::SeqCst);
        Ok(port)
    }

    pub async fn call(&self, method: &str, params: Value, timeout: Duration) -> AppResult<Value> {
        self.call_em(None, method, params, timeout).await
    }

    /// `call` de uma transferência síncrona (envio, download, cópia da aba
    /// Arquivos). Toda chamada vira uma tarefa no rclone, com um grupo de
    /// estatísticas (`job/N`) que ele nunca apaga, e o `core/stats` sem grupo
    /// de `snapshot` soma todos: sem o descarte, os bytes de cada envio
    /// ficariam para sempre no total da barra de progresso. Devolve também o
    /// `core/stats` do grupo, lido antes do descarte (`None` = não deu para ler).
    pub async fn call_transferencia(
        &self,
        method: &str,
        mut params: Value,
        timeout: Duration,
    ) -> (AppResult<Value>, Option<Value>) {
        static PROXIMO: AtomicU64 = AtomicU64::new(0);
        let grupo = format!(
            "brisasync/arquivos/{}",
            PROXIMO.fetch_add(1, Ordering::Relaxed)
        );
        params["_group"] = json!(grupo);
        let resultado = self.call(method, params, timeout).await;
        let stats = self
            .call(
                "core/stats",
                json!({ "group": grupo }),
                crate::volume::PRAZO_DA_LEITURA,
            )
            .await;
        self.descartar_estatisticas(None, &grupo).await;
        (resultado, stats.ok())
    }

    /// Apaga do daemon (da `geracao`, se dada) o grupo de estatísticas de uma
    /// tarefa que terminou (`core/stats-delete`). O `job/status` dela continua
    /// lá; só o progresso some do `core/stats`. Falha só vira log: no pior
    /// caso o total fica adiantado, como antes.
    pub async fn descartar_estatisticas(&self, geracao: Option<u64>, grupo: &str) {
        if let Err(erro) = self
            .call_em(
                geracao,
                "core/stats-delete",
                json!({ "group": grupo }),
                Duration::from_secs(5),
            )
            .await
        {
            eprintln!("rclone: não foi possível descartar as estatísticas de {grupo}: {erro}");
        }
    }

    /// `call` que só fala com o daemon da `geracao` esperada. Os ids de tarefa
    /// recomeçam a cada daemon: parar ou consultar a tarefa 3 de um daemon que
    /// já morreu atingiria a tarefa 3 do novo. A geração é conferida sob a
    /// mesma trava em que `ensure` a incrementa.
    pub async fn call_na_geracao(
        &self,
        geracao: u64,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> AppResult<Value> {
        self.call_em(Some(geracao), method, params, timeout).await
    }

    async fn call_em(
        &self,
        geracao: Option<u64>,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> AppResult<Value> {
        let atual = {
            let guard = self.inner.daemon.lock().await;
            if geracao.is_some_and(|g| g != self.geracao()) {
                return Err(AppError::com_codigo(
                    OUTRA_GERACAO,
                    crate::idioma::texto(
                        "o motor de sincronização foi reiniciado; a tarefa era do anterior",
                        "the sync engine was restarted; the job belonged to the previous one",
                    ),
                ));
            }
            guard
                .as_ref()
                .map(|daemon| (daemon.port, daemon.credenciais()))
        };
        let (port, (usuario, senha)) = atual.ok_or_else(|| {
            AppError::new(crate::idioma::texto(
                "motor de sincronização não está em execução",
                "the sync engine is not running",
            ))
        })?;
        self.call_at(port, &usuario, &senha, method, params, timeout)
            .await
    }

    async fn call_at(
        &self,
        port: u16,
        usuario: &str,
        senha: &str,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> AppResult<Value> {
        let response = self
            .inner
            .client
            .post(format!("http://127.0.0.1:{port}/{method}"))
            // O rclone aceita `--rc-user`/`--rc-pass` como HTTP Basic. Sem isto o
            // daemon responde 401.
            .basic_auth(usuario, Some(senha))
            .timeout(timeout)
            .json(&params)
            .send()
            .await
            .map_err(|erro| erro_de_envio(method, erro))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|erro| erro_de_envio(method, erro))?;
        if !status.is_success() {
            // Nunca repetir o corpo cru: numa falha de `config/create` o rclone
            // ecoa em `input` os parâmetros recebidos (senha, `client_secret`,
            // tokens). `mensagem_de_erro_rc` extrai só o campo `error`.
            // Com código: o rclone respondeu com falha, ao contrário de um prazo
            // ou conexão perdida. Não diz que nada mudou (um `sync/copy`
            // síncrono pode falhar no meio); só que o pedido terminou lá.
            return Err(AppError::com_codigo(
                RECUSADO_PELO_RC,
                format!("rclone {method}: {}", mensagem_de_erro_rc(&body)),
            ));
        }
        if body.trim().is_empty() {
            return Ok(Value::Null);
        }

        let value: Value = serde_json::from_str(&body)?;
        if let (Some(error), Some(_)) = (
            value.get("error").and_then(Value::as_str),
            value.get("path").and_then(Value::as_str),
        ) {
            return Err(AppError::new(format!("rclone {method}: {error}")));
        }
        Ok(value)
    }

    /// O daemon em execução foi iniciado com um proxy diferente do atual (o
    /// ajuste mudou enquanto havia tarefa rodando)?
    pub async fn proxy_desatualizado(&self) -> bool {
        let atual = self.current_proxy();
        self.inner
            .daemon
            .lock()
            .await
            .as_ref()
            .is_some_and(|daemon| daemon.proxy != atual)
    }

    /// Para o daemon com prazo de 3 s para sair sozinho (ver `stop_gracioso`).
    pub async fn stop(&self) {
        self.stop_gracioso(Duration::from_secs(3)).await;
    }

    /// Pede ao rclone para sair (`core/quit`) e espera o processo terminar até
    /// `prazo`; só depois disso o mata. Matar direto interrompia no meio a
    /// gravação de estado (listagens do bisync, cache) que o rclone faz ao sair.
    pub async fn stop_gracioso(&self, prazo: Duration) {
        self.parar_daemon(None, prazo).await;
    }

    /// `stop` só se o daemon ainda é o da `geracao`: um daemon que subiu
    /// depois (com o trabalho dele) não é derrubado por engano.
    pub async fn stop_na_geracao(&self, geracao: u64) {
        self.parar_daemon(Some(geracao), Duration::from_secs(3))
            .await;
    }

    async fn parar_daemon(&self, geracao: Option<u64>, prazo: Duration) {
        let mut guard = self.inner.daemon.lock().await;
        if geracao.is_some_and(|g| g != self.geracao()) {
            return;
        }
        let Some(mut daemon) = guard.take() else {
            return;
        };
        self.inner.rodando.store(false, Ordering::SeqCst);
        let limite = tokio::time::Instant::now() + prazo;
        if matches!(daemon.child.try_wait(), Ok(None)) {
            let (usuario, senha) = daemon.credenciais();
            let _ = tokio::time::timeout_at(
                limite,
                self.call_at(daemon.port, &usuario, &senha, "core/quit", json!({}), prazo),
            )
            .await;
            if tokio::time::timeout_at(limite, daemon.child.wait())
                .await
                .is_ok_and(|saida| saida.is_ok())
            {
                self.anotar_saida();
                return;
            }
        }
        let _ = daemon.child.start_kill();
        // Preso num disco que não responde, nem morto ele sai logo, e a trava do motor
        // pararia o app. Sem a saída, o registro fica, e o próximo motor o trata como o
        // de uma execução anterior (`motor_orfao`): os backups esperam ele sumir.
        let saida = tokio::time::timeout(PRAZO_DEPOIS_DO_KILL, daemon.child.wait()).await;
        if saida.is_ok_and(|saida| saida.is_ok()) {
            self.anotar_saida();
        }
    }
}

/// Quanto `parar_daemon` espera o processo sumir depois de matá-lo.
const PRAZO_DEPOIS_DO_KILL: Duration = Duration::from_secs(5);

/// Variáveis de ambiente do rclone que tiram o log do stderr ou o calam.
const VARIAVEIS_QUE_DESVIAM_O_LOG: [&str; 4] = [
    "RCLONE_LOG_FILE",
    "RCLONE_SYSLOG",
    "RCLONE_LOG_SYSTEMD",
    "RCLONE_QUIET",
];

/// Monta o comando do `rclone rcd` (sem iniciá-lo).
fn comando_do_daemon(binary: &Path, usuario: &str, senha: &str, proxy: &str) -> Command {
    let mut command = Command::new(binary);
    command
        .arg("rcd")
        .arg("--rc-addr")
        .arg("127.0.0.1:0")
        // Sem `--rc-no-auth`: o painel exige HTTP Basic e a senha muda a cada
        // execução (ver `credenciais`). A senha vai por variável de ambiente
        // (`RCLONE_RC_PASS`) para não aparecer em `ps` / `/proc/<pid>/cmdline`.
        .arg("--rc-user")
        .arg(usuario)
        .env("RCLONE_RC_PASS", senha)
        .arg("--log-level")
        // INFO (e não ERROR) para que cada tarefa devolva o log da execução:
        // é dele que sai o resumo "No changes found" usado para não avisar
        // sobre verificações automáticas que não moveram nada.
        .arg("INFO")
        .arg("--stats")
        .arg("1s")
        // ---------- velocidade ----------
        // O Google Drive limita por *requisições por minuto* no projeto OAuth
        // compartilhado do rclone (`project_number:202264815644`). Sem um teto,
        // o rclone leva 403 em cascata e o “pacer” passa a dormir 8 s, 16 s por
        // tentativa — a sincronização anda a poucos KB/s mesmo com banda sobrando.
        // Pedir menos por segundo evita o castigo e o resultado é mais rápido.
        // O teto vale só para o Drive: um `--tpslimit` global também segurava
        // OneDrive, Dropbox e Nextcloud, que têm limites próprios. Vale por
        // conta: duas contas Google ao mesmo tempo têm 10 pedidos por segundo
        // cada, contra 10 somados antes. Aceito, porque a cota do Google é por
        // usuário dentro do projeto.
        .arg("--drive-pacer-min-sleep")
        .arg("100ms")
        .arg("--drive-pacer-burst")
        .arg("20")
        // Arquivos menores que o corte sobem em uma única requisição (em vez de
        // uma por pedaço); os maiores usam pedaços de 32 MiB, o que reduz de ~13
        // para 4 requisições um arquivo de 100 MiB.
        .arg("--drive-upload-cutoff")
        .arg("16M")
        .arg("--drive-chunk-size")
        .arg("32M")
        // Mais arquivos em paralelo — o suficiente para encher a banda sem
        // multiplicar os 403.
        .arg("--transfers")
        .arg("6")
        .arg("--checkers")
        .arg("8")
        // Sufixo padrão (`.partial`): o download apaga o parcial que sobra de
        // uma cópia interrompida. Pela variável e não por `--partial-suffix`,
        // que um rclone externo anterior à 1.65 não conhece.
        .env_remove("RCLONE_PARTIAL_SUFFIX")
        // O workdir do bisync (listas e travas) é fixado quando o rclone inicia,
        // a partir da pasta de cache padrão, e ignora o `RCLONE_CACHE_DIR`; já o
        // `cache` do `config/paths`, onde o app procura as travas e as listas,
        // respeita a variável. Sem ela os dois apontam para o mesmo lugar.
        .env_remove("RCLONE_CACHE_DIR")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        // O stderr traz a porta escolhida (ver `porta_do_log`); depois dela é
        // drenado até o fim para o rclone nunca travar com o pipe cheio.
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // O ambiente do usuário não pode tirar a linha da porta do stderr:
    // `RCLONE_LOG_FILE`, `RCLONE_SYSLOG` e `RCLONE_LOG_SYSTEMD` mandam o log para
    // outro lugar e `RCLONE_QUIET` o reduz a ERROR (conferido no 1.76.1). Já
    // `RCLONE_LOG_LEVEL` não atrapalha: o `--log-level` acima vale mais.
    for variavel in VARIAVEIS_QUE_DESVIAM_O_LOG {
        command.env_remove(variavel);
    }
    if !proxy.is_empty() {
        command
            .env("HTTP_PROXY", proxy)
            .env("HTTPS_PROXY", proxy)
            .env("ALL_PROXY", proxy)
            .env("http_proxy", proxy)
            .env("https_proxy", proxy)
            .env("all_proxy", proxy)
            .env("NO_PROXY", "127.0.0.1,localhost")
            .env("no_proxy", "127.0.0.1,localhost");
    }
    // Sem console piscando no Windows (o rclone roda escondido a vida toda).
    command.sem_console();
    command
}

/// Lê o stderr do daemon: avisa a porta assim que a linha do painel aparece e
/// continua consumindo o resto até o processo fechar o pipe — com `--stats 1s` o
/// rclone escreve sem parar e travaria com o pipe cheio. Do resto só ficam os
/// `repetidos`.
async fn drenar_stderr(
    stderr: ChildStderr,
    aviso_porta: oneshot::Sender<u16>,
    repetidos: Repetidos,
) {
    let mut aviso_porta = Some(aviso_porta);
    let mut stderr = BufReader::new(stderr);
    let mut bytes = Vec::new();
    while matches!(stderr.read_until(b'\n', &mut bytes).await, Ok(n) if n > 0) {
        let linha = String::from_utf8_lossy(&bytes);
        let linha = linha.trim_end_matches(['\r', '\n']);
        if aviso_porta.is_some() {
            if let Some(porta) = porta_do_log(linha) {
                if let Some(aviso) = aviso_porta.take() {
                    let _ = aviso.send(porta);
                }
            }
        } else if let Some(nome) = repetido_na_origem(linha) {
            let mut repetidos = repetidos.lock().unwrap_or_else(|e| e.into_inner());
            if repetidos.len() == LIMITE_DE_REPETIDOS {
                repetidos.pop_front();
            }
            repetidos.push_back((crate::models::now_ms(), nome.to_string()));
        }
        bytes.clear();
    }
}

/// `… NOTICE: sub/a.txt: Duplicate object found in source - ignoring` → o nome.
/// Numa cópia, o rclone pula um de dois nomes que só mudam em como o acento está
/// guardado, ou que são iguais (o Google Drive aceita), e segue com sucesso.
fn repetido_na_origem(linha: &str) -> Option<&str> {
    let (_, mensagem) = linha.split_once(" NOTICE: ")?;
    [
        ": Duplicate object found in source - ignoring",
        ": Duplicate directory found in source - ignoring",
    ]
    .iter()
    .find_map(|fim| mensagem.strip_suffix(fim))
}

/// Gid que nenhum arquivo tem (`(gid_t)-1`): usado quando não dá para saber o
/// grupo do usuário, e aí nenhum binário gravável pelo grupo é aceito.
#[cfg(unix)]
const GID_NENHUM: u32 = u32::MAX;

/// Grupo efetivo deste processo. No Linux, `/proc/self` pertence ao uid/gid
/// efetivos (sem `libc` como dependência direta não há `getegid()`); nos outros
/// Unix, o grupo da pasta pessoal faz as vezes (no esquema de grupo privado é o
/// mesmo).
#[cfg(unix)]
fn gid_do_usuario() -> u32 {
    use std::os::unix::fs::MetadataExt as _;
    #[cfg(target_os = "linux")]
    if let Ok(proc_self) = std::fs::metadata("/proc/self") {
        return proc_self.gid();
    }
    std::env::var_os("HOME")
        .and_then(|home| std::fs::metadata(home).ok())
        .map_or(GID_NENHUM, |home| home.gid())
}

/// Permissões aceitáveis para o binário do rclone (que recebe os tokens OAuth):
/// executável, nunca gravável por outros, e gravável pelo grupo só quando o
/// grupo do arquivo é o do usuário — o caso normal do Ubuntu (grupo privado,
/// umask 002) e não um grupo compartilhado cujos membros poderiam trocá-lo.
#[cfg(unix)]
fn permissoes_seguras(mode: u32, gid_arquivo: u32, gid_usuario: u32) -> bool {
    if mode & 0o111 == 0 || mode & 0o002 != 0 {
        return false;
    }
    mode & 0o020 == 0 || gid_arquivo == gid_usuario
}

/// Porta do painel RC na linha `Serving remote control on http://127.0.0.1:<porta>/`
/// que o `rclone rcd` imprime no stderr ao começar a escutar. Porta 0 não serve.
fn porta_do_log(linha: &str) -> Option<u16> {
    let (_, resto) = linha.split_once("Serving remote control on http://")?;
    let endereco = resto.split('/').next()?;
    let (_, porta) = endereco.rsplit_once(':')?;
    porta.trim().parse::<u16>().ok().filter(|porta| *porta != 0)
}

/// Resposta de `core/version` que prova que quem atendeu é o rclone: precisa
/// trazer o campo `version` preenchido.
fn resposta_de_versao_valida(resposta: &Value) -> bool {
    resposta
        .get("version")
        .and_then(Value::as_str)
        .is_some_and(|versao| !versao.trim().is_empty())
}

/// Mensagem de erro de uma resposta RC sem vazar credenciais. O rclone devolve
/// um JSON `{ error, input, status, path }` e repete em `input` os parâmetros
/// recebidos — em `config/create` isso inclui senha, `client_secret` e tokens.
/// Por isso só o campo `error` é aproveitado; um corpo que não seja esse JSON
/// não é repetido cru.
fn mensagem_de_erro_rc(body: &str) -> String {
    let sem_detalhe = || crate::idioma::texto("erro não detalhado", "no error details");
    match serde_json::from_str::<Value>(body) {
        Ok(json) => json
            .get("error")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| sem_detalhe().to_string()),
        Err(_) => sem_detalhe().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// O corpo de erro do rclone traz os parâmetros enviados em `input`; a
    /// mensagem que chega à tela não pode conter senha, `client_secret` nem token.
    #[test]
    fn repetido_so_na_origem_da_copia() {
        let linha = |fim: &str| format!("2026/12/26 23:44:10 NOTICE: a: b/c.txt: {fim}");
        for tipo in ["object", "directory"] {
            let da_origem = linha(&format!("Duplicate {tipo} found in source - ignoring"));
            assert_eq!(repetido_na_origem(&da_origem), Some("a: b/c.txt"));
        }
        for outra in [
            linha("Duplicate object found in destination - ignoring"),
            "Transferred: 1 / 1, 100%".into(),
        ] {
            assert_eq!(repetido_na_origem(&outra), None);
        }
    }

    #[test]
    fn erro_do_rc_nao_vaza_credenciais() {
        let corpo = r#"{"error":"couldn't connect","input":{"parameters":{"pass":"segredo","client_secret":"abc","token":"xyz"}},"path":"config/create","status":500}"#;
        let msg = mensagem_de_erro_rc(corpo);
        assert_eq!(msg, "couldn't connect");
        assert!(!msg.contains("segredo"));
        assert!(!msg.contains("abc"));
        assert!(!msg.contains("xyz"));
    }

    /// Corpo que não é o JSON de erro do RC não é repetido cru.
    #[test]
    fn erro_do_rc_sem_json_nao_repete_corpo() {
        let _trava = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|erro| erro.into_inner());
        crate::idioma::definir("pt");
        assert_eq!(mensagem_de_erro_rc("pass=segredo"), "erro não detalhado");
        assert_eq!(mensagem_de_erro_rc("{}"), "erro não detalhado");
        crate::idioma::definir("en");
        let ingles = mensagem_de_erro_rc("pass=segredo");
        crate::idioma::definir("pt");
        assert_eq!(ingles, "no error details");
    }

    /// Duas execuções nunca compartilham a senha e ela tem tamanho de sobra.
    #[test]
    fn credenciais_sao_aleatorias() {
        let (usuario, senha) = credenciais().expect("credenciais");
        assert_eq!(usuario, "brisasync");
        assert_eq!(senha.len(), 48);
        assert!(senha.chars().all(|c| c.is_ascii_hexdigit()));

        let (_, outra) = credenciais().expect("credenciais");
        assert_ne!(senha, outra, "a senha do painel não pode se repetir");
    }

    /// O `call_at` precisa mandar `Authorization: Basic`, senão o rclone — que
    /// agora roda com `--rc-user`/`--rc-pass` — responde 401 e o app fica sem
    /// motor. Aqui um servidor TCP de mentira guarda a requisição e confere.
    #[tokio::test]
    async fn chamada_leva_autenticacao_basica() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("porta");
        let port = listener.local_addr().expect("endereço").port();

        let servidor = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("conexão");
            let mut buffer = vec![0u8; 2048];
            let lidos = socket.read(&mut buffer).await.expect("leitura");
            let _ = socket
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}")
                .await;
            String::from_utf8_lossy(&buffer[..lidos]).to_string()
        });

        let rclone = Rclone::new();
        let _ = rclone
            .call_at(
                port,
                "brisasync",
                "segredo",
                "core/version",
                json!({}),
                Duration::from_secs(5),
            )
            .await;
        let requisicao = servidor.await.expect("servidor");

        // base64("brisasync:segredo")
        assert!(
            requisicao.contains("authorization: Basic YnJpc2FzeW5jOnNlZ3JlZG8=")
                || requisicao.contains("Authorization: Basic YnJpc2FzeW5jOnNlZ3JlZG8="),
            "requisição sem HTTP Basic: {requisicao}"
        );
    }

    /// Binário gravável por todos é recusado no disco de verdade; 755 passa.
    #[cfg(unix)]
    #[test]
    fn binario_gravavel_por_outros_recusado() {
        use std::os::unix::fs::PermissionsExt as _;
        let pasta = std::env::temp_dir().join(format!(
            "brisasync-binario-{}-{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(&pasta).expect("pasta");
        let arquivo = pasta.join("rclone");
        std::fs::write(&arquivo, b"#!/bin/sh\n").expect("arquivo");

        std::fs::set_permissions(&arquivo, std::fs::Permissions::from_mode(0o757))
            .expect("chmod 757");
        assert!(!Rclone::is_valid_binary(&arquivo), "0o757 foi aceito");

        std::fs::set_permissions(&arquivo, std::fs::Permissions::from_mode(0o755))
            .expect("chmod 755");
        assert!(Rclone::is_valid_binary(&arquivo), "0o755 foi recusado");

        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// Gravável pelo grupo só é aceito quando o grupo é o do próprio usuário
    /// (grupo privado do Ubuntu, umask 002); de outro grupo, um membro dele
    /// trocaria o rclone que recebe os tokens OAuth. Gravável por todos e sem
    /// permissão de execução nunca passam.
    #[cfg(unix)]
    #[test]
    fn permissoes_do_binario() {
        assert!(permissoes_seguras(0o755, 1000, 1000));
        assert!(permissoes_seguras(0o755, 0, 1000));
        assert!(permissoes_seguras(0o775, 1000, 1000));
        assert!(!permissoes_seguras(0o775, 27, 1000));
        assert!(!permissoes_seguras(0o757, 1000, 1000));
        assert!(!permissoes_seguras(0o777, 1000, 1000));
        assert!(!permissoes_seguras(0o644, 1000, 1000));
    }

    /// Variáveis do ambiente do usuário que mandam o log do rclone para fora do
    /// stderr (ou o calam) sumiriam com a linha da porta e o motor não subiria.
    #[test]
    fn daemon_ignora_variaveis_que_desviam_o_log() {
        let comando = comando_do_daemon(Path::new("rclone"), "brisasync", "segredo", "");
        let removidas: Vec<String> = comando
            .as_std()
            .get_envs()
            .filter(|(_, valor)| valor.is_none())
            .map(|(chave, _)| chave.to_string_lossy().to_string())
            .collect();
        for variavel in [
            "RCLONE_LOG_FILE",
            "RCLONE_SYSLOG",
            "RCLONE_LOG_SYSTEMD",
            "RCLONE_QUIET",
            // Não desvia o log, mas separaria o `cache` do `config/paths` do
            // workdir do bisync (ver `comando_do_daemon`).
            "RCLONE_CACHE_DIR",
        ] {
            assert!(
                removidas.iter().any(|chave| chave == variavel),
                "{variavel} não foi removida: {removidas:?}"
            );
        }
    }

    /// O teto de pedidos vale só para o Google Drive: um `--tpslimit` global
    /// também segurava OneDrive, Dropbox e Nextcloud, que têm limites próprios.
    #[test]
    fn teto_de_pedidos_so_no_google() {
        let cmd = comando_do_daemon(Path::new("/bin/true"), "u", "s", "");
        let args: Vec<String> = cmd
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into())
            .collect();
        assert!(!args.iter().any(|a| a.starts_with("--tpslimit")));
        let pos = args
            .iter()
            .position(|a| a == "--drive-pacer-min-sleep")
            .expect("pacer do drive");
        assert_eq!(args[pos + 1], "100ms");
        let pos = args
            .iter()
            .position(|a| a == "--drive-pacer-burst")
            .expect("rajada do drive");
        assert_eq!(args[pos + 1], "20");
    }

    /// Prontidão só conta com uma resposta de `core/version` que tenha versão:
    /// outro serviço na mesma porta (ou um corpo vazio) não é o rclone.
    #[test]
    fn prontidao_exige_versao() {
        assert!(!resposta_de_versao_valida(&json!({})));
        assert!(!resposta_de_versao_valida(&Value::Null));
        assert!(!resposta_de_versao_valida(&json!({ "version": "" })));
        assert!(resposta_de_versao_valida(&json!({ "version": "v1.75.2" })));
    }

    /// A porta vem da linha que o próprio rclone imprime ao abrir o painel.
    #[test]
    fn porta_lida_do_log_do_daemon() {
        assert_eq!(
            porta_do_log(
                "2026/12/04 20:50:09 NOTICE: Serving remote control on http://127.0.0.1:40241/"
            ),
            Some(40241)
        );
        // Com `RCLONE_USE_JSON_LOG` a linha vira JSON e a porta continua legível.
        assert_eq!(
            porta_do_log(
                r#"{"time":"2026-12-04T21:16:26-03:00","level":"notice","msg":"Serving remote control on http://127.0.0.1:43271/","source":"rcserver/rcserver.go:151"}"#
            ),
            Some(43271)
        );
        assert_eq!(
            porta_do_log("2026/12/04 20:50:09 INFO  : Using --user u --pass XXXX"),
            None
        );
        assert_eq!(
            porta_do_log("NOTICE: Serving remote control on http://127.0.0.1:0/"),
            None
        );
    }

    /// Com o rclone real: `stop_gracioso` encerra pelo `core/quit` dentro do
    /// prazo e cada daemon novo ganha uma geração nova.
    #[tokio::test]
    async fn encerrar_interrompe_a_subida_e_impede_outra() {
        if Rclone::find_binary().is_none() {
            eprintln!("rclone ausente: pulando o teste de integração");
            return;
        }
        let rclone = Rclone::new();
        // `ensure` cede na espera da porta; o encerramento chega no meio dela.
        let (subida, ()) = tokio::join!(rclone.ensure(), async {
            tokio::task::yield_now().await;
            rclone.encerrar();
        });
        assert!(subida.is_err(), "a subida não foi interrompida");
        assert_eq!(rclone.geracao(), 0);
        assert!(!rclone.is_running().await);
        // A trava ficou livre na hora, e nenhuma subida nova começa.
        let inicio = std::time::Instant::now();
        assert!(rclone.ensure().await.is_err());
        rclone.stop_gracioso(Duration::from_secs(1)).await;
        assert!(inicio.elapsed() < Duration::from_secs(1));
    }

    /// Pasta de dados sem espaço, só para leitura ou com um registro que não se
    /// deixa ler: o motor sobe, como sempre subiu. Saindo ele, o registro também sai.
    #[tokio::test]
    async fn registro_do_motor_nunca_impede_ele_de_subir() {
        if Rclone::find_binary().is_none() {
            eprintln!("rclone ausente: pulando o teste de integração");
            return;
        }
        let raiz = std::env::temp_dir().join(format!("brisasync-registro-{}", std::process::id()));
        std::fs::create_dir_all(raiz.join("pasta")).unwrap();
        std::fs::write(raiz.join("arquivo"), b"x").unwrap();
        let ruins = [raiz.join("arquivo/motor.json"), raiz.join("pasta")];
        for registro in ruins {
            let rclone = Rclone::com_registro(registro);
            rclone.ensure().await.expect("o motor não subiu");
            rclone.stop().await;
        }
        let bom = raiz.join("motor.json");
        for sai_sozinho in [false, true] {
            let rclone = Rclone::com_registro(bom.clone());
            rclone.ensure().await.unwrap();
            assert!(bom.exists());
            if sai_sozinho {
                let _ = rclone
                    .call("core/quit", json!({}), Duration::from_secs(5))
                    .await;
                for _ in 0..100 {
                    if !rclone.is_running().await {
                        break;
                    }
                    sleep(Duration::from_millis(50)).await;
                }
            } else {
                rclone.stop().await;
            }
            assert!(!bom.exists(), "sobrou o registro (sozinho: {sai_sozinho})");
        }
        let _ = std::fs::remove_dir_all(&raiz);
    }

    /// Um motor que resiste prende a trava por segundos, e as chamadas de todas as
    /// pastas esperam: encerrar é tentado no máximo uma vez por minuto.
    #[cfg(unix)]
    #[tokio::test]
    async fn encerrar_o_anterior_e_tentado_uma_vez_por_minuto() {
        let raiz = std::env::temp_dir().join(format!("brisasync-minuto-{}", std::process::id()));
        std::fs::create_dir_all(&raiz).unwrap();
        let registro = raiz.join("motor.json");
        let mut antigo = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        crate::motor_orfao::registrar(&registro, antigo.id(), Path::new("sleep"), &[]).unwrap();
        let rclone = Rclone::com_registro(registro.clone());
        *rclone.inner.duvidas.lock().unwrap() = crate::motor_orfao::anotados(&registro);
        let ha = |segundos| std::time::Instant::now().checked_sub(Duration::from_secs(segundos));
        *rclone.inner.tentou_encerrar.lock().unwrap() = ha(50);
        assert!(rclone.sem_motor_anterior().await.is_err());
        assert!(antigo.try_wait().unwrap().is_none(), "tentou antes da hora");
        *rclone.inner.tentou_encerrar.lock().unwrap() = ha(61);
        rclone.sem_motor_anterior().await.unwrap();
        assert!(antigo.try_wait().unwrap().is_some());
        // Vê sozinho, sem tentar nada, que o processo saiu.
        assert!(!registro.exists());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[tokio::test]
    async fn parada_graciosa_e_geracao() {
        if Rclone::find_binary().is_none() {
            eprintln!("rclone ausente: pulando o teste de integração");
            return;
        }

        let rclone = Rclone::new();
        assert_eq!(rclone.geracao(), 0);
        assert!(!rclone.provavelmente_rodando());
        let primeira = rclone.ensure().await.expect("primeiro daemon");
        assert!(rclone.provavelmente_rodando());
        assert_eq!(rclone.geracao(), 1);
        // Reaproveitar o daemon vivo não muda a geração.
        assert_eq!(rclone.ensure().await.expect("mesmo daemon"), primeira);
        assert_eq!(rclone.geracao(), 1);

        let inicio = std::time::Instant::now();
        rclone.stop_gracioso(Duration::from_secs(5)).await;
        assert!(
            inicio.elapsed() < Duration::from_secs(5),
            "o rclone não saiu pelo core/quit"
        );
        assert!(!rclone.is_running().await);
        assert!(!rclone.provavelmente_rodando());

        rclone.ensure().await.expect("segundo daemon");
        assert_eq!(rclone.geracao(), 2);
        // Chamada amarrada ao daemon anterior: recusada, sem chegar ao novo.
        let erro = rclone
            .call_na_geracao(1, "core/version", json!({}), Duration::from_secs(5))
            .await
            .unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(super::OUTRA_GERACAO));
        assert!(rclone
            .call_na_geracao(2, "core/version", json!({}), Duration::from_secs(5))
            .await
            .is_ok());
        // O reinício pedido pela geração antiga não derruba o daemon novo.
        rclone.stop_na_geracao(1).await;
        assert!(rclone.is_running().await);
        rclone.stop_na_geracao(2).await;
        assert!(!rclone.is_running().await);
    }

    /// Teste de verdade contra o rclone instalado (roda só onde ele existe):
    /// sobe o daemon com as credenciais sorteadas, espera o `core/version` pela
    /// rota autenticada e confere que sem credencial a mesma porta devolve 401.
    #[tokio::test]
    async fn daemon_sobe_autenticado() {
        if Rclone::find_binary().is_none() {
            eprintln!("rclone ausente: pulando o teste de integração");
            return;
        }

        let rclone = Rclone::new();
        let porta = match rclone.ensure().await {
            Ok(porta) => porta,
            Err(error) => {
                eprintln!("não foi possível subir o daemon: {error}");
                return;
            }
        };

        let versao = rclone
            .call("core/version", json!({}), Duration::from_secs(10))
            .await
            .expect("daemon respondeu com autenticação");
        assert!(
            versao.get("version").is_some(),
            "resposta inesperada: {versao}"
        );

        let sem_auth = reqwest::Client::new()
            .post(format!("http://127.0.0.1:{porta}/core/version"))
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .expect("requisição sem credencial");
        assert_eq!(
            sem_auth.status().as_u16(),
            401,
            "o painel RC aceitou uma chamada sem credencial"
        );

        rclone.stop().await;
    }
}

/// Código do erro de `call_na_geracao` quando o daemon já é outro: a tarefa
/// morreu com o daemon dela. Código, não texto: o texto segue o idioma.
pub(crate) const OUTRA_GERACAO: &str = "outra_geracao";

/// Código do erro de uma chamada que o rclone respondeu com falha: o pedido
/// chegou ao fim lá dentro. Para o `sync/bisync` com `_async`, isso prova
/// que nenhuma tarefa ficou criada (os erros vêm antes da inserção do job).
pub(crate) const RECUSADO_PELO_RC: &str = "recusado_pelo_rc";

/// Falha ao enviar uma chamada RC ou ler a resposta. Só a listagem ganha "operation timed out"
/// (transitório em `retry`): o prazo de um `sync/bisync` é estado incerto (a
/// rodada pode ter começado sem registro) e não pode virar nova tentativa, que
/// limparia a trava `.lck` de uma rodada viva.
fn erro_de_envio(method: &str, erro: reqwest::Error) -> AppError {
    if erro.is_timeout() && method == "operations/list" {
        return AppError::new(format!("operation timed out: {erro}"));
    }
    erro.into()
}

#[cfg(test)]
mod testes_do_erro_de_envio {
    use std::time::Duration;

    async fn erro_de_prazo() -> reqwest::Error {
        // Aceita a conexão (backlog do SO) e nunca responde.
        let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let erro = reqwest::Client::new()
            .post(format!("http://127.0.0.1:{porta}/x"))
            .timeout(Duration::from_millis(100))
            .send()
            .await
            .unwrap_err();
        drop(ouvinte);
        assert!(erro.is_timeout());
        erro
    }

    #[tokio::test]
    async fn prazo_no_meio_do_corpo_da_listagem_e_transitorio() {
        use tokio::io::AsyncWriteExt;
        // Cabeçalhos chegam, o corpo trava no meio.
        let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let servidor = tokio::spawn(async move {
            let (mut conexao, _) = ouvinte.accept().await.unwrap();
            let mut pedido = [0u8; 1024];
            let _ = tokio::io::AsyncReadExt::read(&mut conexao, &mut pedido).await;
            conexao
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{\"list\":")
                .await
                .unwrap();
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let resposta = reqwest::Client::new()
            .post(format!("http://127.0.0.1:{porta}/operations/list"))
            .timeout(Duration::from_millis(300))
            .send()
            .await
            .expect("cabeçalhos chegaram");
        let erro = resposta.text().await.unwrap_err();
        assert!(erro.is_timeout());
        let erro = super::erro_de_envio("operations/list", erro);
        assert!(
            crate::retry::is_transient(&erro.message),
            "{}",
            erro.message
        );
        servidor.abort();
    }

    #[tokio::test]
    async fn prazo_da_listagem_e_transitorio_e_o_do_bisync_nao() {
        let lista = super::erro_de_envio("operations/list", erro_de_prazo().await);
        assert!(
            crate::retry::is_transient(&lista.message),
            "{}",
            lista.message
        );
        let bisync = super::erro_de_envio("sync/bisync", erro_de_prazo().await);
        assert!(
            !crate::retry::is_transient(&bisync.message),
            "{}",
            bisync.message
        );
    }
}

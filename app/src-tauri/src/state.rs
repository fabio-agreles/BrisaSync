use crate::models::{
    now_ms, AccountUsage, ActivityEntry, FileChange, Profile, Settings, UpdateInfo,
};
use crate::rclone::Rclone;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
};
use tokio::sync::Mutex;

#[derive(Debug, Clone)]
pub struct JobRecord {
    pub profile_id: String,
    pub profile_name: String,
    pub started_at: u64,
    pub resync: bool,
    pub done: bool,
    /// Quantas leituras seguidas de `job/status` falharam. Serve para não ficar
    /// preso em uma tarefa que o rclone já descartou.
    pub misses: u32,
    /// Pedida pelo usuário (ou ao adicionar a pasta). Sincronizações automáticas
    /// que não movem nada não viram atividade nem notificação.
    pub manual: bool,
    /// Regras de filtro usadas nesta rodada; vão para `Profile::filters_applied`
    /// se ela terminar bem.
    pub filtros: String,
    /// Caminhos da pasta local que o próprio rclone escreveu ou apagou nesta
    /// rodada (lidos do log ao terminar). `None` = não deu para saber.
    pub escritas_locais: Option<Vec<String>>,
    /// `(profile.remote(), profile.local_path)` no início da rodada. Se a pasta
    /// for editada enquanto ela corre, o resultado não vale mais para ela.
    pub alvo: (String, String),
    /// O app pediu `job/stop` (pausa, pasta editada, desativada ou removida).
    /// Enquanto o rclone não confirmar a parada, a tarefa continua pendente —
    /// e visível como ativa —, o monitor insiste no pedido e, quando ela
    /// terminar, o resultado é descartado em silêncio.
    pub parada_pedida: bool,
    /// Geração do daemon (`Rclone::geracao`) que criou a tarefa. Os ids do
    /// `job/status` recomeçam a cada daemon; poda e "última rodada" ordenam por
    /// `(geracao, id)`.
    pub geracao: u64,
}

pub struct AppState {
    pub rclone: Rclone,
    pub dir: PathBuf,
    pub profiles: Mutex<Vec<Profile>>,
    pub jobs: Mutex<HashMap<u64, JobRecord>>,
    pub activity: Mutex<Vec<ActivityEntry>>,
    /// Última cota lida com sucesso, por conta. Uma falha passageira da API não
    /// apaga o número que já estava na tela.
    pub usage: Mutex<HashMap<String, AccountUsage>>,
    pub settings: Mutex<Settings>,
    pub paused: AtomicBool,
    /// Timestamp (epoch ms) para reativação automática da pausa temporizada (0 = sem limite).
    pub pause_until: AtomicU64,
    /// Cópia do ajuste "fechar a janela encerra o app". O fechamento da janela
    /// chega por um retorno de chamada síncrono, que não pode esperar o
    /// `Mutex` dos ajustes — e um `try_lock` que falhasse esconderia a janela
    /// justamente de quem pediu para encerrar.
    pub close_quits: AtomicBool,
    /// `profiles.json` ou `settings.json` existe mas não pôde ser lido (permissão,
    /// disco). Enquanto estiver ligado, o app não grava esses arquivos: gravar
    /// com os valores padrão apagaria o que a pessoa tinha. Vale até reiniciar.
    pub somente_leitura: AtomicBool,
    /// Quantas novas tentativas cada perfil já consumiu desde a última falha.
    pub attempts: Mutex<HashMap<String, u32>>,
    /// Pastas com um pedido de sincronização em preparação. Evita que dois
    /// cliques (ou bandeja + janela) disparem duas tarefas para a mesma pasta.
    starting: Mutex<HashSet<String>>,
    /// Avisos de leitura na inicialização (JSON corrompido, backup usado). O
    /// `lib.rs` transforma cada um em uma entrada da atividade.
    pub recuperacao: Vec<String>,
    /// Versão nova achada pela procura automática (`atualizacao.rs`), para a
    /// interface mostrar mesmo que o aviso tenha saído antes de ela abrir.
    pub atualizacao: Mutex<Option<UpdateInfo>>,
    /// Provedor de cada conta na última leitura boa do `rclone config dump`.
    /// Uma falha passageira da leitura não pode mudar as regras de filtro da
    /// rodada (o Cofre Pessoal do OneDrive) e, com isso, forçar um resync.
    pub provedores: Mutex<HashMap<String, String>>,
    /// Quando cada cota foi lida da API (epoch ms), para não repetir a
    /// consulta a cada atualização da tela.
    pub usage_lido_em: Mutex<HashMap<String, u64>>,
    /// Uma conexão de conta por vez (`connect_account`).
    pub conexao: Mutex<()>,
    /// Serializa quem mexe na lixeira local (`lixeira/`) e no seu índice
    /// (`lixeira-indice.json`): listar/purgar, restaurar, esvaziar e o
    /// descarte da resolução de conflitos. Sem ela, duas leituras-e-escritas
    /// do índice ao mesmo tempo perdiam entradas.
    pub lixeira_trava: Mutex<()>,
    /// Atualização (ou saída) em curso: nenhuma rodada começa e a pausa não
    /// pode ser desfeita nem trocada até a atualização falhar e devolver o
    /// estado anterior (`commands::system::PausaAnterior`).
    pub em_manutencao: AtomicBool,
    /// Envios e downloads da aba Arquivos em andamento (não são tarefas do
    /// bisync, então a parada não os cancela). A atualização espera chegar a 0.
    pub transferencias: AtomicUsize,
    /// O app começou a sair. Nunca volta a `false`: nem a restauração de uma
    /// atualização que falhou pode religar rodadas depois disso.
    pub saindo: AtomicBool,
    /// Trava curta de admissão de rodada. `start_profile_inner` a segura da
    /// última conferência (pausa, manutenção, configuração da pasta) até
    /// registrar a tarefa; quem edita/remove pasta a segura só para gravar, e
    /// quem pausa a toma e solta antes de listar as tarefas. Assim a tarefa
    /// admitida ou nasce com a configuração atual, ou já está registrada
    /// quando a edição/pausa vai pará-la.
    /// Ordem: `admissao` antes de `profiles`/`jobs`; nunca tomá-la segurando
    /// uma dessas.
    pub admissao: Mutex<()>,
    /// Pastas que a última varredura de conflitos não conseguiu ler; só
    /// avisa de novo quando esse conjunto muda.
    pub conflitos_incompletos: Mutex<Vec<String>>,
    /// Serializa `scan_conflicts_inner` (varredura recursiva das pastas): duas
    /// chamadas simultâneas esperam em fila em vez de varrer em dobro.
    /// Ordem: esta trava vem antes de `profiles` e `conflitos_incompletos`.
    pub varredura_conflitos: Mutex<()>,
    /// Job do `operations/size` em andamento, `(jobid, geracao)`. Um pedido
    /// novo para o anterior; fica fora de `jobs`, então nunca conta como
    /// sincronização.
    pub tamanho_em_curso: Mutex<Option<(u64, u64)>>,
}

impl AppState {
    pub fn load(dir: PathBuf) -> Self {
        let mut recuperacao = Vec::new();
        let mut aviso = |leitura: Aviso| {
            if let Some(texto) = leitura {
                recuperacao.push(texto);
            }
        };

        let mut somente_leitura = false;
        // Ilegível sem ter sido movido para `.corrompido`: o arquivo continua lá
        // e a próxima gravação o sobrescreveria.
        let mut travado = |caminho: &Path, falhou: bool, texto: &Aviso| {
            if falhou && texto.is_some() && caminho.exists() {
                somente_leitura = true;
            }
        };

        let caminho = dir.join("profiles.json");
        let (profiles, texto) = read_json::<Vec<Profile>>(&caminho);
        travado(&caminho, profiles.is_none(), &texto);
        aviso(texto);
        let profiles = profiles.unwrap_or_default();
        let (activity, texto) = read_json::<Vec<ActivityEntry>>(&dir.join("activity.json"));
        aviso(texto);
        let mut activity = activity.unwrap_or_default();
        activity.sort_by_key(|entry| std::cmp::Reverse(entry.at));
        let caminho = dir.join("settings.json");
        let (settings, texto) = read_json::<Settings>(&caminho);
        travado(&caminho, settings.is_none(), &texto);
        aviso(texto);
        let settings = settings.unwrap_or_default();
        // Lido antes de o `settings` ir para o `Mutex`: o fechamento da janela
        // consulta só a cópia atômica.
        let close_quits = settings.close_quits;
        let rclone = Rclone::new();
        rclone.set_proxy(&settings.proxy);

        Self {
            rclone,
            dir,
            profiles: Mutex::new(profiles),
            jobs: Mutex::new(HashMap::new()),
            activity: Mutex::new(activity),
            usage: Mutex::new(HashMap::new()),
            settings: Mutex::new(settings),
            paused: AtomicBool::new(false),
            pause_until: AtomicU64::new(0),
            close_quits: AtomicBool::new(close_quits),
            somente_leitura: AtomicBool::new(somente_leitura),
            attempts: Mutex::new(HashMap::new()),
            starting: Mutex::new(HashSet::new()),
            recuperacao,
            atualizacao: Mutex::new(None),
            provedores: Mutex::new(HashMap::new()),
            usage_lido_em: Mutex::new(HashMap::new()),
            conexao: Mutex::new(()),
            lixeira_trava: Mutex::new(()),
            conflitos_incompletos: Mutex::new(Vec::new()),
            varredura_conflitos: Mutex::new(()),
            tamanho_em_curso: Mutex::new(None),
            em_manutencao: AtomicBool::new(false),
            transferencias: AtomicUsize::new(0),
            saindo: AtomicBool::new(false),
            admissao: Mutex::new(()),
        }
    }

    /// Incrementa e devolve o número da tentativa atual do perfil.
    pub async fn bump_attempt(&self, profile_id: &str) -> u32 {
        let mut attempts = self.attempts.lock().await;
        let counter = attempts.entry(profile_id.to_string()).or_insert(0);
        *counter += 1;
        *counter
    }

    pub async fn attempts_used(&self, profile_id: &str) -> u32 {
        self.attempts
            .lock()
            .await
            .get(profile_id)
            .copied()
            .unwrap_or(0)
    }

    pub async fn reset_attempts(&self, profile_id: &str) {
        self.attempts.lock().await.remove(profile_id);
    }

    /// Reserva a pasta para um novo pedido. `false` significa que já existe um
    /// pedido em preparação para ela.
    pub async fn begin_start(&self, profile_id: &str) -> bool {
        self.starting.lock().await.insert(profile_id.to_string())
    }

    pub async fn end_start(&self, profile_id: &str) {
        self.starting.lock().await.remove(profile_id);
    }

    /// Tarefas de sincronização que o app disparou e ainda não viu terminar.
    ///
    /// Deliberadamente **não** usa `job/list` do rclone: toda chamada RC também
    /// vira uma tarefa lá dentro e aparece em `runningIds`, inclusive a própria
    /// chamada que pediu a lista. O resultado nunca fica vazio, então o app
    /// achava que havia sincronização para sempre e nunca concluía nada.
    pub async fn running_job_ids(&self) -> Vec<u64> {
        let jobs = self.jobs.lock().await;
        let mut ids: Vec<u64> = jobs
            .iter()
            .filter(|(_, record)| !record.done)
            .map(|(id, _)| *id)
            .collect();
        ids.sort_unstable();
        ids
    }

    /// `true` quando a pasta já tem uma rodada em andamento (um job registrado e
    /// ainda não concluído). Serve para não disparar um segundo bisync para a
    /// mesma pasta depois que a preparação terminou e o `starting` já foi
    /// liberado.
    pub async fn perfil_tem_job_pendente(&self, profile_id: &str) -> bool {
        self.jobs
            .lock()
            .await
            .values()
            .any(|record| !record.done && record.profile_id == profile_id)
    }

    pub async fn pending_jobs(&self) -> Vec<(u64, JobRecord)> {
        let jobs = self.jobs.lock().await;
        let mut pending: Vec<(u64, JobRecord)> = jobs
            .iter()
            .filter(|(_, record)| !record.done)
            .map(|(id, record)| (*id, record.clone()))
            .collect();
        pending.sort_by_key(|(id, _)| *id);
        pending
    }

    /// Pastas com uma rodada em andamento: as que estão em preparação
    /// (`starting`) e as que já têm um job ainda não concluído. A tela usa isso
    /// para mostrar "sincronizando" na própria pasta, em vez do selo guardado
    /// no perfil — que, numa pasta nova, ainda diz "precisa ressincronizar"
    /// justamente porque a primeira rodada é a ressincronização.
    pub async fn pastas_em_andamento(&self) -> Vec<String> {
        let mut pastas: Vec<String> = self.starting.lock().await.iter().cloned().collect();
        pastas.extend(
            self.jobs
                .lock()
                .await
                .values()
                .filter(|record| !record.done)
                .map(|record| record.profile_id.clone()),
        );
        pastas.sort_unstable();
        pastas.dedup();
        pastas
    }

    pub async fn mark_job_done(&self, job_id: u64, geracao: u64) {
        self.concluir_job(job_id, geracao, None).await;
    }

    /// Conclui a tarefa `(id, geração)` e diz se foi esta chamada que a
    /// concluiu (falso: já concluída, ou a id é de outra geração agora).
    pub async fn concluir_se_pendente(&self, job_id: u64, geracao: u64) -> bool {
        match self.jobs.lock().await.get_mut(&job_id) {
            Some(record) if !record.done && record.geracao == geracao => {
                record.done = true;
                true
            }
            _ => false,
        }
    }

    /// Marca a tarefa como concluída junto com o que ela escreveu na pasta
    /// local, de uma vez: quem vê `done` já encontra as escritas.
    ///
    /// Devolve `true` só se esta chamada foi quem concluiu a tarefa. `false`
    /// quer dizer que ela já estava concluída (parada por `stop_profile_jobs`
    /// porque a pasta foi editada ou desativada) ou que sumiu: o resultado
    /// não vale mais e quem chamou não deve aplicá-lo.
    ///
    /// Só a tarefa da `geracao` informada: o id pode ter sido reaproveitado por
    /// uma tarefa de um daemon novo, que não pode ser concluída por engano.
    pub async fn concluir_job(
        &self,
        job_id: u64,
        geracao: u64,
        escritas_locais: Option<Vec<String>>,
    ) -> bool {
        match self.jobs.lock().await.get_mut(&job_id) {
            Some(record) if !record.done && record.geracao == geracao => {
                record.done = true;
                record.escritas_locais = escritas_locais;
                // Terminou depois de um pedido de parada: o resultado é de uma
                // rodada que o app já desistiu de aplicar.
                !record.parada_pedida
            }
            _ => false,
        }
    }

    /// Anota que o app pediu a parada da tarefa. Ela segue pendente até o
    /// rclone confirmar (ver `commands::parar_tarefa_em`).
    pub async fn pedir_parada(&self, job_id: u64, geracao: u64) {
        if let Some(record) = self.jobs.lock().await.get_mut(&job_id) {
            if record.geracao == geracao {
                record.parada_pedida = true;
            }
        }
    }

    /// Tarefas com parada pedida e ainda não confirmada.
    pub async fn paradas_pendentes(&self) -> Vec<(u64, u64)> {
        let jobs = self.jobs.lock().await;
        let mut tarefas: Vec<(u64, u64)> = jobs
            .iter()
            .filter(|(_, record)| !record.done && record.parada_pedida)
            .map(|(id, record)| (*id, record.geracao))
            .collect();
        tarefas.sort_unstable();
        tarefas
    }

    /// Tarefas não concluídas como `(id, geração)`: quem vai pará-las carrega a
    /// geração desde a coleta (os ids recomeçam a cada daemon).
    pub async fn tarefas_ativas(&self) -> Vec<(u64, u64)> {
        let jobs = self.jobs.lock().await;
        let mut tarefas: Vec<(u64, u64)> = jobs
            .iter()
            .filter(|(_, record)| !record.done)
            .map(|(id, record)| (*id, record.geracao))
            .collect();
        tarefas.sort_unstable();
        tarefas
    }

    /// O que a rodada concluída mais recente da pasta escreveu localmente.
    pub async fn escritas_da_ultima_rodada(&self, profile_id: &str) -> Option<Vec<String>> {
        let jobs = self.jobs.lock().await;
        jobs.iter()
            .filter(|(_, record)| record.done && record.profile_id == profile_id)
            .max_by_key(|(id, record)| (record.geracao, **id))
            .and_then(|(_, record)| record.escritas_locais.clone())
    }

    /// Conta mais uma leitura falha de `job/status` e devolve o total.
    pub async fn record_job_miss(&self, job_id: u64, geracao: u64) -> u32 {
        let mut jobs = self.jobs.lock().await;
        match jobs.get_mut(&job_id) {
            Some(record) if record.geracao == geracao => {
                record.misses += 1;
                record.misses
            }
            _ => 0,
        }
    }

    /// Zera o contador de falhas seguidas de `job/status` após uma leitura boa,
    /// para que timeouts espaçados (não seguidos) não somem até o limite e
    /// encerrem por engano uma tarefa que ainda roda.
    pub async fn reset_job_miss(&self, job_id: u64, geracao: u64) {
        if let Some(record) = self
            .jobs
            .lock()
            .await
            .get_mut(&job_id)
            .filter(|r| r.geracao == geracao)
        {
            record.misses = 0;
        }
    }

    /// Registra a tarefa. Se já havia um registro PENDENTE com o mesmo id mas de
    /// outra geração do daemon, ele é órfão (o id foi reaproveitado por um
    /// daemon novo): sai do mapa e é devolvido para quem chama dar o desfecho
    /// dele, em vez de ser substituído em silêncio.
    pub async fn registrar_job(&self, job_id: u64, record: JobRecord) -> Option<JobRecord> {
        let mut jobs = self.jobs.lock().await;
        let orfao = match jobs.get(&job_id) {
            Some(antigo) if !antigo.done && antigo.geracao != record.geracao => {
                jobs.remove(&job_id)
            }
            _ => None,
        };
        jobs.insert(job_id, record);
        orfao
    }

    /// Mantém apenas as `keep` tarefas concluídas mais recentes.
    pub async fn prune_jobs(&self, keep: usize) {
        let mut jobs = self.jobs.lock().await;
        // Os ids recomeçam a cada daemon: ordena por `(geracao, id)` para que
        // um id alto de um daemon antigo não passe por mais recente.
        let mut done: Vec<(u64, u64)> = jobs
            .iter()
            .filter(|(_, record)| record.done)
            .map(|(id, record)| (record.geracao, *id))
            .collect();
        if done.len() <= keep {
            return;
        }
        done.sort_unstable();
        let excess = done.len() - keep;
        for (_, id) in done.into_iter().take(excess) {
            jobs.remove(&id);
        }
    }

    /// Recusa a gravação quando o arquivo existente não pôde ser lido na
    /// abertura: o app começou com valores padrão e sobrescreveria o original.
    fn checar_gravavel(&self) -> std::io::Result<()> {
        if self.somente_leitura.load(Ordering::SeqCst) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                crate::idioma::texto(
                    "não foi possível ler os ajustes ou as pastas salvos; para não apagá-los, o BrisaSync não grava nada até reiniciar. Confira as permissões da pasta de dados.",
                    "the saved settings or folders could not be read; to avoid erasing them, BrisaSync will not save anything until it restarts. Check the permissions of the data folder.",
                ),
            ));
        }
        Ok(())
    }

    /// Muda a lista de pastas sob a trava de admissão: edita uma cópia e só
    /// troca a memória se o disco aceitar. Solta as travas ao voltar, antes de
    /// quem chamou parar as tarefas da pasta.
    pub async fn editar_perfis<T>(
        &self,
        editar: impl FnOnce(&mut Vec<Profile>) -> crate::error::AppResult<T>,
    ) -> crate::error::AppResult<T> {
        let _admissao = self.admissao.lock().await;
        let mut profiles = self.profiles.lock().await;
        let mut nova = profiles.clone();
        let resultado = editar(&mut nova)?;
        self.save_profiles(&nova)?;
        *profiles = nova;
        Ok(resultado)
    }

    pub fn save_profiles(&self, profiles: &[Profile]) -> std::io::Result<()> {
        self.checar_gravavel()?;
        write_json(&self.dir.join("profiles.json"), profiles)
    }

    pub fn save_settings(&self, settings: &Settings) -> std::io::Result<()> {
        self.checar_gravavel()?;
        write_json(&self.dir.join("settings.json"), settings)
    }

    /// Ajuste "fechar a janela encerra o app", sincronizado com `settings`.
    pub fn guardar_close_quits(&self, encerra: bool) {
        self.close_quits.store(encerra, Ordering::Relaxed);
    }

    pub fn encerra_ao_fechar(&self) -> bool {
        self.close_quits.load(Ordering::Relaxed)
    }

    /// O aviso "a janela fechou, o app continua na bandeja" aparece uma vez na
    /// vida do perfil. O marcador fica num arquivo separado de propósito: o
    /// `settings.json` é regravado inteiro pelo front a cada mudança, e o aviso
    /// voltaria a aparecer na primeira vez que o campo fosse esquecido.
    fn arquivo_do_aviso(&self) -> PathBuf {
        self.dir.join("bandeja-aviso.visto")
    }

    pub fn bandeja_avisada(&self) -> bool {
        self.arquivo_do_aviso().exists()
    }

    pub fn marcar_bandeja_avisada(&self) {
        let _ = std::fs::write(self.arquivo_do_aviso(), b"1");
    }

    pub async fn push_activity(
        &self,
        kind: &str,
        title: &str,
        detail: &str,
        profile: Option<&str>,
    ) {
        self.push_activity_with_files(kind, title, detail, profile, Vec::new())
            .await;
    }

    /// Esvazia o histórico. O arquivo em disco é reescrito para que a limpeza
    /// sobreviva ao fechamento do app.
    pub async fn clear_activity(&self) {
        // A trava segue segura durante a gravação: soltá-la antes deixava uma
        // gravação mais antiga terminar depois e desfazer a limpeza no disco.
        let mut activity = self.activity.lock().await;
        activity.clear();
        self.gravar_atividade(&activity).await;
    }

    /// Grava `activity.json` fora das threads do runtime (o `fsync` pode demorar
    /// em disco lento), mas ainda sob a trava de quem chama: espera terminar, e
    /// a ordem no disco continua sendo a da memória.
    async fn gravar_atividade(&self, activity: &[ActivityEntry]) {
        let caminho = self.dir.join("activity.json");
        let copia = activity.to_vec();
        let _ = tokio::task::spawn_blocking(move || write_json(&caminho, &copia)).await;
    }

    /// Mesma atividade de `push_activity`, com a lista de arquivos que mudaram.
    pub async fn push_activity_with_files(
        &self,
        kind: &str,
        title: &str,
        detail: &str,
        profile: Option<&str>,
        files: Vec<FileChange>,
    ) {
        let entry = ActivityEntry {
            id: format!("{}-{:04}", now_ms(), rand_suffix()),
            kind: kind.to_string(),
            title: title.to_string(),
            detail: detail.to_string(),
            at: now_ms(),
            profile: profile.map(str::to_string),
            files,
        };

        // Gravar com a trava segura (arquivo pequeno, `std::fs` síncrono) garante
        // que a ordem no disco é a ordem da memória.
        {
            let mut activity = self.activity.lock().await;
            // Um erro que se repete (rede caindo por horas) viraria dezenas de
            // linhas idênticas na atividade. Mantém a primeira e ignora as cópias
            // próximas.
            if kind == "error" {
                if let Some(last) = activity.first() {
                    let repeticao = last.kind == "error"
                        && last.title == entry.title
                        && last.detail == entry.detail
                        && last.profile == entry.profile
                        && now_ms().saturating_sub(last.at) < 10 * 60 * 1000;
                    if repeticao {
                        return;
                    }
                }
            }
            activity.insert(0, entry);
            activity.truncate(200);
            self.gravar_atividade(&activity).await;
        }
    }
}

fn rand_suffix() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

/// Aviso de leitura: texto para a atividade quando o arquivo estava ilegível.
type Aviso = Option<String>;

fn backup_de(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

/// `0600` no Unix: `settings.json` guarda o `client_secret` do Google e os
/// ajustes; em máquina multiusuário ninguém além do dono precisa ler isso.
#[cfg(unix)]
fn restringir(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restringir(_path: &Path) {}

/// Cria o arquivo já com `0600` no Unix, em vez de gravar com a umask (0644) e
/// só depois restringir: entre uma coisa e outra o segredo ficava legível.
fn gravar_privado(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut opcoes = std::fs::OpenOptions::new();
    opcoes.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opcoes.mode(0o600);
    }
    let mut arquivo = opcoes.open(path)?;
    arquivo.write_all(bytes)?;
    // Sem isto, uma queda de energia logo depois do `rename` podia deixar o
    // arquivo final vazio: o nome já trocado, o conteúdo ainda só no cache.
    arquivo.sync_all()?;
    drop(arquivo);
    // Um `.tmp` que sobrou de antes mantém o modo antigo: `mode` só vale na criação.
    restringir(path);
    Ok(())
}

/// Lê um JSON do disco sem fingir que “arquivo quebrado” é “primeira execução”.
///
/// Se o arquivo existe mas não desserializa (queda de energia no meio da
/// gravação, disco cheio, edição manual), a cópia com problema é preservada como
/// `<arquivo>.corrompido`, o backup `<arquivo>.bak` é tentado e o resultado volta
/// com um aviso para a atividade. Antes disto o app abria com os valores padrão e
/// a próxima gravação apagava o resto — perda silenciosa de perfis e ajustes.
fn read_json<T: DeserializeOwned>(path: &Path) -> (Option<T>, Aviso) {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        // Não existe: primeira execução, não há nada a avisar.
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => return (None, None),
        // Existe mas não abre (permissão, disco): não é primeira execução.
        Err(erro) => {
            let nome = path.display();
            return (
                None,
                Some(crate::idioma::escolhe(
                    format!(
                        "não consegui ler {nome} ({erro}); usei os valores padrão e não vou gravar por cima até reiniciar."
                    ),
                    format!(
                        "could not read {nome} ({erro}); using defaults and will not overwrite it until restart."
                    ),
                )),
            );
        }
    };

    let nome = path
        .file_name()
        .map(|nome| nome.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());

    match serde_json::from_slice::<T>(&bytes) {
        Ok(value) => (Some(value), None),
        Err(error) => {
            let copia = path.with_extension("json.corrompido");
            let _ = std::fs::rename(path, &copia);
            let recuperado = std::fs::read(backup_de(path))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<T>(&bytes).ok());

            match recuperado {
                Some(value) => {
                    // Devolve o arquivo bom ao lugar: a próxima gravação parte dele.
                    let _ = std::fs::copy(backup_de(path), path);
                    (
                        Some(value),
                        Some(format!(
                            "{nome} estava ilegível ({error}); recuperei o backup. \
                             A cópia com problema ficou em {}.",
                            copia.display()
                        )),
                    )
                }
                None => (
                    None,
                    Some(format!(
                        "{nome} estava ilegível ({error}) e não havia backup; \
                         comecei com os valores padrão. A cópia com problema ficou em {}.",
                        copia.display()
                    )),
                ),
            }
        }
    }
}

/// Nome de temporário exclusivo da gravação: `<arquivo>.<pid>-<contador>.tmp`.
/// Um `.tmp` fixo por arquivo (ou por extensão) fazia gravações simultâneas
/// pisarem umas nas outras e o `rename` do perdedor falhar com “não encontrado”.
fn temporario_unico(path: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static CONTADOR: AtomicU64 = AtomicU64::new(0);
    let mut nome = path.as_os_str().to_owned();
    nome.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        CONTADOR.fetch_add(1, Ordering::Relaxed)
    ));
    PathBuf::from(nome)
}

/// Grava de forma atômica, com permissão restrita e guardando a versão anterior.
pub fn write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|erro| std::io::Error::new(std::io::ErrorKind::InvalidData, erro))?;
    let temporary = temporario_unico(path);
    gravar_temporario(&temporary, &bytes)?;
    // A versão anterior vira `.bak`: se a próxima leitura encontrar lixo (queda
    // no meio do `rename`, disco cheio), `read_json` ainda tem de onde voltar.
    // O `copy` herda o modo do original, que em instalações antigas era 0644.
    if path.is_file() {
        let backup = backup_de(path);
        if std::fs::copy(path, &backup).is_ok() {
            restringir(&backup);
        }
    }
    renomear_ou_limpar(&temporary, path)
}

/// Grava o temporário e o apaga se a gravação falhar no meio (disco cheio, por
/// exemplo): com nome único, o `.tmp` que sobrasse nunca seria reaproveitado.
fn gravar_temporario(temporario: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let resultado = gravar_privado(temporario, bytes);
    if resultado.is_err() {
        let _ = std::fs::remove_file(temporario);
    }
    resultado
}

/// `rename` que não deixa o temporário (agora de nome único) para trás se falhar.
fn renomear_ou_limpar(temporario: &Path, destino: &Path) -> std::io::Result<()> {
    let resultado = renomear_com_tentativas(temporario, destino);
    if resultado.is_err() {
        let _ = std::fs::remove_file(temporario);
    }
    resultado
}

/// No Windows, trocar um arquivo que outro processo está lendo (antivírus,
/// indexador) falha com `PermissionDenied` por violação de compartilhamento, mas
/// só por instantes: tenta de novo algumas vezes antes de desistir, devolvendo
/// o erro original. Fora do Windows é um `rename` simples.
fn renomear_com_tentativas(temporario: &Path, destino: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        let mut resultado = std::fs::rename(temporario, destino);
        for _ in 0..5 {
            let negado = matches!(&resultado, Err(erro) if erro.kind() == std::io::ErrorKind::PermissionDenied);
            if !negado {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
            resultado = std::fs::rename(temporario, destino);
        }
        resultado
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(temporario, destino)
    }
}

/// Grava texto com a mesma garantia dos JSONs: temporário, `0600` e `rename`.
/// Usado pelo relatório de diagnóstico, que não é JSON.
pub fn write_text(path: &Path, texto: &str) -> std::io::Result<()> {
    let temporary = temporario_unico(path);
    gravar_temporario(&temporary, texto.as_bytes())?;
    renomear_ou_limpar(&temporary, path)
}

/// Data/hora em UTC, `AAAA-MM-DD-HHMMSS-UTC`, para nome de arquivo. O sufixo
/// avisa o fuso: o `std` não o informa sem dependência nova.
pub fn agora_legivel() -> String {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(tempo) => {
            let segundos = tempo.as_secs();
            let (dias, resto) = (segundos / 86_400, segundos % 86_400);
            let (ano, mes, dia) = data_de_dias(dias as i64);
            format!(
                "{ano:04}-{mes:02}-{dia:02}-{:02}{:02}{:02}-UTC",
                resto / 3600,
                (resto % 3600) / 60,
                resto % 60
            )
        }
        Err(_) => "sem-data".to_string(),
    }
}

/// Carimbo de uma entrada de atividade, no mesmo formato (sem segundos).
pub fn formatar_quando(carimbo_ms: u64) -> Option<String> {
    if carimbo_ms == 0 {
        return None;
    }
    let segundos = carimbo_ms / 1000;
    let (dias, resto) = (segundos / 86_400, segundos % 86_400);
    let (ano, mes, dia) = data_de_dias(dias as i64);
    Some(format!(
        "{ano:04}-{mes:02}-{dia:02} {:02}:{:02}",
        resto / 3600,
        (resto % 3600) / 60
    ))
}

/// Dias desde 1970 → (ano, mês, dia), pelo algoritmo civil (Howard Hinnant).
fn data_de_dias(dias: i64) -> (i64, u32, u32) {
    let z = dias + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let ano = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if mes <= 2 { ano + 1 } else { ano }, mes, dia)
}

/// Uma transferência da aba Arquivos em andamento (ver `AppState::transferencias`).
/// Conta primeiro e confere a manutenção depois; a atualização liga a
/// manutenção primeiro e confere a contagem depois: com `SeqCst`, ou a
/// transferência vê a manutenção e desiste, ou a atualização a vê e recusa.
pub(crate) struct Transferencia<'a>(&'a AppState);

impl<'a> Transferencia<'a> {
    pub(crate) async fn comecar(state: &'a AppState) -> crate::error::AppResult<Self> {
        // Pela admissão: quem confere "nenhuma transferência" sob ela (reinício
        // por proxy, entrada em manutenção) não é furado por uma que começa
        // entre a conferência e o `stop`.
        let _admissao = state.admissao.lock().await;
        state.transferencias.fetch_add(1, Ordering::SeqCst);
        let guarda = Self(state);
        if state.em_manutencao.load(Ordering::SeqCst) {
            return Err(crate::error::AppError::new(crate::idioma::texto(
                "o app está atualizando ou fechando; tente de novo depois",
                "the app is updating or closing; try again later",
            )));
        }
        Ok(guarda)
    }
}

impl Drop for Transferencia<'_> {
    fn drop(&mut self) {
        self.0.transferencias.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::{read_json, write_json, AppState, JobRecord};
    use crate::models::{ActivityEntry, Settings};
    use std::path::PathBuf;

    #[tokio::test]
    async fn pastas_em_andamento_juntam_preparo_e_jobs_ativos() {
        let dir = pasta_temporaria("em-andamento");
        let state = AppState::load(dir.clone());
        let registro = |pasta: &str, done: bool| JobRecord {
            profile_id: pasta.to_string(),
            profile_name: pasta.to_string(),
            started_at: 0,
            resync: false,
            done,
            misses: 0,
            manual: false,
            filtros: String::new(),
            escritas_locais: None,
            parada_pedida: false,
            geracao: 0,
            alvo: ("c:".to_string(), "/x".to_string()),
        };
        assert!(state.pastas_em_andamento().await.is_empty());
        {
            let mut jobs = state.jobs.lock().await;
            jobs.insert(1, registro("b", false));
            jobs.insert(2, registro("a", false));
            jobs.insert(3, registro("b", false));
            jobs.insert(4, registro("concluida", true));
        }
        assert!(state.begin_start("c").await);
        assert!(state.begin_start("a").await);
        // Ordenadas, sem repetição e sem a rodada que já terminou.
        assert_eq!(state.pastas_em_andamento().await, vec!["a", "b", "c"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn agora_legivel_diz_que_e_utc() {
        assert!(super::agora_legivel().ends_with("-UTC"));
    }

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let carimbo = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|tempo| tempo.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "brisasync-teste-{nome}-{}-{carimbo}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("pasta temporária");
        dir
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn limpar_historico_sobrevive_a_gravacao_concorrente() {
        let dir = pasta_temporaria("limpar-historico");
        let state = std::sync::Arc::new(AppState::load(dir.clone()));
        for rodada in 0..100 {
            let mut tarefas = Vec::new();
            for i in 0..4 {
                let s = state.clone();
                tarefas.push(tokio::spawn(async move {
                    s.push_activity("info", &format!("t{rodada}-{i}"), "d", None)
                        .await;
                }));
            }
            let s = state.clone();
            tarefas.push(tokio::spawn(async move { s.clear_activity().await }));
            for tarefa in tarefas {
                tarefa.await.expect("tarefa");
            }
            let (em_disco, _) = read_json::<Vec<ActivityEntry>>(&dir.join("activity.json"));
            let em_memoria = state.activity.lock().await.clone();
            assert_eq!(
                serde_json::to_value(em_disco.unwrap_or_default()).unwrap(),
                serde_json::to_value(&em_memoria).unwrap(),
                "rodada {rodada}: disco divergiu da memória"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gravacoes_simultaneas_nao_falham() {
        let dir = pasta_temporaria("gravacoes-simultaneas");
        let caminho = dir.join("x.json");
        let threads: Vec<_> = (0..8)
            .map(|t| {
                let caminho = caminho.clone();
                std::thread::spawn(move || {
                    for i in 0..50 {
                        write_json(&caminho, &vec![t, i]).expect("gravação falhou");
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().expect("thread");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn concluir_job_so_vale_para_tarefa_ainda_ativa() {
        let dir = pasta_temporaria("concluir-job");
        let state = AppState::load(dir.clone());
        let registro = |id: &str| JobRecord {
            profile_id: id.to_string(),
            profile_name: id.to_string(),
            started_at: 0,
            resync: false,
            done: false,
            misses: 0,
            manual: false,
            filtros: String::new(),
            escritas_locais: None,
            parada_pedida: false,
            geracao: 0,
            alvo: ("c:".to_string(), "/x".to_string()),
        };
        state.jobs.lock().await.insert(1, registro("a"));
        state.jobs.lock().await.insert(2, registro("b"));

        // Parada (como `stop_profile_jobs` faz): o resultado tardio é ignorado.
        state.mark_job_done(1, 0).await;
        assert!(!state.concluir_job(1, 0, Some(vec!["x".into()])).await);
        assert_eq!(state.jobs.lock().await[&1].escritas_locais, None);
        // A mesma id de outra geração (daemon novo) não é concluída por engano.
        assert!(!state.concluir_job(2, 1, None).await);
        state.pedir_parada(2, 1).await;
        assert!(!state.jobs.lock().await[&2].parada_pedida);
        assert!(!state.jobs.lock().await[&2].done);
        // Conclusão normal do monitor continua valendo.
        assert!(state.concluir_job(2, 0, None).await);
        assert!(!state.concluir_job(99, 0, None).await);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn id_reaproveitado_devolve_o_orfao_pendente() {
        let dir = pasta_temporaria("id-reaproveitado");
        let state = AppState::load(dir.clone());
        let registro = |perfil: &str, geracao: u64, done: bool| JobRecord {
            profile_id: perfil.to_string(),
            profile_name: perfil.to_string(),
            started_at: 0,
            resync: false,
            done,
            misses: 0,
            manual: false,
            filtros: String::new(),
            escritas_locais: None,
            parada_pedida: false,
            geracao,
            alvo: ("c:".to_string(), "/x".to_string()),
        };
        assert!(state
            .registrar_job(7, registro("a", 1, false))
            .await
            .is_none());
        // Mesma geração ou registro já concluído: nada a devolver.
        assert!(state
            .registrar_job(7, registro("a", 1, false))
            .await
            .is_none());
        let orfao = state.registrar_job(7, registro("b", 2, false)).await;
        assert_eq!(orfao.map(|r| r.profile_id), Some("a".to_string()));
        assert_eq!(state.jobs.lock().await[&7].profile_id, "b");
        // Só uma conclusão conta: a segunda (ou a de outra geração) não.
        assert!(!state.concluir_se_pendente(7, 1).await);
        assert!(state.concluir_se_pendente(7, 2).await);
        assert!(!state.concluir_se_pendente(7, 2).await);
        assert!(state
            .registrar_job(7, registro("c", 3, false))
            .await
            .is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn poda_respeita_geracao() {
        let dir = pasta_temporaria("poda-geracao");
        let state = AppState::load(dir.clone());
        let registro = |geracao: u64, escrita: &str| JobRecord {
            profile_id: "p".to_string(),
            profile_name: "p".to_string(),
            started_at: 0,
            resync: false,
            done: true,
            misses: 0,
            manual: false,
            filtros: String::new(),
            escritas_locais: Some(vec![escrita.to_string()]),
            parada_pedida: false,
            geracao,
            alvo: ("c:".to_string(), "/x".to_string()),
        };
        {
            let mut jobs = state.jobs.lock().await;
            jobs.insert(50, registro(1, "g1-50"));
            jobs.insert(1, registro(2, "g2-1"));
            jobs.insert(2, registro(2, "g2-2"));
        }
        assert_eq!(
            state.escritas_da_ultima_rodada("p").await,
            Some(vec!["g2-2".to_string()])
        );
        state.prune_jobs(2).await;
        let mut ids: Vec<u64> = state.jobs.lock().await.keys().copied().collect();
        ids.sort_unstable();
        assert_eq!(ids, vec![1, 2]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn limpar_atividade_apaga_memoria_e_arquivo() {
        let dir = pasta_temporaria("limpar-atividade");
        let state = AppState::load(dir.clone());
        state
            .push_activity("sync", "Sincronização concluída", "teste", None)
            .await;
        assert_eq!(state.activity.lock().await.len(), 1);

        state.clear_activity().await;
        assert!(state.activity.lock().await.is_empty());

        // A limpeza precisa sobreviver ao fechamento do app.
        let bytes = std::fs::read(dir.join("activity.json")).expect("activity.json");
        let salvo: Vec<ActivityEntry> = serde_json::from_slice(&bytes).expect("json válido");
        assert!(salvo.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Arquivo ilegível não pode virar “primeira execução”: o backup entra e a
    /// cópia quebrada fica guardada para inspeção.
    #[test]
    fn json_corrompido_usa_backup_e_avisa() {
        let dir = pasta_temporaria("json-backup");
        let path = dir.join("settings.json");

        let bom = Settings {
            sync_interval_min: 15,

            ..Settings::default()
        };
        write_json(&path, &bom).expect("gravar");
        // Segunda gravação: a versão anterior passa a existir como `.bak`.
        write_json(&path, &bom).expect("gravar");
        assert!(dir.join("settings.json.bak").is_file());

        std::fs::write(&path, b"{ isto nao e json").expect("corromper");

        let (lido, aviso) = read_json::<Settings>(&path);
        let lido = lido.expect("leu o backup");
        assert_eq!(lido.sync_interval_min, 15);
        let aviso = aviso.expect("aviso para a atividade");
        assert!(aviso.contains("ilegível"), "{aviso}");
        assert!(aviso.contains("recuperei o backup"), "{aviso}");

        // A cópia quebrada fica ao lado, e o arquivo bom volta ao lugar.
        assert!(dir.join("settings.json.corrompido").is_file());
        let (de_novo, _) = read_json::<Settings>(&path);
        assert_eq!(de_novo.map(|s| s.sync_interval_min), Some(15));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Arquivo que existe mas não pode ser lido (permissão) não é "primeira
    /// execução": avisa, e o app não grava por cima.
    #[cfg(unix)]
    #[test]
    fn read_json_permissao_negada_avisa() {
        use std::os::unix::fs::PermissionsExt;
        let dir = pasta_temporaria("json-sem-permissao");
        let path = dir.join("settings.json");
        write_json(&path, &Settings::default()).expect("gravar");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).expect("chmod");
        // Como root a leitura passa; não há o que testar.
        if std::fs::read(&path).is_ok() {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }

        let (lido, aviso) = read_json::<Settings>(&path);
        assert!(lido.is_none());
        assert!(aviso.is_some(), "o erro de leitura precisa avisar");

        // E o estado fica protegido contra gravação por cima.
        let state = AppState::load(dir.clone());
        assert!(state
            .somente_leitura
            .load(std::sync::atomic::Ordering::SeqCst));
        assert!(state.save_settings(&Settings::default()).is_err());
        assert!(state.save_profiles(&[]).is_err());

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Vale também como root (onde o `chmod 000` não impede a leitura): um
    /// caminho que existe mas não pode ser lido como arquivo.
    #[test]
    fn read_json_erro_de_leitura_trava_gravacao() {
        let dir = pasta_temporaria("json-erro-leitura");
        std::fs::create_dir(dir.join("settings.json")).expect("diretório no lugar do arquivo");
        let (lido, aviso) = read_json::<Settings>(&dir.join("settings.json"));
        assert!(lido.is_none());
        assert!(aviso.is_some());
        let state = AppState::load(dir.clone());
        assert!(state
            .somente_leitura
            .load(std::sync::atomic::Ordering::SeqCst));
        assert!(!state.recuperacao.is_empty());
        assert!(state.save_settings(&Settings::default()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arquivo_ausente_nao_avisa_nem_trava() {
        let dir = pasta_temporaria("json-ausente");
        let (lido, aviso) = read_json::<Settings>(&dir.join("settings.json"));
        assert!(lido.is_none() && aviso.is_none());
        let state = AppState::load(dir.clone());
        assert!(!state
            .somente_leitura
            .load(std::sync::atomic::Ordering::SeqCst));
        assert!(state.save_settings(&Settings::default()).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn json_corrompido_sem_backup_avisa_que_perdeu() {
        let dir = pasta_temporaria("json-sem-backup");
        let path = dir.join("settings.json");
        // `[]` não serve: o serde aceita struct a partir de sequência posicional
        // (daria os padrões). Lixo de verdade é o que uma queda no meio do write deixa.
        std::fs::write(&path, b"{\"sync_interval_min\": ").expect("lixo");

        let (lido, aviso) = read_json::<Settings>(&path);
        assert!(lido.is_none());
        let aviso = aviso.expect("aviso");
        assert!(aviso.contains("não havia backup"), "{aviso}");
        assert!(dir.join("settings.json.corrompido").is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Um `settings.json` de versão anterior (sem `closeQuits`) continua
    /// carregando, e a janela segue indo para a bandeja — que é o que o app
    /// fazia antes de a opção existir.
    #[test]
    fn settings_antigo_continua_abrindo_na_bandeja() {
        let antigo = r#"{"theme":"system","autoSync":true,"syncIntervalMin":5}"#;
        let settings: Settings = serde_json::from_str(antigo).expect("json da versão anterior");
        assert!(!settings.close_quits);

        let dir = pasta_temporaria("close-quits-antigo");
        write_json(&dir.join("settings.json"), &settings).expect("gravar");
        let state = AppState::load(dir.clone());
        assert!(!state.encerra_ao_fechar());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// O ajuste chega ao `AppState` por uma cópia atômica: é ela que o
    /// fechamento da janela consulta.
    #[test]
    fn ajuste_de_fechar_vale_na_hora() {
        let dir = pasta_temporaria("close-quits");
        let state = AppState::load(dir.clone());
        assert!(!state.encerra_ao_fechar());
        state.guardar_close_quits(true);
        assert!(state.encerra_ao_fechar());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// O aviso da bandeja aparece uma vez. O marcador é um arquivo próprio: se
    /// ficasse nos ajustes, o front (que regrava o `settings.json` inteiro)
    /// apagaria o campo e o aviso voltaria.
    #[test]
    fn aviso_da_bandeja_aparece_uma_vez() {
        let dir = pasta_temporaria("aviso-bandeja");
        let state = AppState::load(dir.clone());
        assert!(!state.bandeja_avisada());
        state.marcar_bandeja_avisada();
        assert!(state.bandeja_avisada());

        // Reabrir o app não pode mostrar o aviso de novo.
        let de_novo = AppState::load(dir.clone());
        assert!(de_novo.bandeja_avisada());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// O `settings.json` guarda o `client_secret` do Google: `0600`, como o
    /// `rclone.conf`. Antes ficava `0644` (legível por qualquer usuário da máquina).
    /// O `.bak` de uma instalação antiga (arquivo ainda `0644`) também fecha.
    #[cfg(unix)]
    #[test]
    fn json_gravado_fica_so_para_o_dono() {
        use std::os::unix::fs::PermissionsExt;

        let dir = pasta_temporaria("json-permissao");
        let path = dir.join("settings.json");
        std::fs::write(&path, b"{}").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_json(&path, &Settings::default()).expect("gravar");

        let modo = |p: &std::path::Path| {
            std::fs::metadata(p).expect("arquivo").permissions().mode() & 0o777
        };
        assert_eq!(modo(&path), 0o600, "modo {:o}", modo(&path));
        assert_eq!(
            modo(&super::backup_de(&path)),
            0o600,
            "bak {:o}",
            modo(&super::backup_de(&path))
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

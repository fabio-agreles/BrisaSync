use crate::cota::Nivel;
use crate::models::{
    now_ms, AccountUsage, ActivityEntry, FileChange, FolderSize, Modo, Profile, Settings,
    UpdateInfo,
};
use crate::rclone::Rclone;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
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
    /// O modo da pasta no início da rodada.
    pub modo: Modo,
    /// Para onde a rodada manda o que substitui; numa de dois sentidos, a do
    /// computador.
    pub lixeira: Option<String>,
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
    /// `profiles.json`, `profiles-backup.json` ou `settings.json` existe mas não
    /// pôde ser lido (permissão, disco). Enquanto estiver ligado, o app não grava esses arquivos: gravar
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
    /// Último nível de cota avisado de cada conta (`avisos-de-cota.json`).
    pub niveis_de_cota: Mutex<HashMap<String, Nivel>>,
    /// Uma conexão de conta por vez (`connect_account`).
    pub conexao: Mutex<()>,
    /// Serializa quem mexe na lixeira local (`lixeira/`) e no seu índice
    /// (`lixeira-indice.json`): listar/purgar, restaurar, esvaziar e o
    /// descarte da resolução de conflitos. Sem ela, duas leituras-e-escritas
    /// do índice ao mesmo tempo perdiam entradas.
    pub lixeira_trava: Mutex<()>,
    /// Itens da lixeira local em cópia para outro lugar. A cópia pode demorar e não
    /// segura `lixeira_trava`: quem apaga da lixeira pula as pastas deles.
    em_restauracao: std::sync::Mutex<Vec<String>>,
    /// Um Esvaziar da lixeira local está em curso: o segundo é recusado.
    pub esvaziando: Mutex<()>,
    /// Atualização (ou saída) em curso: nenhuma rodada começa e a pausa não
    /// pode ser desfeita nem trocada até a atualização falhar e devolver o
    /// estado anterior (`commands::system::PausaAnterior`).
    pub em_manutencao: AtomicBool,
    /// Onde o motor disse que ficam as listas do bisync.
    pub listas_em: std::sync::Mutex<Option<PathBuf>>,
    /// Tarefas `(id, geração)` em conclusão: o disco está sendo gravado, fora da
    /// trava de `jobs` (ver `concluir_job`).
    concluindo: std::sync::Mutex<HashSet<(u64, u64)>>,
    /// Envios e downloads da aba Arquivos em andamento (não são tarefas do
    /// bisync, então a parada não os cancela). A atualização espera chegar a 0.
    pub transferencias: AtomicUsize,
    /// Quando a última delas terminou (epoch ms).
    fim_da_transferencia: AtomicU64,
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
    /// Pastas cuja rodada anterior terminou sem que o app registrasse o que
    /// ela fez (parada no meio por pausa, edição ou atualização; motor caído;
    /// trava de execução interrompida), com os arquivos que ela tinha na fila
    /// (vazio quando não deu para ler o log). Sem isto, a rodada seguinte
    /// encontra os dois lados iguais ("No changes found") e o que a rodada
    /// perdida copiou some da atividade. A próxima rodada da pasta entra na
    /// atividade mesmo sem mudanças, somando estes arquivos aos dela.
    pub rodadas_perdidas: std::sync::Mutex<HashMap<String, RodadaPerdida>>,
    /// O que a rodada de backup em curso (ou a última, ainda não registrada) de
    /// cada pasta copiou até a última leitura.
    pub copias: std::sync::Mutex<HashMap<String, crate::commands::Copia>>,
    /// Sobe a cada pedido de parada: a devolução de um backup em segundo plano
    /// que começou antes dele desiste (ver `commands::devolucao`).
    pub paradas_da_devolucao: AtomicU64,
    /// Lixeira da nuvem (`.brisasync-lixeira`) de cada conta: travas do
    /// esvaziar e da medida, medidas guardadas e envios em curso.
    pub lixeira_nuvem: LixeiraNaNuvem,
    /// Uma rodada de bisync por vez no app inteiro. O rclone captura o log do
    /// bisync num único destino por processo: duas rodadas juntas trocavam os
    /// logs, e o "No changes found" de uma pasta parada escondia da atividade
    /// o que a outra enviou. Quem a segura espera as tarefas pendentes
    /// acabarem e só a solta com a própria rodada já registrada. A conferência
    /// demorada dos dois lados é feita antes de tomá-la.
    /// Ordem: antes de `admissao`; nunca tomá-la segurando outra trava.
    pub vez_da_rodada: Mutex<()>,
    /// Quanto o app copiou em cada dia (`crate::volume`).
    pub volume: std::sync::Arc<crate::volume::Volume>,
    /// Quando o automático pode rodar, e as pastas que esperam por isso.
    pub condicoes: crate::condicoes::Condicoes,
    /// A cópia entre nuvens em curso, ou o resultado da última.
    pub entre_nuvens: crate::commands::EntreNuvens,
    /// Pastas que esperam `vez_da_rodada` (ver `entrar_na_fila`).
    na_fila: std::sync::Mutex<HashSet<String>>,
    /// Prévias em curso (preparando, esperando a vez ou simulando). Não são
    /// rodadas: ficam fora de `jobs`, e a própria prévia para a tarefa dela no
    /// rclone (`commands::previa`).
    previas: std::sync::Mutex<Previas>,
    /// Quando a parada de cada tarefa `(id, geração)` foi pedida, e se já se avisou
    /// que ela não se confirma (ver `commands::soltar_motor_preso`).
    paradas_desde: std::sync::Mutex<HashMap<(u64, u64), (std::time::Instant, bool)>>,
}

#[derive(Default)]
struct Previas {
    /// Por pasta: o número do pedido da tela e o aviso de parada.
    em_curso: HashMap<String, (Option<u64>, AtomicBool)>,
    /// Pedidos cancelados antes de começar (só os últimos).
    canceladas: VecDeque<(String, u64)>,
}

/// Quantos cancelamentos adiantados guardar: os de pedidos já terminados também
/// caem aqui e nunca são consumidos.
const CANCELAMENTOS_GUARDADOS: usize = 16;

/// Prévia em curso de uma pasta; sair de escopo a encerra.
pub struct PreviaEmCurso<'a> {
    state: &'a AppState,
    id: String,
}

impl Drop for PreviaEmCurso<'_> {
    fn drop(&mut self) {
        self.state.previas().em_curso.remove(&self.id);
    }
}

/// Ver `AppState::reservar`.
pub struct PastaReservada<'a>(&'a AppState, String);

impl Drop for PastaReservada<'_> {
    fn drop(&mut self) {
        self.0.soltar_pasta(&self.1);
    }
}

/// Lugar de uma pasta na fila das rodadas; sair de escopo a tira dela.
pub struct NaFila<'a> {
    fila: &'a std::sync::Mutex<HashSet<String>>,
    id: String,
}

impl Drop for NaFila<'_> {
    fn drop(&mut self) {
        if let Ok(mut fila) = self.fila.lock() {
            fila.remove(&self.id);
        }
    }
}

/// Por quanto tempo a medida da lixeira da nuvem vale sem nova consulta: cada
/// medida percorre a pasta inteira na nuvem.
pub const VALIDADE_DA_MEDIDA_DA_LIXEIRA_MS: u64 = 5 * 60 * 1000;

/// O que a lixeira da nuvem de cada conta precisa lembrar (ver
/// `commands::files::esvaziar_lixeira_da_nuvem`). As travas `std` são curtas e
/// nunca ficam seguradas num `await`.
#[derive(Default)]
pub struct LixeiraNaNuvem {
    /// Um esvaziar por conta. Trava própria: a operação na nuvem pode levar
    /// minutos e não pode segurar `lixeira_trava`, que é da lixeira local.
    travas: std::sync::Mutex<HashMap<String, std::sync::Arc<Mutex<()>>>>,
    /// Uma medida (`operations/size`) por conta por vez.
    travas_da_medida: std::sync::Mutex<HashMap<String, std::sync::Arc<Mutex<()>>>>,
    estado: std::sync::Mutex<EstadoDaLixeiraNaNuvem>,
}

#[derive(Default)]
struct EstadoDaLixeiraNaNuvem {
    /// Contas esvaziando agora (a tela reaberta mostra "Esvaziando…").
    esvaziando: HashSet<String>,
    /// Envios da aba Arquivos em curso por conta: podem gravar backup em
    /// `.brisasync-lixeira/envios`.
    envios_em_curso: HashMap<String, usize>,
    /// Contas cujo `envios/` está sendo apagado: nenhum envio começa nelas.
    envios_bloqueados: HashSet<String>,
    /// Pastas reservadas (`begin_start`) só porque a lixeira delas está sendo
    /// apagada ou uma cópia entre nuvens pode escrever nelas: não estão sincronizando (ver `AppState::pastas_sincronizando`).
    reservadas: HashSet<String>,
    /// Última medida boa por conta: `(lida_em_ms, tamanho)`.
    medidas: HashMap<String, (u64, FolderSize)>,
    /// Medida em curso por conta: `(jobid, geracao)`.
    medindo: HashMap<String, (u64, u64)>,
    /// Muda a cada esvaziar: uma medida que começou antes não é guardada.
    versao: HashMap<String, u64>,
}

impl LixeiraNaNuvem {
    fn estado(&self) -> std::sync::MutexGuard<'_, EstadoDaLixeiraNaNuvem> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn trava_em(
        mapa: &std::sync::Mutex<HashMap<String, std::sync::Arc<Mutex<()>>>>,
        conta: &str,
    ) -> std::sync::Arc<Mutex<()>> {
        mapa.lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(conta.to_string())
            .or_default()
            .clone()
    }

    /// Trava do esvaziar da conta.
    pub fn trava(&self, conta: &str) -> std::sync::Arc<Mutex<()>> {
        Self::trava_em(&self.travas, conta)
    }

    /// Trava da medida da conta.
    pub fn trava_da_medida(&self, conta: &str) -> std::sync::Arc<Mutex<()>> {
        Self::trava_em(&self.travas_da_medida, conta)
    }

    /// Marca a conta como esvaziando até o guarda sair.
    pub fn marcar_esvaziando<'a>(&'a self, conta: &str) -> Esvaziando<'a> {
        self.estado().esvaziando.insert(conta.to_string());
        Esvaziando(self, conta.to_string())
    }

    /// Marca (ou desmarca) a pasta como reservada pelo esvaziar.
    pub fn marcar_reservada(&self, id: &str, reservada: bool) {
        let mut estado = self.estado();
        if reservada {
            estado.reservadas.insert(id.to_string());
        } else {
            estado.reservadas.remove(id);
        }
    }

    pub fn reservadas(&self) -> HashSet<String> {
        self.estado().reservadas.clone()
    }

    pub fn esvaziando(&self) -> Vec<String> {
        let mut contas: Vec<String> = self.estado().esvaziando.iter().cloned().collect();
        contas.sort();
        contas
    }

    /// Um envio que pode gravar backup em `.brisasync-lixeira/envios` da conta.
    /// Recusado enquanto essa pasta está sendo apagada.
    pub fn comecar_envio<'a>(&'a self, conta: &str) -> crate::error::AppResult<EnvioNaConta<'a>> {
        let mut estado = self.estado();
        if estado.envios_bloqueados.contains(conta) {
            return Err(crate::error::AppError::com_codigo(
                "lixeira_esvaziando",
                crate::idioma::texto(
                    "a lixeira na nuvem desta conta está sendo esvaziada; tente de novo quando terminar",
                    "this account's cloud trash is being emptied; try again when it finishes",
                ),
            ));
        }
        *estado.envios_em_curso.entry(conta.to_string()).or_default() += 1;
        Ok(EnvioNaConta(self, conta.to_string()))
    }

    /// Impede novos envios na conta enquanto o guarda viver. `None` se já há
    /// envio em curso: o `envios/` fica para depois.
    pub fn bloquear_envios<'a>(&'a self, conta: &str) -> Option<EnviosBloqueados<'a>> {
        let mut estado = self.estado();
        if estado.envios_em_curso.get(conta).copied().unwrap_or(0) > 0 {
            return None;
        }
        estado.envios_bloqueados.insert(conta.to_string());
        Some(EnviosBloqueados(self, conta.to_string()))
    }

    /// Medida guardada ainda válida.
    pub fn medida_guardada(&self, conta: &str, agora_ms: u64) -> Option<FolderSize> {
        self.estado()
            .medidas
            .get(conta)
            .filter(|(lida, _)| agora_ms.saturating_sub(*lida) < VALIDADE_DA_MEDIDA_DA_LIXEIRA_MS)
            .map(|(_, tamanho)| tamanho.clone())
    }

    pub fn versao(&self, conta: &str) -> u64 {
        self.estado().versao.get(conta).copied().unwrap_or(0)
    }

    /// Guarda a medida se nenhum esvaziar mudou a lixeira desde `versao`.
    pub fn guardar_medida(&self, conta: &str, versao: u64, agora_ms: u64, tamanho: &FolderSize) {
        let mut estado = self.estado();
        if estado.versao.get(conta).copied().unwrap_or(0) == versao {
            estado
                .medidas
                .insert(conta.to_string(), (agora_ms, tamanho.clone()));
        }
    }

    /// A lixeira mudou: esquece a medida guardada e a que estiver em curso.
    pub fn invalidar(&self, conta: &str) {
        let mut estado = self.estado();
        estado.medidas.remove(conta);
        *estado.versao.entry(conta.to_string()).or_default() += 1;
    }

    pub fn registrar_medida(&self, conta: &str, job: (u64, u64)) {
        self.estado().medindo.insert(conta.to_string(), job);
    }

    /// A medida `job` da conta segue valendo (não foi cancelada)?
    pub fn medida_em_curso(&self, conta: &str, job: (u64, u64)) -> bool {
        self.estado().medindo.get(conta) == Some(&job)
    }

    pub fn encerrar_medida(&self, conta: &str, job: (u64, u64)) {
        let mut estado = self.estado();
        if estado.medindo.get(conta) == Some(&job) {
            estado.medindo.remove(conta);
        }
    }

    /// Tira todas as medidas em curso e devolve os jobs, para parar no rclone.
    pub fn cancelar_medidas(&self) -> Vec<(u64, u64)> {
        self.estado().medindo.drain().map(|(_, job)| job).collect()
    }
}

/// Ver `LixeiraNaNuvem::marcar_esvaziando`.
pub struct Esvaziando<'a>(&'a LixeiraNaNuvem, String);

impl Drop for Esvaziando<'_> {
    fn drop(&mut self) {
        self.0.estado().esvaziando.remove(&self.1);
    }
}

/// Ver `LixeiraNaNuvem::comecar_envio`.
pub struct EnvioNaConta<'a>(&'a LixeiraNaNuvem, String);

impl Drop for EnvioNaConta<'_> {
    fn drop(&mut self) {
        let mut estado = self.0.estado();
        if let Some(n) = estado.envios_em_curso.get_mut(&self.1) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                estado.envios_em_curso.remove(&self.1);
            }
        }
    }
}

/// Ver `LixeiraNaNuvem::bloquear_envios`.
pub struct EnviosBloqueados<'a>(&'a LixeiraNaNuvem, String);

impl Drop for EnviosBloqueados<'_> {
    fn drop(&mut self) {
        self.0.estado().envios_bloqueados.remove(&self.1);
    }
}

/// Arquivos de uma rodada que o app não registrou (ver `AppState::rodadas_perdidas`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RodadaPerdida {
    pub files: Vec<FileChange>,
    /// Contagem por ação além dos nomes guardados.
    pub omitidos: BTreeMap<String, u32>,
}

impl RodadaPerdida {
    /// Junta outra rodada a esta, sem repetir arquivo.
    pub fn somar(&mut self, outra: RodadaPerdida) {
        for file in outra.files {
            if !self.files.contains(&file) {
                self.files.push(file);
            }
        }
        for (acao, quantos) in outra.omitidos {
            *self.omitidos.entry(acao).or_insert(0) += quantos;
        }
    }

    /// Guarda só os primeiros `maximo` nomes; os outros entram na contagem.
    pub fn limitar(&mut self, maximo: usize) {
        if self.files.len() <= maximo {
            return;
        }
        for file in self.files.split_off(maximo) {
            *self.omitidos.entry(file.action).or_insert(0) += 1;
        }
    }
}

/// Um item da lixeira local em cópia (ver `AppState::proteger_na_lixeira`).
pub struct EmRestauracao<'a> {
    state: &'a AppState,
    item: String,
}

impl Drop for EmRestauracao<'_> {
    fn drop(&mut self) {
        let mut itens = self.state.itens_em_restauracao();
        itens.retain(|item| *item != self.item);
    }
}

/// Uma tarefa em conclusão. Largada no meio, volta a poder ser concluída.
struct EmConclusao<'a> {
    state: &'a AppState,
    tarefa: (u64, u64),
}

impl Drop for EmConclusao<'_> {
    fn drop(&mut self) {
        self.state.tarefas_em_conclusao().remove(&self.tarefa);
    }
}

/// Como terminou o registro de uma tarefa (ver `AppState::concluir_job_detalhado`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conclusao {
    /// Esta chamada concluiu a tarefa e o resultado vale para a pasta.
    Aplicar,
    /// Esta chamada concluiu a tarefa, mas o app tinha pedido a parada: o
    /// resultado não se aplica à pasta (só ao registro do que ela moveu).
    Descartada,
    /// Já estava concluída, ou a id é de outra geração.
    Nada,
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

        let caminho = dir.join(ARQUIVO_DAS_PASTAS);
        let (profiles, texto) = read_json::<Vec<Profile>>(&caminho);
        travado(&caminho, profiles.is_none(), &texto);
        aviso(texto);
        let caminho = dir.join(ARQUIVO_DOS_BACKUPS);
        let (backups, texto) = read_json::<Vec<PastaDeBackup>>(&caminho);
        travado(&caminho, backups.is_none(), &texto);
        aviso(texto);
        let mut profiles = juntar_pastas(profiles.unwrap_or_default(), backups.unwrap_or_default());
        for texto in crate::commands::desativar_ao_abrir(&mut profiles) {
            aviso(Some(texto));
        }
        let (activity, texto) = read_json::<Vec<ActivityEntry>>(&dir.join("activity.json"));
        aviso(texto);
        let mut activity = activity.unwrap_or_default();
        activity.sort_by_key(|entry| std::cmp::Reverse(entry.at));
        let caminho = dir.join("settings.json");
        let (settings, texto) = read_json::<Settings>(&caminho);
        travado(&caminho, settings.is_none(), &texto);
        aviso(texto);
        let mut settings = settings.unwrap_or_default();
        if ajustes_ate_a_1_2_1(&caminho) {
            regras_com_a_leitura_antiga(&mut settings, &mut profiles);
        }
        let (niveis_de_cota, texto) =
            read_json::<HashMap<String, Nivel>>(&dir.join(crate::cota::ARQUIVO));
        aviso(texto);
        let (volume, texto) = crate::volume::Volume::abrir(&dir);
        aviso(texto);
        // Lido antes de o `settings` ir para o `Mutex`: o fechamento da janela
        // consulta só a cópia atômica.
        let close_quits = settings.close_quits;
        let rclone = Rclone::com_registro(dir.join("motor.json"));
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
            niveis_de_cota: Mutex::new(niveis_de_cota.unwrap_or_default()),
            conexao: Mutex::new(()),
            lixeira_trava: Mutex::new(()),
            em_restauracao: Default::default(),
            esvaziando: Mutex::new(()),
            conflitos_incompletos: Mutex::new(Vec::new()),
            varredura_conflitos: Mutex::new(()),
            tamanho_em_curso: Mutex::new(None),
            em_manutencao: AtomicBool::new(false),
            listas_em: Default::default(),
            concluindo: Default::default(),
            transferencias: AtomicUsize::new(0),
            fim_da_transferencia: AtomicU64::new(0),
            saindo: AtomicBool::new(false),
            admissao: Mutex::new(()),
            rodadas_perdidas: std::sync::Mutex::new(HashMap::new()),
            copias: std::sync::Mutex::default(),
            paradas_da_devolucao: AtomicU64::new(0),
            lixeira_nuvem: LixeiraNaNuvem::default(),
            vez_da_rodada: Mutex::new(()),
            volume: std::sync::Arc::new(volume),
            condicoes: crate::condicoes::Condicoes::default(),
            entre_nuvens: crate::commands::EntreNuvens::default(),
            na_fila: std::sync::Mutex::new(HashSet::new()),
            previas: std::sync::Mutex::default(),
            paradas_desde: std::sync::Mutex::default(),
        }
    }

    /// Guarda (somando às já guardadas) uma rodada que o app não registrou.
    pub fn guardar_rodada_perdida(&self, profile_id: &str, rodada: RodadaPerdida) {
        if let Ok(mut perdidas) = self.rodadas_perdidas.lock() {
            perdidas
                .entry(profile_id.to_string())
                .or_default()
                .somar(rodada);
        }
    }

    /// Tira a rodada perdida guardada para a pasta, se houver.
    pub fn tirar_rodada_perdida(&self, profile_id: &str) -> Option<RodadaPerdida> {
        self.rodadas_perdidas
            .lock()
            .ok()
            .and_then(|mut perdidas| perdidas.remove(profile_id))
    }

    /// Cópia do registro de uma tarefa `(id, geração)`, se ainda existir.
    pub async fn registro_do_job(&self, job_id: u64, geracao: u64) -> Option<JobRecord> {
        self.jobs
            .lock()
            .await
            .get(&job_id)
            .filter(|record| record.geracao == geracao)
            .cloned()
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

    /// Põe a pasta na fila das rodadas até a guarda sair de escopo. `None` = já
    /// está nela. Na fila a pasta continua livre para envios, downloads e
    /// conflitos: só `begin_start`, na vez dela, a reserva.
    pub fn entrar_na_fila(&self, profile_id: &str) -> Option<NaFila<'_>> {
        let nova = self
            .na_fila
            .lock()
            .is_ok_and(|mut fila| fila.insert(profile_id.to_string()));
        nova.then(|| NaFila {
            fila: &self.na_fila,
            id: profile_id.to_string(),
        })
    }

    pub fn esperando_na_fila(&self, profile_id: &str) -> bool {
        self.na_fila
            .lock()
            .is_ok_and(|fila| fila.contains(profile_id))
    }

    /// Pastas que esperam a vez, em ordem estável para a tela.
    pub fn pastas_na_fila(&self) -> Vec<String> {
        let mut pastas: Vec<String> = self
            .na_fila
            .lock()
            .map(|fila| fila.iter().cloned().collect())
            .unwrap_or_default();
        pastas.sort_unstable();
        pastas
    }

    fn previas(&self) -> std::sync::MutexGuard<'_, Previas> {
        self.previas.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Registra a prévia da pasta até a guarda sair de escopo. `None` = já há
    /// uma. Se o `pedido` foi cancelado antes, ela já nasce com a parada pedida.
    pub fn comecar_previa(&self, id: &str, pedido: Option<u64>) -> Option<PreviaEmCurso<'_>> {
        let mut previas = self.previas();
        if previas.em_curso.contains_key(id) {
            return None;
        }
        let cancelada = previas
            .canceladas
            .iter()
            .any(|(pasta, numero)| pasta == id && Some(*numero) == pedido);
        let parar = AtomicBool::new(cancelada);
        previas.em_curso.insert(id.to_string(), (pedido, parar));
        Some(PreviaEmCurso {
            state: self,
            id: id.to_string(),
        })
    }

    /// Cancela só esse pedido. `false` = ele não está em curso; fica anotado,
    /// para o caso de ainda chegar.
    pub fn cancelar_pedido_de_previa(&self, id: &str, pedido: u64) -> bool {
        let mut previas = self.previas();
        if let Some((atual, parar)) = previas.em_curso.get(id) {
            if *atual == Some(pedido) {
                parar.store(true, Ordering::SeqCst);
                return true;
            }
        }
        previas.canceladas.push_back((id.to_string(), pedido));
        if previas.canceladas.len() > CANCELAMENTOS_GUARDADOS {
            previas.canceladas.pop_front();
        }
        false
    }

    pub fn pedido_de_previa_em_curso(&self, id: &str, pedido: u64) -> bool {
        self.previas()
            .em_curso
            .get(id)
            .is_some_and(|(atual, _)| *atual == Some(pedido))
    }

    /// Pede a parada das prévias (`None` = todas), sem esperar.
    pub fn pedir_parada_das_previas(&self, profile_id: Option<&str>) {
        for (id, (_, parar)) in self.previas().em_curso.iter() {
            if profile_id.is_none_or(|alvo| alvo == id) {
                parar.store(true, Ordering::SeqCst);
            }
        }
    }

    pub fn previa_deve_parar(&self, profile_id: &str) -> bool {
        self.previas()
            .em_curso
            .get(profile_id)
            .is_some_and(|(_, parar)| parar.load(Ordering::SeqCst))
    }

    /// Quantas prévias estão em curso (`None` = de qualquer pasta).
    pub fn previas_em_curso(&self, profile_id: Option<&str>) -> usize {
        self.previas()
            .em_curso
            .keys()
            .filter(|id| profile_id.is_none_or(|alvo| alvo == *id))
            .count()
    }

    pub async fn end_start(&self, profile_id: &str) {
        self.starting.lock().await.remove(profile_id);
    }

    /// `begin_start` que se solta sozinha, também num erro ou pânico no meio.
    pub async fn reservar(&self, profile_id: &str) -> Option<PastaReservada<'_>> {
        self.begin_start(profile_id)
            .await
            .then(|| PastaReservada(self, profile_id.to_string()))
    }

    /// `end_start` para um `Drop`. Ninguém segura essa trava durante um `await`:
    /// a espera é de instantes.
    pub(crate) fn soltar_pasta(&self, profile_id: &str) {
        loop {
            if let Ok(mut pastas) = self.starting.try_lock() {
                pastas.remove(profile_id);
                return;
            }
            std::thread::yield_now();
        }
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
    pub async fn pastas_rodando(&self) -> Vec<String> {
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

    /// `pastas_rodando` mais as que esperam a vez na fila: nenhuma delas deve
    /// receber outro pedido do agendador.
    pub async fn pastas_em_andamento(&self) -> Vec<String> {
        let mut pastas = self.pastas_rodando().await;
        pastas.extend(self.pastas_na_fila());
        pastas.sort_unstable();
        pastas.dedup();
        pastas
    }

    /// `pastas_rodando` sem as reservadas por uma prévia ou pelo Esvaziar da
    /// lixeira na nuvem: para a tela e a bandeja, que não devem mostrar "sincronizando"
    /// por isso. A admissão e o autosync seguem com `pastas_em_andamento`.
    pub async fn pastas_sincronizando(&self) -> Vec<String> {
        let reservadas = self.lixeira_nuvem.reservadas();
        let mut pastas = self.pastas_rodando().await;
        pastas.retain(|id| !reservadas.contains(id) && self.previas_em_curso(Some(id)) == 0);
        pastas
    }

    pub async fn mark_job_done(&self, job_id: u64, geracao: u64) -> Conclusao {
        self.concluir_job_detalhado(job_id, geracao, None).await
    }

    /// Conclui a tarefa `(id, geração)` e diz se foi esta chamada que a
    /// concluiu (falso: já concluída, ou a id é de outra geração agora).
    pub async fn concluir_se_pendente(&self, job_id: u64, geracao: u64) -> bool {
        let mut jobs = self.jobs.lock().await;
        match jobs.get_mut(&job_id) {
            Some(record)
                if !record.done
                    && record.geracao == geracao
                    && !self.em_conclusao(job_id, geracao) =>
            {
                record.done = true;
                true
            }
            _ => false,
        }
    }

    /// Marca a tarefa como concluída junto com o que ela escreveu na pasta
    /// local, de uma vez: quem vê `done` já encontra as escritas.
    ///
    /// `Aplicar`: esta chamada concluiu a tarefa e o resultado vale para a
    /// pasta. `Descartada`: esta chamada a concluiu, mas o app tinha pedido a
    /// parada (pausa, pasta editada ou desativada, atualização): o resultado
    /// não se aplica, mas o que ela moveu ainda é registrado. `Nada`: ela já
    /// estava concluída ou sumiu, e quem chamou não deve fazer nada.
    ///
    /// Só a tarefa da `geracao` informada: o id pode ter sido reaproveitado por
    /// uma tarefa de um daemon novo, que não pode ser concluída por engano.
    pub async fn concluir_job_detalhado(
        &self,
        job_id: u64,
        geracao: u64,
        escritas_locais: Option<Vec<String>>,
    ) -> Conclusao {
        self.concluir_job(job_id, geracao, escritas_locais, true)
            .await
    }

    /// `concluir_job_detalhado`, dizendo se o fim foi `informado` pelo rclone (e
    /// não deduzido de um motor que parou de responder). Só um resultado
    /// informado e aplicável marca as listas como confiáveis e descarta a cópia
    /// das de antes da rodada, antes de a tarefa sair das pendentes: a próxima da
    /// pasta pode começar logo em seguida (ver `commands::listas`).
    pub async fn concluir_job(
        &self,
        job_id: u64,
        geracao: u64,
        escritas_locais: Option<Vec<String>>,
        informado: bool,
    ) -> Conclusao {
        let (pasta, alvo, _em_conclusao) = {
            let mut jobs = self.jobs.lock().await;
            let Some(record) = jobs.get_mut(&job_id).filter(|record| {
                !record.done && record.geracao == geracao && !self.em_conclusao(job_id, geracao)
            }) else {
                return Conclusao::Nada;
            };
            // Terminou depois de um pedido de parada: o resultado é de uma
            // rodada que o app já desistiu de aplicar.
            let parada = record.parada_pedida;
            if parada || !informado || record.modo.e_backup() {
                record.done = true;
                record.escritas_locais = escritas_locais;
                return if parada {
                    Conclusao::Descartada
                } else {
                    Conclusao::Aplicar
                };
            }
            let tarefa = (job_id, geracao);
            self.tarefas_em_conclusao().insert(tarefa);
            let em_conclusao = EmConclusao {
                state: self,
                tarefa,
            };
            (record.profile_id.clone(), record.alvo.clone(), em_conclusao)
        };
        // Sem a trava: quem lê as tarefas (tela, pausa, outras pastas) não espera o
        // disco. Esta segue pendente até o fim, e ninguém mais a conclui.
        let dados = self.dir.clone();
        let listas_em = self
            .listas_em
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let gravar = tokio::task::spawn_blocking(move || {
            crate::commands::confirmar_listas(&dados, &pasta, listas_em.as_deref(), &alvo);
        });
        let _ = gravar.await;
        let mut jobs = self.jobs.lock().await;
        if let Some(record) = jobs.get_mut(&job_id).filter(|r| r.geracao == geracao) {
            record.done = true;
            record.escritas_locais = escritas_locais;
        }
        Conclusao::Aplicar
    }

    /// Alguma transferência da aba Arquivos ou entre nuvens esteve em curso desde
    /// `desde` (epoch ms)?
    pub fn transferiu_desde(&self, desde: u64) -> bool {
        self.transferencias.load(Ordering::SeqCst) > 0
            || self.fim_da_transferencia.load(Ordering::SeqCst) >= desde
    }

    fn itens_em_restauracao(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        let itens = self.em_restauracao.lock();
        itens.unwrap_or_else(|e| e.into_inner())
    }

    /// Até o guarda cair, o Esvaziar e a limpeza da lixeira local não mexem na pasta
    /// do `item`. Chame com `lixeira_trava`, que pode ser solta em seguida. `None` =
    /// ele já está sendo copiado.
    pub fn proteger_na_lixeira(&self, item: &str) -> Option<EmRestauracao<'_>> {
        let mut itens = self.itens_em_restauracao();
        if itens.iter().any(|outro| outro == item) {
            return None;
        }
        itens.push(item.to_string());
        Some(EmRestauracao {
            state: self,
            item: item.to_string(),
        })
    }

    /// As pastas de primeiro nível da lixeira local com um item em cópia.
    pub fn lixeiras_em_restauracao(&self) -> Vec<String> {
        let itens = self.itens_em_restauracao();
        let pasta = |item: &String| item.split('/').next().unwrap_or_default().to_string();
        itens.iter().map(pasta).collect()
    }

    fn tarefas_em_conclusao(&self) -> std::sync::MutexGuard<'_, HashSet<(u64, u64)>> {
        self.concluindo.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn em_conclusao(&self, job_id: u64, geracao: u64) -> bool {
        self.tarefas_em_conclusao().contains(&(job_id, geracao))
    }

    /// Anota que o app pediu a parada da tarefa. Ela segue pendente até o
    /// rclone confirmar (ver `commands::parar_tarefa_em`).
    pub async fn pedir_parada(&self, job_id: u64, geracao: u64) {
        if let Some(record) = self.jobs.lock().await.get_mut(&job_id) {
            if record.geracao == geracao {
                record.parada_pedida = true;
                self.paradas_desde()
                    .entry((job_id, geracao))
                    .or_insert_with(|| (std::time::Instant::now(), false));
            }
        }
    }

    fn paradas_desde(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<(u64, u64), (std::time::Instant, bool)>> {
        self.paradas_desde.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Das tarefas `ativas`, as que passaram do `prazo` sem confirmar a parada pedida.
    /// Esquece as que já terminaram.
    pub fn paradas_vencidas(
        &self,
        ativas: &[(u64, u64)],
        prazo: std::time::Duration,
    ) -> Vec<(u64, u64)> {
        let mut desde = self.paradas_desde();
        desde.retain(|tarefa, _| ativas.contains(tarefa));
        let vencidas = desde
            .iter()
            .filter(|(_, (quando, _))| quando.elapsed() >= prazo);
        let mut vencidas: Vec<(u64, u64)> = vencidas.map(|(tarefa, _)| *tarefa).collect();
        vencidas.sort_unstable();
        vencidas
    }

    /// `true` = alguma delas ainda não tinha aviso.
    pub fn avisar_da_parada_vencida(&self, tarefas: &[(u64, u64)]) -> bool {
        let mut desde = self.paradas_desde();
        let mut nova = false;
        for tarefa in tarefas {
            if let Some((_, avisada)) = desde.get_mut(tarefa) {
                nova |= !std::mem::replace(avisada, true);
            }
        }
        nova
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
        self.condicoes.comecou(&record.profile_id);
        let mut jobs = self.jobs.lock().await;
        let orfao = match jobs.get(&job_id) {
            // Em conclusão, já tem quem lhe dê o desfecho.
            Some(antigo)
                if !antigo.done
                    && antigo.geracao != record.geracao
                    && !self.em_conclusao(job_id, antigo.geracao) =>
            {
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

    /// Grava as pastas, cada modo no seu arquivo (ver `ARQUIVO_DOS_BACKUPS`).
    ///
    /// Os backups vão primeiro. Se o app cair entre as duas gravações, uma pasta
    /// que estava mudando de arquivo fica nos dois, e `juntar_pastas` escolhe a
    /// de backup; na ordem inversa ela não estaria em nenhum. Nenhuma pasta faz
    /// o caminho contrário, porque o modo não muda.
    ///
    /// Arquivo que não mudou não é regravado: criar ou editar uma pasta mexe num
    /// só, e a falha do outro não deixa a operação pela metade. Remover uma de
    /// dois sentidos regrava os dois se houver backup depois dela (muda a
    /// `ordem`); a queda no meio só faz a remoção não valer.
    pub fn save_profiles(&self, profiles: &[Profile]) -> std::io::Result<()> {
        self.checar_gravavel()?;
        let (mut principais, mut backups) = (Vec::new(), Vec::new());
        for (ordem, pasta) in profiles.iter().enumerate() {
            if pasta.modo == Modo::DoisSentidos {
                principais.push(pasta);
            } else {
                backups.push(PastaDeBackup {
                    ordem: Some(ordem),
                    pasta: pasta.clone(),
                });
            }
        }
        let caminho = self.dir.join(ARQUIVO_DOS_BACKUPS);
        // Quem nunca teve backup não ganha um arquivo vazio.
        if !backups.is_empty() || caminho.try_exists().unwrap_or(true) {
            gravar_se_mudou(&caminho, &backups)?;
        }
        gravar_se_mudou(&self.dir.join(ARQUIVO_DAS_PASTAS), &principais)
    }

    pub fn save_settings(&self, settings: &Settings) -> std::io::Result<()> {
        self.checar_gravavel()?;
        write_json(&self.dir.join("settings.json"), settings)
    }

    /// Registra uma leitura de cota e devolve o que há para avisar. A trava
    /// fica até o fim da gravação, para o disco seguir a ordem da memória.
    pub async fn anotar_cota(&self, leitura: &AccountUsage) -> Option<(Nivel, u64)> {
        let mut niveis = self.niveis_de_cota.lock().await;
        let antes = niveis.clone();
        let aviso = crate::cota::aplicar_leitura(&mut niveis, leitura);
        if *niveis != antes {
            self.save_niveis_de_cota(&niveis);
        }
        aviso
    }

    /// Conta removida: o próximo uso do mesmo nome volta a avisar.
    pub async fn esquecer_nivel_de_cota(&self, conta: &str) {
        let mut niveis = self.niveis_de_cota.lock().await;
        if niveis.remove(conta).is_some() {
            self.save_niveis_de_cota(&niveis);
        }
    }

    /// Descarta os níveis de contas que não existem mais (removidas por fora).
    pub async fn manter_niveis_de_cota(&self, contas: &[&str]) {
        let mut niveis = self.niveis_de_cota.lock().await;
        let antes = niveis.len();
        niveis.retain(|conta, _| contas.contains(&conta.as_str()));
        if niveis.len() != antes {
            self.save_niveis_de_cota(&niveis);
        }
    }

    fn save_niveis_de_cota(&self, niveis: &HashMap<String, Nivel>) {
        let gravado = self
            .checar_gravavel()
            .and_then(|()| write_json(&self.dir.join(crate::cota::ARQUIVO), niveis));
        if let Err(erro) = gravado {
            eprintln!("cota: não foi possível salvar os avisos: {erro}");
        }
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
        self.push_activity_completa(kind, title, detail, profile, files, BTreeMap::new())
            .await;
    }

    /// Como `push_activity_with_files`, com a contagem por ação das mudanças que
    /// passaram do limite da lista (ver `monitor::texto::file_changes`).
    pub async fn push_activity_completa(
        &self,
        kind: &str,
        title: &str,
        detail: &str,
        profile: Option<&str>,
        files: Vec<FileChange>,
        files_omitted: BTreeMap<String, u32>,
    ) {
        let entry = ActivityEntry {
            id: format!("{}-{:04}", now_ms(), rand_suffix()),
            kind: kind.to_string(),
            title: title.to_string(),
            detail: detail.to_string(),
            at: now_ms(),
            profile: profile.map(str::to_string),
            files,
            files_omitted,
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

/// As pastas de dois sentidos. As versões até a 1.2.1 só leem este arquivo e
/// sincronizam nos dois sentidos tudo o que há nele.
const ARQUIVO_DAS_PASTAS: &str = "profiles.json";

/// As demais (backups e modos desconhecidos), longe das versões antigas: elas
/// ignorariam o `modo`, e as exclusões de um lado chegariam ao outro.
const ARQUIVO_DOS_BACKUPS: &str = "profiles-backup.json";

/// Um registro de `profiles-backup.json`.
#[derive(Serialize, Deserialize)]
struct PastaDeBackup {
    /// Posição na lista inteira, para a tela manter a ordem ao reabrir.
    /// Valor inválido conta como ausente: não vale perder o arquivo inteiro.
    #[serde(default, deserialize_with = "ordem_ou_nada")]
    ordem: Option<usize>,
    #[serde(flatten)]
    pasta: Profile,
}

fn ordem_ou_nada<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<usize>, D::Error> {
    let valor = serde_json::Value::deserialize(de)?;
    Ok(valor.as_u64().and_then(|n| usize::try_from(n).ok()))
}

/// O arquivo de ajustes foi gravado até a 1.2.1? `maxExclusoes` só existe depois dela,
/// e a primeira gravação desta versão já o põe lá.
fn ajustes_ate_a_1_2_1(caminho: &Path) -> bool {
    let texto = std::fs::read_to_string(caminho).unwrap_or_default();
    serde_json::from_str::<serde_json::Value>(&texto)
        .is_ok_and(|lido| lido.is_object() && lido.get("maxExclusoes").is_none())
}

/// As regras de ignorar continuam deixando de fora o mesmo que deixavam (ver
/// `filtro::com_a_leitura_antiga`). As já aplicadas a cada pasta mudam junto: o
/// efeito é o mesmo, e a diferença no texto a faria ressincronizar.
fn regras_com_a_leitura_antiga(ajustes: &mut Settings, pastas: &mut [Profile]) {
    for regra in &mut ajustes.ignore_rules {
        *regra = crate::filtro::com_a_leitura_antiga(regra);
    }
    for aplicadas in pastas.iter_mut().filter_map(|p| p.filters_applied.as_mut()) {
        let linhas = aplicadas
            .split('\n')
            .map(crate::filtro::com_a_leitura_antiga);
        *aplicadas = linhas.collect::<Vec<_>>().join("\n");
    }
}

/// A lista única a partir dos dois arquivos. Entre registros de mesmo id vale o
/// de backup, e nada do arquivo dos backups vira dois sentidos: sem um modo de
/// backup reconhecido, o registro fica com modo desconhecido (e desativado).
fn juntar_pastas(mut pastas: Vec<Profile>, mut backups: Vec<PastaDeBackup>) -> Vec<Profile> {
    let no_outro: HashSet<String> = backups.iter().map(|b| b.pasta.id.clone()).collect();
    pastas.retain(|pasta| !no_outro.contains(&pasta.id));
    // Backup posto à mão em `profiles.json`.
    let de_backup: HashSet<String> = pastas
        .iter()
        .filter(|pasta| pasta.modo != Modo::DoisSentidos)
        .map(|pasta| pasta.id.clone())
        .collect();
    pastas.retain(|pasta| pasta.modo != Modo::DoisSentidos || !de_backup.contains(&pasta.id));

    backups.sort_by_key(|backup| backup.ordem.unwrap_or(usize::MAX));
    for PastaDeBackup { ordem, mut pasta } in backups {
        if pasta.modo == Modo::DoisSentidos {
            pasta.modo = Modo::Desconhecido(serde_json::Value::Null);
        }
        // Estados do bisync, que uma pasta de backup nunca tem.
        pasta.resync_needed = false;
        pasta.deletes_blocked = false;
        // A lista pode ter encolhido numa versão antiga.
        let posicao = ordem.unwrap_or(usize::MAX).min(pastas.len());
        pastas.insert(posicao, pasta);
    }
    pastas
}

/// `write_json`, a não ser que o arquivo já tenha exatamente esse conteúdo. Aí só
/// a cópia é posta em dia: velha, ela poderia devolver como dois sentidos uma
/// pasta que desde então virou backup.
fn gravar_se_mudou<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let igual = serde_json::to_vec_pretty(value)
        .is_ok_and(|novo| std::fs::read(path).is_ok_and(|atual| atual == novo));
    if igual {
        let copia = backup_de(path);
        if std::fs::read(&copia).ok() != std::fs::read(path).ok()
            && std::fs::copy(path, &copia).is_ok()
        {
            restringir(&copia);
        }
        return Ok(());
    }
    write_json(path, value)
}

/// Aviso de leitura: texto para a atividade quando o arquivo estava ilegível.
pub(crate) type Aviso = Option<String>;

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
pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> (Option<T>, Aviso) {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        // Não existe: primeira execução, a não ser que haja uma cópia boa (o app
        // caiu no meio de uma recuperação, ou o arquivo foi apagado por fora).
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => {
            let Some(value) = ler_copia(path) else {
                return (None, None);
            };
            if std::fs::copy(backup_de(path), path).is_ok() {
                restringir(path);
            }
            let nome = path.file_name().unwrap_or_default().to_string_lossy();
            return (
                Some(value),
                Some(crate::idioma::escolhe(
                    format!("{nome} não estava lá; recuperei a cópia de segurança."),
                    format!("{nome} was missing; the backup copy was restored."),
                )),
            );
        }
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

            match ler_copia(path) {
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

fn ler_copia<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = std::fs::read(backup_de(path)).ok()?;
    serde_json::from_slice(&bytes).ok()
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
    write_bytes(path, texto.as_bytes())
}

/// `write_text` para qualquer conteúdo.
pub fn write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temporary = temporario_unico(path);
    gravar_temporario(&temporary, bytes)?;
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
        let agora = crate::models::now_ms();
        self.0.fim_da_transferencia.store(agora, Ordering::SeqCst);
        self.0.transferencias.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    /// Uma tarefa que cai no meio não deixa a pasta reservada para sempre.
    #[tokio::test]
    async fn reserva_se_solta_sozinha_num_panico() {
        let dir = pasta_temporaria("reserva-panico");
        let state = std::sync::Arc::new(AppState::load(dir.clone()));
        let dela = state.clone();
        let tarefa = tokio::spawn(async move {
            let _reserva = dela.reservar("p").await.expect("livre");
            assert!(dela.reservar("p").await.is_none());
            std::panic::resume_unwind(Box::new("de propósito"));
        });
        assert!(tarefa.await.unwrap_err().is_panic());
        assert!(state.reservar("p").await.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::{read_json, write_json, AppState, Conclusao, JobRecord, RodadaPerdida};
    use crate::models::{ActivityEntry, FileChange, Settings};
    use std::path::PathBuf;

    #[test]
    fn lixeira_na_nuvem_guarda_a_medida_e_marca_o_esvaziar() {
        let lixeira = super::LixeiraNaNuvem::default();
        let tamanho = crate::models::FolderSize {
            count: 2,
            bytes: 10,
            sizeless: 0,
        };
        let versao = lixeira.versao("gd");
        lixeira.guardar_medida("gd", versao, 1_000, &tamanho);
        assert_eq!(lixeira.medida_guardada("gd", 2_000), Some(tamanho.clone()));
        // Vencida depois da validade.
        assert_eq!(
            lixeira.medida_guardada("gd", 1_000 + super::VALIDADE_DA_MEDIDA_DA_LIXEIRA_MS),
            None
        );
        // Uma medida que começou antes de um esvaziar não é guardada.
        let antiga = lixeira.versao("gd");
        lixeira.invalidar("gd");
        assert_eq!(lixeira.medida_guardada("gd", 2_000), None);
        lixeira.guardar_medida("gd", antiga, 2_000, &tamanho);
        assert_eq!(lixeira.medida_guardada("gd", 2_000), None);

        // Esvaziando só enquanto o guarda vive.
        {
            let _guarda = lixeira.marcar_esvaziando("gd");
            assert_eq!(lixeira.esvaziando(), vec!["gd".to_string()]);
        }
        assert!(lixeira.esvaziando().is_empty());

        // Envio e esvaziar do `envios/` se excluem, por conta.
        let envio = lixeira.comecar_envio("gd").unwrap();
        assert!(lixeira.bloquear_envios("gd").is_none());
        assert!(lixeira.bloquear_envios("od").is_some());
        drop(envio);
        let bloqueio = lixeira.bloquear_envios("gd").unwrap();
        assert!(lixeira.comecar_envio("gd").is_err());
        drop(bloqueio);
        assert!(lixeira.comecar_envio("gd").is_ok());

        // Cancelar tira as medidas em curso.
        lixeira.registrar_medida("gd", (7, 1));
        assert!(lixeira.medida_em_curso("gd", (7, 1)));
        assert_eq!(lixeira.cancelar_medidas(), vec![(7, 1)]);
        assert!(!lixeira.medida_em_curso("gd", (7, 1)));
    }

    fn arquivo(nome: &str, action: &str) -> FileChange {
        FileChange {
            name: nome.to_string(),
            action: action.to_string(),
        }
    }

    #[test]
    fn rodada_perdida_soma_sem_repetir_e_limita_os_nomes() {
        let mut total = RodadaPerdida {
            files: vec![arquivo("a.txt", "sent"), arquivo("b.txt", "sent")],
            omitidos: [("sent".to_string(), 3)].into_iter().collect(),
        };
        total.somar(RodadaPerdida {
            files: vec![arquivo("b.txt", "sent"), arquivo("c.txt", "received")],
            omitidos: [("sent".to_string(), 2), ("received".to_string(), 1)]
                .into_iter()
                .collect(),
        });
        assert_eq!(
            total.files,
            vec![
                arquivo("a.txt", "sent"),
                arquivo("b.txt", "sent"),
                arquivo("c.txt", "received")
            ]
        );
        assert_eq!(total.omitidos["sent"], 5);
        total.limitar(1);
        assert_eq!(total.files, vec![arquivo("a.txt", "sent")]);
        assert_eq!(total.omitidos["sent"], 6);
        assert_eq!(total.omitidos["received"], 2);
    }

    #[tokio::test]
    async fn rodada_perdida_fica_guardada_ate_a_proxima_da_pasta() {
        let dir = pasta_temporaria("rodada-perdida");
        let state = AppState::load(dir.clone());
        assert_eq!(state.tirar_rodada_perdida("p1"), None);
        state.guardar_rodada_perdida(
            "p1",
            RodadaPerdida {
                files: vec![arquivo("a.txt", "sent")],
                ..Default::default()
            },
        );
        // Sem log (motor caído): guarda vazia, mas soma à que já havia.
        state.guardar_rodada_perdida("p1", RodadaPerdida::default());
        assert_eq!(state.tirar_rodada_perdida("p2"), None);
        assert_eq!(
            state.tirar_rodada_perdida("p1").map(|r| r.files),
            Some(vec![arquivo("a.txt", "sent")])
        );
        assert_eq!(state.tirar_rodada_perdida("p1"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn tarefa_parada_conclui_como_descartada_uma_vez_so() {
        let dir = pasta_temporaria("descartada");
        let state = AppState::load(dir.clone());
        let registro = JobRecord {
            profile_id: "p".to_string(),
            profile_name: "p".to_string(),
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
            modo: Default::default(),
            lixeira: None,
        };
        state.jobs.lock().await.insert(1, registro.clone());
        state.jobs.lock().await.insert(2, registro);
        state.pedir_parada(1, 0).await;
        assert_eq!(
            state.registro_do_job(1, 0).await.map(|r| r.parada_pedida),
            Some(true)
        );
        assert_eq!(
            state.registro_do_job(1, 9).await.map(|r| r.profile_id),
            None
        );
        assert_eq!(state.mark_job_done(1, 0).await, Conclusao::Descartada);
        assert_eq!(state.mark_job_done(1, 0).await, Conclusao::Nada);
        assert_eq!(
            state.concluir_job_detalhado(2, 0, None).await,
            Conclusao::Aplicar
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn pasta_reservada_pela_lixeira_nao_aparece_sincronizando() {
        let dir = pasta_temporaria("reservada-lixeira");
        let state = AppState::load(dir.clone());
        assert!(state.begin_start("p1").await);
        assert!(state.begin_start("p2").await);
        state.lixeira_nuvem.marcar_reservada("p2", true);
        assert_eq!(state.pastas_em_andamento().await, vec!["p1", "p2"]);
        assert_eq!(state.pastas_sincronizando().await, vec!["p1"]);
        state.lixeira_nuvem.marcar_reservada("p2", false);
        assert_eq!(state.pastas_sincronizando().await, vec!["p1", "p2"]);
        let _ = std::fs::remove_dir_all(dir);
    }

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
            modo: Default::default(),
            lixeira: None,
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

    /// Arquivos gravados pela 1.2.1 abrem sem aviso e sem perder pasta ou ajuste.
    #[tokio::test]
    async fn arquivos_da_1_2_1_abrem_inteiros() {
        let dir = pasta_temporaria("v121");
        std::fs::create_dir_all(&dir).unwrap();
        for (nome, conteudo) in [
            (
                "settings.json",
                include_str!("../tests/fixtures/v1.2.1/settings.json"),
            ),
            (
                "profiles.json",
                include_str!("../tests/fixtures/v1.2.1/profiles.json"),
            ),
        ] {
            std::fs::write(dir.join(nome), conteudo).unwrap();
        }
        let state = AppState::load(dir.clone());
        let ajustes = state.settings.lock().await.clone();
        assert_eq!(ajustes.sync_interval_min, 5);
        assert_eq!(ajustes.bandwidth_up, "2M");
        assert_eq!(ajustes.ignore_rules.len(), 3);
        let pastas = state.profiles.lock().await.clone();
        assert_eq!(pastas.len(), 2);
        assert_eq!(pastas[0].remote(), "Trabalho:Documentos");
        assert_eq!(pastas[1].excluded_folders, vec!["Rascunhos"]);
        assert_eq!(pastas[1].sync_interval_min, Some(15));
        // Campos novos: o limite vem com o padrão, e sem contagem vale a metade.
        assert_eq!(ajustes.max_exclusoes, 500);
        assert!(pastas.iter().all(|p| p.itens_na_ultima_rodada.is_none()));
        assert!(pastas
            .iter()
            .all(|p| p.modo == crate::models::Modo::DoisSentidos));
        assert!(!dir.join("profiles.json.corrompido").exists());
        // Sem backup, o arquivo novo nem aparece.
        state.save_profiles(&pastas).unwrap();
        assert!(!dir.join("profiles-backup.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Até a 1.2.1 o motor lia `[!a]` como "`!` ou `a`"; o de agora lê "menos `a`", e a
    /// mesma regra passaria a deixar de fora quase tudo. O que a pessoa tinha continua
    /// valendo como valia, e sem ressincronizar as pastas.
    #[tokio::test]
    async fn regra_com_exclamacao_da_1_2_1_continua_ignorando_o_mesmo() {
        let dir = pasta_temporaria("exclamacao");
        std::fs::create_dir_all(&dir).unwrap();
        let antigo = include_str!("../tests/fixtures/v1.2.1/settings.json");
        let regras = [
            "[!a]*", "{b,x[!]}", "\\[!c\\]", "[^!d]", "[^-g]", "[e!]", "[\\[!]", "{{[!f]}}",
            "*.tmp",
        ];
        let novas = [
            "[\\!a]*",
            "{b,x[\\!]}",
            "\\[!c\\]",
            "[^!d]",
            "[^\\-g]",
            "[e!]",
            "[\\[!]",
            "{{[!f]}}",
            "*.tmp",
        ];
        let texto = |regras: &[&str]| regras.iter().map(|r| format!("- {r}")).collect::<Vec<_>>();
        let gravar = |ajustes: &serde_json::Value| {
            let mut pastas: serde_json::Value =
                serde_json::from_str(include_str!("../tests/fixtures/v1.2.1/profiles.json"))
                    .unwrap();
            pastas[0]["filtersApplied"] = texto(&regras).join("\n").into();
            std::fs::write(dir.join("settings.json"), ajustes.to_string()).unwrap();
            std::fs::write(dir.join("profiles.json"), pastas.to_string()).unwrap();
        };
        let mut ajustes: serde_json::Value = serde_json::from_str(antigo).unwrap();
        ajustes["ignoreRules"] = regras.to_vec().into();
        gravar(&ajustes);
        let state = AppState::load(dir.clone());
        let lidos = state.settings.lock().await.clone();
        assert_eq!(lidos.ignore_rules, novas);
        let pastas = state.profiles.lock().await.clone();
        assert_eq!(
            pastas[0].filters_applied.as_deref(),
            Some(texto(&novas).join("\n").as_str())
        );
        // Gravado por esta versão, a regra já foi escrita para o motor de agora.
        let mut ajustes = serde_json::to_value(&lidos).unwrap();
        ajustes["ignoreRules"] = regras.to_vec().into();
        gravar(&ajustes);
        let state = AppState::load(dir.clone());
        assert_eq!(state.settings.lock().await.ignore_rules, regras);
        let pastas = state.profiles.lock().await.clone();
        assert_eq!(
            pastas[0].filters_applied.as_deref(),
            Some(texto(&regras).join("\n").as_str())
        );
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

    /// O disco da cópia das listas pode demorar: a tela, a pausa e as outras pastas
    /// não esperam por ele, e a pasta só deixa de estar em andamento no fim.
    #[tokio::test(flavor = "multi_thread", worker_threads = 3)]
    #[allow(clippy::await_holding_lock)] // é o que segura o disco
    async fn concluir_job_nao_prende_as_tarefas_durante_o_disco() {
        let dir = pasta_temporaria("concluir-disco");
        let state = std::sync::Arc::new(AppState::load(dir.clone()));
        let registro = crate::commands::registro_de_tarefa("a");
        state.jobs.lock().await.insert(1, registro);
        let disco = crate::commands::prender_listas();
        let concluir = |state: std::sync::Arc<AppState>| {
            tokio::spawn(async move { state.concluir_job(1, 0, None, true).await })
        };
        let primeira = concluir(state.clone());
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let prazo = std::time::Duration::from_secs(1);
        let pendente = tokio::time::timeout(prazo, state.perfil_tem_job_pendente("a")).await;
        let segunda = tokio::time::timeout(prazo, concluir(state.clone())).await;
        let terceira = tokio::time::timeout(prazo, state.concluir_se_pendente(1, 0)).await;
        drop(disco);
        assert_eq!(primeira.await.unwrap(), Conclusao::Aplicar);
        assert_eq!(pendente, Ok(true), "a próxima rodada começaria cedo demais");
        assert_eq!(segunda.unwrap().unwrap(), Conclusao::Nada);
        assert_eq!(terceira, Ok(false));
        assert!(!state.perfil_tem_job_pendente("a").await);
        assert_eq!(state.mark_job_done(1, 0).await, Conclusao::Nada);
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
            modo: Default::default(),
            lixeira: None,
        };
        state.jobs.lock().await.insert(1, registro("a"));
        state.jobs.lock().await.insert(2, registro("b"));

        // Parada (como `stop_profile_jobs` faz): o resultado tardio é ignorado.
        state.mark_job_done(1, 0).await;
        assert_ne!(
            state
                .concluir_job_detalhado(1, 0, Some(vec!["x".into()]))
                .await,
            Conclusao::Aplicar
        );
        assert_eq!(state.jobs.lock().await[&1].escritas_locais, None);
        // A mesma id de outra geração (daemon novo) não é concluída por engano.
        assert_ne!(
            state.concluir_job_detalhado(2, 1, None).await,
            Conclusao::Aplicar
        );
        state.pedir_parada(2, 1).await;
        assert!(!state.jobs.lock().await[&2].parada_pedida);
        assert!(!state.jobs.lock().await[&2].done);
        // Conclusão normal do monitor continua valendo.
        assert_eq!(
            state.concluir_job_detalhado(2, 0, None).await,
            Conclusao::Aplicar
        );
        assert_ne!(
            state.concluir_job_detalhado(99, 0, None).await,
            Conclusao::Aplicar
        );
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
            modo: Default::default(),
            lixeira: None,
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
            modo: Default::default(),
            lixeira: None,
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

#[cfg(test)]
mod testes_dos_avisos_de_cota {
    use super::AppState;
    use crate::{cota::Nivel, models::AccountUsage};

    fn leitura(conta: &str, used: u64) -> AccountUsage {
        AccountUsage {
            account: conta.to_string(),
            label: conta.to_string(),
            provider: "drive".to_string(),
            total: Some(100),
            used: Some(used),
            free: None,
            error: None,
            stale: false,
            nivel: Nivel::Normal,
        }
    }

    #[tokio::test]
    async fn nivel_avisado_sobrevive_a_reabertura_e_conta_removida_sai_do_arquivo() {
        let dir = std::env::temp_dir().join(format!("brisasync-avisos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("pasta temporária");

        let state = AppState::load(dir.clone());
        for conta in ["A", "B", "C"] {
            assert_eq!(
                state.anotar_cota(&leitura(conta, 91)).await,
                Some((Nivel::Alta, 91))
            );
        }

        let state = AppState::load(dir.clone());
        assert_eq!(state.anotar_cota(&leitura("A", 92)).await, None);
        state.esquecer_nivel_de_cota("A").await;
        // Removida por fora do app: só as contas que ainda existem ficam.
        state.manter_niveis_de_cota(&["B"]).await;

        let state = AppState::load(dir.clone());
        let niveis = state.niveis_de_cota.lock().await;
        assert_eq!(niveis.len(), 1);
        assert_eq!(niveis.get("B"), Some(&Nivel::Alta));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// O modo de cada pasta em disco: `profiles.json` (que a 1.2.1 lê e trata como
/// dois sentidos) e `profiles-backup.json`.
#[cfg(test)]
mod testes_do_modo_em_disco {
    use super::AppState;
    use crate::models::{Modo, Profile};
    use serde_json::{json, Value};
    use std::path::{Path, PathBuf};

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "brisasync-modo-{nome}-{}-{}",
            std::process::id(),
            crate::models::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Uma pasta como fica em disco. `modo` nulo = campo ausente.
    fn registro(id: &str, modo: Value) -> Value {
        let mut registro = json!({
            "id": id, "account": "A", "remotePath": format!("nuvem-{id}"),
            "localPath": format!("/tmp/brisasync-nao-existe/{id}"),
            "enabled": true, "resyncNeeded": false,
        });
        if !modo.is_null() {
            registro["modo"] = modo;
        }
        registro
    }

    fn pasta(id: &str, modo: Modo) -> Profile {
        serde_json::from_value(registro(id, modo.into())).unwrap()
    }

    fn escrever(dir: &Path, nome: &str, registros: &[Value]) {
        std::fs::write(dir.join(nome), serde_json::to_vec(registros).unwrap()).unwrap();
    }

    fn ids_em(dir: &Path, nome: &str) -> Vec<String> {
        let bytes = std::fs::read(dir.join(nome)).unwrap();
        let registros: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
        registros
            .iter()
            .map(|r| r["id"].as_str().unwrap().to_string())
            .collect()
    }

    async fn lidas(state: &AppState) -> Vec<(String, Modo, bool)> {
        let pastas = state.profiles.lock().await;
        pastas
            .iter()
            .map(|p| (p.id.clone(), p.modo.clone(), p.enabled))
            .collect()
    }

    #[tokio::test]
    async fn ida_e_volta_preserva_modo_e_ordem_sem_backup_no_arquivo_antigo() {
        let dir = pasta_temporaria("ida-e-volta");
        let mut pastas = vec![
            pasta("a", Modo::ParaNuvem),
            pasta("b", Modo::DoisSentidos),
            pasta("c", Modo::DaNuvem),
            pasta("d", Modo::ParaNuvem),
            pasta("e", Modo::DoisSentidos),
        ];
        pastas[0].last_sync = Some(1_797_900_000_000);
        pastas[2].excluded_folders = vec!["Rascunhos".into()];
        pastas[3].sync_interval_min = Some(15);
        AppState::load(dir.clone()).save_profiles(&pastas).unwrap();

        assert_eq!(ids_em(&dir, "profiles.json"), ["b", "e"]);
        assert_eq!(ids_em(&dir, "profiles-backup.json"), ["a", "c", "d"]);
        let antigo = std::fs::read_to_string(dir.join("profiles.json")).unwrap();
        assert!(!antigo.contains("Nuvem\""), "{antigo}");

        let state = AppState::load(dir.clone());
        assert!(state.recuperacao.is_empty(), "{:?}", state.recuperacao);
        assert_eq!(
            serde_json::to_value(&*state.profiles.lock().await).unwrap(),
            serde_json::to_value(&pastas).unwrap()
        );

        // Removido o último backup, ele não volta ao reabrir.
        pastas.retain(|p| p.modo == Modo::DoisSentidos);
        state.save_profiles(&pastas).unwrap();
        assert!(ids_em(&dir, "profiles-backup.json").is_empty());
        assert_eq!(lidas(&AppState::load(dir.clone())).await.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn backup_corrompido_usa_a_copia_e_avisa() {
        let dir = pasta_temporaria("bak");
        let mut pastas = vec![pasta("a", Modo::DoisSentidos), pasta("b", Modo::ParaNuvem)];
        let state = AppState::load(dir.clone());
        state.save_profiles(&pastas).unwrap();
        pastas[1].last_sync = Some(5);
        state.save_profiles(&pastas).unwrap();
        std::fs::write(dir.join("profiles-backup.json"), b"[{ lixo").unwrap();

        let state = AppState::load(dir.clone());
        assert_eq!(
            lidas(&state).await,
            [
                ("a".to_string(), Modo::DoisSentidos, true),
                ("b".to_string(), Modo::ParaNuvem, true)
            ]
        );
        assert_eq!(state.recuperacao.len(), 1);
        assert!(state.recuperacao[0].contains("profiles-backup.json"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn backup_e_copia_corrompidos_nao_perdem_as_pastas_de_dois_sentidos() {
        let dir = pasta_temporaria("bak-ruim");
        escrever(&dir, "profiles.json", &[registro("a", Value::Null)]);
        for nome in ["profiles-backup.json", "profiles-backup.json.bak"] {
            std::fs::write(dir.join(nome), b"[{ lixo").unwrap();
        }
        let state = AppState::load(dir.clone());
        assert_eq!(lidas(&state).await.len(), 1);
        assert_eq!(state.recuperacao.len(), 1);
        // Gravar depois disso não apaga o arquivo ruim: ele está guardado.
        state.save_profiles(&[pasta("b", Modo::DaNuvem)]).unwrap();
        assert_eq!(
            std::fs::read(dir.join("profiles-backup.json.corrompido")).unwrap(),
            b"[{ lixo"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn backup_que_nao_se_deixa_ler_trava_a_gravacao() {
        let dir = pasta_temporaria("ilegivel");
        escrever(&dir, "profiles.json", &[registro("a", Value::Null)]);
        std::fs::create_dir(dir.join("profiles-backup.json")).unwrap();
        let state = AppState::load(dir.clone());
        assert_eq!(lidas(&state).await.len(), 1);
        assert_eq!(state.recuperacao.len(), 1);
        assert!(state.save_profiles(&[]).is_err());
        assert_eq!(ids_em(&dir, "profiles.json"), ["a"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn falha_ao_gravar_um_dos_arquivos_nao_altera_a_memoria() {
        for nome in ["profiles.json", "profiles-backup.json"] {
            let dir = pasta_temporaria(&format!("falha-{nome}"));
            let state = AppState::load(dir.clone());
            // Um diretório no lugar do arquivo: o `rename` falha, também como root.
            std::fs::create_dir(dir.join(nome)).unwrap();
            let resultado = state
                .editar_perfis(|perfis| {
                    perfis.push(pasta("a", Modo::DoisSentidos));
                    perfis.push(pasta("b", Modo::ParaNuvem));
                    Ok(())
                })
                .await;
            assert!(resultado.is_err(), "{nome}");
            assert!(state.profiles.lock().await.is_empty(), "{nome}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Com um arquivo só por operação, a falha do outro não deixa a mudança pela
    /// metade (um backup removido na tela que voltaria, ou o contrário).
    #[test]
    fn mexer_num_backup_nao_regrava_as_pastas_de_dois_sentidos() {
        let dir = pasta_temporaria("um-so");
        let state = AppState::load(dir.clone());
        let mut pastas = vec![pasta("a", Modo::DoisSentidos), pasta("b", Modo::ParaNuvem)];
        state.save_profiles(&pastas).unwrap();
        let antes = std::fs::read(dir.join("profiles.json")).unwrap();
        pastas[1].last_sync = Some(5);
        state.save_profiles(&pastas).unwrap();
        assert_eq!(std::fs::read(dir.join("profiles.json")).unwrap(), antes);
        assert!(dir.join("profiles-backup.json.bak").exists());
        // A cópia, porém, acompanha o arquivo.
        assert_eq!(std::fs::read(dir.join("profiles.json.bak")).unwrap(), antes);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Trocar o modo é remover a pasta e adicionar o mesmo par como backup: a
    /// recuperação de `profiles.json` não pode trazer de volta a de dois sentidos.
    #[tokio::test]
    async fn copia_velha_nao_devolve_a_pasta_que_virou_backup() {
        let dir = pasta_temporaria("copia-velha");
        let state = AppState::load(dir.clone());
        state
            .save_profiles(&[pasta("x", Modo::DoisSentidos)])
            .unwrap();
        state.save_profiles(&[]).unwrap();
        let mut novo = pasta("y", Modo::ParaNuvem);
        novo.remote_path = "nuvem-x".into();
        for rodada in 0..3 {
            novo.last_sync = Some(rodada);
            state.save_profiles(std::slice::from_ref(&novo)).unwrap();
        }
        std::fs::write(dir.join("profiles.json"), b"").unwrap();
        assert_eq!(
            lidas(&AppState::load(dir.clone())).await,
            [("y".to_string(), Modo::ParaNuvem, true)]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn gravar_so_o_backup_deixa_copia_das_de_dois_sentidos() {
        let dir = pasta_temporaria("sem-copia");
        let state = AppState::load(dir.clone());
        let mut pastas = vec![pasta("a", Modo::DoisSentidos), pasta("b", Modo::ParaNuvem)];
        for rodada in 0..3 {
            pastas[1].last_sync = Some(rodada);
            state.save_profiles(&pastas).unwrap();
        }
        std::fs::write(dir.join("profiles.json"), b"").unwrap();
        assert_eq!(lidas(&AppState::load(dir.clone())).await.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Queda entre mover o ilegível para `.corrompido` e devolver a cópia.
    #[tokio::test]
    async fn arquivo_ausente_com_copia_boa_e_recuperado_com_aviso() {
        let dir = pasta_temporaria("ausente");
        escrever(&dir, "profiles.json", &[registro("a", Value::Null)]);
        escrever(
            &dir,
            "profiles-backup.json.bak",
            &[registro("b", json!("paraNuvem"))],
        );
        let state = AppState::load(dir.clone());
        assert_eq!(lidas(&state).await.len(), 2);
        assert_eq!(state.recuperacao.len(), 1);
        assert!(state.recuperacao[0].contains("profiles-backup.json"));
        // Recuperado de vez: a abertura seguinte não avisa de novo.
        assert!(AppState::load(dir.clone()).recuperacao.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ordem_invalida_nao_derruba_os_outros_backups() {
        for ordem in [json!(-1), json!("1"), json!(1.5), json!({}), Value::Null] {
            let dir = pasta_temporaria("ordem");
            let mut ruim = registro("z", json!("daNuvem"));
            ruim["ordem"] = ordem.clone();
            escrever(
                &dir,
                "profiles-backup.json",
                &[registro("b", json!("paraNuvem")), ruim],
            );
            let state = AppState::load(dir.clone());
            assert_eq!(lidas(&state).await.len(), 2, "{ordem}");
            assert!(state.recuperacao.is_empty(), "{ordem}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test]
    async fn backup_posto_a_mao_no_arquivo_antigo_muda_de_arquivo() {
        let dir = pasta_temporaria("a-mao");
        escrever(
            &dir,
            "profiles.json",
            &[
                registro("a", json!("daNuvem")),
                registro("b", Value::Null),
                registro("x", json!("doisSentidos")),
            ],
        );
        // Também é o que fica se o app cair entre as duas gravações.
        escrever(
            &dir,
            "profiles-backup.json",
            &[registro("x", json!("paraNuvem"))],
        );
        let state = AppState::load(dir.clone());
        assert_eq!(
            lidas(&state).await,
            [
                ("a".to_string(), Modo::DaNuvem, true),
                ("b".to_string(), Modo::DoisSentidos, true),
                ("x".to_string(), Modo::ParaNuvem, true)
            ]
        );
        let pastas = state.profiles.lock().await.clone();
        state.save_profiles(&pastas).unwrap();
        assert_eq!(ids_em(&dir, "profiles.json"), ["b"]);
        assert_eq!(ids_em(&dir, "profiles-backup.json"), ["a", "x"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn modo_desconhecido_fica_desativado_e_volta_igual_ao_arquivo() {
        for arquivo in ["profiles.json", "profiles-backup.json"] {
            for modo in [json!("espelho"), json!({"tipo": 7})] {
                let dir = pasta_temporaria("futuro");
                escrever(&dir, "profiles.json", &[registro("a", Value::Null)]);
                let mut registros = vec![registro("f", modo.clone())];
                if arquivo == "profiles.json" {
                    registros.push(registro("a", Value::Null));
                }
                escrever(&dir, arquivo, &registros);
                let state = AppState::load(dir.clone());
                let mut pastas = lidas(&state).await;
                pastas.sort_by(|x, y| x.0.cmp(&y.0));
                assert_eq!(
                    pastas,
                    [
                        ("a".to_string(), Modo::DoisSentidos, true),
                        ("f".to_string(), Modo::Desconhecido(modo.clone()), false)
                    ]
                );
                assert_eq!(state.recuperacao.len(), 1, "{:?}", state.recuperacao);

                let pastas = state.profiles.lock().await.clone();
                state.save_profiles(&pastas).unwrap();
                // Nunca onde a 1.2.1 o leria como dois sentidos.
                assert_eq!(ids_em(&dir, "profiles.json"), ["a"]);
                let bytes = std::fs::read(dir.join("profiles-backup.json")).unwrap();
                let gravado: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(gravado[0]["modo"], modo);
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }

    /// No arquivo dos backups, um registro sem modo (ou com o modo errado) não
    /// vira dois sentidos.
    #[tokio::test]
    async fn arquivo_dos_backups_nunca_traz_dois_sentidos() {
        let dir = pasta_temporaria("sem-modo");
        escrever(
            &dir,
            "profiles-backup.json",
            &[
                registro("a", Value::Null),
                registro("b", json!("doisSentidos")),
            ],
        );
        for _ in 0..2 {
            let state = AppState::load(dir.clone());
            let nulo = Modo::Desconhecido(Value::Null);
            assert_eq!(
                lidas(&state).await,
                [
                    ("a".to_string(), nulo.clone(), false),
                    ("b".to_string(), nulo, false)
                ]
            );
            let pastas = state.profiles.lock().await.clone();
            state.save_profiles(&pastas).unwrap();
            assert!(ids_em(&dir, "profiles.json").is_empty());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Voltar à 1.2.1, adicionar lá uma pasta por cima do backup (que ela não vê)
    /// e abrir a 1.3.0 de novo: o backup fica parado, com aviso.
    #[tokio::test]
    async fn backup_sobreposto_por_pasta_criada_na_1_2_1_fica_desativado() {
        let sobrepostas = [
            json!({ "localPath": "/tmp/brisasync-nao-existe/b/dentro" }),
            json!({ "remotePath": "nuvem-b/dentro" }),
        ];
        for mudanca in sobrepostas {
            let dir = pasta_temporaria("sobreposta");
            let state = AppState::load(dir.clone());
            state
                .save_profiles(&[pasta("b", Modo::ParaNuvem), pasta("c", Modo::DaNuvem)])
                .unwrap();
            let mut nova = registro("n", Value::Null);
            for (campo, valor) in mudanca.as_object().unwrap() {
                nova[campo] = valor.clone();
            }
            // Desativada na 1.2.1, ela não roda: o backup segue.
            let mut desligada = nova.clone();
            desligada["enabled"] = json!(false);
            escrever(&dir, "profiles.json", &[desligada]);
            let state = AppState::load(dir.clone());
            assert!(state.recuperacao.is_empty(), "{:?}", state.recuperacao);
            assert!(lidas(&state).await.iter().any(|p| p.0 == "b" && p.2));

            escrever(&dir, "profiles.json", &[nova]);
            let state = AppState::load(dir.clone());
            let ligadas: Vec<String> = lidas(&state)
                .await
                .into_iter()
                .filter(|p| p.2)
                .map(|p| p.0)
                .collect();
            assert_eq!(ligadas, ["c", "n"], "{mudanca}");
            assert_eq!(state.recuperacao.len(), 1);
            assert!(state.recuperacao[0].contains("nuvem-b"));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

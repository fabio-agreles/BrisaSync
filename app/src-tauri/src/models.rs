use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub name: String,
    pub provider: String,
    pub label: String,
    /// Qual projeto OAuth autorizou a conta: `rclone` (o compartilhado, sem
    /// `client_id`), `brisasync` (o embutido no build) ou `usuario` (o que a pessoa
    /// colou em Ajustes → Avançado).
    pub client_origem: String,
}

/// Em que sentido os arquivos de uma pasta andam. Escolhido na criação e fixo
/// depois disso: trocar é remover e adicionar a pasta.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Value", into = "Value")]
pub enum Modo {
    #[default]
    DoisSentidos,
    /// Backup do computador na nuvem: nada é apagado na nuvem.
    ParaNuvem,
    /// Backup da nuvem no computador: nada é apagado no computador.
    DaNuvem,
    /// Valor que esta versão não conhece (gravado por uma mais nova). Guardado
    /// como veio, para voltar igual ao arquivo; a pasta fica desativada e nunca
    /// roda. Jamais vira `DoisSentidos`, que poderia apagar arquivos.
    Desconhecido(Value),
}

impl Modo {
    /// Cópia em um só sentido: nunca passa pelo bisync.
    pub fn e_backup(&self) -> bool {
        matches!(self, Self::ParaNuvem | Self::DaNuvem)
    }
}

impl From<Value> for Modo {
    fn from(valor: Value) -> Self {
        match valor.as_str() {
            Some("doisSentidos") => Self::DoisSentidos,
            Some("paraNuvem") => Self::ParaNuvem,
            Some("daNuvem") => Self::DaNuvem,
            _ => Self::Desconhecido(valor),
        }
    }
}

impl From<Modo> for Value {
    fn from(modo: Modo) -> Self {
        match modo {
            Modo::DoisSentidos => "doisSentidos".into(),
            Modo::ParaNuvem => "paraNuvem".into(),
            Modo::DaNuvem => "daNuvem".into(),
            Modo::Desconhecido(valor) => valor,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub account: String,
    pub remote_path: String,
    pub local_path: String,
    pub enabled: bool,
    pub resync_needed: bool,
    #[serde(default)]
    pub last_sync: Option<u64>,
    #[serde(default)]
    pub last_error: Option<String>,
    /// Causa estável de `last_error` (`texto::codigo_do_erro`), para a tela
    /// escolher a mensagem e a ação sem ler o texto. `None` em erros gravados
    /// por versões anteriores ou sem causa conhecida.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error_code: Option<String>,
    #[serde(default)]
    pub last_bytes: u64,
    #[serde(default)]
    pub excluded_folders: Vec<String>,
    /// Intervalo próprio desta pasta em minutos (`None` = usa o ajuste global).
    #[serde(default)]
    pub sync_interval_min: Option<u64>,
    /// Regras de filtro (uma por linha) com que as listas do bisync desta pasta
    /// foram montadas na última rodada bem-sucedida. Quando as regras mudam, o
    /// bisync precisa de `--resync`: os itens recém-excluídos somem das listas e
    /// pareceriam exclusões ("too many deletes"). `None` = perfil de uma versão
    /// em que os filtros não chegavam ao rclone, ou seja, nenhuma regra.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filters_applied: Option<String>,
    /// O bisync parou com "too many deletes": a rodada apagaria arquivos demais
    /// de um lado (ver `Settings::max_exclusoes`). A pasta espera o usuário escolher entre
    /// confirmar as exclusões (`force`) e restaurar os arquivos (`--resync`);
    /// o agendador não a roda sozinho enquanto isso. Vale também para "all
    /// files were changed" (`last_error_code` = `todos_mudaram`), a outra trava
    /// do bisync que só cede com `force`.
    #[serde(default)]
    pub deletes_blocked: bool,
    /// Arquivos que a pasta tinha ao fim da última rodada boa. Reserva para
    /// converter o `Settings::max_exclusoes` em porcentagem quando a lista do
    /// bisync não se deixa ler; `None` = desconhecido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub itens_na_ultima_rodada: Option<u64>,
    /// Ausente nos arquivos até a 1.2.1, que só tinham dois sentidos.
    #[serde(default)]
    pub modo: Modo,
    /// Num backup, a pessoa aceitou que a origem está vazia. Volta a `false`
    /// quando a origem tem arquivos de novo.
    #[serde(default)]
    pub vazio_aceito: bool,
}

impl Profile {
    /// Caminho do rclone para a pasta na nuvem: `conta:Documentos`.
    pub fn remote(&self) -> String {
        format!("{}:{}", self.account, self.remote_path)
    }

    /// Uma rodada falhou e o rclone exigiu `--resync`. O resync junta os dois
    /// lados e traria de volta o que foi apagado desde a última rodada boa, então
    /// a pasta espera o usuário confirmar, como nas exclusões barradas: nenhuma
    /// rodada automática a ressincroniza. O `resync_needed` de uma edição da
    /// pasta (conta, caminhos, filtros) não tem esse código e segue sozinho.
    pub fn espera_ressincronizar(&self) -> bool {
        self.resync_needed && self.last_error_code.as_deref() == Some(CODIGO_RESSINCRONIZAR)
    }
}

/// Código de `last_error_code` para "o rclone exige `--resync`"
/// (`monitor::texto::codigo_do_erro`; a tela usa o mesmo em `src/lib/erros.ts`).
pub const CODIGO_RESSINCRONIZAR: &str = "ressincronizar";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProfile {
    pub account: String,
    pub remote_path: String,
    pub local_path: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub excluded_folders: Vec<String>,
    #[serde(default)]
    pub modo: Modo,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub name: String,
    pub size: u64,
    pub bytes: u64,
    pub percent: f64,
    pub speed: f64,
    pub eta: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub engine_ready: bool,
    pub paused: bool,
    pub pause_until: Option<u64>,
    pub running: bool,
    pub speed: f64,
    pub bytes: u64,
    pub total_bytes: u64,
    pub errors: u64,
    pub transfers: Vec<Transfer>,
    pub jobs: usize,
    /// Ids das pastas com rodada em preparação ou em andamento (vazio em pausa).
    pub running_profiles: Vec<String>,
    /// Ids das pastas que esperam outra terminar para começar (vazio em pausa).
    pub queued_profiles: Vec<String>,
    /// Por que a sincronização automática está esperando (`condicoes`).
    pub esperando: Option<crate::condicoes::Motivo>,
    /// Só estas pastas esperam; `None` = todas.
    pub esperando_pastas: Option<Vec<String>>,
}

impl Snapshot {
    pub fn stopped(paused: bool) -> Self {
        Self {
            engine_ready: false,
            paused,
            pause_until: None,
            running: false,
            speed: 0.0,
            bytes: 0,
            total_bytes: 0,
            errors: 0,
            transfers: Vec::new(),
            jobs: 0,
            running_profiles: Vec::new(),
            queued_profiles: Vec::new(),
            esperando: None,
            esperando_pastas: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEntry {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
    pub modified: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub id: String,
    pub folder: String,
    pub local_folder: String,
    pub base_name: String,
    pub path1: Option<String>,
    pub path2: Option<String>,
    pub path1_size: Option<u64>,
    pub path2_size: Option<u64>,
    pub path1_modified: Option<u64>,
    pub path2_modified: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashItem {
    pub id: String,
    pub name: String,
    pub relative_path: String,
    pub size: u64,
    pub deleted_at: u64,
    pub profile_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountUsage {
    pub account: String,
    pub label: String,
    pub provider: String,
    pub total: Option<u64>,
    pub used: Option<u64>,
    pub free: Option<u64>,
    /// Motivo de a leitura ter falhado nesta rodada (fica também no tooltip).
    pub error: Option<String>,
    /// `true` quando os números vieram de uma leitura anterior — é o que evita
    /// trocar a cota por “indisponível” a cada solavanco da API.
    pub stale: bool,
    /// Ocupação dos números acima, para a tela destacar a nuvem quase cheia.
    pub nivel: crate::cota::Nivel,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthInfo {
    /// `usuario`, `brisasync` ou `rclone`.
    pub fonte: String,
    /// `client_id` do projeto em vigor (público; o segredo nunca sai daqui).
    pub client_id: Option<String>,
    /// Mesma ideia para o Dropbox: `usuario`, `brisasync` ou `rclone`.
    pub dropbox_fonte: String,
    /// `app key` do app do Dropbox em vigor (pública; o secret nunca sai daqui).
    pub dropbox_client_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// Versão publicada, sem o `v` do tag.
    pub version: String,
    /// Página da release, para abrir no navegador.
    pub url: String,
    /// URL direta do pacote compatível com este sistema (quando disponível).
    pub asset_url: Option<String>,
    /// Nome do arquivo do pacote compatível.
    pub asset_name: Option<String>,
    /// Comando de terminal, quando o app veio de um gerenciador de pacotes.
    pub comando: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub available: bool,
    pub version: Option<String>,
    pub binary: Option<String>,
    pub accounts: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub at: u64,
    #[serde(default)]
    pub profile: Option<String>,
    /// O que cada arquivo fez nesta sincronização (vazio quando não houve
    /// movimento ou em registros gravados antes desta versão).
    #[serde(default)]
    pub files: Vec<FileChange>,
    /// Quantas mudanças de cada ação (`sent`, `received`…) aconteceram além das
    /// listadas em `files`, que guarda só as primeiras. Vazio quando a lista
    /// está completa e em registros gravados antes desta versão.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files_omitted: BTreeMap<String, u32>,
}

/// Uma linha do histórico por arquivo, já traduzida para o ponto de vista do
/// usuário: subiu, desceu ou foi apagado de um dos lados.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub name: String,
    /// `sent` | `received` | `deletedRemote` | `deletedLocal`
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub bandwidth_up: String,
    #[serde(default)]
    pub bandwidth_down: String,
    #[serde(default = "default_true")]
    pub notifications: bool,
    #[serde(default)]
    pub ignore_rules: Vec<String>,
    #[serde(default)]
    pub proxy: String,
    #[serde(default = "default_true")]
    pub auto_retry: bool,
    /// Sincroniza sozinho: por intervalo e ao detectar mudanças na pasta local.
    #[serde(default = "default_true")]
    pub auto_sync: bool,
    /// Intervalo da verificação automática, em minutos.
    #[serde(default = "default_interval")]
    pub sync_interval_min: u64,
    /// Credenciais OAuth próprias para o Google Drive (Google Cloud Console).
    /// Vazias = usa o projeto compartilhado do rclone.
    #[serde(default)]
    pub drive_client_id: String,
    #[serde(default)]
    pub drive_client_secret: String,
    /// Só para a interface: há um segredo do Drive gravado. O segredo em si não
    /// vai ao webview (`get_settings` o devolve vazio); ao salvar, segredo vazio
    /// com esta flag ligada mantém o que está gravado.
    #[serde(default)]
    pub drive_secret_salvo: bool,
    /// App próprio do Dropbox (App Console): `app key` e `app secret`.
    /// Vazios = usa o app do BrisaSync embutido no build ou, sem ele, o do rclone.
    #[serde(default)]
    pub dropbox_client_id: String,
    #[serde(default)]
    pub dropbox_client_secret: String,
    /// Mesma ideia de `drive_secret_salvo`, para o app secret do Dropbox.
    #[serde(default)]
    pub dropbox_secret_salvo: bool,
    /// Idioma da interface: "pt" (padrão) ou "en".
    #[serde(default = "default_language")]
    pub language: String,
    /// Fechar a janela encerra o app. Desligado (padrão): a janela some, o app
    /// continua na bandeja e a sincronização não é interrompida.
    #[serde(default)]
    pub close_quits: bool,
    /// Política de conflito: "ask" (padrão), "newer", "remote" ou "local".
    #[serde(default = "default_conflict_policy")]
    pub conflict_policy: String,
    /// Procura atualização sozinho (ao abrir e uma vez por dia). Ligado por
    /// padrão; desligado, o GitHub só é consultado pelo botão Verificar.
    #[serde(default = "default_true")]
    pub check_updates: bool,
    /// Quantos arquivos uma rodada pode apagar de um lado antes de parar e
    /// perguntar; 0 = só quando passar da metade, que vale sempre.
    #[serde(default = "default_max_exclusoes")]
    pub max_exclusoes: u64,
    /// Sozinho, só sincroniza neste horário do computador, em minutos desde a
    /// meia-noite (ver `condicoes`). `None` = a qualquer hora.
    #[serde(default, deserialize_with = "minuto_do_arquivo")]
    pub janela_inicio: Option<u16>,
    #[serde(default, deserialize_with = "minuto_do_arquivo")]
    pub janela_fim: Option<u16>,
    /// Sozinho, espera a tomada com a bateria abaixo desta porcentagem.
    #[serde(default, deserialize_with = "porcentagem_do_arquivo")]
    pub pausar_na_bateria: Option<u8>,
    /// Sozinho, espera sair de uma rede marcada como limitada no sistema.
    #[serde(default)]
    pub pausar_em_rede_limitada: bool,
}

/// Um número que não cabe no campo não pode invalidar o arquivo inteiro: vira o
/// maior valor, que `condicoes` ignora e `save_settings` recusa.
fn minuto_do_arquivo<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<u16>, D::Error> {
    let valor = Option::<Value>::deserialize(de)?;
    Ok(valor.map(|valor| serde_json::from_value(valor).unwrap_or(u16::MAX)))
}

/// Como `minuto_do_arquivo`.
fn porcentagem_do_arquivo<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<u8>, D::Error> {
    let valor = Option::<Value>::deserialize(de)?;
    Ok(valor.map(|valor| serde_json::from_value(valor).unwrap_or(u8::MAX)))
}

fn default_conflict_policy() -> String {
    "ask".to_string()
}

fn default_theme() -> String {
    "system".to_string()
}

fn default_language() -> String {
    "pt".to_string()
}

fn default_max_exclusoes() -> u64 {
    500
}

fn default_interval() -> u64 {
    5
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            bandwidth_up: String::new(),
            bandwidth_down: String::new(),
            notifications: true,
            ignore_rules: vec![
                "*.tmp".to_string(),
                ".git/".to_string(),
                "node_modules/".to_string(),
            ],
            proxy: String::new(),
            auto_retry: true,
            auto_sync: true,
            sync_interval_min: default_interval(),
            drive_client_id: String::new(),
            drive_client_secret: String::new(),
            drive_secret_salvo: false,
            dropbox_client_id: String::new(),
            dropbox_client_secret: String::new(),
            dropbox_secret_salvo: false,
            language: default_language(),
            close_quits: false,
            conflict_policy: default_conflict_policy(),
            check_updates: true,
            max_exclusoes: default_max_exclusoes(),
            janela_inicio: None,
            janela_fim: None,
            pausar_na_bateria: None,
            pausar_em_rede_limitada: false,
        }
    }
}

/// Resultado de `operations/size`: quanto ocupa uma pasta na nuvem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSize {
    pub count: u64,
    pub bytes: u64,
    /// Itens cujo tamanho o provedor não informa (docs nativos do Google, por exemplo).
    pub sizeless: u64,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

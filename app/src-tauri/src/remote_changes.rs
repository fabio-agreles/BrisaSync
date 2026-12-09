//! Detecção rápida de alterações remotas via APIs de mudanças (Google Drive
//! Changes API, Microsoft Graph OneDrive Delta API e `list_folder/continue` do
//! Dropbox).
//!
//! Em vez de esperar o intervalo completo (`syncIntervalMin`) para descobrir que
//! um arquivo mudou na nuvem, consultamos apenas o token de alterações a cada
//! 30 segundos. Se não houver novidade, nenhuma tarefa `bisync` é disparada.
//!
//! Quando há novidade, o resultado diz **onde** ela caiu (`Alcance`): só as
//! pastas sincronizadas que contêm o item mudado rodam. Uma mudança em outro
//! canto da conta não acorda todas as pastas dela. O Dropbox já devolve o
//! caminho; o Drive e o OneDrive devolvem IDs, e o caminho é montado subindo
//! pelos pais (com cache das pastas). Quando não dá para saber — item apagado
//! de vez, erro de API, Nextcloud —, vale a conta inteira, como antes.

use crate::{commands::dump_da_configuracao, state::AppState};
use reqwest::StatusCode;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

const REMOTE_POLL_INTERVAL: Duration = Duration::from_secs(30);
/// Páginas de mudanças lidas por consulta. O que sobrar fica para a próxima
/// (30 s depois): uma rajada enorme não trava o supervisor.
const MAX_PAGINAS: usize = 10;
/// Pastas consultadas para montar caminhos numa mesma consulta. Acima disso a
/// conta inteira sincroniza, que é o que aconteceria sem o filtro.
const MAX_BUSCAS_DE_PAIS: usize = 50;
/// Teto do cache de nós por conta; passou, recomeça vazio.
const MAX_NOS: usize = 50_000;

/// Onde caíram as mudanças de uma conta desde a última consulta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Alcance {
    /// Não deu para saber onde: todas as pastas da conta sincronizam.
    Conta,
    /// Caminhos mudados, relativos à raiz da conta (`Documentos/nota.txt`).
    Caminhos(Vec<String>),
}

impl Alcance {
    /// A pasta sincronizada `remote_path` (relativa à raiz da conta; vazia =
    /// a conta inteira) contém alguma das mudanças?
    pub fn afeta(&self, remote_path: &str) -> bool {
        let pasta = normalizar(remote_path);
        match self {
            Alcance::Conta => true,
            Alcance::Caminhos(caminhos) => {
                if pasta.is_empty() {
                    return !caminhos.is_empty();
                }
                let prefixo = format!("{pasta}/");
                caminhos
                    .iter()
                    .map(|c| normalizar(c))
                    .any(|caminho| caminho == pasta || caminho.starts_with(&prefixo))
            }
        }
    }

    fn juntar(self, outro: Alcance) -> Alcance {
        match (self, outro) {
            (Alcance::Caminhos(mut a), Alcance::Caminhos(b)) => {
                a.extend(b);
                Alcance::Caminhos(a)
            }
            _ => Alcance::Conta,
        }
    }
}

/// Comparação sem diferenciar maiúsculas (OneDrive e Dropbox não diferenciam;
/// no Drive, no pior caso, uma pasta a mais sincroniza) e sem `/` nas pontas.
fn normalizar(caminho: &str) -> String {
    caminho.trim_matches('/').to_lowercase()
}

/// Pastas e arquivos já vistos de uma conta: id → (nome, id do pai).
#[derive(Default)]
struct Arvore {
    raiz: Option<String>,
    nos: HashMap<String, (String, Option<String>)>,
}

impl Arvore {
    fn guardar(&mut self, id: &str, nome: &str, pai: Option<&str>) {
        if self.nos.len() >= MAX_NOS {
            self.nos.clear();
        }
        self.nos.insert(
            id.to_string(),
            (nome.to_string(), pai.map(ToString::to_string)),
        );
    }
}

/// Resultado de subir pelos pais de um item.
#[derive(Debug, PartialEq, Eq)]
enum Passo {
    /// Caminho completo a partir da raiz ("" = a própria raiz).
    Caminho(String),
    /// Falta conhecer esta pasta para continuar subindo.
    Falta(String),
    /// O item não está abaixo da raiz da conta (compartilhado comigo, etc.):
    /// nenhuma pasta sincronizada o contém.
    Fora,
}

fn caminho_de(id: &str, nome: &str, pai: Option<&str>, arvore: &Arvore) -> Passo {
    let Some(raiz) = arvore.raiz.as_deref() else {
        return Passo::Fora;
    };
    if id == raiz {
        return Passo::Caminho(String::new());
    }
    let mut partes = vec![nome.to_string()];
    let mut atual = pai.map(ToString::to_string);
    // Profundidade limitada: um ciclo no cache (dados estranhos da API) não
    // pode prender o supervisor.
    for _ in 0..128 {
        match atual {
            None => return Passo::Fora,
            Some(ref p) if p == raiz => {
                partes.reverse();
                return Passo::Caminho(partes.join("/"));
            }
            Some(p) => match arvore.nos.get(&p) {
                Some((nome_do_pai, avo)) => {
                    partes.push(nome_do_pai.clone());
                    atual = avo.clone();
                }
                None => return Passo::Falta(p),
            },
        }
    }
    Passo::Fora
}

/// Um item mudado, como as APIs do Drive e do OneDrive o descrevem.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ItemMudado {
    id: String,
    nome: String,
    pai: Option<String>,
}

/// O que uma página de mudanças diz.
#[derive(Debug, Default, PartialEq, Eq)]
struct Pagina {
    itens: Vec<ItemMudado>,
    /// Houve mudança que não dá para localizar (apagada de vez, sem nome).
    sem_local: bool,
    /// Ainda há páginas (`nextPageToken`/`@odata.nextLink`)?
    continua: Option<String>,
    /// Próximo ponto de partida quando acabou (`newStartPageToken`/`@odata.deltaLink`).
    fim: Option<String>,
}

fn pagina_do_drive(body: &Value) -> Pagina {
    let mut pagina = Pagina {
        continua: texto(body, "nextPageToken"),
        fim: texto(body, "newStartPageToken"),
        ..Pagina::default()
    };
    for mudanca in body
        .get("changes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let arquivo = mudanca.get("file");
        let removido = mudanca.get("removed").and_then(Value::as_bool) == Some(true);
        let id = texto(mudanca, "fileId");
        let nome = arquivo.and_then(|f| texto(f, "name"));
        match (removido, id, nome) {
            (false, Some(id), Some(nome)) => pagina.itens.push(ItemMudado {
                id,
                nome,
                pai: arquivo
                    .and_then(|f| f.get("parents"))
                    .and_then(Value::as_array)
                    .and_then(|pais| pais.first())
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
            }),
            _ => pagina.sem_local = true,
        }
    }
    pagina
}

fn pagina_do_onedrive(body: &Value) -> Pagina {
    let mut pagina = Pagina {
        continua: texto(body, "@odata.nextLink"),
        fim: texto(body, "@odata.deltaLink"),
        ..Pagina::default()
    };
    for item in body
        .get("value")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = texto(item, "id");
        // O delta pode trazer um item apagado só com o id: não dá para dizer
        // em que pasta ele estava.
        let nome = texto(item, "name");
        let pai = item.get("parentReference").and_then(|p| texto(p, "id"));
        match (id, nome) {
            (Some(id), Some(nome)) => pagina.itens.push(ItemMudado { id, nome, pai }),
            (Some(id), None) if item.get("root").is_some() => pagina.itens.push(ItemMudado {
                id,
                nome: String::new(),
                pai: None,
            }),
            _ => pagina.sem_local = true,
        }
    }
    pagina
}

/// Caminhos (`path_lower`) das entradas de uma página do Dropbox.
fn caminhos_do_dropbox(body: &Value) -> Vec<String> {
    body.get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entrada| {
            texto(entrada, "path_lower").or_else(|| texto(entrada, "path_display"))
        })
        .collect()
}

fn texto(valor: &Value, campo: &str) -> Option<String> {
    valor
        .get(campo)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Quantas vezes seguidas a busca de pastas pode falhar antes de o token andar
/// mesmo assim: cada falha já manda sincronizar a conta inteira, então segurar
/// o token para sempre só repetiria o disparo.
const MAX_FALHAS_DE_BUSCA: u32 = 3;

/// Client OAuth para renovar o token do Drive. Sem `client_id` próprio o token
/// foi emitido para o client do rclone e o do app não consegue renová-lo.
pub(crate) fn client_para_renovar(config: &Value) -> Option<(String, String)> {
    let campo = |nome: &str| {
        config
            .get(nome)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
    };
    Some((campo("client_id")?, campo("client_secret")?))
}

/// Endereço da página de mudanças do Drive; inclui os drives compartilhados.
pub(crate) fn url_de_mudancas_do_drive(page_token: &str) -> String {
    format!(
        "https://www.googleapis.com/drive/v3/changes?pageToken={page_token}&pageSize=100&supportsAllDrives=true&includeItemsFromAllDrives=true&fields=newStartPageToken,nextPageToken,changes(fileId,removed,file(name,parents))"
    )
}

/// Dados para falar com o provedor de uma conta.
struct Conta<'a> {
    client: &'a reqwest::Client,
    nome: &'a str,
    provider: &'a str,
    config: &'a Value,
    /// Para gravar no `rclone.conf` o `refresh_token` que a Microsoft rotaciona.
    state: Option<&'a AppState>,
}

#[derive(Default)]
pub struct RemoteWatcher {
    /// Último `pageToken` (Drive), `@odata.deltaLink` (OneDrive), cursor
    /// (Dropbox) ou impressão digital (Nextcloud) por conta.
    tokens: HashMap<String, String>,
    /// `access_token` renovado em memória quando o token do `rclone.conf` expira (401).
    refreshed_tokens: HashMap<String, String>,
    /// `refresh_token` que o `rclone.conf` tinha quando o token em memória foi
    /// renovado: se o conf trouxer outro, o rclone (ou o usuário) renovou/religou
    /// a conta e o renovado em memória é velho.
    origem_do_renovado: HashMap<String, String>,
    /// Pastas já vistas de cada conta (Drive e OneDrive), para montar caminhos.
    arvores: HashMap<String, Arvore>,
    /// Buscas de pasta que falharam em seguida, por conta (Drive e OneDrive).
    falhas_de_busca: HashMap<String, u32>,
    /// Última chamada de `localizar` precisou desistir de achar o caminho.
    busca_falhou: bool,
    /// Endereço do Drive no lugar do Google (só os testes usam).
    #[cfg(test)]
    base_do_drive: Option<String>,
    last_check: Option<Instant>,
    /// Contas cuja API recusou o token (401) mesmo depois de tentar renovar:
    /// quem chama confirma com o rclone e marca as pastas (`tomar_recusadas`).
    recusadas: HashSet<String>,
}

impl RemoteWatcher {
    /// Esquece o token e o cursor de uma conta (removida ou reconectada).
    pub fn esquecer(&mut self, conta: &str) {
        self.tokens.remove(conta);
        self.refreshed_tokens.remove(conta);
        self.origem_do_renovado.remove(conta);
        self.arvores.remove(conta);
        self.falhas_de_busca.remove(conta);
    }

    /// Esquece as contas que já não existem no `rclone.conf`.
    pub fn esquecer_contas_ausentes(&mut self, existentes: &HashSet<String>) {
        let conhecidas: HashSet<String> = self
            .tokens
            .keys()
            .chain(self.refreshed_tokens.keys())
            .chain(self.origem_do_renovado.keys())
            .chain(self.arvores.keys())
            .chain(self.falhas_de_busca.keys())
            .cloned()
            .collect();
        for conta in conhecidas.difference(existentes) {
            self.esquecer(conta);
        }
    }

    /// Verifica se alguma das contas ativas teve alterações na nuvem desde a
    /// última consulta. Devolve, por conta com mudanças, onde elas caíram.
    /// Contas que levaram 401 desde a última chamada (e esvazia a lista).
    pub fn tomar_recusadas(&mut self) -> HashSet<String> {
        std::mem::take(&mut self.recusadas)
    }

    pub async fn check_accounts(
        &mut self,
        state: &AppState,
        active_accounts: &HashSet<String>,
    ) -> HashMap<String, Alcance> {
        let mut changed = HashMap::new();
        if active_accounts.is_empty() {
            return changed;
        }
        if let Some(last) = self.last_check {
            if last.elapsed() < REMOTE_POLL_INTERVAL {
                return changed;
            }
        }
        self.last_check = Some(Instant::now());

        let Ok(dump) = dump_da_configuracao(state).await else {
            return changed;
        };

        self.esquecer_contas_ausentes(&dump.keys().cloned().collect());

        let Ok(client) = crate::rede::construtor()
            .timeout(Duration::from_secs(10))
            .build()
        else {
            return changed;
        };

        for account in active_accounts {
            let Some(config) = dump.get(account) else {
                continue;
            };
            let provider = config
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if provider == "webdav" {
                if self.check_nextcloud(state, account).await {
                    changed.insert(account.clone(), Alcance::Conta);
                }
                continue;
            }
            if provider != "drive" && provider != "onedrive" && provider != "dropbox" {
                continue;
            }
            if self.token_atual(account, config).is_none() {
                continue;
            }
            let conta = Conta {
                client: &client,
                nome: account,
                provider,
                config,
                state: Some(state),
            };

            let alcance = match provider {
                "drive" => self.check_drive(&conta).await,
                "onedrive" => self.check_onedrive(&conta).await,
                "dropbox" => self.check_dropbox(&conta).await,
                _ => None,
            };
            if let Some(alcance) = alcance {
                changed.insert(account.clone(), alcance);
            }
        }

        changed
    }

    fn token_atual(&self, account: &str, config: &Value) -> Option<String> {
        let refresh_do_conf = refresh_token_do_conf(config);
        self.refreshed_tokens
            .get(account)
            .filter(|_| self.origem_do_renovado.get(account) == refresh_do_conf.as_ref())
            .cloned()
            .or_else(|| extract_access_token(config))
    }

    /// Um pedido à API do provedor. Com 401, renova o token uma vez e repete.
    /// `None` para falha de rede, de autorização ou resposta que não é JSON.
    async fn pedir(
        &mut self,
        conta: &Conta<'_>,
        url: &str,
        corpo: Option<&Value>,
    ) -> Option<Value> {
        let montar = |token: &str| {
            let pedido = match corpo {
                Some(corpo) => conta.client.post(url).json(corpo),
                None => conta.client.get(url),
            };
            pedido.bearer_auth(token)
        };
        let token = self.token_atual(conta.nome, conta.config)?;
        let mut resp = montar(&token).send().await.ok()?;
        if resp.status() == StatusCode::UNAUTHORIZED {
            let Some(novo) = self
                .refresh_for_account(conta.state, conta.nome, conta.provider, conta.config)
                .await
            else {
                // Sem renovar não se sabe se é acesso revogado ou só um token
                // que o rclone ainda vai renovar: fica para a confirmação.
                self.recusadas.insert(conta.nome.to_string());
                return None;
            };
            resp = montar(&novo).send().await.ok()?;
            if resp.status() == StatusCode::UNAUTHORIZED {
                self.recusadas.insert(conta.nome.to_string());
            }
        }
        if !resp.status().is_success() {
            return None;
        }
        resp.json::<Value>().await.ok()
    }

    async fn refresh_for_account(
        &mut self,
        state: Option<&AppState>,
        account: &str,
        provider: &str,
        config: &Value,
    ) -> Option<String> {
        let raw = config.get("token").and_then(Value::as_str)?;
        let token: Value = serde_json::from_str(raw).ok()?;
        let mut origem = refresh_token_do_conf(config);
        let novo = match provider {
            "drive" => {
                // Sem client próprio, o token é do client do rclone: renovar com
                // o do app falharia. O próximo `config dump` traz o que o
                // rclone renovou.
                let (client_id, client_secret) = client_para_renovar(config)?;
                crate::login_google::renovar_token(&token, &client_id, &client_secret).await
            }
            "onedrive" => {
                let client_id = config.get("client_id").and_then(Value::as_str);
                let completo = crate::login_microsoft::renovar_token(&token, client_id).await?;
                let acesso = completo
                    .get("access_token")
                    .and_then(Value::as_str)?
                    .to_string();
                // A Microsoft pode trocar o `refresh_token` a cada uso: o novo
                // vai para o conf, senão o antigo morre e a conta pede login.
                let novo_refresh = completo.get("refresh_token").and_then(Value::as_str);
                if let (Some(state), Some(novo_refresh)) = (state, novo_refresh) {
                    if origem.as_deref() != Some(novo_refresh)
                        && gravar_token_no_conf(state, account, &completo).await
                    {
                        origem = Some(novo_refresh.to_string());
                    }
                }
                Some(acesso)
            }
            "dropbox" => {
                let client_id = config.get("client_id").and_then(Value::as_str);
                let client_secret = config.get("client_secret").and_then(Value::as_str);
                crate::login_dropbox::renovar_token(&token, client_id, client_secret).await
            }
            _ => None,
        }?;
        self.refreshed_tokens
            .insert(account.to_string(), novo.clone());
        match origem {
            Some(origem) => self.origem_do_renovado.insert(account.to_string(), origem),
            None => self.origem_do_renovado.remove(account),
        };
        Some(novo)
    }

    async fn check_drive(&mut self, conta: &Conta<'_>) -> Option<Alcance> {
        let Some(mut token) = self.tokens.get(conta.nome).cloned() else {
            let body = self
                .pedir(
                    conta,
                    "https://www.googleapis.com/drive/v3/changes/startPageToken?supportsAllDrives=true",
                    None,
                )
                .await?;
            let inicio = texto(&body, "startPageToken")?;
            self.tokens.insert(conta.nome.to_string(), inicio);
            return None;
        };

        // O token novo só vale depois que `localizar` entregar o resultado:
        // gravá-lo antes perderia os eventos se a busca das pastas falhasse.
        let mut novo_token = None;
        let mut paginas = Vec::new();
        for _ in 0..MAX_PAGINAS {
            let url = self.url_do_drive(&url_de_mudancas_do_drive(&token));
            let body = self.pedir(conta, &url, None).await?;
            let pagina = pagina_do_drive(&body);
            let proxima = pagina.continua.clone();
            if let Some(proximo) = pagina.fim.clone().or_else(|| proxima.clone()) {
                novo_token = Some(proximo);
            }
            paginas.push(pagina);
            match proxima {
                Some(p) => token = p,
                None => break,
            }
        }

        let base = self.url_do_drive("https://www.googleapis.com/drive/v3");
        let arquivo =
            |id: &str| format!("{base}/files/{id}?supportsAllDrives=true&fields=id,name,parents");
        let alcance = self
            .localizar(
                conta,
                paginas,
                &format!("{base}/files/root?fields=id"),
                arquivo,
                |body| {
                    let pai = body
                        .get("parents")
                        .and_then(Value::as_array)
                        .and_then(|pais| pais.first())
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                    Some((texto(body, "name")?, pai))
                },
            )
            .await;
        self.concluir(conta, alcance, novo_token)
    }

    /// Só no teste o Drive pode ficar em outro endereço.
    fn url_do_drive(&self, url: &str) -> String {
        #[cfg(test)]
        if let Some(base) = &self.base_do_drive {
            return url.replacen("https://www.googleapis.com/drive/v3", base, 1);
        }
        url.to_string()
    }

    /// Grava o token novo depois de `localizar`. Se a busca de pastas falhou, o
    /// token fica onde estava para os mesmos eventos virem de novo (e a conta
    /// inteira já foi marcada); só depois de `MAX_FALHAS_DE_BUSCA` falhas
    /// seguidas ele anda, para não repetir o disparo para sempre.
    fn concluir(
        &mut self,
        conta: &Conta<'_>,
        alcance: Option<Alcance>,
        novo_token: Option<String>,
    ) -> Option<Alcance> {
        let falhou = std::mem::take(&mut self.busca_falhou);
        let falhas = self
            .falhas_de_busca
            .entry(conta.nome.to_string())
            .or_default();
        *falhas = if falhou { *falhas + 1 } else { 0 };
        if !falhou || *falhas >= MAX_FALHAS_DE_BUSCA {
            if falhou {
                *falhas = 0;
            }
            if let Some(token) = novo_token {
                self.tokens.insert(conta.nome.to_string(), token);
            }
        }
        alcance
    }

    async fn check_onedrive(&mut self, conta: &Conta<'_>) -> Option<Alcance> {
        let Some(mut link) = self.tokens.get(conta.nome).cloned() else {
            let body = self
                .pedir(
                    conta,
                    "https://graph.microsoft.com/v1.0/me/drive/root/delta?token=latest",
                    None,
                )
                .await?;
            let delta = texto(&body, "@odata.deltaLink")?;
            self.tokens.insert(conta.nome.to_string(), delta);
            return None;
        };

        // Mesmo cuidado do Drive: o link novo só vale depois de `localizar`.
        let mut novo_link = None;
        let mut paginas = Vec::new();
        for _ in 0..MAX_PAGINAS {
            let body = self.pedir(conta, &link, None).await?;
            let pagina = pagina_do_onedrive(&body);
            let proxima = pagina.continua.clone();
            if let Some(proximo) = pagina.fim.clone().or_else(|| proxima.clone()) {
                novo_link = Some(proximo);
            }
            paginas.push(pagina);
            match proxima {
                Some(p) => link = p,
                None => break,
            }
        }

        let item = |id: &str| {
            format!(
                "https://graph.microsoft.com/v1.0/me/drive/items/{id}?$select=id,name,parentReference"
            )
        };
        let alcance = self
            .localizar(
                conta,
                paginas,
                "https://graph.microsoft.com/v1.0/me/drive/root?$select=id",
                item,
                |body| {
                    let pai = body.get("parentReference").and_then(|p| texto(p, "id"));
                    Some((texto(body, "name")?, pai))
                },
            )
            .await;
        self.concluir(conta, alcance, novo_link)
    }

    /// Transforma páginas de itens (por ID) em caminhos, buscando as pastas
    /// que o cache ainda não conhece. `None` = nada mudou.
    async fn localizar(
        &mut self,
        conta: &Conta<'_>,
        paginas: Vec<Pagina>,
        url_da_raiz: &str,
        url_do_item: impl Fn(&str) -> String,
        ler_item: impl Fn(&Value) -> Option<(String, Option<String>)>,
    ) -> Option<Alcance> {
        let sem_local = paginas.iter().any(|p| p.sem_local);
        let itens: Vec<ItemMudado> = paginas.into_iter().flat_map(|p| p.itens).collect();
        if itens.is_empty() {
            return sem_local.then_some(Alcance::Conta);
        }
        if sem_local {
            return Some(Alcance::Conta);
        }

        let raiz_conhecida = self.arvores.get(conta.nome).and_then(|a| a.raiz.clone());
        if raiz_conhecida.is_none() {
            let Some(raiz) = self
                .pedir(conta, url_da_raiz, None)
                .await
                .and_then(|body| texto(&body, "id"))
            else {
                self.busca_falhou = true;
                return Some(Alcance::Conta);
            };
            self.arvores.entry(conta.nome.to_string()).or_default().raiz = Some(raiz);
        }

        // Os próprios itens entram no cache: uma pasta renomeada aparece aqui
        // e corrige o nome guardado.
        // Item que mudou de pasta: o caminho de antes também precisa acordar,
        // senão mover um arquivo para fora de uma pasta sincronizada não dispara
        // a pasta de origem.
        let mut caminhos = Vec::new();
        {
            let arvore = self.arvores.entry(conta.nome.to_string()).or_default();
            for item in &itens {
                if let Some((nome, pai)) = arvore.nos.get(&item.id) {
                    if let Passo::Caminho(antigo) =
                        caminho_de(&item.id, nome, pai.as_deref(), arvore)
                    {
                        caminhos.push(antigo);
                    }
                }
                arvore.guardar(&item.id, &item.nome, item.pai.as_deref());
            }
        }

        let mut buscas = 0;
        for item in &itens {
            loop {
                let passo = caminho_de(
                    &item.id,
                    &item.nome,
                    item.pai.as_deref(),
                    self.arvores.entry(conta.nome.to_string()).or_default(),
                );
                match passo {
                    Passo::Caminho(caminho) => {
                        caminhos.push(caminho);
                        break;
                    }
                    Passo::Fora => break,
                    Passo::Falta(id) => {
                        buscas += 1;
                        if buscas > MAX_BUSCAS_DE_PAIS {
                            self.busca_falhou = true;
                            return Some(Alcance::Conta);
                        }
                        let Some((nome, pai)) = self
                            .pedir(conta, &url_do_item(&id), None)
                            .await
                            .and_then(|body| ler_item(&body))
                        else {
                            self.busca_falhou = true;
                            return Some(Alcance::Conta);
                        };
                        self.arvores
                            .entry(conta.nome.to_string())
                            .or_default()
                            .guardar(&id, &nome, pai.as_deref());
                    }
                }
            }
        }
        Some(Alcance::Caminhos(caminhos))
    }

    async fn check_dropbox(&mut self, conta: &Conta<'_>) -> Option<Alcance> {
        let Some(mut cursor) = self.tokens.get(conta.nome).cloned() else {
            let payload = serde_json::json!({ "path": "", "recursive": true });
            let body = self
                .pedir(
                    conta,
                    "https://api.dropboxapi.com/2/files/list_folder/get_latest_cursor",
                    Some(&payload),
                )
                .await?;
            let inicio = texto(&body, "cursor")?;
            self.tokens.insert(conta.nome.to_string(), inicio);
            return None;
        };

        let mut alcance: Option<Alcance> = None;
        for _ in 0..MAX_PAGINAS {
            let payload = serde_json::json!({ "cursor": cursor });
            let body = self
                .pedir(
                    conta,
                    "https://api.dropboxapi.com/2/files/list_folder/continue",
                    Some(&payload),
                )
                .await?;
            if let Some(proximo) = texto(&body, "cursor") {
                cursor = proximo;
            }
            let caminhos = caminhos_do_dropbox(&body);
            if !caminhos.is_empty() {
                let novo = Alcance::Caminhos(caminhos);
                alcance = Some(match alcance {
                    Some(anterior) => anterior.juntar(novo),
                    None => novo,
                });
            }
            if body.get("has_more").and_then(Value::as_bool) != Some(true) {
                break;
            }
        }
        // O cursor só anda depois de todas as páginas lidas: se uma falhar no
        // meio, as anteriores voltam na próxima rodada em vez de se perderem.
        self.tokens.insert(conta.nome.to_string(), cursor);
        alcance
    }

    async fn check_nextcloud(&mut self, state: &AppState, account: &str) -> bool {
        // O daemon pode ainda não estar de pé (ou ter caído): sem ele a chamada
        // falharia em silêncio e a conta nunca seria verificada.
        if state.rclone.ensure().await.is_err() {
            return false;
        }
        let Ok(resp) = state
            .rclone
            .call(
                "operations/list",
                serde_json::json!({ "fs": format!("{account}:"), "remote": "" }),
                Duration::from_secs(10),
            )
            .await
        else {
            return false;
        };
        let Some(list) = resp.get("list").and_then(Value::as_array) else {
            return false;
        };
        let mut fingerprint = String::new();
        for item in list {
            let name = item.get("Name").and_then(Value::as_str).unwrap_or_default();
            let mod_time = item
                .get("ModTime")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let size = item.get("Size").and_then(Value::as_i64).unwrap_or(0);
            fingerprint.push_str(&format!("{name}|{mod_time}|{size};"));
        }
        match self.tokens.get(account) {
            None => {
                self.tokens.insert(account.to_string(), fingerprint);
                false
            }
            Some(prev) if prev == &fingerprint => false,
            Some(_) => {
                self.tokens.insert(account.to_string(), fingerprint);
                true
            }
        }
    }
}

fn refresh_token_do_conf(config: &Value) -> Option<String> {
    let raw = config.get("token").and_then(Value::as_str)?;
    let parsed: Value = serde_json::from_str(raw).ok()?;
    texto(&parsed, "refresh_token")
}

/// Grava o token renovado da conta no `rclone.conf` (mesma chamada do reparo
/// das contas OneDrive, só que sem mexer nos outros parâmetros).
async fn gravar_token_no_conf(state: &AppState, conta: &str, token: &Value) -> bool {
    match state
        .rclone
        .call(
            "config/update",
            serde_json::json!({
                "name": conta,
                "parameters": { "token": token.to_string() },
                "opt": { "nonInteractive": true }
            }),
            Duration::from_secs(30),
        )
        .await
    {
        Ok(_) => true,
        Err(erro) => {
            eprintln!("remote_changes: não foi possível gravar o token de {conta}: {erro}");
            false
        }
    }
}

fn extract_access_token(config: &Value) -> Option<String> {
    let raw = config.get("token").and_then(Value::as_str)?;
    let parsed: Value = serde_json::from_str(raw).ok()?;
    parsed
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extrai_access_token_do_rclone_conf() {
        let cfg = json!({
            "type": "drive",
            "token": r#"{"access_token":"ya29.abc","token_type":"Bearer"}"#
        });
        assert_eq!(extract_access_token(&cfg), Some("ya29.abc".to_string()));

        let sem_token = json!({ "type": "drive" });
        assert_eq!(extract_access_token(&sem_token), None);
    }

    #[test]
    fn alcance_dispara_so_as_pastas_que_contem_a_mudanca() {
        let mudou = Alcance::Caminhos(vec!["Documentos/Contratos/nota.txt".to_string()]);
        assert!(mudou.afeta("Documentos"));
        assert!(mudou.afeta("/Documentos/Contratos/"));
        assert!(
            mudou.afeta("documentos/contratos"),
            "OneDrive/Dropbox não diferenciam maiúsculas"
        );
        assert!(mudou.afeta(""), "a pasta da conta inteira contém tudo");
        assert!(!mudou.afeta("Fotos"));
        assert!(!mudou.afeta("Documentos/Outra"));
        // Prefixo de nome não é prefixo de pasta.
        assert!(!mudou.afeta("Docs"));
        assert!(!Alcance::Caminhos(vec!["Documentos2/x".to_string()]).afeta("Documentos"));

        // O OneDrive devolve a raiz e as pastas acima de um item mudado: elas
        // não podem acordar as pastas vizinhas.
        let com_pais = Alcance::Caminhos(vec![
            String::new(),
            "Documentos".to_string(),
            "Documentos/Contratos/nota.txt".to_string(),
        ]);
        assert!(!com_pais.afeta("Documentos/Outra"));
        assert!(com_pais.afeta("Documentos/Contratos"));

        assert!(Alcance::Conta.afeta("Fotos"));
        assert!(!Alcance::Caminhos(vec![]).afeta(""));
    }

    #[test]
    fn juntar_alcances() {
        let a = Alcance::Caminhos(vec!["a".to_string()]);
        let b = Alcance::Caminhos(vec!["b".to_string()]);
        assert_eq!(
            a.clone().juntar(b),
            Alcance::Caminhos(vec!["a".to_string(), "b".to_string()])
        );
        assert_eq!(a.juntar(Alcance::Conta), Alcance::Conta);
    }

    #[test]
    fn caminho_sobe_pelos_pais_ate_a_raiz() {
        let mut arvore = Arvore {
            raiz: Some("R".to_string()),
            ..Arvore::default()
        };
        arvore.guardar("D", "Documentos", Some("R"));
        assert_eq!(
            caminho_de("C", "Contratos", Some("D"), &arvore),
            Passo::Caminho("Documentos/Contratos".to_string())
        );
        assert_eq!(
            caminho_de("N", "nota.txt", Some("X"), &arvore),
            Passo::Falta("X".to_string())
        );
        arvore.guardar("X", "Contratos", Some("D"));
        assert_eq!(
            caminho_de("N", "nota.txt", Some("X"), &arvore),
            Passo::Caminho("Documentos/Contratos/nota.txt".to_string())
        );
        assert_eq!(
            caminho_de("R", "", None, &arvore),
            Passo::Caminho(String::new())
        );
        // Sem pai (compartilhado comigo): fora de qualquer pasta sincronizada.
        assert_eq!(
            caminho_de("S", "de outra pessoa", None, &arvore),
            Passo::Fora
        );
        // Ciclo no cache não prende.
        arvore.guardar("L1", "a", Some("L2"));
        arvore.guardar("L2", "b", Some("L1"));
        assert_eq!(caminho_de("Z", "z", Some("L1"), &arvore), Passo::Fora);
    }

    #[test]
    fn le_pagina_do_drive() {
        let body = json!({
            "nextPageToken": "7",
            "changes": [
                { "fileId": "f1", "removed": false, "file": { "name": "nota.txt", "parents": ["D"] } },
                { "fileId": "f2", "removed": false, "file": { "name": "solto.txt" } }
            ]
        });
        let pagina = pagina_do_drive(&body);
        assert_eq!(pagina.continua.as_deref(), Some("7"));
        assert_eq!(pagina.fim, None);
        assert!(!pagina.sem_local);
        assert_eq!(pagina.itens[0].pai.as_deref(), Some("D"));
        assert_eq!(pagina.itens[1].pai, None);

        // Apagado de vez: o Drive só manda o id.
        let removido = json!({
            "newStartPageToken": "8",
            "changes": [{ "fileId": "f3", "removed": true }]
        });
        let pagina = pagina_do_drive(&removido);
        assert!(pagina.sem_local);
        assert_eq!(pagina.fim.as_deref(), Some("8"));

        let vazia = pagina_do_drive(&json!({ "newStartPageToken": "9", "changes": [] }));
        assert!(vazia.itens.is_empty() && !vazia.sem_local);
    }

    #[test]
    fn le_pagina_do_onedrive() {
        let body = json!({
            "@odata.deltaLink": "https://graph.microsoft.com/v1.0/me/drive/root/delta?token=3",
            "value": [
                { "id": "R", "root": {} },
                { "id": "D", "name": "Documentos", "parentReference": { "id": "R" } },
                { "id": "N", "name": "nota.txt", "parentReference": { "id": "D" } }
            ]
        });
        let pagina = pagina_do_onedrive(&body);
        assert!(pagina.fim.is_some());
        assert!(!pagina.sem_local);
        assert_eq!(pagina.itens.len(), 3);
        assert_eq!(pagina.itens[0].pai, None);

        let apagado = pagina_do_onedrive(&json!({
            "@odata.nextLink": "https://graph.microsoft.com/next",
            "value": [{ "id": "Q", "deleted": { "state": "deleted" } }]
        }));
        assert!(apagado.sem_local);
        assert_eq!(
            apagado.continua.as_deref(),
            Some("https://graph.microsoft.com/next")
        );
    }

    /// Provedor de mentira em `127.0.0.1`: responde por caminho e conta os
    /// pedidos, para exercitar a busca de pastas sem tocar na internet.
    async fn provedor_de_mentira(
        rotas: Vec<(&'static str, &'static str)>,
    ) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let ouvinte = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let pedidos = std::sync::Arc::new(AtomicUsize::new(0));
        let contador = pedidos.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut fluxo, _)) = ouvinte.accept().await else {
                    return;
                };
                contador.fetch_add(1, Ordering::SeqCst);
                let mut pedido = Vec::new();
                let mut pedaco = [0u8; 1024];
                while !pedido.windows(4).any(|janela| janela == b"\r\n\r\n") {
                    let lido = fluxo.read(&mut pedaco).await.unwrap_or(0);
                    if lido == 0 {
                        break;
                    }
                    pedido.extend_from_slice(&pedaco[..lido]);
                }
                let pedido = String::from_utf8_lossy(&pedido);
                let caminho = pedido.split_whitespace().nth(1).unwrap_or("").to_string();
                let (codigo, corpo) = rotas
                    .iter()
                    .find(|(rota, _)| caminho.starts_with(rota))
                    .map(|(_, corpo)| (200, *corpo))
                    .unwrap_or((404, "{}"));
                let resposta = format!(
                    "HTTP/1.1 {codigo} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
                    corpo.len()
                );
                let _ = fluxo.write_all(resposta.as_bytes()).await;
            }
        });
        (format!("http://127.0.0.1:{porta}"), pedidos)
    }

    #[tokio::test]
    async fn localizar_busca_as_pastas_que_faltam_e_guarda_no_cache() {
        use std::sync::atomic::Ordering;
        let (base, pedidos) = provedor_de_mentira(vec![
            ("/raiz", r#"{"id":"R"}"#),
            (
                "/item/D",
                r#"{"id":"D","name":"Documentos","parents":["R"]}"#,
            ),
            (
                "/item/C",
                r#"{"id":"C","name":"Contratos","parents":["D"]}"#,
            ),
        ])
        .await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let config = json!({ "type": "drive", "token": r#"{"access_token":"t"}"# });
        let conta = Conta {
            client: &client,
            nome: "pessoal",
            provider: "drive",
            config: &config,
            state: None,
        };
        let pagina = |id: &str, nome: &str, pai: &str| Pagina {
            itens: vec![ItemMudado {
                id: id.to_string(),
                nome: nome.to_string(),
                pai: Some(pai.to_string()),
            }],
            ..Pagina::default()
        };
        let ler = |body: &Value| {
            let pai = body["parents"][0].as_str().map(ToString::to_string);
            Some((texto(body, "name")?, pai))
        };
        let url_item = |id: &str| format!("{base}/item/{id}");
        let url_raiz = format!("{base}/raiz");

        let mut watcher = RemoteWatcher::default();
        let alcance = watcher
            .localizar(
                &conta,
                vec![pagina("N", "nota.txt", "C")],
                &url_raiz,
                url_item,
                ler,
            )
            .await;
        assert_eq!(
            alcance,
            Some(Alcance::Caminhos(vec![
                "Documentos/Contratos/nota.txt".to_string()
            ]))
        );
        // raiz + Contratos + Documentos
        assert_eq!(pedidos.load(Ordering::SeqCst), 3);
        assert!(alcance.as_ref().unwrap().afeta("Documentos"));
        assert!(!alcance.as_ref().unwrap().afeta("Fotos"));

        // Segunda mudança na mesma pasta: tudo vem do cache.
        let alcance = watcher
            .localizar(
                &conta,
                vec![pagina("M", "outra.txt", "C")],
                &url_raiz,
                url_item,
                ler,
            )
            .await;
        assert_eq!(
            alcance,
            Some(Alcance::Caminhos(vec![
                "Documentos/Contratos/outra.txt".to_string()
            ]))
        );
        assert_eq!(pedidos.load(Ordering::SeqCst), 3);

        // Pasta que o provedor não encontra: não dá para saber onde, vale a conta.
        let alcance = watcher
            .localizar(
                &conta,
                vec![pagina("Z", "z.txt", "SUMIU")],
                &url_raiz,
                url_item,
                ler,
            )
            .await;
        assert_eq!(alcance, Some(Alcance::Conta));

        // Nada mudou.
        let vazio = watcher
            .localizar(&conta, vec![Pagina::default()], &url_raiz, url_item, ler)
            .await;
        assert_eq!(vazio, None);
    }

    #[test]
    fn client_para_renovar_exige_client_proprio() {
        assert_eq!(client_para_renovar(&json!({})), None);
        assert_eq!(
            client_para_renovar(&json!({ "client_id": "", "client_secret": "s" })),
            None
        );
        assert_eq!(
            client_para_renovar(&json!({ "client_id": "i", "client_secret": "s" })),
            Some(("i".to_string(), "s".to_string()))
        );
    }

    #[test]
    fn url_de_mudancas_do_drive_enxerga_drives_compartilhados() {
        let url = url_de_mudancas_do_drive("7");
        assert!(url.contains("pageToken=7"));
        assert!(url.contains("supportsAllDrives=true"));
        assert!(url.contains("includeItemsFromAllDrives=true"));
    }

    #[tokio::test]
    async fn token_so_avanca_depois_de_localizar() {
        let changes = r#"{"newStartPageToken":"9","changes":[{"fileId":"N","file":{"name":"nota.txt","parents":["P"]}}]}"#;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let config = json!({ "type": "drive", "token": r#"{"access_token":"t"}"# });

        // `files/<id>` falha: o evento não pode ser dado como visto.
        let (base, _) = provedor_de_mentira(vec![("/changes", changes)]).await;
        let conta = Conta {
            client: &client,
            nome: "pessoal",
            provider: "drive",
            config: &config,
            state: None,
        };
        let mut watcher = RemoteWatcher {
            base_do_drive: Some(base),
            ..RemoteWatcher::default()
        };
        watcher.tokens.insert("pessoal".into(), "5".into());
        let alcance = watcher.check_drive(&conta).await;
        assert_eq!(alcance, Some(Alcance::Conta));
        assert_eq!(watcher.tokens["pessoal"], "5");
        // Falha que não passa: depois de algumas tentativas o token anda, para
        // não disparar para sempre (a conta inteira já foi sincronizada).
        watcher.check_drive(&conta).await;
        watcher.check_drive(&conta).await;
        assert_eq!(watcher.tokens["pessoal"], "9");

        // Tudo responde: o token avança.
        let (base, _) = provedor_de_mentira(vec![
            ("/changes", changes),
            ("/files/root", r#"{"id":"R"}"#),
            ("/files/P", r#"{"id":"P","name":"Docs","parents":["R"]}"#),
        ])
        .await;
        let mut watcher = RemoteWatcher {
            base_do_drive: Some(base),
            ..RemoteWatcher::default()
        };
        watcher.tokens.insert("pessoal".into(), "5".into());
        let alcance = watcher.check_drive(&conta).await;
        assert_eq!(
            alcance,
            Some(Alcance::Caminhos(vec!["Docs/nota.txt".to_string()]))
        );
        assert_eq!(watcher.tokens["pessoal"], "9");
    }

    #[test]
    fn le_caminhos_do_dropbox() {
        let body = json!({
            "cursor": "c2",
            "has_more": false,
            "entries": [
                { ".tag": "file", "path_lower": "/documentos/nota.txt" },
                { ".tag": "deleted", "path_lower": "/fotos/velha.jpg" }
            ]
        });
        let caminhos = caminhos_do_dropbox(&body);
        assert_eq!(caminhos, vec!["/documentos/nota.txt", "/fotos/velha.jpg"]);
        let alcance = Alcance::Caminhos(caminhos);
        assert!(alcance.afeta("Documentos"));
        assert!(alcance.afeta("Fotos"));
        assert!(!alcance.afeta("Trabalho"));
    }

    #[test]
    fn conta_reconectada_esquece_token_e_cursor() {
        let mut watcher = RemoteWatcher::default();
        watcher.tokens.insert("Drive".into(), "cursor".into());
        watcher.refreshed_tokens.insert("Drive".into(), "t".into());
        watcher
            .origem_do_renovado
            .insert("Drive".into(), "r".into());
        watcher.arvores.insert("Drive".into(), Arvore::default());
        watcher.esquecer_contas_ausentes(&HashSet::new());
        assert!(watcher.tokens.is_empty());
        assert!(watcher.refreshed_tokens.is_empty());
        assert!(watcher.origem_do_renovado.is_empty());
        assert!(watcher.arvores.is_empty());

        watcher.tokens.insert("Drive".into(), "cursor".into());
        watcher.esquecer_contas_ausentes(&HashSet::from(["Drive".to_string()]));
        assert_eq!(watcher.tokens.len(), 1);
    }

    #[test]
    fn token_do_conf_mudou_descarta_renovado() {
        let conf = |refresh: &str| json!({ "token": json!({"access_token": "do_conf", "refresh_token": refresh}).to_string() });
        let mut watcher = RemoteWatcher::default();
        watcher
            .refreshed_tokens
            .insert("c".into(), "renovado".into());
        watcher.origem_do_renovado.insert("c".into(), "r1".into());
        assert_eq!(
            watcher.token_atual("c", &conf("r1")).as_deref(),
            Some("renovado")
        );
        assert_eq!(
            watcher.token_atual("c", &conf("r2")).as_deref(),
            Some("do_conf")
        );
    }

    #[tokio::test]
    async fn mover_para_fora_acorda_origem() {
        let (base, _) = provedor_de_mentira(vec![
            ("/raiz", r#"{"id":"R"}"#),
            ("/item/O", r#"{"id":"O","name":"Outra","parents":["R"]}"#),
        ])
        .await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let config = json!({ "type": "drive", "token": r#"{"access_token":"t"}"# });
        let conta = Conta {
            client: &client,
            nome: "pessoal",
            provider: "drive",
            config: &config,
            state: None,
        };
        let mut watcher = RemoteWatcher::default();
        let arvore = watcher.arvores.entry("pessoal".into()).or_default();
        arvore.raiz = Some("R".into());
        arvore.guardar("D", "Docs", Some("R"));
        arvore.guardar("f1", "a.txt", Some("D"));
        let pagina = Pagina {
            itens: vec![ItemMudado {
                id: "f1".into(),
                nome: "a.txt".into(),
                pai: Some("O".into()),
            }],
            ..Pagina::default()
        };
        let ler = |body: &Value| {
            let pai = body["parents"][0].as_str().map(ToString::to_string);
            Some((texto(body, "name")?, pai))
        };
        let alcance = watcher
            .localizar(
                &conta,
                vec![pagina],
                &format!("{base}/raiz"),
                |id| format!("{base}/item/{id}"),
                ler,
            )
            .await;
        let Some(Alcance::Caminhos(caminhos)) = alcance else {
            panic!("esperava caminhos");
        };
        assert!(caminhos.contains(&"Docs/a.txt".to_string()), "{caminhos:?}");
        assert!(
            caminhos.contains(&"Outra/a.txt".to_string()),
            "{caminhos:?}"
        );
    }
}

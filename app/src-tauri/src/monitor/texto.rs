//! Leitura do log e do erro de cada rodada do rclone: o que mudou, se algo se
//! moveu, a mensagem amigável e se a próxima rodada precisa de `--resync`. Sem
//! estado: tudo aqui é texto entrando e texto saindo.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};

use crate::models::{FileChange, Snapshot};

/// O que mudou numa rodada: as primeiras mudanças, com nome, e a contagem por
/// ação das que passaram do limite.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ArquivosDaRodada {
    pub files: Vec<FileChange>,
    pub omitidos: BTreeMap<String, u32>,
}

/// O rclone colore parte das mensagens com códigos ANSI; na interface isso
/// aparecia como lixo (\u{1b}[31m) no meio do texto.
pub(crate) fn clean_error(text: &str) -> String {
    sem_cores(text).trim().to_string()
}

/// Uma linha do log sem as cores. Não apara: o espaço no fim é parte do nome.
pub(crate) fn sem_cores(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character == '\u{1b}' {
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(character);
        }
    }
    out
}

/// Lê as linhas de fila do bisync para descobrir o que aconteceu com cada
/// arquivo. `Path1` é a nuvem e `Path2` a pasta local — é assim que
/// `start_profile` monta o bisync —, e cada linha diz para qual lado a ação foi
/// enfileirada:
///
/// ```text
/// - Path1     Queue copy to Path2        - /home/ana/Brisa/sub/tres.txt
/// - Path2     Queue delete               - /home/ana/Brisa/sub/dois.txt
/// ```
/// Um log de sincronização de pasta enorme não deve virar um JSON gigante: só
/// os primeiros nomes são guardados, mas todos entram na contagem, para a tela
/// não dizer "80 enviados" numa rodada que enviou 500.
pub(super) const LIMITE_DE_NOMES: usize = 80;

pub(super) fn file_changes(log: &str, remote: &str, local: &str) -> ArquivosDaRodada {
    let mut rodada = ArquivosDaRodada::default();
    cada_mudanca(log, remote, local, |name, action| {
        if rodada.files.len() < LIMITE_DE_NOMES {
            rodada.files.push(FileChange {
                name,
                action: action.to_string(),
            });
        } else {
            *rodada.omitidos.entry(action.to_string()).or_insert(0) += 1;
        }
    });
    rodada
}

/// Chama `registrar` com o nome e a ação de cada mudança do log de uma rodada, sem
/// repetir.
pub(crate) fn cada_mudanca(
    log: &str,
    remote: &str,
    local: &str,
    registrar: impl FnMut(String, &'static str),
) {
    ler_mudancas(log, remote, local, false, registrar);
}

/// `cada_mudanca` do log de uma simulação (`dryRun`). As linhas de fila são as
/// mesmas; na ressincronização vem `Skipped copy` no lugar de `Copied`, e só ela
/// vale: uma cópia de verdade no meio é de outra tarefa (o log é um só).
pub(crate) fn cada_mudanca_simulada(
    log: &str,
    remote: &str,
    local: &str,
    registrar: impl FnMut(String, &'static str),
) {
    ler_mudancas(log, remote, local, true, registrar);
}

fn ler_mudancas(
    log: &str,
    remote: &str,
    local: &str,
    simulacao: bool,
    mut registrar: impl FnMut(String, &'static str),
) {
    let mut vistos: HashSet<(String, &'static str)> = HashSet::new();
    let mut registrar = |name: String, action: &'static str| {
        if !name.is_empty() && vistos.insert((name.clone(), action)) {
            registrar(name, action);
        }
    };
    // O que a primeira metade da ressincronização copiou já ficou igual e não
    // volta na segunda. A simulação, que não copia, listaria nas duas.
    let mut copiados: HashSet<String> = HashSet::new();
    // Metade da ressincronização em que o log está (`None` fora dela).
    let mut copiando: Option<&'static str> = None;

    for raw in log.lines() {
        let line = sem_cores(raw);
        if let Some(direcao) = metade_da_ressincronizacao(&line) {
            copiando = direcao;
            continue;
        }
        if let (Some(action), Some(nome)) = (copiando, arquivo_copiado(&line, simulacao)) {
            if copiados.insert(nome.to_string()) {
                registrar(nome.to_string(), action);
            }
            continue;
        }
        let Some((lado, acao, caminho)) = linha_de_fila(&line) else {
            continue;
        };
        let (action, base) = match (lado, acao) {
            // veio da nuvem
            (_, COPIAR_PARA_O_LOCAL) => ("received", local),
            // foi para a nuvem
            (_, COPIAR_PARA_A_NUVEM) => ("sent", remote),
            // A exclusão é aplicada no lado que ainda tem o arquivo: se ela é
            // enfileirada no local, o arquivo sumiu da nuvem.
            ("Path2", _) => ("deletedRemote", local),
            _ => ("deletedLocal", remote),
        };
        registrar(relativo(&caminho, base), action);
    }
}

/// O texto de uma linha `INFO` ou `NOTICE` do log, sem data e nível. A
/// simulação escreve em `NOTICE` o que a rodada de verdade escreve em `INFO`.
/// Vale o primeiro nível da linha: outro mais adiante é do nome de um arquivo.
pub(crate) fn mensagem_da_linha(line: &str) -> Option<&str> {
    const NIVEIS: [(&str, bool); 4] = [
        ("INFO  : ", true),
        ("NOTICE: ", true),
        ("ERROR : ", false),
        ("DEBUG : ", false),
    ];
    let (inicio, tamanho, serve) = NIVEIS
        .iter()
        .filter_map(|(nivel, serve)| Some((line.find(nivel)?, nivel.len(), *serve)))
        .min()?;
    serve.then(|| &line[inicio + tamanho..])
}

/// `- Path1    <texto>` → (`Path1`, `<texto>`). O bisync alinha as colunas com
/// pelo menos dois espaços.
pub(crate) fn linha_de_um_lado(mensagem: &str) -> Option<(&'static str, &str)> {
    let (lado, resto) = ["Path1", "Path2"].into_iter().find_map(|lado| {
        let resto = mensagem.strip_prefix("- ")?.strip_prefix(lado)?;
        Some((lado, resto))
    })?;
    resto
        .starts_with("  ")
        .then(|| (lado, resto.trim_start_matches(' ')))
}

/// `<acao>       - <nome>` → `<nome>`, inteiro e como está no disco. A ação tem de
/// vir logo no começo: mais adiante, ela é parte do nome de um arquivo.
pub(crate) fn alvo_da_acao<'a>(texto: &'a str, acao: &str) -> Option<Cow<'a, str>> {
    let resto = texto.strip_prefix(acao)?;
    if !resto.starts_with("  ") {
        return None;
    }
    let alvo = resto.trim_start_matches(' ').strip_prefix("- ")?;
    Some(sem_aspas(alvo))
}

/// Nas linhas `- PathN`, o bisync põe o caminho inteiro entre aspas, no formato do
/// `strconv.Quote` do Go, quando algo nele pede escape (aspas, `\`, caractere
/// invisível). Um nome que tem aspas nas pontas também vem assim, então as de fora
/// nunca são do nome. O que não estiver nesse formato fica como veio.
pub(crate) fn sem_aspas(alvo: &str) -> Cow<'_, str> {
    alvo.strip_prefix('"')
        .and_then(|resto| resto.strip_suffix('"'))
        .and_then(desfazer_escapes)
        .map_or(Cow::Borrowed(alvo), Cow::Owned)
}

/// `None` se houver aspas soltas ou um escape que o Go não escreve.
fn desfazer_escapes(texto: &str) -> Option<String> {
    // Em bytes: `\xNN` é um byte solto, não um caractere.
    let mut saida = Vec::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(c) = resto.chars().next() {
        resto = &resto[c.len_utf8()..];
        let mut novo = c;
        if c == '"' {
            return None;
        }
        if c == '\\' {
            let escape = resto.chars().next()?;
            resto = &resto[escape.len_utf8()..];
            let digitos = match escape {
                'x' => 2,
                'u' => 4,
                'U' => 8,
                _ => 0,
            };
            if digitos > 0 {
                let hexa = resto.get(..digitos)?;
                if !hexa.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return None;
                }
                resto = &resto[digitos..];
                let valor = u32::from_str_radix(hexa, 16).ok()?;
                if escape == 'x' {
                    saida.push(u8::try_from(valor).ok()?);
                    continue;
                }
                novo = char::from_u32(valor)?;
            } else {
                novo = match escape {
                    '"' | '\\' => escape,
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'a' => '\u{7}',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'v' => '\u{b}',
                    _ => return None,
                };
            }
        }
        saida.extend_from_slice(novo.encode_utf8(&mut [0; 4]).as_bytes());
    }
    Some(String::from_utf8_lossy(&saida).into_owned())
}

/// A ressincronização não tem linhas de fila: copia direto, primeiro num
/// sentido e depois no outro, cada metade com um cabeçalho
/// (`- Path2    Resync is copying files to    - Path1`). `Some(Some(ação))` no
/// cabeçalho, `Some(None)` no fim das cópias, `None` nas outras linhas.
fn metade_da_ressincronizacao(line: &str) -> Option<Option<&'static str>> {
    let mensagem = mensagem_da_linha(line)?;
    if mensagem == "Resync updating listings" {
        return Some(None);
    }
    let (_, texto) = linha_de_um_lado(mensagem)?;
    match &*alvo_da_acao(texto, "Resync is copying files to")? {
        "Path1" => Some(Some("sent")),
        "Path2" => Some(Some("received")),
        _ => None,
    }
}

/// O log sem as linhas de cópia dos arquivos que `da_pasta` não reconhece.
pub(super) fn sem_copias_alheias(log: &str, da_pasta: impl Fn(&str) -> bool) -> String {
    log.split_inclusive('\n')
        .filter(|crua| {
            let linha = sem_cores(crua.trim_end_matches(['\r', '\n']));
            arquivo_copiado(&linha, false).is_none_or(&da_pasta)
        })
        .collect()
}

/// `sub/a.mp3: Copied (new)` → `sub/a.mp3` (relativo à pasta sincronizada).
fn arquivo_copiado(line: &str, simulacao: bool) -> Option<&str> {
    let mensagem = mensagem_da_linha(line)?;
    if simulacao {
        return antes_da_marca(mensagem, COPIA_SIMULADA).map(|(nome, _)| nome);
    }
    // "Multi-thread" primeiro: a outra marca não casa com ela.
    [": Multi-thread Copied (", ": Copied ("]
        .iter()
        .find_map(|marca| {
            antes_da_marca(mensagem, marca)
                .map(|(nome, _)| nome)
                .or_else(|| copiado_com_outro_nome(mensagem, marca))
        })
}

/// `nome: Copied (new) to: outro` → `nome`: o destino ficou com outro nome. Se o
/// que vem depois termina em outra mensagem do rclone, a marca é parte do nome do
/// arquivo de que ela fala.
fn copiado_com_outro_nome<'a>(mensagem: &'a str, marca: &str) -> Option<&'a str> {
    const OUTRAS: [&str; 10] = [
        ": Copied (",
        ": Multi-thread Copied (",
        ": Moved ",
        ": Set ",
        ": Updated ",
        ": Skipped ",
        ": Deleted",
        ": Removing ",
        ": Making ",
        ": Files are equal",
    ];
    let inicio = mensagem.rfind(marca)?;
    let (tipo, destino) = mensagem[inicio + marca.len()..].split_once(") to: ")?;
    let limpo = !tipo.contains([')', ':']) && !OUTRAS.iter().any(|outra| destino.contains(outra));
    limpo.then(|| &mensagem[..inicio])
}

/// `nome<marca>valor)` → (`nome`, `valor`), só com a marca no fim da mensagem: no
/// meio, ela é parte do nome.
pub(crate) fn antes_da_marca<'a>(mensagem: &'a str, marca: &str) -> Option<(&'a str, &'a str)> {
    let inicio = mensagem.rfind(marca)?;
    let valor = mensagem[inicio + marca.len()..].strip_suffix(')')?;
    (!valor.contains([')', ':'])).then_some((&mensagem[..inicio], valor))
}

/// Marca da cópia que uma simulação faria: `nome: Skipped copy as --dry-run is
/// set (size 1.526Mi)`.
pub(crate) const COPIA_SIMULADA: &str = ": Skipped copy as --dry-run is set (size ";

/// Quantas mudanças a rodada teve, com as que passaram do limite de nomes.
#[cfg(test)]
pub(crate) fn total_de_mudancas(log: &str, remote: &str, local: &str) -> usize {
    let rodada = file_changes(log, remote, local);
    rodada.files.len() + rodada.omitidos.values().sum::<u32>() as usize
}

const COPIAR_PARA_A_NUVEM: &str = "Queue copy to Path1";
const COPIAR_PARA_O_LOCAL: &str = "Queue copy to Path2";
const APAGAR: &str = "Queue delete";

/// Separa uma linha de fila do bisync (já sem cores) em lado, ação e caminho:
/// `- Path1    Queue copy to Path2    - /home/ana/Brisa/Relatório - final.docx`.
/// `None` para as outras linhas.
fn linha_de_fila(line: &str) -> Option<(&'static str, &'static str, Cow<'_, str>)> {
    let (lado, texto) = linha_de_um_lado(mensagem_da_linha(line)?)?;
    [COPIAR_PARA_A_NUVEM, COPIAR_PARA_O_LOCAL, APAGAR]
        .into_iter()
        .find_map(|acao| Some((lado, acao, alvo_da_acao(texto, acao)?)))
}

/// Caminhos da pasta local que o próprio rclone escreveu ou apagou na rodada.
/// As linhas de fila trazem o destino: no lado local (`Path2`), o caminho
/// absoluto. O observador de arquivos usa isso para separar os eventos do
/// rclone dos do usuário. `None` sem log (não deu para ler a tarefa) ou com
/// lista grande demais para comparar.
pub(crate) fn escritas_locais(log: &str) -> Option<Vec<String>> {
    const LIMITE: usize = 20_000;
    if log.trim().is_empty() {
        return None;
    }
    let mut caminhos = Vec::new();
    for raw in log.lines() {
        let line = sem_cores(raw);
        let Some((lado, acao, caminho)) = linha_de_fila(&line) else {
            continue;
        };
        if acao == COPIAR_PARA_O_LOCAL || (acao == APAGAR && lado == "Path2") {
            caminhos.push(caminho.into_owned());
            if caminhos.len() > LIMITE {
                return None;
            }
        }
    }
    Some(caminhos)
}

/// `/home/ana/Brisa/sub/tres.txt` + `/home/ana/Brisa` → `sub/tres.txt`
pub(super) fn relativo(caminho: &str, base: &str) -> String {
    let caminho = sem_sufixo_do_remote(caminho);
    let caminho = caminho.as_str();
    let base = base.trim_end_matches(['/', '\\']);
    if base.is_empty() {
        return caminho.to_string();
    }
    if let Some(resto) = sem_a_base(caminho, base) {
        // Caminho local: a base termina antes de uma barra (no Windows, `\`:
        // o rclone escreve `C:\Docs\` + `sub/x.txt`). Remoto (`gdrive:x`): o
        // separador é o próprio `:`.
        if let Some(limpo) = resto.strip_prefix(['/', '\\']) {
            return limpo.to_string();
        }
        if base.ends_with(':') {
            return resto.to_string();
        }
    }
    // Rede de segurança: base sem o nome do remote (`Documentos` contra
    // `gdrive:Documentos/arquivo`).
    if !base.contains(':') {
        if let Some((_, depois)) = caminho.split_once(':') {
            let depois = depois.trim_start_matches('/');
            if let Some(resto) = depois.strip_prefix(base) {
                return resto.trim_start_matches('/').to_string();
            }
        }
    }
    caminho.to_string()
}

/// `caminho` sem o começo `base`. Com letra de unidade (`C:\…`), a caixa não
/// conta: o Windows não a diferencia, e o caminho do perfil pode ter vindo
/// escrito de outro jeito (`c:\users\…`).
fn sem_a_base<'a>(caminho: &'a str, base: &str) -> Option<&'a str> {
    if let Some(resto) = caminho.strip_prefix(base) {
        return Some(resto);
    }
    let unidade = base.as_bytes();
    let tem_unidade = unidade.len() >= 2
        && unidade[0].is_ascii_alphabetic()
        && unidade[1] == b':'
        && unidade.get(2).is_none_or(|c| *c == b'\\' || *c == b'/');
    if !tem_unidade || !caminho.is_char_boundary(base.len()) {
        return None;
    }
    let (inicio, resto) = caminho.split_at(base.len());
    inicio.eq_ignore_ascii_case(base).then_some(resto)
}

/// O rclone acrescenta ao nome do remote um sufixo `{xxxxx}` quando a conta é
/// usada com parâmetros que mudam a configuração dela (`Teste1{SB8n-}:pasta`).
/// Sem tirá-lo, o caminho não começa com o do perfil (`Teste1:`) e a atividade
/// mostrava o nome interno inteiro em vez do caminho do arquivo.
fn sem_sufixo_do_remote(caminho: &str) -> String {
    if let Some((remote, resto)) = caminho.split_once(':') {
        if let Some(inicio) = remote.find('{') {
            if remote.ends_with('}') && !remote.contains('/') && !remote.contains('\\') {
                return format!("{}:{resto}", &remote[..inicio]);
            }
        }
    }
    caminho.to_string()
}

/// O log do bisync diz explicitamente quando nada mudou; qualquer outro caso
/// com resumo de mudanças conta como movimento. Log vazio (por exemplo de uma
/// versão anterior do app) não esconde nada: melhor avisar a mais.
pub(crate) fn moved_anything(log: &str) -> bool {
    if log.trim().is_empty() {
        return true;
    }
    let parada = |raw| mensagem_da_linha(&sem_cores(raw)) == Some("No changes found");
    if log.lines().any(parada) {
        return false;
    }
    // A ressincronização não traz o resumo de mudanças: valem as cópias dela.
    log.contains(" changes:") || !file_changes(log, "", "").files.is_empty()
}

/// Texto do erro de uma rodada, para classificar e mostrar. Quase toda falha
/// séria do bisync chega no `job/status` só como "bisync aborted"; o motivo
/// fica no log, na linha `Bisync critical error: …`. Sem ele a rodada não
/// era reconhecida como falha de rede (nova tentativa), de autorização ou de
/// listas perdidas (ressincronizar). A linha seguinte ("Bisync aborted. Error
/// is retryable without --resync due to --resilient mode." ou "… Must run
/// --resync to recover.") fica de fora: cita `--resync` e faria
/// `needs_resync` pedir ressincronização à toa — com `recover`, a rodada
/// seguinte retoma pelas listas de reserva; se nem elas existirem, o rclone
/// responde "cannot find prior … listings", e aí sim o resync é pedido.
pub(crate) fn erro_da_rodada(error: &str, log: &str) -> String {
    const MARCA: &str = "Bisync critical error:";
    let error = clean_error(error);
    if !error.eq_ignore_ascii_case("bisync aborted") {
        return error;
    }
    let motivos: Vec<String> = log
        .lines()
        .filter_map(|raw| {
            let linha = clean_error(raw);
            let (_, motivo) = linha.split_once(MARCA)?;
            let motivo = motivo.trim();
            (!motivo.is_empty()).then(|| motivo.to_string())
        })
        .collect();
    if motivos.is_empty() {
        return error;
    }
    format!("{error}: {}", motivos.join("; "))
}

/// Erros que o usuário consegue resolver sozinho, explicados sem jargão.
pub(crate) fn friendly_error(error: &str) -> String {
    let lower = error.to_lowercase();
    if falha_de_token(error) {
        // O texto bruto manda rodar `rclone config reconnect`, comando que o
        // usuário do app não tem como executar. A remoção fica em Visão geral →
        // Contas e é recusada enquanto alguma pasta usa a conta.
        return crate::idioma::texto(
            "a autorização da conta expirou ou foi recusada. Remova as pastas que usam a conta, depois remova a conta em Visão geral → Contas e conecte de novo.",
            "the account authorization expired or was refused. Remove the folders that use the account, then remove the account in Overview → Accounts and connect it again.",
        )
        .to_string();
    }
    if lower.contains("objecthandle is invalid") || lower.contains("invalidresourceid") {
        return crate::idioma::escolhe(
            "o OneDrive bloqueou o acesso a uma pasta protegida (como o Cofre Pessoal / Personal Vault). Desmarque essa pasta em Escolher subpastas ou sincronize uma subpasta específica.".to_string(),
            "OneDrive blocked access to a protected folder (such as Personal Vault). Uncheck that folder in Choose subfolders or sync a specific subfolder.".to_string(),
        );
    }
    if lower.contains("drive_id and drive_type") {
        return crate::idioma::escolhe(
            "a conta OneDrive foi conectada sem escolher o drive. O BrisaSync tenta completar isso sozinho — se a mensagem voltar, remova a conta em Visão geral → Contas e conecte de novo.".to_string(),
            "the OneDrive account was connected without choosing a drive. BrisaSync tries to complete this on its own — if the message comes back, remove the account in Overview → Accounts and connect it again.".to_string(),
        );
    }
    if lower.contains("too many deletes") {
        // Proteção do bisync: ele recusa apagar arquivos demais de uma vez
        // (`exclusoes::porcentagem`) para não mascarar uma listagem incompleta. A decisão é do
        // usuário: confirmar as exclusões ou trazer os arquivos de volta.
        return crate::idioma::escolhe(
            "a sincronização foi barrada porque apagaria muitos arquivos de uma vez. Toque no aviso para confirmar as exclusões ou restaurar os arquivos.".to_string(),
            "sync was blocked because it would delete many files at once. Tap the notice to confirm the deletions or restore the files.".to_string(),
        );
    }
    if todos_mudaram(error) {
        // Outra trava do bisync: copiar tudo de uma vez costuma ser engano
        // (relógio, horário de verão). A decisão também é do usuário.
        return crate::idioma::escolhe(
            "a sincronização foi barrada porque todos os arquivos de um dos lados mudaram de uma vez. Toque no aviso para confirmar as alterações ou ressincronizar.".to_string(),
            "sync was blocked because all files on one side changed at once. Tap the notice to confirm the changes or resync.".to_string(),
        );
    }
    if lower.contains("file too big for remaining disk space") {
        return crate::idioma::escolhe(
            "não há espaço livre no disco de destino. Libere espaço e tente de novo.".to_string(),
            "there is no free space on the destination disk. Free up space and try again."
                .to_string(),
        );
    }
    if lower.contains("prior lock file found") || lower.contains("is locked by") {
        // Trava deixada por uma execução interrompida (app fechado no meio). O app
        // remove sozinho na próxima tentativa; a mensagem não deve mandar o usuário
        // “esperar” por algo que não vai destravar sozinho.
        return crate::idioma::escolhe(
            "uma execução anterior desta pasta não terminou (o BrisaSync foi fechado no meio?). A trava é removida na próxima sincronização.".to_string(),
            "a previous run of this folder did not finish (was BrisaSync closed midway?). The lock is removed on the next sync.".to_string(),
        );
    }
    error.to_string()
}

/// O provedor recusou a autorização da conta: renovar o token falhou
/// (expirada ou revogada, ou o `client_id` errado numa conta OneDrive antiga),
/// ou a API recusou o token em uso com HTTP 401 — o Google responde assim logo
/// depois de o acesso ser revogado, e o WebDAV/Nextcloud com a senha de
/// aplicativo errada ou revogada.
pub(crate) fn falha_de_token(error: &str) -> bool {
    let lower = error.to_lowercase();
    lower.contains("couldn't fetch token")
        || lower.contains("invalid_grant")
        || lower.contains("invalid authentication credentials")
        || lower.contains("401 unauthorized")
}

/// Mensagens em que o rclone pede uma ressincronização completa.
/// O erro clássico de conta OneDrive conectada pela metade.
pub(super) fn precisa_reparar_onedrive(error: &str) -> bool {
    error.contains("drive_id and drive_type")
}

/// A trava de exclusões em massa do bisync (`maxDelete`) parou a rodada.
pub(crate) fn barrou_exclusoes(error: &str) -> bool {
    error.to_lowercase().contains("too many deletes")
}

/// Todos os arquivos de um lado mudaram desde a última rodada (horário de
/// verão, pasta copiada de novo por cima) e o bisync parou para não copiar
/// tudo por engano ("Safety abort: all files were changed … Run with --force
/// if desired.").
pub(crate) fn todos_mudaram(error: &str) -> bool {
    error.to_lowercase().contains("all files were changed")
}

/// Uma das travas de segurança do bisync que só cedem com `force`: a pasta
/// espera o usuário confirmar (`Profile::deletes_blocked`) em vez de falhar
/// a cada rodada. Nenhuma das duas é caso de `--resync`, que juntaria os dois
/// lados.
pub(crate) fn barrou_por_seguranca(error: &str) -> bool {
    barrou_exclusoes(error) || todos_mudaram(error)
}

pub(crate) fn needs_resync(error: &str) -> bool {
    let lower = error.to_lowercase();
    // Falha de autorização não se resolve ressincronizando; regra explícita e
    // separada da lista abaixo, que pode mudar de agulhas.
    if falha_de_token(&lower) {
        return false;
    }
    [
        // Com os dois hifens: "resync" solto casaria com nomes de arquivo.
        "--resync",
        "prior listing",
        "cannot find prior",
        "listing not found",
        "previous listing",
        // O rclone pede confirmação quando a lista anterior foi descartada.
        "empty prior",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Código estável da causa de um erro do motor, gravado junto de `last_error`.
/// A tela escolhe a mensagem e a ação por este código (`src/lib/erros.ts`), em
/// vez de adivinhar pelo texto, que já chega traduzido e mudaria com o idioma.
/// Recebe o texto **bruto** do rclone (antes de `friendly_error`). A ordem
/// importa: a falha de autorização vence tudo, como em `needs_resync`.
pub(crate) fn codigo_do_erro(error: &str) -> Option<&'static str> {
    let lower = error.to_lowercase();
    let tem = |agulhas: &[&str]| agulhas.iter().any(|agulha| lower.contains(agulha));
    // Inclui o 401 do Google (acesso revogado) e do WebDAV/Nextcloud (senha de
    // aplicativo recusada): a saída é a mesma, conectar a conta de novo.
    if falha_de_token(error) {
        return Some("autorizacao");
    }
    if barrou_exclusoes(error) {
        return Some("exclusoes");
    }
    if todos_mudaram(error) {
        return Some("todos_mudaram");
    }
    if tem(&["objecthandle is invalid", "invalidresourceid"]) {
        return Some("onedrive_protegido");
    }
    if precisa_reparar_onedrive(error) {
        return Some("onedrive_drive");
    }
    if tem(&["prior lock file found", "is locked by"]) {
        return Some("trava");
    }
    if needs_resync(error) {
        return Some("ressincronizar");
    }
    if tem(&[
        "no such host",
        "dial tcp",
        "i/o timeout",
        "network is unreachable",
        "connection refused",
        "connection reset",
        "tls handshake",
        "temporary failure in name resolution",
    ]) {
        return Some("rede");
    }
    if tem(&[
        "storagequotaexceeded",
        "insufficient storage",
        "quota exceeded",
        "storage full",
        "no space left",
        // O rclone reserva o tamanho antes de gravar no computador.
        "file too big for remaining disk space",
        "not enough space on the disk",
    ]) {
        return Some("espaco");
    }
    if tem(&["ratelimitexceeded", "rate limit", "too many requests"]) {
        return Some("limite");
    }
    if tem(&["permission denied", "access is denied"]) {
        return Some("permissao");
    }
    if tem(&["directory not found", "couldn't find root"]) {
        return Some("pasta_ausente");
    }
    None
}

/// Formata a velocidade para exibição na dica da bandeja (ex.: "3,5 MB/s" ou "3.5 MB/s").
pub(crate) fn formatar_velocidade(speed: f64) -> Option<String> {
    if !speed.is_finite() || speed <= 0.0 {
        return None;
    }
    let (valor, unidade) = if speed >= 1024.0 * 1024.0 * 1024.0 {
        (speed / (1024.0 * 1024.0 * 1024.0), "GB/s")
    } else if speed >= 1024.0 * 1024.0 {
        (speed / (1024.0 * 1024.0), "MB/s")
    } else if speed >= 1024.0 {
        (speed / 1024.0, "KB/s")
    } else {
        (speed, "B/s")
    };

    let numero = if valor >= 100.0 || unidade == "B/s" {
        format!("{valor:.0}")
    } else {
        format!("{valor:.1}")
    };

    let formatado = if crate::idioma::ingles() {
        numero
    } else {
        numero.replace('.', ",")
    };

    Some(format!("{formatado} {unidade}"))
}

/// Monta o texto de status quando há sincronização em andamento, incluindo
/// velocidade e progresso quando disponíveis.
pub(crate) fn formatar_status_sincronizando(snap: &Snapshot) -> String {
    let rotulo = crate::idioma::texto("sincronizando", "syncing");
    let mut detalhes = Vec::new();

    if let Some(vel) = formatar_velocidade(snap.speed) {
        detalhes.push(vel);
    }

    let percent = if snap.total_bytes > 0 && snap.bytes > 0 {
        Some((snap.bytes as f64 / snap.total_bytes as f64 * 100.0).clamp(0.0, 100.0))
    } else if let Some(first) = snap.transfers.first() {
        if first.percent > 0.0 {
            Some(first.percent.clamp(0.0, 100.0))
        } else {
            None
        }
    } else {
        None
    };

    if let Some(pct) = percent {
        detalhes.push(format!("{pct:.0}%"));
    }

    if detalhes.is_empty() {
        rotulo.to_string()
    } else {
        format!("{rotulo} ({})", detalhes.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        barrou_exclusoes, clean_error, erro_da_rodada, escritas_locais, falha_de_token,
        file_changes, formatar_status_sincronizando, formatar_velocidade, friendly_error,
        moved_anything, needs_resync, precisa_reparar_onedrive, relativo,
    };

    #[test]
    fn acesso_revogado_e_senha_recusada_sao_falha_de_token() {
        assert!(falha_de_token(
            "rclone operations/list: error in ListJSON: couldn't list directory: googleapi: Error 401: Request had invalid authentication credentials."
        ));
        assert!(falha_de_token("webdav: Unauthorized: 401 Unauthorized"));
        assert!(!falha_de_token(
            "googleapi: Error 403: User rate limit exceeded"
        ));
        // O texto explica a saída, sem mandar ressincronizar.
        let amigavel =
            friendly_error("googleapi: Error 401: Request had invalid authentication credentials.");
        assert!(amigavel.contains("autoriza") || amigavel.contains("authorization"));
        assert!(!needs_resync(
            "googleapi: Error 401: Request had invalid authentication credentials. Must run --resync"
        ));
    }

    #[test]
    fn reconhece_falha_de_token() {
        assert!(falha_de_token(&erro_da_rodada(
            "bisync aborted",
            LOG_TOKEN_RECUSADO
        )));
        assert!(falha_de_token("oauth2: \"invalid_grant\""));
        assert!(!falha_de_token("too many deletes"));
    }
    use crate::models::{FileChange, Snapshot, Transfer};

    #[test]
    fn erros_amigaveis_em_ingles() {
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("en");
        let msg = friendly_error("too many deletes");
        crate::idioma::definir("pt");
        assert!(msg.contains("many files at once"), "{msg}");
        assert!(friendly_error("too many deletes").contains("muitos arquivos de uma vez"));
    }

    #[test]
    fn friendly_error_explica_autorizacao_expirada_sem_mandar_rodar_rclone() {
        let bruto = &erro_da_rodada("bisync aborted", LOG_TOKEN_RECUSADO);
        assert!(bruto.contains("rclone config reconnect"), "{bruto}");
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let msg = friendly_error(bruto);
        assert!(!msg.contains("rclone config"), "{msg}");
        // A remoção mora em Visão geral → Contas e só vale sem pastas usando a conta.
        assert!(msg.contains("Visão geral → Contas"), "{msg}");
        assert!(msg.contains("pastas"), "{msg}");
        assert!(friendly_error("oauth2: invalid_grant").contains("Visão geral → Contas"));
        crate::idioma::definir("en");
        let em_ingles = friendly_error(bruto);
        crate::idioma::definir("pt");
        assert!(em_ingles.contains("Overview → Accounts"), "{em_ingles}");
        assert!(em_ingles.contains("folders"), "{em_ingles}");
    }

    #[test]
    fn falha_de_autorizacao_nao_pede_resync() {
        let erro = erro_da_rodada("bisync aborted", LOG_TOKEN_RECUSADO);
        assert!(!needs_resync(&erro));
        // Mesmo que o texto chegue com o pedido de resync junto.
        assert!(!needs_resync(&format!(
            "{erro} Must run --resync to recover."
        )));
        assert!(needs_resync("Must run --resync to recover"));
    }

    // Logs reais do `rclone rcd` 1.76.1 (`output.output` do `job/status`, com
    // `resilient` e `recover`, como o app roda). Em todos o campo `error` do
    // `job/status` era só "bisync aborted".

    /// Rede caiu: o servidor WebDAV saiu do ar depois da última rodada boa.
    const LOG_REDE_CAIU: &str = "2026/12/16 20:50:54 INFO  : Synching Path1 \":webdav{TRotW}:dados/\" with Path2 \"/tmp/expN/w2/\"
2026/12/16 20:50:54 INFO  : Building Path1 and Path2 listings
2026/12/16 20:50:59 ERROR : webdav root 'dados': error reading source root directory: couldn't list files: Propfind \"http://127.0.0.1:57740/dados/\": dial tcp 127.0.0.1:57740: connect: connection refused
2026/12/16 20:50:59 ERROR : march: error during march: couldn't list files: Propfind \"http://127.0.0.1:57740/dados/\": dial tcp 127.0.0.1:57740: connect: connection refused
2026/12/16 20:50:59 ERROR : \u{1b}[31mThere were errors while building listings. Aborting as it is too dangerous to continue.\u{1b}[0m
2026/12/16 20:50:59 ERROR : \u{1b}[31mBisync critical error: couldn't list files: Propfind \"http://127.0.0.1:57740/dados/\": dial tcp 127.0.0.1:57740: connect: connection refused\u{1b}[0m
2026/12/16 20:50:59 ERROR : \u{1b}[33mBisync aborted. Error is retryable without --resync due to --resilient mode.\u{1b}[0m
";

    /// Google: a renovação do token voltou `invalid_grant` no meio da rodada.
    const LOG_TOKEN_RECUSADO: &str = "2026/12/16 20:53:52 INFO  : Synching Path1 \"gd:dados/\" with Path2 \"/tmp/expN/w3/\"
2026/12/16 20:53:52 INFO  : Building Path1 and Path2 listings
2026/12/16 20:53:52 ERROR : \u{1b}[31mThere were errors while building listings. Aborting as it is too dangerous to continue.\u{1b}[0m
2026/12/16 20:53:52 ERROR : \u{1b}[31mBisync critical error: couldn't list directory: Get \"https://www.googleapis.com/drive/v3/files?alt=json&pageSize=1000&prettyPrint=false&supportsAllDrives=true\": couldn't fetch token: invalid_grant: maybe token expired? - try refreshing with \"rclone config reconnect gd:\"\u{1b}[0m
2026/12/16 20:53:52 ERROR : \u{1b}[33mBisync aborted. Error is retryable without --resync due to --resilient mode.\u{1b}[0m
";

    /// WebDAV/Nextcloud com a senha trocada.
    const LOG_SENHA_RECUSADA: &str = "2026/12/16 20:51:04 INFO  : Building Path1 and Path2 listings
2026/12/16 20:51:04 ERROR : webdav root 'dados': error reading source root directory: couldn't list files: 401 Unauthorized: 401 Unauthorized
2026/12/16 20:51:04 ERROR : \u{1b}[31mThere were errors while building listings. Aborting as it is too dangerous to continue.\u{1b}[0m
2026/12/16 20:51:04 ERROR : \u{1b}[31mBisync critical error: couldn't list files: 401 Unauthorized: 401 Unauthorized\u{1b}[0m
2026/12/16 20:51:04 ERROR : \u{1b}[33mBisync aborted. Error is retryable without --resync due to --resilient mode.\u{1b}[0m
";

    /// As listas do bisync sumiram (e não há as `-old` para o `recover`).
    const LOG_SEM_LISTAS: &str = "2026/12/16 20:50:32 INFO  : Synching Path1 \"/tmp/expN/q1/\" with Path2 \"/tmp/expN/q2/\"
2026/12/16 20:50:32 ERROR : \u{1b}[31mBisync critical error: cannot find prior Path1 or Path2 listings, likely due to critical error on prior run
\u{1b}[35mTip: here are the filenames we were looking for. Do they exist?
\u{1b}[0m\u{1b}[36mPath1: \u{1b}[94m/tmp/expN/work/tmp_expN_q1..tmp_expN_q2.path1.lst\u{1b}[0m
\u{1b}[0m\u{1b}[36mPath2: \u{1b}[94m/tmp/expN/work/tmp_expN_q1..tmp_expN_q2.path2.lst\u{1b}[0m
\u{1b}[0m\u{1b}[35mTry running this command to inspect the work dir:
\u{1b}[0m\u{1b}[96mrclone lsl \"/tmp/expN/work\"\u{1b}[0m\u{1b}[0m
2026/12/16 20:50:32 ERROR : \u{1b}[33mBisync aborted. Error is retryable without --resync due to --resilient mode.\u{1b}[0m
";

    #[test]
    fn rodada_abortada_e_classificada_pelo_motivo_do_log() {
        use super::codigo_do_erro;
        let rede = erro_da_rodada("bisync aborted", LOG_REDE_CAIU);
        assert!(rede.contains("connection refused"), "{rede}");
        // A linha do modo resiliente cita "--resync" e não pode entrar.
        assert!(!rede.contains("--resync"), "{rede}");
        assert!(crate::retry::is_transient(&rede));
        assert!(crate::retry::next_attempt(false, &rede, true, 0).is_some());
        assert_eq!(codigo_do_erro(&rede), Some("rede"));
        assert!(!needs_resync(&rede));

        for log in [LOG_TOKEN_RECUSADO, LOG_SENHA_RECUSADA] {
            let token = erro_da_rodada("bisync aborted", log);
            assert!(falha_de_token(&token), "{token}");
            assert_eq!(codigo_do_erro(&token), Some("autorizacao"));
            assert!(!crate::retry::is_transient(&token), "{token}");
            assert!(!needs_resync(&token));
        }

        // Sem as listas (nem as de reserva do `recover`), só o resync
        // destrava, ainda que o rclone diga "retryable".
        let sem_listas = erro_da_rodada("bisync aborted", LOG_SEM_LISTAS);
        assert!(needs_resync(&sem_listas), "{sem_listas}");
        assert_eq!(codigo_do_erro(&sem_listas), Some("ressincronizar"));
        assert!(!sem_listas.contains("Tip:"), "{sem_listas}");
    }

    /// Log real do rclone 1.76.1: os dois arquivos da pasta mudaram no
    /// computador. O `error` do `job/status` era "all files were changed".
    const LOG_TODOS_MUDARAM: &str = "2026/12/16 20:50:29 INFO  : Path2:    2 changes: \u{1b}[32m   0 new\u{1b}[0m, \u{1b}[33m   2 modified\u{1b}[0m, \u{1b}[31m   0 deleted\u{1b}[0m
2026/12/16 20:50:29 ERROR : Safety abort: all files were changed on Path2 \"/tmp/expN/p2/\". Run with --force if desired.
2026/12/16 20:50:29 NOTICE: \u{1b}[31mBisync aborted. Please try again.\u{1b}[0m
";

    #[test]
    fn todos_os_arquivos_mudados_esperam_a_confirmacao() {
        use super::{barrou_por_seguranca, codigo_do_erro};
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");
        let erro = erro_da_rodada("all files were changed", LOG_TODOS_MUDARAM);
        assert!(barrou_por_seguranca(&erro));
        assert!(!barrou_exclusoes(&erro));
        assert_eq!(codigo_do_erro(&erro), Some("todos_mudaram"));
        // Nem resync (juntaria os lados) nem nova tentativa (falharia igual).
        assert!(!needs_resync(&erro));
        assert!(!crate::retry::is_transient(&erro));
        let msg = friendly_error(&erro);
        assert!(msg.contains("todos os arquivos"), "{msg}");
        assert!(!msg.contains("metade"), "{msg}");
        crate::idioma::definir("en");
        let em_ingles = friendly_error(&erro);
        crate::idioma::definir("pt");
        assert!(em_ingles.contains("all files"), "{em_ingles}");
        // A trava de exclusões continua com o código dela.
        assert!(barrou_por_seguranca("too many deletes"));
        assert_eq!(codigo_do_erro("too many deletes"), Some("exclusoes"));
    }

    #[test]
    fn erro_que_nao_e_aborto_fica_como_veio() {
        assert_eq!(
            erro_da_rodada("too many deletes", LOG_REDE_CAIU),
            "too many deletes"
        );
        assert_eq!(erro_da_rodada("bisync aborted", ""), "bisync aborted");
        assert_eq!(
            erro_da_rodada("\u{1b}[31mbisync aborted\u{1b}[0m", "INFO  : nada"),
            "bisync aborted"
        );
    }

    fn mudanca(nome: &str, action: &str) -> FileChange {
        FileChange {
            name: nome.to_string(),
            action: action.to_string(),
        }
    }

    #[test]
    fn historico_por_arquivo_em_cada_direcao() {
        let log = "2026/10/29 22:29:45 INFO  : - Path1     Queue copy to Path2        - /home/ana/Brisa/sub/tres.txt
2026/10/29 22:29:45 INFO  : - Path2     Queue copy to Path1        - gdrive:Documentos/quatro.txt
2026/10/29 22:29:45 INFO  : - Path2     Queue delete               - /home/ana/Brisa/sub/dois.txt
2026/10/29 22:29:45 INFO  : - Path1     Queue delete               - gdrive:Documentos/velho.txt
2026/10/29 22:29:45 INFO  : - Path1     Do queued copies to Path2  - Path2
2026/10/29 22:29:45 INFO  : Path1 checking for diffs
";
        assert_eq!(
            file_changes(log, "gdrive:Documentos", "/home/ana/Brisa").files,
            vec![
                mudanca("sub/tres.txt", "received"),
                mudanca("quatro.txt", "sent"),
                mudanca("sub/dois.txt", "deletedRemote"),
                mudanca("velho.txt", "deletedLocal"),
            ]
        );
    }

    /// Linhas reais do rclone 1.76.1 com " - " dentro do nome do arquivo.
    const LOG_NOMES_COM_HIFEN: &str = "2026/12/16 20:51:13 INFO  : - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path2\u{1b}[0m       - \u{1b}[36m/tmp/expN/q2/Outro - nome.txt\u{1b}[0m
2026/12/16 20:51:13 INFO  : - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path1\u{1b}[0m       - \u{1b}[36m/tmp/expN/q1/Local - y.txt\u{1b}[0m
2026/12/16 20:51:13 INFO  : - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[31mQueue delete\u{1b}[0m\u{1b}[0m              - \u{1b}[36m/tmp/expN/q1/Relatório - final.docx\u{1b}[0m
2026/12/16 20:51:13 INFO  : - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[31mQueue delete\u{1b}[0m              - \u{1b}[36m/tmp/expN/q2/Ata - 1 - rascunho.txt\u{1b}[0m
2026/12/16 20:51:13 INFO  : - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35mDo queued copies to\u{1b}[0m                - \u{1b}[36mPath1\u{1b}[0m
";

    #[test]
    fn nome_com_hifen_cercado_de_espacos_fica_inteiro() {
        assert_eq!(
            file_changes(LOG_NOMES_COM_HIFEN, "/tmp/expN/q1", "/tmp/expN/q2").files,
            vec![
                mudanca("Outro - nome.txt", "received"),
                mudanca("Local - y.txt", "sent"),
                mudanca("Relatório - final.docx", "deletedLocal"),
                mudanca("Ata - 1 - rascunho.txt", "deletedRemote"),
            ]
        );
        // O eco local tem de casar com o caminho que o observador vê.
        assert_eq!(
            escritas_locais(LOG_NOMES_COM_HIFEN),
            Some(vec![
                "/tmp/expN/q2/Outro - nome.txt".to_string(),
                "/tmp/expN/q2/Ata - 1 - rascunho.txt".to_string(),
            ])
        );
    }

    #[test]
    fn historico_ignora_cor_do_terminal() {
        // Linha real do rclone: os códigos ANSI vêm no meio das palavras.
        let log = "2026/10/29 22:29:45 INFO  : - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path1\u{1b}[0m       - \u{1b}[36m/tmp/bis-a/quatro.txt\u{1b}[0m";
        assert_eq!(
            file_changes(log, "/tmp/bis-a", "/tmp/bis-b").files,
            vec![mudanca("quatro.txt", "sent")]
        );
    }

    #[test]
    fn historico_conta_o_que_passa_do_limite() {
        let mut log = String::new();
        for i in 0..100 {
            log.push_str(&format!(
                "2026/10/29 22:29:45 INFO  : - Path2     Queue copy to Path1        - gdrive:Docs/e{i}.txt\n"
            ));
        }
        for i in 0..5 {
            log.push_str(&format!(
                "2026/10/29 22:29:45 INFO  : - Path1     Queue copy to Path2        - /home/ana/Brisa/r{i}.txt\n"
            ));
        }
        // Linha repetida (o bisync às vezes registra a mesma fila duas vezes) não conta duas vezes.
        log.push_str("2026/10/29 22:29:45 INFO  : - Path2     Queue copy to Path1        - gdrive:Docs/e99.txt\n");

        let rodada = file_changes(&log, "gdrive:Docs", "/home/ana/Brisa");
        assert_eq!(rodada.files.len(), 80);
        assert!(rodada.files.iter().all(|f| f.action == "sent"));
        let esperado: std::collections::BTreeMap<String, u32> =
            [("received".to_string(), 5), ("sent".to_string(), 20)]
                .into_iter()
                .collect();
        assert_eq!(rodada.omitidos, esperado);
    }

    #[test]
    fn historico_pequeno_nao_tem_omitidos() {
        let log =
            "2026/10/29 22:29:45 INFO  : - Path2     Queue copy to Path1        - gdrive:Docs/a.txt
2026/10/29 22:29:45 INFO  : - Path2     Queue copy to Path1        - gdrive:Docs/a.txt";
        let rodada = file_changes(log, "gdrive:Docs", "/home/ana/Brisa");
        assert_eq!(rodada.files, vec![mudanca("a.txt", "sent")]);
        assert!(rodada.omitidos.is_empty());
    }

    #[test]
    fn caminho_ignora_o_sufixo_do_remote() {
        // Linha real (11/12): conta do Google com cliente próprio.
        assert_eq!(
            relativo("Teste1{SB8n-}:/My Photos/brisa.png", "Teste1:"),
            "My Photos/brisa.png"
        );
        assert_eq!(
            relativo("Teste1{SB8n-}:Documentos/a.txt", "Teste1:Documentos"),
            "a.txt"
        );
        // Chaves no nome de um arquivo local não são sufixo de remote.
        assert_eq!(
            relativo("/home/ana/Brisa/{x}/a.txt", "/home/ana/Brisa"),
            "{x}/a.txt"
        );
        let log = "2026/12/11 22:49:09 INFO  : - Path2     Queue copy to Path1        - Teste1{SB8n-}:/My Photos/brisa.png";
        assert_eq!(
            file_changes(log, "Teste1:", "/home/ana/Brisa").files,
            vec![mudanca("My Photos/brisa.png", "sent")]
        );
    }

    #[test]
    fn caminho_do_windows_fica_relativo_a_pasta() {
        // `bilib.FsPath` do rclone: base local com `\` e barra final, e o
        // resto do caminho com `/` (`C:\Users\a\Docs\` + `sub/x.txt`).
        assert_eq!(
            relativo(r"C:\Users\a\Docs\sub/x.txt", r"C:\Users\a\Docs"),
            "sub/x.txt"
        );
        assert_eq!(
            relativo(r"C:\Users\a\Docs\x.txt", r"C:\Users\a\Docs\"),
            "x.txt"
        );
        // A letra da unidade (e o resto) pode vir com outra caixa.
        assert_eq!(
            relativo(r"c:\users\a\docs\sub/x.txt", r"C:\Users\a\Docs"),
            "sub/x.txt"
        );
        // Prefixo que não termina num separador não é a mesma pasta.
        assert_eq!(
            relativo(r"C:\Users\a\Docs2\x.txt", r"C:\Users\a\Docs"),
            r"C:\Users\a\Docs2\x.txt"
        );
        // Fora do Windows a caixa continua valendo.
        assert_eq!(
            relativo("/home/ana/brisa/x.txt", "/home/ana/Brisa"),
            "/home/ana/brisa/x.txt"
        );
        let log = r"2026/12/16 20:51:13 INFO  : - Path1    Queue copy to Path2       - C:\Users\a\Docs\sub/Relatório - final.docx";
        assert_eq!(
            file_changes(log, "gdrive:Docs", r"C:\Users\a\Docs").files,
            vec![mudanca("sub/Relatório - final.docx", "received")]
        );
    }

    #[test]
    fn caminho_fica_relativo_a_pasta() {
        assert_eq!(
            relativo("/home/ana/Brisa/sub/a.txt", "/home/ana/Brisa/"),
            "sub/a.txt"
        );
        assert_eq!(
            relativo("gdrive:Documentos/a.txt", "gdrive:Documentos"),
            "a.txt"
        );
        // Base sem o nome do remote: recorta pelo caminho do perfil.
        assert_eq!(relativo("gdrive:Documentos/a.txt", "Documentos"), "a.txt");
        // Fora da base (não deveria acontecer) mantém o caminho como veio.
        assert_eq!(relativo("/outro/a.txt", "/home/ana/Brisa"), "/outro/a.txt");
    }

    #[test]
    fn reconhece_conta_onedrive_incompleta() {
        // Texto em português: a trava impede que outro teste troque o idioma
        // global no meio (como `erros_amigaveis_em_ingles`).
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");
        let erro = "unable to get drive_id and drive_type - if you are upgrading from older versions of rclone, please run `rclone config` and re-configure this backend";
        assert!(precisa_reparar_onedrive(erro));
        assert!(!precisa_reparar_onedrive("too many deletes"));
        assert!(friendly_error(erro).contains("sem escolher o drive"));
    }

    #[test]
    fn remove_codigos_ansi_do_rclone() {
        let cru = "\u{1b}[31mprior lock file found\u{1b}[0m: \u{1b}[93m/home/x.lck\u{1b}[0m";
        assert_eq!(clean_error(cru), "prior lock file found: /home/x.lck");
    }

    #[test]
    fn texto_sem_ansi_fica_igual() {
        assert_eq!(clean_error(" too many deletes "), "too many deletes");
    }

    #[test]
    fn escritas_locais_saem_das_linhas_de_fila_do_path2() {
        // Linhas como o bisync do rclone 1.75 escreve (com as cores).
        let log = "2026/11/29 13:07:04 INFO  : - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path2\u{1b}[0m       - \u{1b}[36m/home/ana/Brisa/sub/novo.txt\u{1b}[0m
2026/11/29 13:07:04 INFO  : - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[31mQueue delete\u{1b}[0m\u{1b}[0m              - \u{1b}[36m/home/ana/Brisa/x.txt\u{1b}[0m
2026/11/29 13:07:04 INFO  : - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path1\u{1b}[0m       - \u{1b}[36mgdrive:Docs/meu.txt\u{1b}[0m
2026/11/29 13:07:04 INFO  : - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35mDo queued copies to\u{1b}[0m                - \u{1b}[36mPath1\u{1b}[0m";
        assert_eq!(
            escritas_locais(log),
            Some(vec![
                "/home/ana/Brisa/sub/novo.txt".to_string(),
                "/home/ana/Brisa/x.txt".to_string(),
            ])
        );
        assert_eq!(escritas_locais(""), None);
        assert_eq!(escritas_locais("INFO : No changes found"), Some(vec![]));
    }

    #[test]
    fn pede_resync_quando_a_lista_anterior_sumiu() {
        assert!(needs_resync(
            "Bisync aborted. Must run --resync to recover."
        ));
        // "resync" solto num nome de arquivo não é o pedido do rclone.
        assert!(!needs_resync("arquivo resync-notas.txt não encontrado"));
        assert!(needs_resync("cannot find prior listing"));
        assert!(needs_resync("Bisync aborted. Try running with --resync"));
        // O resync traria de volta os arquivos apagados: essa trava pede a
        // escolha do usuário, não uma ressincronização automática.
        assert!(!needs_resync("too many deletes"));
        assert!(!needs_resync(
            "Safety abort: too many deletes (>50%, 2 of 3) on Path2. Bisync aborted. Please try again."
        ));
        assert!(barrou_exclusoes("Failed to bisync: too many deletes"));
        assert!(!barrou_exclusoes("cannot find prior listing"));
        assert!(!needs_resync("no such host"));
    }

    #[test]
    fn reconhece_verificacao_sem_mudancas() {
        let parado = "INFO  : Path1 checking for diffs\nINFO  : No changes found\nINFO  : Updating listings\n";
        assert!(!moved_anything(parado));
    }

    #[test]
    fn reconhece_arquivo_novo() {
        let log = "INFO  : Path2:    1 changes:    1 new,    0 modified,    0 deleted\nINFO  : dois.txt: Copied (new)\n";
        assert!(moved_anything(log));
    }

    /// Log real do rclone 1.75.2: a ressincronização não tem linhas de fila; a
    /// direção vem do cabeçalho de cada metade.
    #[test]
    fn ressincronizacao_lista_o_que_copiou() {
        let log = "2026/12/22 19:04:32 INFO  : Copying Path2 files to Path1\n\
2026/12/22 19:04:32 INFO  : - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35mResync is copying files to\u{1b}[0m         - \u{1b}[36mPath1\u{1b}[0m\n\
2026/12/22 19:04:33 INFO  : rs/m0.mp3: Copied (new)\n\
2026/12/22 19:04:33 INFO  : rs/a: b - c.mp3: Multi-thread Copied (new)\n\
2026/12/22 19:04:33 INFO  : rs: Set directory modification time (using DirSetModTime)\n\
2026/12/22 19:04:33 INFO  : - \u{1b}[36mPath1\u{1b}[0m    \u{1b}[35mResync is copying files to\u{1b}[0m         - \u{1b}[36mPath2\u{1b}[0m\n\
2026/12/22 19:04:33 INFO  : nuvem/n0 - x.txt: Copied (replaced existing)\n\
2026/12/22 19:04:33 INFO  : Resync updating listings\n\
2026/12/22 19:04:33 INFO  : de-outro-envio.txt: Copied (new)\n\
2026/12/22 19:04:33 INFO  : \u{1b}[32mBisync successful\u{1b}[0m\n";
        let rodada = file_changes(log, "gdrive:", "/home/ana/Brisa");
        let vistos: Vec<_> = rodada
            .files
            .iter()
            .map(|f| (f.name.as_str(), f.action.as_str()))
            .collect();
        assert_eq!(
            vistos,
            vec![
                ("rs/m0.mp3", "sent"),
                ("rs/a: b - c.mp3", "sent"),
                ("nuvem/n0 - x.txt", "received"),
            ]
        );
        assert!(moved_anything(log));
        let parada = log
            .lines()
            .filter(|linha| !linha.contains("Copied ("))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!moved_anything(&parada));
    }

    /// Log real do rclone 1.75.2 (só os caminhos foram trocados). Ele põe entre
    /// aspas, com escapes, o caminho que tem aspas, `\` ou caractere invisível.
    const LOG_COM_ASPAS: &str = r#"2026/12/23 14:26:59 NOTICE: - Path1    Queue copy to Path2       - "/b/\"inteiro\"..path1"
2026/12/23 14:26:59 NOTICE: - Path2    Queue copy to Path1       - "nuvem{x1}:asp\"as..path2"
2026/12/23 14:26:59 INFO  : - Path1    Queue copy to Path2       - "/b/zwj👨\u200d👩"
2026/12/23 14:26:59 INFO  : - Path1    Queue copy to Path2       - "/b/nn\u202fx"
2026/12/23 14:26:59 INFO  : - Path2    Queue delete              - "/b/fim\\"
2026/12/23 14:26:59 INFO  : - Path2    Queue delete              - "/b/tag\U000e0061x"
2026/12/23 14:26:59 INFO  : - Path2    Queue delete              - /b/comum '`
"#;

    #[test]
    fn nome_entre_aspas_sai_como_no_disco() {
        assert_eq!(
            file_changes(LOG_COM_ASPAS, "nuvem:", "/b").files,
            vec![
                mudanca("\"inteiro\"..path1", "received"),
                mudanca("asp\"as..path2", "sent"),
                mudanca("zwj👨\u{200d}👩", "received"),
                mudanca("nn\u{202f}x", "received"),
                mudanca("fim\\", "deletedRemote"),
                mudanca("tag\u{e0061}x", "deletedRemote"),
                mudanca("comum '`", "deletedRemote"),
            ]
        );
        assert_eq!(
            escritas_locais(LOG_COM_ASPAS).unwrap(),
            [
                "/b/\"inteiro\"..path1",
                "/b/zwj👨\u{200d}👩",
                "/b/nn\u{202f}x",
                "/b/fim\\",
                "/b/tag\u{e0061}x",
                "/b/comum '`",
            ]
        );
    }

    /// No Windows a `\` do caminho vem dobrada quando há aspas. Se vier crua
    /// (`\U`, `\D` não são escapes válidos), o texto fica como está.
    #[test]
    fn caminho_do_windows_entre_aspas() {
        let log = r#"2026/12/23 14:26:59 INFO  : - Path1    Queue copy to Path2       - "C:\\Users\\a\\Docs\\sub/nb\u00a0x.txt"
2026/12/23 14:26:59 INFO  : - Path2    Queue delete              - C:\Users\a\Docs\novo.txt
"#;
        assert_eq!(
            file_changes(log, "nuvem:", r"C:\Users\a\Docs").files,
            vec![
                mudanca("sub/nb\u{a0}x.txt", "received"),
                mudanca("novo.txt", "deletedRemote"),
            ]
        );
        let cru = r#"2026/12/23 14:26:59 INFO  : - Path2    Queue delete              - "C:\Users\Docs\x""#;
        assert_eq!(escritas_locais(cru).unwrap(), [r#""C:\Users\Docs\x""#]);
    }

    #[test]
    fn desfaz_os_escapes_do_go() {
        for (alvo, esperado) in [
            (r#""\"\\\n\t\r\a\b\f\v""#, "\"\\\n\t\r\u{7}\u{8}\u{c}\u{b}"),
            (r#""\xc3\xa9 \u00e9 \U0001f30a é""#, "é é 🌊 é"),
            (r#""\xff""#, "\u{fffd}"),
            // Sem escapes o rclone não põe aspas, mas o formato é o mesmo.
            (r#""a b""#, "a b"),
            // Fora do formato: fica como veio.
            (r#""a"b""#, r#""a"b""#),
            (r#""\q""#, r#""\q""#),
            (r#""\x4""#, r#""\x4""#),
            (r#""\u+123""#, r#""\u+123""#),
            (r#""\ud800""#, r#""\ud800""#),
            (r#""\U00110000""#, r#""\U00110000""#),
            (r#""\u12é4""#, r#""\u12é4""#),
            (r#""fim\""#, r#""fim\""#),
            ("\"", "\""),
            ("\"só no começo", "\"só no começo"),
            ("", ""),
        ] {
            assert_eq!(super::sem_aspas(alvo), esperado, "{alvo}");
        }
    }

    /// O destino com outro nome vem depois da marca. Outra mensagem sobre um
    /// arquivo que imita isso no nome não vira cópia.
    #[test]
    fn copia_com_outro_nome_no_destino_conta() {
        let log = "2026/12/23 14:26:59 INFO  : - Path2    Resync is copying files to         - Path1
2026/12/23 14:26:59 INFO  : a: b.txt: Copied (new) to: a_ b.txt
2026/12/23 14:26:59 INFO  : grande.bin: Multi-thread Copied (replaced existing) to: Grande.bin
2026/12/23 14:26:59 INFO  : x: Copied (new) to: y: Copied (new)
2026/12/23 14:26:59 INFO  : p: Copied (new) to: q: Set directory modification time (using DirSetModTime)
2026/12/23 14:26:59 INFO  : v: Copied (new) to: w: Moved (server-side)
";
        assert_eq!(
            file_changes(log, "nuvem:", "/b").files,
            vec![
                mudanca("a: b.txt", "sent"),
                mudanca("grande.bin", "sent"),
                mudanca("x: Copied (new) to: y", "sent"),
            ]
        );
    }

    #[test]
    fn sem_mudancas_so_vale_como_mensagem_do_rclone() {
        let log = "2026/12/23 14:26:59 INFO  : - Path2    File is new               - No changes found.txt
2026/12/23 14:26:59 INFO  : Path2:    1 changes:    1 new,    0 modified,    0 deleted
2026/12/23 14:26:59 INFO  : - Path2    Queue copy to Path1       - nuvem:No changes found.txt
2026/12/23 14:26:59 INFO  : INFO  : No changes found: Copied (new)
";
        assert!(moved_anything(log));
        assert!(!moved_anything(
            "2026/12/23 14:26:59 INFO  : \u{1b}[32mNo changes found\u{1b}[0m\n"
        ));
    }

    /// Um nome que imita as frases do rclone não vira mudança, e o espaço no fim
    /// faz parte do nome.
    #[test]
    fn nome_que_imita_o_log_nao_vira_mudanca() {
        let log = "2026/12/23 14:26:59 INFO  : - Path1    File is new               - Queue delete - x.txt
2026/12/23 14:26:59 INFO  : - Path1    Queue copy to Path2       - /b/Queue delete - x.txt
2026/12/23 14:26:59 INFO  : - Path2    File is new               - - Path2 Queue copy to Path1 - z
2026/12/23 14:26:59 INFO  : - Path2    Queue copy to Path1       - nuvem:- Path2 Queue copy to Path1 - z
2026/12/23 14:26:59 INFO  : - Path1    Queue copy to Path2       - /b/nota
2026/12/23 14:26:59 INFO  : - Path1    Queue copy to Path2       - /b/nota\u{20}
2026/12/23 14:26:59 INFO  : - Path1    Do queued copies to                - Path2
2026/12/23 14:26:59 INFO  : - Path2 Queue copy to Path1 - z: Copied (new)
";
        assert_eq!(
            file_changes(log, "nuvem:", "/b").files,
            vec![
                mudanca("Queue delete - x.txt", "received"),
                mudanca("- Path2 Queue copy to Path1 - z", "sent"),
                mudanca("nota", "received"),
                mudanca("nota ", "received"),
            ]
        );
        assert_eq!(
            escritas_locais(log).unwrap(),
            ["/b/Queue delete - x.txt", "/b/nota", "/b/nota "]
        );
        let log =
            "2026/12/23 14:26:59 INFO  : - Path2    Resync is copying files to         - Path1
2026/12/23 14:26:59 INFO  : a: Copied (new) b.txt: Copied (new)
2026/12/23 14:26:59 INFO  : a: Copied (new) b: Set directory modification time (using DirSetModTime)
";
        assert_eq!(
            file_changes(log, "nuvem:", "/b").files,
            vec![mudanca("a: Copied (new) b.txt", "sent")]
        );
    }

    #[test]
    fn log_ausente_nao_esconde_aviso() {
        assert!(moved_anything(""));
        assert!(moved_anything("   \n"));
    }

    #[test]
    fn traducao_de_erros_conhecidos() {
        // Texto em português: a trava impede que outro teste troque o idioma
        // global no meio (como `erros_amigaveis_em_ingles`).
        let _guarda = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");
        assert!(friendly_error("too many deletes").contains("exclusões"));
        assert!(friendly_error("prior lock file found: /tmp/x.lck").contains("trava"));
        assert_eq!(friendly_error("no such host"), "no such host");
    }

    #[test]
    fn formatacao_de_velocidade_cobre_escalas_e_idioma() {
        let _trava = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");
        assert_eq!(formatar_velocidade(0.0), None);
        assert_eq!(formatar_velocidade(-10.0), None);

        // Bytes por segundo
        assert_eq!(formatar_velocidade(500.0), Some("500 B/s".to_string()));

        // Kilobytes por segundo
        assert_eq!(formatar_velocidade(1536.0), Some("1,5 KB/s".to_string()));
        assert_eq!(formatar_velocidade(102400.0), Some("100 KB/s".to_string()));

        // Megabytes por segundo
        let mb = 3.5 * 1024.0 * 1024.0;
        assert_eq!(formatar_velocidade(mb), Some("3,5 MB/s".to_string()));

        // Em inglês: ponto decimal
        crate::idioma::definir("en");
        assert_eq!(formatar_velocidade(mb), Some("3.5 MB/s".to_string()));
        crate::idioma::definir("pt");
    }

    #[test]
    fn formatacao_de_status_sincronizando() {
        let _trava = crate::idioma::TRAVA
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::idioma::definir("pt");

        // Sem dados de velocidade ou progresso
        let mut snap = Snapshot::stopped(false);
        assert_eq!(formatar_status_sincronizando(&snap), "sincronizando");

        // Com velocidade e porcentagem pelo total de bytes
        snap.speed = 4.2 * 1024.0 * 1024.0;
        snap.total_bytes = 1000;
        snap.bytes = 450;
        assert_eq!(
            formatar_status_sincronizando(&snap),
            "sincronizando (4,2 MB/s · 45%)"
        );

        // Com porcentagem vinda da primeira transferência ativa
        snap.total_bytes = 0;
        snap.bytes = 0;
        snap.transfers = vec![Transfer {
            name: "arquivo.zip".to_string(),
            size: 100,
            bytes: 75,
            percent: 75.0,
            speed: 0.0,
            eta: None,
        }];
        assert_eq!(
            formatar_status_sincronizando(&snap),
            "sincronizando (4,2 MB/s · 75%)"
        );

        // Em inglês
        crate::idioma::definir("en");
        assert_eq!(
            formatar_status_sincronizando(&snap),
            "syncing (4.2 MB/s · 75%)"
        );
        crate::idioma::definir("pt");
    }

    #[test]
    fn codigo_do_erro_classifica_o_texto_bruto_do_rclone() {
        use super::codigo_do_erro;
        let casos = [
            (
                "couldn't list directory: Get \"https://www.googleapis.com/drive/v3/files\": couldn't fetch token: invalid_grant: maybe token expired? - try refreshing with \"rclone config reconnect gd:\"",
                "autorizacao",
            ),
            ("oauth2: \"invalid_grant\"", "autorizacao"),
            (
                "webdav: couldn't list files: Unauthorized: 401 Unauthorized",
                "autorizacao",
            ),
            (
                "couldn't list directory: googleapi: Error 401: Request had invalid authentication credentials. Expected OAuth 2 access token, login cookie or other valid authentication credential. More details: Reason: authError, Message: Invalid Credentials",
                "autorizacao",
            ),
            ("Bisync critical error: too many deletes", "exclusoes"),
            ("ObjectHandle is Invalid", "onedrive_protegido"),
            ("drive_id and drive_type are required", "onedrive_drive"),
            ("prior lock file found: /tmp/x.lck", "trava"),
            ("cannot find prior listing", "ressincronizar"),
            ("dial tcp: lookup graph.microsoft.com: no such host", "rede"),
            ("googleapi: Error 403: storageQuotaExceeded", "espaco"),
            ("googleapi: Error 403: rateLimitExceeded", "limite"),
            ("open /x: permission denied", "permissao"),
            ("error listing: directory not found", "pasta_ausente"),
        ];
        for (texto, esperado) in casos {
            assert_eq!(codigo_do_erro(texto), Some(esperado), "{texto}");
        }
        assert_eq!(codigo_do_erro("algo nunca visto"), None);
        assert_eq!(codigo_do_erro(""), None);
    }

    #[test]
    fn codigo_do_erro_autorizacao_vence_a_ressincronizacao() {
        use super::codigo_do_erro;
        assert_eq!(
            codigo_do_erro("couldn't fetch token, --resync"),
            Some("autorizacao")
        );
    }
}

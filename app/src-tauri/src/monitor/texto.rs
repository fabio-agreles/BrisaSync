//! Leitura do log e do erro de cada rodada do rclone: o que mudou, se algo se
//! moveu, a mensagem amigável e se a próxima rodada precisa de `--resync`. Sem
//! estado: tudo aqui é texto entrando e texto saindo.

use crate::models::{FileChange, Snapshot};

/// O rclone colore parte das mensagens com códigos ANSI; na interface isso
/// aparecia como lixo (\u{1b}[31m) no meio do texto.
pub(super) fn clean_error(text: &str) -> String {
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
    out.trim().to_string()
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
pub(super) fn file_changes(log: &str, remote: &str, local: &str) -> Vec<FileChange> {
    /// Um log de sincronização de pasta enorme não deve virar um JSON gigante.
    const LIMITE: usize = 80;
    let mut changes: Vec<FileChange> = Vec::new();

    for raw in log.lines() {
        let line = clean_error(raw);
        let Some((_, resto)) = line.split_once(" - ") else {
            continue;
        };
        let Some((descricao, caminho)) = resto.rsplit_once(" - ") else {
            continue;
        };

        let (action, base) = if descricao.contains("Queue copy to Path2") {
            // veio da nuvem
            ("received", local)
        } else if descricao.contains("Queue copy to Path1") {
            // foi para a nuvem
            ("sent", remote)
        } else if descricao.contains("Queue delete") {
            // A exclusão é aplicada no lado que ainda tem o arquivo: se ela é
            // enfileirada no local, o arquivo sumiu da nuvem.
            if descricao.trim_start().starts_with("Path2") {
                ("deletedRemote", local)
            } else {
                ("deletedLocal", remote)
            }
        } else {
            // "Do queued copies to", diffs, validação: nada a registrar aqui.
            continue;
        };

        let name = relativo(caminho, base);
        if name.is_empty() {
            continue;
        }
        let change = FileChange {
            name,
            action: action.to_string(),
        };
        if changes.len() < LIMITE && !changes.contains(&change) {
            changes.push(change);
        }
    }
    changes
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
        let line = clean_error(raw);
        let Some((_, resto)) = line.split_once(" - ") else {
            continue;
        };
        let Some((descricao, caminho)) = resto.rsplit_once(" - ") else {
            continue;
        };
        let local = descricao.contains("Queue copy to Path2")
            || (descricao.trim_start().starts_with("Path2") && descricao.contains("Queue delete"));
        if local {
            caminhos.push(caminho.trim().to_string());
            if caminhos.len() > LIMITE {
                return None;
            }
        }
    }
    Some(caminhos)
}

/// `/home/ana/Brisa/sub/tres.txt` + `/home/ana/Brisa` → `sub/tres.txt`
pub(super) fn relativo(caminho: &str, base: &str) -> String {
    let caminho = caminho.trim();
    let base = base.trim_end_matches('/');
    if base.is_empty() {
        return caminho.to_string();
    }
    if let Some(resto) = caminho.strip_prefix(base) {
        // Caminho local: a base termina antes de uma barra. Remoto (`gdrive:x`):
        // o separador é o próprio `:`.
        if let Some(limpo) = resto.strip_prefix('/') {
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

/// O log do bisync diz explicitamente quando nada mudou; qualquer outro caso
/// com resumo de mudanças conta como movimento. Log vazio (por exemplo de uma
/// versão anterior do app) não esconde nada: melhor avisar a mais.
pub(super) fn moved_anything(log: &str) -> bool {
    if log.trim().is_empty() {
        return true;
    }
    if log.contains("No changes found") {
        return false;
    }
    log.contains(" changes:")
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
            "o OneDrive bloqueou o acesso a uma pasta protegida (como o Cofre Pessoal / Personal Vault). Exclua essa pasta na sincronização seletiva ou sincronize uma subpasta específica.".to_string(),
            "OneDrive blocked access to a protected folder (such as Personal Vault). Exclude that folder in selective sync or sync a specific subfolder.".to_string(),
        );
    }
    if lower.contains("drive_id and drive_type") {
        return crate::idioma::escolhe(
            "a conta OneDrive foi conectada sem escolher o drive. O BrisaSync tenta completar isso sozinho — se a mensagem voltar, remova a conta em Visão geral → Contas e conecte de novo.".to_string(),
            "the OneDrive account was connected without choosing a drive. BrisaSync tries to complete this on its own — if the message comes back, remove the account in Overview → Accounts and connect it again.".to_string(),
        );
    }
    if lower.contains("too many deletes") {
        // Proteção do bisync: ele recusa apagar mais da metade dos arquivos de
        // uma vez para não mascarar uma listagem incompleta. A decisão é do
        // usuário: confirmar as exclusões ou trazer os arquivos de volta.
        return crate::idioma::escolhe(
            "a sincronização foi barrada porque apagaria mais da metade dos arquivos de uma vez. Toque no aviso para confirmar as exclusões ou restaurar os arquivos.".to_string(),
            "sync was blocked because it would delete more than half of the files at once. Tap the notice to confirm the deletions or restore the files.".to_string(),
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
        barrou_exclusoes, clean_error, escritas_locais, falha_de_token, file_changes,
        formatar_status_sincronizando, formatar_velocidade, friendly_error, moved_anything,
        needs_resync, precisa_reparar_onedrive, relativo,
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
        assert!(falha_de_token(
            "bisync aborted: couldn't fetch token: invalid_grant: maybe token expired?"
        ));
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
        assert!(msg.contains("more than half"), "{msg}");
        assert!(friendly_error("too many deletes").contains("mais da metade"));
    }

    #[test]
    fn friendly_error_explica_autorizacao_expirada_sem_mandar_rodar_rclone() {
        let bruto = "bisync aborted: operations/list: couldn't fetch token: invalid_grant: maybe token expired? - try refreshing with \"rclone config reconnect OneDrive 1:\"";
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
        let erro = "bisync aborted: couldn't fetch token: invalid_grant --resync";
        assert!(!needs_resync(erro));
        assert!(needs_resync("Must run --resync to recover"));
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
            file_changes(log, "gdrive:Documentos", "/home/ana/Brisa"),
            vec![
                mudanca("sub/tres.txt", "received"),
                mudanca("quatro.txt", "sent"),
                mudanca("sub/dois.txt", "deletedRemote"),
                mudanca("velho.txt", "deletedLocal"),
            ]
        );
    }

    #[test]
    fn historico_ignora_cor_do_terminal() {
        // Linha real do rclone: os códigos ANSI vêm no meio das palavras.
        let log = "2026/10/29 22:29:45 INFO  : - \u{1b}[34mPath2\u{1b}[0m    \u{1b}[35m\u{1b}[32mQueue copy to\u{1b}[0m Path1\u{1b}[0m       - \u{1b}[36m/tmp/bis-a/quatro.txt\u{1b}[0m";
        assert_eq!(
            file_changes(log, "/tmp/bis-a", "/tmp/bis-b"),
            vec![mudanca("quatro.txt", "sent")]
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
                "bisync aborted: couldn't fetch token: invalid_grant",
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

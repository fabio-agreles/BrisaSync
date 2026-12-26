//! O que a pessoa lê quando uma cópia entre nuvens falha: o que houve e o que fazer.
//! O texto do motor vai só para o log do app.

use crate::{
    idioma::texto,
    monitor::texto::{codigo_do_erro, falha_de_token},
};

pub(super) fn nao_chegou() -> &'static str {
    texto(
        "não chegou inteiro; repita a cópia para tentar de novo",
        "did not arrive whole; repeat the copy to try again",
    )
}

pub(super) fn pasta_no_lugar() -> &'static str {
    texto(
        "já existe uma pasta com esse nome no destino; renomeie um dos dois e repita a cópia",
        "a folder with this name already exists at the destination; rename one of them and repeat the copy",
    )
}

pub(super) fn arquivo_no_lugar() -> &'static str {
    texto(
        "já existe um arquivo no destino com o nome da pasta deste item; renomeie um dos dois e repita a cópia",
        "a file with the name of this item's folder already exists at the destination; rename one of them and repeat the copy",
    )
}

pub(super) fn motor_parou() -> &'static str {
    texto(
        "o motor parou durante a cópia; repita-a para copiar o que falta. Se acontecer de novo, reinicie o BrisaSync",
        "the engine stopped during the copy; repeat it to copy what is missing. If it happens again, restart BrisaSync",
    )
}

fn desconhecido() -> &'static str {
    texto(
        "a nuvem não aceitou o pedido; repita a cópia. Se continuar, confira o item no site do provedor",
        "the cloud did not accept the request; repeat the copy. If it continues, check the item on the provider's website",
    )
}

/// Manda o texto do motor para o log e devolve o que mostrar. `nome` é o do arquivo,
/// se o erro é de um: sai da conta, para um nome não imitar uma causa.
pub(super) fn explicar(bruto: &str, nome: Option<&str>) -> &'static str {
    let onde = nome.unwrap_or("pedido");
    eprintln!("cópia entre nuvens: {onde}: {bruto}");
    let sem_nome = nome.map(|nome| bruto.replace(nome, ""));
    causa(sem_nome.as_deref().unwrap_or(bruto)).unwrap_or_else(desconhecido)
}

/// `None` = causa que o app não conhece.
fn causa(bruto: &str) -> Option<&'static str> {
    let baixo = bruto.to_lowercase();
    let tem = |agulhas: &[&str]| agulhas.iter().any(|agulha| baixo.contains(agulha));
    let resposta = |codigos: &[&str]| {
        let mut numeros = baixo.split(|c: char| !c.is_ascii_alphanumeric());
        numeros.any(|parte| codigos.contains(&parte))
    };
    let codigo = codigo_do_erro(bruto);
    if falha_de_token(bruto) {
        return Some(texto(
            "a autorização de uma das contas venceu. Conecte-a de novo em Visão geral → Contas e repita a cópia",
            "the authorization of one of the accounts has expired. Connect it again in Overview → Accounts and repeat the copy",
        ));
    }
    if tem(&[
        "corrupted on transfer",
        "sizes differ",
        "can't copy - source file is being updated",
    ]) {
        return Some(nao_chegou());
    }
    // Antes da permissão: o Google responde 403 também para o limite e a cota.
    if codigo == Some("espaco")
        || tem(&[
            "insufficient_space",
            "insufficientstorage",
            "quotalimitreached",
            "quotaexceeded",
        ])
        || resposta(&["507"])
    {
        return Some(texto(
            "a conta de destino está cheia. Libere espaço nela e repita a cópia",
            "the destination account is full. Free up space in it and repeat the copy",
        ));
    }
    if codigo == Some("limite")
        || tem(&[
            "too_many_requests",
            "too_many_write_operations",
            "activitylimitreached",
            "limitexceeded",
        ])
        || resposta(&["429"])
    {
        return Some(texto(
            "a nuvem pediu uma pausa. Espere alguns minutos e repita a cópia",
            "the cloud asked for a pause. Wait a few minutes and repeat the copy",
        ));
    }
    if tem(&["is a directory not a file"]) {
        return Some(pasta_no_lugar());
    }
    if tem(&["not a directory", "is a file not a directory"]) {
        return Some(arquivo_no_lugar());
    }
    if codigo == Some("permissao")
        || tem(&[
            "accessdenied",
            "access denied",
            "insufficientfilepermissions",
            "no_write_permission",
        ])
        || resposta(&["403"])
    {
        return Some(texto(
            "sem permissão para ler na origem ou gravar no destino. Confira a permissão na nuvem e repita a cópia",
            "no permission to read from the source or write to the destination. Check the permission in the cloud and repeat the copy",
        ));
    }
    if codigo == Some("rede")
        || tem(&[
            "timeout",
            "deadline exceeded",
            "unexpected eof",
            "broken pipe",
            "proxyconnect",
            "no route to host",
        ])
    {
        return Some(texto(
            "sem conexão com a nuvem. Confira a internet e repita a cópia",
            "no connection to the cloud. Check your internet and repeat the copy",
        ));
    }
    resposta(&["500", "502", "503", "504"]).then(|| {
        texto(
            "a nuvem está com problemas agora. Espere um pouco e repita a cópia",
            "the cloud is having trouble right now. Wait a little and repeat the copy",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_causa_diz_o_que_fazer() {
        for (bruto, esperado) in [
            ("unchunked simple update failed: 507 Insufficient Storage", "cheia"),
            ("googleapi: Error 403: The user's Drive storage quota has been exceeded., storageQuotaExceeded", "cheia"),
            ("path/insufficient_space/...", "cheia"),
            ("googleapi: Error 403: Rate Limit Exceeded, rateLimitExceeded", "pausa"),
            ("googleapi: Error 403: The user does not have sufficient permissions, insufficientFilePermissions", "permissão"),
            ("accessDenied: Access denied", "permissão"),
            ("dial tcp: lookup graph.microsoft.com: no such host", "internet"),
            ("net/http: TLS handshake timeout", "internet"),
            ("503 Service Unavailable", "problemas"),
            ("couldn't fetch token: invalid_grant", "autorização"),
            ("rclone operations/movefile: is a directory not a file", "já existe uma pasta"),
            ("lstat /x/y: not a directory", "já existe um arquivo"),
            ("corrupted on transfer: sizes differ src(507) 403 vs dst 0", "não chegou inteiro"),
            ("nunca visto", "não aceitou"),
        ] {
            let dito = explicar(bruto, None);
            assert!(dito.contains(esperado), "{bruto}: {dito}");
        }
    }

    #[test]
    fn nome_do_arquivo_nao_imita_uma_causa() {
        let nome = "403 quota exceeded.txt";
        let dito = explicar(&format!("{nome}: algo novo"), Some(nome));
        assert_eq!(dito, desconhecido());
    }
}

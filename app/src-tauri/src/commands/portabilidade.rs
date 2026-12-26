//! Exportar e importar as configurações, sem senhas.
//!
//! O arquivo é montado campo a campo por tipos próprios (`Arquivo`): um campo
//! novo de `Settings` ou `Profile` só vai para ele se alguém o puser aqui.
//! Importar nunca altera nem remove uma pasta, e as que entram ficam
//! desativadas. O arquivo pode vir de qualquer lugar: nada nele é tomado por certo.

use super::perfis::{
    caminho_normalizado, nuvem_sem_diferenciar_maiusculas, pasta_nova, recusar_dentro_da_lixeira,
    recusar_sobreposicao,
};
use super::sincronia::{
    canonico_com_ancestral, erro_modo_desconhecido, fora_do_executor, pasta_pessoal,
    pastas_protegidas, pastas_protegidas_de, recusar_pasta_proibida, validar_tamanho_da_sessao,
};
use super::system::{anunciar_ajustes, conferir_novos_ajustes, gravar_ajustes};
use super::{contas_do_dump, dump_da_configuracao, list_accounts_inner, provider_label};
use crate::{
    error::{AppError, AppResult},
    models::{Account, Modo, NewProfile, Profile, Settings},
    state::{write_bytes, AppState},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    future::Future,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, State};

const APP: &str = "BrisaSync";
/// Sobe quando um arquivo novo não puder mais ser lido por esta versão.
const FORMATO: u64 = 1;
pub(super) const TAMANHO_MAXIMO: u64 = 5 * 1024 * 1024;
pub(super) const MAXIMO_DE_PASTAS: usize = 500;
const MAXIMO_DE_REGRAS: usize = 1000;
const MAXIMO_DA_REGRA: usize = 500;
/// Todas as regras e todas as subpastas excluídas do arquivo, somadas.
const MAXIMO_DE_LETRAS_NAS_REGRAS: usize = 250_000;
const MAXIMO_DE_SUBPASTAS: usize = 5000;
/// Chaves dentro de chaves numa regra.
const MAXIMO_DE_CHAVES: usize = 5;
const MAXIMO_DO_CAMINHO: usize = 4096;
/// Um dia, em minutos.
const MAIOR_INTERVALO: u64 = 24 * 60;
/// Num disco de rede que parou de responder a leitura não volta: a tela desiste.
const PRAZO_DO_DISCO: Duration = Duration::from_secs(30);

/// Código de "o arquivo ou o computador mudou desde o resumo".
pub(super) const CONFERIR_DE_NOVO: &str = "conferir_de_novo";

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Arquivo {
    app: String,
    formato: u64,
    /// Versão do app que gravou: só para o suporte.
    #[serde(default)]
    versao: String,
    #[serde(default)]
    ajustes: Ajustes,
    #[serde(default)]
    regras: Vec<String>,
    #[serde(default)]
    pastas: Vec<PastaNoArquivo>,
}

/// O bastante para dizer que arquivo é este antes de ler o resto.
#[derive(Deserialize)]
struct Cabecalho {
    app: String,
    formato: u64,
}

/// Os ajustes que viajam, com os nomes que têm em `Settings`. Ausente = quem
/// importa fica com o seu.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Ajustes {
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bandwidth_up: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bandwidth_down: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    notifications: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_retry: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_sync: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sync_interval_min: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    conflict_policy: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    close_quits: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    check_updates: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_exclusoes: Option<u64>,
    /// Aqui `null` é "desligado", diferente de ausente.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "presente")]
    janela_inicio: Option<Option<u16>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "presente")]
    janela_fim: Option<Option<u16>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "presente")]
    pausar_na_bateria: Option<Option<u8>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pausar_em_rede_limitada: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proxy: Option<String>,
}

fn presente<'de, D, T>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(de).map(Some)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PastaNoArquivo {
    conta: String,
    provedor: String,
    nuvem: String,
    /// `~/…` quando fica na pasta pessoal.
    local: String,
    #[serde(default)]
    excluidas: Vec<String>,
    #[serde(default)]
    intervalo_min: Option<u64>,
    modo: Modo,
}

/// O que a importação faria, para a pessoa conferir antes.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumoDaImportacao {
    pub ajustes: Vec<MudancaDeAjuste>,
    /// Ajustes com valor que não serve: ficam como estão.
    pub ajustes_recusados: Vec<&'static str>,
    /// Só as que ainda não existem aqui.
    pub regras: Vec<String>,
    pub regras_recusadas: Vec<String>,
    pub pastas: Vec<PastaDoResumo>,
    /// Este computador já tem pastas no BrisaSync.
    pub ha_pastas: bool,
    /// Identifica este resumo; `import_config` a exige de volta.
    pub conferencia: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MudancaDeAjuste {
    /// Nome do campo em `Settings`.
    pub campo: &'static str,
    pub de: Value,
    pub para: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastaDoResumo {
    pub conta: String,
    pub provedor: String,
    pub nuvem: String,
    pub local: String,
    pub modo: Modo,
    /// Subpastas que ficam de fora da sincronização.
    pub excluidas: Vec<String>,
    /// `None` = o intervalo dos Ajustes.
    pub intervalo_min: Option<u64>,
    /// Por que fica de fora; `None` = entra, desativada.
    pub motivo: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EscolhasDaImportacao {
    pub ajustes: bool,
    pub regras: bool,
    pub pastas: bool,
    pub conferencia: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultadoDaImportacao {
    pub ajustes: usize,
    pub regras: usize,
    pub pastas: usize,
    /// As pastas entraram, mas os ajustes ou as regras não puderam ser gravados.
    pub falha: Option<String>,
}

/// O que já existe neste computador, contra o que o arquivo é conferido.
#[derive(Debug, Clone)]
pub(super) struct Computador {
    pub contas: Vec<Account>,
    pub perfis: Vec<Profile>,
    pub ajustes: Settings,
    pub protegidas: Vec<PathBuf>,
    pub home: Option<PathBuf>,
}

/// O resumo e o que será gravado se a pessoa confirmar.
#[derive(Debug)]
pub(super) struct Avaliacao {
    pub resumo: ResumoDaImportacao,
    pub ajustes: Ajustes,
    pub regras: Vec<String>,
    pub pastas: Vec<Profile>,
}

fn texto(pt: &'static str, en: &'static str) -> String {
    crate::idioma::texto(pt, en).to_string()
}

/// Texto do arquivo que foi recusado, para mostrar: sem o que confunde a leitura,
/// e um nome de megabytes não vai para a tela.
fn curto(texto: &str) -> String {
    cortado(texto, 200)
}

fn cortado(texto: &str, limite: usize) -> String {
    let mut visto: String = texto
        .chars()
        .take(limite)
        .map(|c| if proibido(c) { '\u{fffd}' } else { c })
        .collect();
    if texto.chars().nth(limite).is_some() {
        visto.push('…');
    }
    visto
}

/// Caractere de controle (uma quebra de linha viraria outra regra de filtro) ou
/// dos que invertem a ordem do texto na tela (`gpj.exe` lido como `exe.jpg`).
fn proibido(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
}

fn conferir_de_novo() -> AppError {
    AppError::com_codigo(
        CONFERIR_DE_NOVO,
        crate::idioma::texto(
            "o arquivo ou as configurações deste computador mudaram desde o resumo. Nada foi importado; escolha o arquivo e confira de novo.",
            "the file or this computer's settings changed since the summary. Nothing was imported; choose the file and check it again.",
        ),
    )
}

// ---------- Exportar ----------

pub(super) fn montar_arquivo(
    ajustes: &Settings,
    perfis: &[Profile],
    contas: &[Account],
    home: Option<&Path>,
) -> AppResult<Vec<u8>> {
    // Sem `..`: um campo novo não compila até alguém decidir se ele vai.
    let Settings {
        theme,
        bandwidth_up,
        bandwidth_down,
        notifications,
        ignore_rules,
        proxy,
        auto_retry,
        auto_sync,
        sync_interval_min,
        drive_client_id: _,
        drive_client_secret: _,
        drive_secret_salvo: _,
        dropbox_client_id: _,
        dropbox_client_secret: _,
        dropbox_secret_salvo: _,
        language,
        close_quits,
        conflict_policy,
        check_updates,
        max_exclusoes,
        janela_inicio,
        janela_fim,
        pausar_na_bateria,
        pausar_em_rede_limitada,
    } = ajustes;
    // Versões antigas aceitavam qualquer texto nos limites.
    let limite = |valor: &String| limite_vale(valor).then(|| valor.trim().to_string());
    let arquivo = Arquivo {
        app: APP.to_string(),
        formato: FORMATO,
        versao: env!("CARGO_PKG_VERSION").to_string(),
        ajustes: Ajustes {
            theme: Some(theme.clone()),
            language: Some(language.clone()),
            bandwidth_up: limite(bandwidth_up),
            bandwidth_down: limite(bandwidth_down),
            notifications: Some(*notifications),
            auto_retry: Some(*auto_retry),
            auto_sync: Some(*auto_sync),
            sync_interval_min: Some(*sync_interval_min),
            conflict_policy: Some(conflict_policy.clone()),
            close_quits: Some(*close_quits),
            check_updates: Some(*check_updates),
            max_exclusoes: Some(*max_exclusoes),
            janela_inicio: Some(*janela_inicio),
            janela_fim: Some(*janela_fim),
            pausar_na_bateria: Some(*pausar_na_bateria),
            pausar_em_rede_limitada: Some(*pausar_em_rede_limitada),
            proxy: crate::rede::proxy_sem_credenciais(proxy),
        },
        regras: ignore_rules.clone(),
        pastas: perfis
            .iter()
            .map(|perfil| pasta_para_o_arquivo(perfil, contas, home))
            .collect(),
    };
    Ok(serde_json::to_vec_pretty(&arquivo)?)
}

fn pasta_para_o_arquivo(
    perfil: &Profile,
    contas: &[Account],
    home: Option<&Path>,
) -> PastaNoArquivo {
    let Profile {
        id: _,
        account,
        remote_path,
        local_path,
        enabled: _,
        resync_needed: _,
        last_sync: _,
        last_error: _,
        last_error_code: _,
        last_bytes: _,
        excluded_folders,
        sync_interval_min,
        filters_applied: _,
        deletes_blocked: _,
        itens_na_ultima_rodada: _,
        modo,
        vazio_aceito: _,
    } = perfil;
    PastaNoArquivo {
        conta: account.clone(),
        provedor: contas
            .iter()
            .find(|conta| conta.name == *account)
            .map(|conta| conta.provider.clone())
            .unwrap_or_default(),
        nuvem: remote_path.clone(),
        local: local_para_o_arquivo(local_path, home),
        excluidas: excluded_folders.clone(),
        intervalo_min: *sync_interval_min,
        modo: modo.clone(),
    }
}

/// `~/Docs` para o que está na pasta pessoal, com `/` em qualquer sistema.
fn local_para_o_arquivo(local: &str, home: Option<&Path>) -> String {
    let resto = home.and_then(|home| {
        let real = std::fs::canonicalize(home).ok();
        let local = Path::new(local);
        // A pasta pessoal pode ser um link (`/home` → `/var/home`).
        local
            .strip_prefix(home)
            .ok()
            .or_else(|| local.strip_prefix(real?).ok())
    });
    let Some(resto) = resto else {
        return local.to_string();
    };
    let partes: Vec<_> = resto.iter().map(|parte| parte.to_string_lossy()).collect();
    format!("~/{}", partes.join("/"))
}

/// Grava de uma vez, só para o dono, fora das pastas do app e do rclone.
pub(super) fn gravar_exportacao(
    destino: &Path,
    bytes: &[u8],
    protegidas: &[PathBuf],
) -> AppResult<()> {
    let pasta = destino.parent().filter(|_| destino.is_absolute());
    let Some(pasta) = pasta.filter(|pasta| pasta.is_dir() && !destino.is_dir()) else {
        return Err(AppError::new(crate::idioma::texto(
            "escolha uma pasta que existe para salvar o arquivo",
            "choose an existing folder to save the file in",
        )));
    };
    let pasta = canonico_com_ancestral(pasta);
    if protegidas.iter().any(|dados| pasta.starts_with(dados)) {
        return Err(AppError::new(crate::idioma::texto(
            "esta pasta guarda os dados do próprio BrisaSync. Salve o arquivo em outra.",
            "this folder holds BrisaSync's own data. Save the file somewhere else.",
        )));
    }
    write_bytes(destino, bytes).map_err(|erro| {
        AppError::new(crate::idioma::escolhe(
            format!("não foi possível salvar o arquivo: {erro}"),
            format!("could not save the file: {erro}"),
        ))
    })
}

// ---------- Ler e conferir ----------

/// Lê um arquivo comum de até 5 MB. O tipo é visto antes de abrir (abrir um FIFO
/// esperaria para sempre) e de novo depois, com o tamanho, no que foi aberto.
pub(super) fn ler_arquivo(origem: &Path) -> AppResult<Vec<u8>> {
    let ilegivel = |erro: std::io::Error| {
        AppError::new(crate::idioma::escolhe(
            format!("não foi possível ler o arquivo: {erro}"),
            format!("could not read the file: {erro}"),
        ))
    };
    let conferir = |meta: std::fs::Metadata| {
        if !meta.is_file() {
            return Err(AppError::new(crate::idioma::texto(
                "escolha o arquivo exportado pelo BrisaSync, não uma pasta nem um atalho",
                "choose the file exported by BrisaSync, not a folder or a shortcut",
            )));
        }
        if meta.len() > TAMANHO_MAXIMO {
            return Err(grande_demais());
        }
        Ok(())
    };
    conferir(std::fs::symlink_metadata(origem).map_err(ilegivel)?)?;
    let arquivo = std::fs::File::open(origem).map_err(ilegivel)?;
    conferir(arquivo.metadata().map_err(ilegivel)?)?;
    let mut bytes = Vec::new();
    arquivo
        .take(TAMANHO_MAXIMO + 1)
        .read_to_end(&mut bytes)
        .map_err(ilegivel)?;
    if bytes.len() as u64 > TAMANHO_MAXIMO {
        return Err(grande_demais());
    }
    Ok(bytes)
}

fn grande_demais() -> AppError {
    AppError::new(crate::idioma::texto(
        "o arquivo é grande demais para ser uma configuração do BrisaSync. Nada foi importado.",
        "the file is too big to be a BrisaSync configuration. Nothing was imported.",
    ))
}

fn interpretar(bytes: &[u8]) -> AppResult<Arquivo> {
    let quebrado = || {
        AppError::new(crate::idioma::texto(
            "o arquivo não é uma configuração do BrisaSync ou está quebrado. Nada foi importado.",
            "the file is not a BrisaSync configuration or it is broken. Nothing was imported.",
        ))
    };
    let cabecalho: Cabecalho = serde_json::from_slice(bytes).map_err(|_| quebrado())?;
    if cabecalho.app != APP || cabecalho.formato == 0 {
        return Err(quebrado());
    }
    if cabecalho.formato > FORMATO {
        return Err(AppError::new(crate::idioma::texto(
            "este arquivo foi feito por uma versão mais nova do BrisaSync. Atualize o app e importe de novo.",
            "this file was made by a newer version of BrisaSync. Update the app and import it again.",
        )));
    }
    let arquivo: Arquivo = serde_json::from_slice(bytes).map_err(|_| quebrado())?;
    let letras: usize = arquivo.regras.iter().map(String::len).sum();
    let subpastas: usize = arquivo.pastas.iter().map(|p| p.excluidas.len()).sum();
    if arquivo.pastas.len() > MAXIMO_DE_PASTAS
        || arquivo.regras.len() > MAXIMO_DE_REGRAS
        || letras > MAXIMO_DE_LETRAS_NAS_REGRAS
        || subpastas > MAXIMO_DE_SUBPASTAS
    {
        return Err(AppError::new(crate::idioma::texto(
            "o arquivo tem pastas ou regras demais. Nada foi importado.",
            "the file has too many folders or rules. Nothing was imported.",
        )));
    }
    Ok(arquivo)
}

/// Passou da hora: quem pediu já desistiu, e seguir só gastaria o processador.
fn no_prazo(ate: Instant) -> AppResult<()> {
    if Instant::now() < ate {
        return Ok(());
    }
    Err(demorou())
}

fn demorou() -> AppError {
    AppError::new(crate::idioma::texto(
        "a conferência demorou demais. Tente de novo.",
        "the check took too long. Try again.",
    ))
}

/// Confere o arquivo contra este computador, até a hora `ate`. Só lê: nada é
/// criado nem gravado.
pub(super) fn avaliar(bytes: &[u8], pc: &Computador, ate: Instant) -> AppResult<Avaliacao> {
    let arquivo = interpretar(bytes)?;
    let (ajustes, ajustes_recusados) = conferir_ajustes(&mut pc.ajustes.clone(), &arquivo.ajustes);
    let (regras, regras_recusadas) =
        conferir_regras(&pc.ajustes.ignore_rules, &arquivo.regras, ate)?;

    let home = pc.home.as_deref().map(canonico_com_ancestral);
    // Cada pasta aceita passa a ocupar o lugar dela para as seguintes.
    let mut ocupadas: Vec<(Profile, PathBuf)> = pc
        .perfis
        .iter()
        .map(|perfil| (perfil.clone(), caminho_normalizado(&perfil.local_path)))
        .collect();
    let existentes = ocupadas.len();
    let mut pastas = Vec::new();
    for item in &arquivo.pastas {
        no_prazo(ate)?;
        let conferida = conferir_pasta(item, pc, home.as_deref(), &ocupadas);
        // A que entra aparece inteira: é o que a pessoa está aceitando.
        let (nuvem, local, excluidas, intervalo_min) = match &conferida {
            Ok((perfil, _)) => (
                perfil.remote_path.clone(),
                perfil.local_path.clone(),
                perfil.excluded_folders.clone(),
                perfil.sync_interval_min,
            ),
            Err(_) => (
                cortado(&item.nuvem, MAXIMO_DO_CAMINHO),
                cortado(&item.local, MAXIMO_DO_CAMINHO),
                Vec::new(),
                None,
            ),
        };
        pastas.push(PastaDoResumo {
            conta: curto(&item.conta),
            provedor: curto(provider_label(&item.provedor)),
            nuvem,
            local,
            modo: match &item.modo {
                Modo::Desconhecido(_) => Modo::Desconhecido(Value::Null),
                modo => modo.clone(),
            },
            excluidas,
            intervalo_min,
            motivo: conferida.as_ref().err().cloned(),
        });
        ocupadas.extend(conferida);
    }

    let mut resumo = ResumoDaImportacao {
        ajustes,
        ajustes_recusados,
        regras: regras.clone(),
        regras_recusadas,
        pastas,
        ha_pastas: existentes > 0,
        conferencia: String::new(),
    };
    let mut conferencia = Sha256::new();
    conferencia.update(Sha256::digest(bytes));
    conferencia.update(serde_json::to_vec(&resumo)?);
    resumo.conferencia = conferencia
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(Avaliacao {
        resumo,
        ajustes: arquivo.ajustes,
        regras,
        pastas: ocupadas
            .into_iter()
            .skip(existentes)
            .map(|(perfil, _)| perfil)
            .collect(),
    })
}

fn limite_vale(valor: &str) -> bool {
    valor.len() <= 20 && super::sincronia::bwlimit_valido(valor)
}

/// Põe em `atual` os valores do arquivo que servem. Devolve o que mudou e os
/// campos cujo valor foi recusado.
fn conferir_ajustes(
    atual: &mut Settings,
    novos: &Ajustes,
) -> (Vec<MudancaDeAjuste>, Vec<&'static str>) {
    let (mut mudancas, mut recusados) = (Vec::new(), Vec::new());
    let mut conferir = Conferidor {
        mudancas: &mut mudancas,
        recusados: &mut recusados,
    };
    let uma_de =
        |opcoes: &'static [&'static str]| move |valor: &String| opcoes.contains(&valor.as_str());
    let sempre = |_: &bool| true;
    let banda = |valor: &String| limite_vale(valor);
    conferir.campo(
        "theme",
        &mut atual.theme,
        &novos.theme,
        uma_de(&["light", "dark", "system"]),
    );
    conferir.campo(
        "language",
        &mut atual.language,
        &novos.language,
        uma_de(&["pt", "en"]),
    );
    conferir.campo(
        "bandwidthUp",
        &mut atual.bandwidth_up,
        &novos.bandwidth_up,
        banda,
    );
    conferir.campo(
        "bandwidthDown",
        &mut atual.bandwidth_down,
        &novos.bandwidth_down,
        banda,
    );
    conferir.campo(
        "notifications",
        &mut atual.notifications,
        &novos.notifications,
        sempre,
    );
    conferir.campo(
        "autoRetry",
        &mut atual.auto_retry,
        &novos.auto_retry,
        sempre,
    );
    conferir.campo("autoSync", &mut atual.auto_sync, &novos.auto_sync, sempre);
    conferir.campo(
        "syncIntervalMin",
        &mut atual.sync_interval_min,
        &novos.sync_interval_min,
        |minutos| (1..=MAIOR_INTERVALO).contains(minutos),
    );
    conferir.campo(
        "conflictPolicy",
        &mut atual.conflict_policy,
        &novos.conflict_policy,
        uma_de(&["ask", "newer", "remote", "local"]),
    );
    conferir.campo(
        "closeQuits",
        &mut atual.close_quits,
        &novos.close_quits,
        sempre,
    );
    conferir.campo(
        "checkUpdates",
        &mut atual.check_updates,
        &novos.check_updates,
        sempre,
    );
    conferir.campo(
        "maxExclusoes",
        &mut atual.max_exclusoes,
        &novos.max_exclusoes,
        |limite| super::system::LIMITES_DE_EXCLUSOES.contains(limite),
    );
    // Os dois horários só valem juntos.
    let janela_vale = crate::condicoes::janela_vale(
        novos.janela_inicio.unwrap_or(atual.janela_inicio),
        novos.janela_fim.unwrap_or(atual.janela_fim),
    );
    conferir.campo(
        "janelaInicio",
        &mut atual.janela_inicio,
        &novos.janela_inicio,
        |_| janela_vale,
    );
    conferir.campo(
        "janelaFim",
        &mut atual.janela_fim,
        &novos.janela_fim,
        |_| janela_vale,
    );
    conferir.campo(
        "pausarNaBateria",
        &mut atual.pausar_na_bateria,
        &novos.pausar_na_bateria,
        |limite| crate::condicoes::limite_da_bateria_vale(*limite),
    );
    conferir.campo(
        "pausarEmRedeLimitada",
        &mut atual.pausar_em_rede_limitada,
        &novos.pausar_em_rede_limitada,
        sempre,
    );

    // O proxy daqui é comparado e mostrado sem usuário e senha. Se ele os tem,
    // fica como está: trocá-lo apagaria um segredo que o arquivo não traz.
    let tem_senha = atual.proxy.contains('@');
    let mut sem_senha = crate::rede::proxy_sem_credenciais(&atual.proxy).unwrap_or_default();
    let antes = sem_senha.clone();
    conferir.campo("proxy", &mut sem_senha, &novos.proxy, |proxy| {
        !tem_senha
            && proxy.len() <= MAXIMO_DA_REGRA
            && crate::rede::proxy_sem_credenciais(proxy).as_ref() == Some(proxy)
    });
    if sem_senha != antes {
        // Um que o app não entende aparece como está, para a troca não passar por
        // "do sistema".
        if antes.is_empty() && !atual.proxy.trim().is_empty() {
            let visto = crate::rede::proxy_sem_senha(&atual.proxy)
                .unwrap_or_else(|| texto("(inválido)", "(invalid)"));
            if let Some(mudanca) = mudancas.last_mut() {
                mudanca.de = visto.into();
            }
        }
        atual.proxy = sem_senha;
    }
    (mudancas, recusados)
}

struct Conferidor<'a> {
    mudancas: &'a mut Vec<MudancaDeAjuste>,
    recusados: &'a mut Vec<&'static str>,
}

impl Conferidor<'_> {
    fn campo<T: Clone + PartialEq + Into<Value>>(
        &mut self,
        campo: &'static str,
        atual: &mut T,
        novo: &Option<T>,
        vale: impl Fn(&T) -> bool,
    ) {
        let Some(novo) = novo.as_ref().filter(|novo| **novo != *atual) else {
            return;
        };
        if !vale(novo) {
            self.recusados.push(campo);
            return;
        }
        self.mudancas.push(MudancaDeAjuste {
            campo,
            de: atual.clone().into(),
            para: novo.clone().into(),
        });
        *atual = novo.clone();
    }
}

/// Regras do arquivo que ainda não existem aqui e as que não servem.
fn conferir_regras(
    atuais: &[String],
    novas: &[String],
    ate: Instant,
) -> AppResult<(Vec<String>, Vec<String>)> {
    let (mut entram, mut recusadas) = (Vec::<String>::new(), Vec::new());
    for regra in novas.iter().map(|regra| regra.trim()) {
        no_prazo(ate)?;
        if regra.is_empty()
            || atuais.iter().any(|atual| atual.trim() == regra)
            || entram.iter().any(|outra| outra == regra)
        {
            continue;
        }
        // `{{…}}` é uma expressão regular para o rclone: o app não sabe conferir,
        // e uma errada pararia todas as pastas.
        let serve = regra.chars().count() <= MAXIMO_DA_REGRA
            && !regra.chars().any(proibido)
            && !regra.contains("{{")
            && crate::filtro::profundidade_das_chaves(regra) <= MAXIMO_DE_CHAVES
            && crate::filtro::validar_regra(regra).is_ok();
        if serve {
            entram.push(regra.to_string());
        } else {
            recusadas.push(curto(regra));
        }
    }
    Ok((entram, recusadas))
}

/// As mesmas recusas de `create_profile`, mais as de um caminho que não foi
/// escolhido numa janela. O erro é o motivo mostrado no resumo.
fn conferir_pasta(
    item: &PastaNoArquivo,
    pc: &Computador,
    home: Option<&Path>,
    ocupadas: &[(Profile, PathBuf)],
) -> Result<(Profile, PathBuf), String> {
    let conta = curto(&item.conta);
    if item.provedor.is_empty() {
        return Err(crate::idioma::escolhe(
            format!("o arquivo não diz de qual nuvem é a conta “{conta}”"),
            format!("the file does not say which cloud the account “{conta}” belongs to"),
        ));
    }
    // Só o nome igual, em outro provedor, é outra conta.
    if !ha_conta(&pc.contas, &item.conta, &item.provedor) {
        let nuvem = curto(provider_label(&item.provedor));
        return Err(crate::idioma::escolhe(
            format!("a conta “{conta}” ({nuvem}) não está conectada neste computador"),
            format!("the account “{conta}” ({nuvem}) is not connected on this computer"),
        ));
    }
    if matches!(item.modo, Modo::Desconhecido(_)) {
        return Err(erro_modo_desconhecido().message);
    }
    let nuvem = item.nuvem.trim().trim_matches('/').to_string();
    if !caminho_aceito(&nuvem, |c| c == '/')
        || !item
            .excluidas
            .iter()
            .all(|p| caminho_aceito(p, |c| c == '/'))
    {
        return Err(texto(
            "o caminho na nuvem ou o de uma subpasta não é válido",
            "the cloud path or a subfolder path is not valid",
        ));
    }
    let excluidas: Vec<String> = item
        .excluidas
        .iter()
        .map(|pasta| pasta.trim().trim_matches('/').to_string())
        .filter(|pasta| !pasta.is_empty())
        .collect();
    // Decide pelo texto: daqui em diante o caminho é procurado no disco.
    let home_como_texto = pc.home.as_ref().map(|home| home.to_string_lossy());
    let local = resolver_local(&item.local, home_como_texto.as_deref(), cfg!(windows))?;
    let recusa = |erro: AppError| erro.message;
    recusar_pasta_proibida(
        &canonico_com_ancestral(Path::new(&local)),
        &pc.protegidas,
        home,
    )
    .map_err(recusa)?;
    let real = caminho_normalizado(&local);
    if real.exists() && !real.is_dir() {
        return Err(texto(
            "neste computador já existe um arquivo com o nome da pasta local",
            "this computer already has a file with the local folder's name",
        ));
    }
    recusar_dentro_da_lixeira(&nuvem).map_err(recusa)?;
    if !item.modo.e_backup() {
        validar_tamanho_da_sessao(&format!("{}:{nuvem}", item.conta), &local).map_err(recusa)?;
    }
    let sem_diferenciar = nuvem_sem_diferenciar_maiusculas(Some(&item.provedor));
    for (outra, local_da_outra) in ocupadas {
        let mesma = outra.account == item.conta
            && *local_da_outra == real
            && outra.remote_path.trim().trim_matches('/') == nuvem;
        if mesma {
            return Err(texto(
                "esta pasta já está no BrisaSync",
                "this folder is already in BrisaSync",
            ));
        }
        recusar_sobreposicao(
            (&item.conta, &nuvem, &real),
            outra,
            local_da_outra,
            sem_diferenciar,
        )
        .map_err(recusa)?;
    }
    let mut perfil = pasta_nova(NewProfile {
        account: item.conta.clone(),
        remote_path: nuvem,
        local_path: local,
        enabled: false,
        excluded_folders: excluidas,
        modo: item.modo.clone(),
    });
    perfil.sync_interval_min = item
        .intervalo_min
        .map(|minutos| minutos.clamp(1, MAIOR_INTERVALO));
    Ok((perfil, real))
}

fn ha_conta(contas: &[Account], nome: &str, provedor: &str) -> bool {
    contas
        .iter()
        .any(|conta| conta.name == nome && conta.provider == provedor)
}

/// Sem tamanho absurdo, caractere `proibido` nem `.`/`..`.
fn caminho_aceito(caminho: &str, separador: impl Fn(char) -> bool) -> bool {
    caminho.len() <= MAXIMO_DO_CAMINHO
        && !caminho.chars().any(proibido)
        && !caminho
            .split(separador)
            .any(|parte| matches!(parte, "." | ".."))
}

/// O caminho local do arquivo neste computador: `~/…` na pasta pessoal de quem
/// importa, ou absoluto deste mesmo sistema. O sistema é parâmetro para os dois
/// casos serem testados em qualquer um.
pub(super) fn resolver_local(
    escrito: &str,
    home: Option<&str>,
    windows: bool,
) -> Result<String, String> {
    let separador = |c: char| c == '/' || (windows && c == '\\');
    let invalido = || {
        texto(
            "o caminho da pasta local não é válido",
            "the local folder path is not valid",
        )
    };
    // Proibidos num nome do Windows; `:` abriria outro fluxo do mesmo arquivo.
    let nome_proibido = |c: char| windows && r#"<>:"|?*"#.contains(c);
    // `\\servidor\pasta`, em qualquer sistema e com qualquer barra. No Windows só
    // abri-lo já manda ao servidor a senha da sessão, cifrada; `\\?\` e `\\.\` levam
    // a ele ou a um dispositivo.
    if escrito
        .chars()
        .take_while(|c| matches!(c, '/' | '\\'))
        .count()
        >= 2
    {
        return Err(texto(
            "a pasta local fica na rede. Adicione-a à mão em Pastas",
            "the local folder is on the network. Add it by hand in Folders",
        ));
    }
    if !caminho_aceito(escrito, separador) {
        return Err(invalido());
    }
    if escrito == "~" || escrito.starts_with("~/") {
        let resto = &escrito[1..];
        if resto.contains(|c| nome_proibido(c) || (windows && c == '\\')) {
            return Err(invalido());
        }
        let home = home.ok_or_else(|| {
            texto(
                "não foi possível saber qual é a sua pasta pessoal",
                "could not tell which one is your home folder",
            )
        })?;
        let mut caminho = home.trim_end_matches(separador).to_string();
        for parte in resto.split('/').filter(|parte| !parte.is_empty()) {
            caminho.push(if windows { '\\' } else { '/' });
            caminho.push_str(parte);
        }
        return Ok(caminho);
    }
    let bytes = escrito.as_bytes();
    let com_letra = bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && matches!(bytes.get(2), Some(b'/' | b'\\'));
    let do_unix = escrito.starts_with('/');
    if (windows && do_unix) || (!windows && com_letra) {
        return Err(texto(
            "o caminho da pasta local é de outro sistema",
            "the local folder path belongs to another system",
        ));
    }
    let depois_da_letra = if com_letra { &escrito[2..] } else { escrito };
    if !(com_letra || do_unix) || depois_da_letra.contains(nome_proibido) {
        return Err(invalido());
    }
    let sem_barra = escrito.trim_end_matches(separador);
    let raiz = sem_barra.is_empty() || (com_letra && sem_barra.len() == 2);
    Ok(if raiz { escrito } else { sem_barra }.to_string())
}

// ---------- Importar ----------

/// Grava o que a pessoa marcou. As pastas vão numa gravação e os ajustes em
/// outra; cada uma vale inteira ou não vale. `ler_contas` é chamada já com a
/// trava das pastas (ver `create_profile`).
pub(super) async fn aplicar<F>(
    state: &AppState,
    feita: Avaliacao,
    pc: &Computador,
    escolhas: &EscolhasDaImportacao,
    ler_contas: impl FnOnce() -> F,
) -> AppResult<ResultadoDaImportacao>
where
    F: Future<Output = AppResult<Vec<Account>>>,
{
    if escolhas.conferencia != feita.resumo.conferencia {
        return Err(conferir_de_novo());
    }
    let mut resultado = ResultadoDaImportacao::default();
    let quer_ajustes = escolhas.ajustes && !feita.resumo.ajustes.is_empty();
    let quer_regras = escolhas.regras && !feita.regras.is_empty();
    let montar = |atual: &Settings| {
        // O resumo mostrou "de → para" sobre os ajustes daquele momento.
        if serde_json::to_value(atual)? != serde_json::to_value(&pc.ajustes)? {
            return Err(conferir_de_novo());
        }
        let mut novo = atual.clone();
        if quer_ajustes {
            conferir_ajustes(&mut novo, &feita.ajustes);
        }
        if quer_regras {
            novo.ignore_rules.extend(feita.regras.iter().cloned());
        }
        Ok(novo)
    };
    if quer_ajustes || quer_regras {
        // Uma recusa tem de vir antes de as pastas serem gravadas.
        let atual = state.settings.lock().await.clone();
        conferir_novos_ajustes(&atual, &montar(&atual)?)?;
    }

    if escolhas.pastas && !feita.pastas.is_empty() {
        let mut profiles = state.profiles.lock().await;
        if !mesmas_pastas(&profiles, &pc.perfis) {
            return Err(conferir_de_novo());
        }
        let contas = ler_contas().await?;
        let provedor = |nome: &str| pc.contas.iter().find(|conta| conta.name == nome);
        let contas_ok = feita.pastas.iter().all(|pasta| {
            provedor(&pasta.account)
                .is_some_and(|conta| ha_conta(&contas, &conta.name, &conta.provider))
        });
        if !contas_ok {
            return Err(conferir_de_novo());
        }
        let mut nova = profiles.clone();
        nova.extend(feita.pastas.iter().cloned());
        state.save_profiles(&nova)?;
        *profiles = nova;
        resultado.pastas = feita.pastas.len();
    }

    if quer_ajustes || quer_regras {
        match gravar_ajustes(state, montar).await {
            Ok(_) => {
                resultado.ajustes = if quer_ajustes {
                    feita.resumo.ajustes.len()
                } else {
                    0
                };
                resultado.regras = if quer_regras { feita.regras.len() } else { 0 };
            }
            Err(erro) if resultado.pastas == 0 => return Err(erro),
            Err(erro) => resultado.falha = Some(erro.message),
        }
    }
    Ok(resultado)
}

/// Nada que pese na conferência de uma pasta nova mudou.
fn mesmas_pastas(a: &[Profile], b: &[Profile]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.id == b.id
                && a.account == b.account
                && a.remote_path == b.remote_path
                && a.local_path == b.local_path
        })
}

/// Trabalho de disco com prazo, fora do executor.
async fn no_disco<T: Send + 'static>(
    trabalho: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::time::timeout(PRAZO_DO_DISCO, fora_do_executor(trabalho))
        .await
        .map_err(|_| {
            AppError::new(crate::idioma::texto(
                "o disco demorou demais para responder. Tente de novo.",
                "the disk took too long to respond. Try again.",
            ))
        })??
}

async fn ler_e_avaliar(state: &AppState, origem: String) -> AppResult<(Avaliacao, Computador)> {
    // O arquivo primeiro: um que não serve nem chega a acordar o motor.
    let bytes = no_disco(move || {
        let bytes = ler_arquivo(Path::new(&origem))?;
        interpretar(&bytes)?;
        Ok(bytes)
    })
    .await?;
    let pc = Computador {
        contas: list_accounts_inner(state).await?,
        protegidas: pastas_protegidas(state).await,
        home: pasta_pessoal(),
        perfis: state.profiles.lock().await.clone(),
        ajustes: state.settings.lock().await.clone(),
    };
    let ate = Instant::now() + PRAZO_DO_DISCO;
    no_disco(move || Ok((avaliar(&bytes, &pc, ate)?, pc))).await
}

#[tauri::command]
pub async fn export_config(state: State<'_, AppState>, destino: String) -> AppResult<()> {
    let contas = list_accounts_inner(&state).await?;
    let perfis = state.profiles.lock().await.clone();
    let ajustes = state.settings.lock().await.clone();
    let protegidas = pastas_protegidas_de(None, &state.dir);
    fora_do_executor(move || {
        let bytes = montar_arquivo(&ajustes, &perfis, &contas, pasta_pessoal().as_deref())?;
        gravar_exportacao(Path::new(&destino), &bytes, &protegidas)
    })
    .await?
}

#[tauri::command]
pub async fn inspect_config(
    state: State<'_, AppState>,
    origem: String,
) -> AppResult<ResumoDaImportacao> {
    Ok(ler_e_avaliar(&state, origem).await?.0.resumo)
}

#[tauri::command]
pub async fn import_config(
    app: AppHandle,
    state: State<'_, AppState>,
    origem: String,
    escolhas: EscolhasDaImportacao,
) -> AppResult<ResultadoDaImportacao> {
    let (feita, pc) = ler_e_avaliar(&state, origem).await?;
    let resultado = aplicar(&state, feita, &pc, &escolhas, || async {
        Ok(contas_do_dump(dump_da_configuracao(&state).await?))
    })
    .await?;
    if resultado.ajustes + resultado.regras > 0 {
        let ajustes = state.settings.lock().await.clone();
        anunciar_ajustes(&app, &ajustes);
    }
    if resultado.pastas > 0 {
        state
            .push_activity(
                "info",
                crate::idioma::texto("Pastas importadas", "Folders imported"),
                &crate::idioma::escolhe(
                    format!("{} pasta(s), desativada(s)", resultado.pastas),
                    format!("{} folder(s), turned off", resultado.pastas),
                ),
                None,
            )
            .await;
        let _ = app.emit("sync://changed", ());
    }
    Ok(resultado)
}

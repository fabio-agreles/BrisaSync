//! Guarda das listas do bisync durante uma rodada.
//!
//! Parado no meio (`job/stop`), o rclone 1.75.2 às vezes grava as listas como se
//! tudo tivesse sido copiado (no 1.76.1 não se repetiu em 82 paradas, mas o trecho
//! que as grava não mudou, e quem atualiza traz as de antes). A rodada seguinte lê o
//! que faltou copiar como arquivo apagado e o apaga do outro lado. O sucesso
//! informado pela tarefa não distingue os casos; por isso, antes de cada rodada as
//! listas vigentes são copiadas para `<dados>/listas/<id da pasta>/`, e a cópia só
//! sai quando o resultado da rodada vale (`AppState::concluir_job`). Se sobrou, a
//! anterior não terminou de forma confiável, seja por pausa, edição, saída,
//! atualização ou queda: a próxima parte das listas guardadas.
//!
//! **Invariante: a lista guardada só perde linhas.** Nenhuma entra e nenhuma é
//! trocada depois da cópia. Uma linha a mais, de um arquivo que na verdade não foi
//! copiado, faria a rodada seguinte apagar o original; uma a menos só o torna
//! novo, e os dois lados são comparados de novo. O que a rodada parada copiou não
//! tem prova confiável: a lista do rclone mente, e o log mistura as cópias da aba
//! Arquivos, que podem ter o mesmo nome (`linhas::apagados_no_log`).
//!
//! Saem dos dois lados o que o log da tarefa parada confirma apagado e o que a
//! pessoa restaura da lixeira do app: com a mesma data de antes, a linha antiga
//! faria a rodada seguinte apagá-lo de novo.
//!
//! **Risco que fica**, só para os arquivos em que a rodada interrompida mexeu e a
//! pessoa mexeu de novo antes da próxima: o que já tinha sido copiado e foi
//! apagado volta, o renomeado fica também com o nome velho e o editado vira
//! conflito. Depois de uma queda não há log, e um arquivo restaurado por fora do
//! app, com a mesma data, sai de novo. Nada é apagado sem passar por uma das
//! lixeiras.
//!
//! Até a 1.2.1 não havia cópia, e a última rodada pode ter sido parada (até para
//! instalar a atualização). Por isso, enquanto nenhuma rodada desta versão em
//! diante valer para a pasta (`MARCA`), ela parte só dos arquivos que estão tanto
//! nas listas atuais como nas `-old`, que são as de antes da última rodada. Em
//! troca, uma exclusão dos arquivos dessa última rodada pode voltar.

use super::linhas::{apagados_no_log, e_sobra_de_copia, nomes_na_lista, tem_algum, Lista};
use super::links::SobLinks;
use super::sincronia::*;
use crate::{
    error::{AppError, AppResult},
    models::{now_ms, Profile, CODIGO_RESSINCRONIZAR},
    state::{write_bytes, write_text, AppState, RodadaPerdida},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Arc, Mutex, MutexGuard},
    time::Duration,
};

const LADOS: [&str; 2] = ["path1", "path2"];
/// Gravado por último e apagado primeiro: com ele, a cópia está completa.
const REGISTRO: &str = "registro.json";
/// As listas do par gravado aqui são confiáveis: uma rodada com cópia já valeu, e
/// ninguém as trocou depois.
const MARCA: &str = "confiavel.json";

/// Serializa quem mexe nas cópias: a tarefa que termina pode ser lida pelo
/// monitor e por quem a parou ao mesmo tempo. Só E/S curta, sem `await`.
static TRAVA: Mutex<()> = Mutex::new(());

fn trava() -> MutexGuard<'static, ()> {
    TRAVA.lock().unwrap_or_else(|e| e.into_inner())
}

/// Um disco que demora, para os testes: enquanto durar, ninguém mexe nas cópias.
#[cfg(test)]
pub(crate) fn prender_listas() -> MutexGuard<'static, ()> {
    trava()
}

/// O que foi copiado e de que rodada.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Registro {
    nuvem: String,
    computador: String,
    /// `JobRecord::started_at` da rodada.
    iniciada_em: u64,
    ressincroniza: bool,
    /// Muda a cada troca dos arquivos da cópia e faz parte do nome deles: os
    /// novos são gravados ao lado, e é o registro que passa de uns para os outros.
    #[serde(default)]
    versao: u32,
    /// Sessões copiadas, na ordem dos arquivos (`0-0.path1.lst`…). Vazio = não
    /// havia listas, ou o nome da sessão não é o que o app deriva.
    sessoes: Vec<String>,
}

impl Registro {
    /// A cópia é do par atual? Pelo nome da sessão, que ignora diferenças de
    /// escrita do mesmo caminho.
    fn do_par(&self, nuvem: &str, computador: &str) -> bool {
        nomes_possiveis_da_sessao(&self.nuvem, &self.computador)
            == nomes_possiveis_da_sessao(nuvem, computador)
    }
}

#[derive(Default, PartialEq, Serialize, Deserialize)]
struct Marca {
    nuvem: String,
    computador: String,
    /// As listas de quando a rodada valeu. Se mudaram, foi outra versão do app (a
    /// pessoa voltou à 1.2.1), que não protege das paradas.
    #[serde(default)]
    listas: Vec<Identidade>,
}

/// Nome, tamanho e data (ns) de uma lista.
type Identidade = (String, u64, u64);

/// As listas em uso do par, com os nomes que o app deriva. Vazia numa conta de nome
/// desconhecido: nela `partir_do_que_e_comum` também não tem o que conferir.
fn identidade(dir: &Path, nuvem: &str, computador: &str) -> std::io::Result<Vec<Identidade>> {
    let mut listas = Vec::new();
    for sessao in nomes_possiveis_da_sessao(nuvem, computador) {
        for lado in LADOS {
            let caminho = lista(dir, &sessao, lado, "");
            let meta = match std::fs::metadata(&caminho) {
                Err(erro) if erro.kind() == ErrorKind::NotFound => continue,
                meta => meta?,
            };
            let data = meta.modified()?.duration_since(std::time::UNIX_EPOCH);
            let data = data.map_or(0, |data| data.as_nanos() as u64);
            listas.push((format!("{sessao}.{lado}"), meta.len(), data));
        }
    }
    Ok(listas)
}

fn pasta_da_guarda(dados: &Path, id: &str) -> PathBuf {
    dados.join("listas").join(id)
}

fn lista(dir: &Path, sessao: &str, lado: &str, fim: &str) -> PathBuf {
    dir.join(format!("{sessao}.{lado}.lst{fim}"))
}

fn copia(guarda: &Path, versao: u32, indice: usize, lado: &str) -> PathBuf {
    lista(guarda, &format!("{versao}-{indice}"), lado, "")
}

fn remover(caminho: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(caminho) {
        Err(erro) if erro.kind() != ErrorKind::NotFound => Err(erro),
        _ => Ok(()),
    }
}

/// `None` = nenhuma rodada pendente. Um registro ilegível conta como cópia
/// inutilizável, e não como ausência dela.
fn ler_registro(guarda: &Path) -> std::io::Result<Option<Registro>> {
    match std::fs::read(guarda.join(REGISTRO)) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes).unwrap_or_default())),
        Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(None),
        Err(erro) => Err(erro),
    }
}

fn gravar_registro(guarda: &Path, registro: &Registro) -> std::io::Result<()> {
    write_text(
        &guarda.join(REGISTRO),
        &serde_json::to_string_pretty(registro)?,
    )
}

fn ler_par(par: &[PathBuf; 2]) -> std::io::Result<[Vec<u8>; 2]> {
    Ok([std::fs::read(&par[0])?, std::fs::read(&par[1])?])
}

/// Os dois lados, se der para entender as duas listas.
fn interpretar(par: &[Vec<u8>; 2]) -> Option<[Lista; 2]> {
    Some([Lista::ler(&par[0])?, Lista::ler(&par[1])?])
}

/// Troca as sessões copiadas. Cair no meio deixa a cópia anterior inteira.
fn trocar_copia(
    guarda: &Path,
    registro: &mut Registro,
    sessoes: Vec<(String, [Vec<u8>; 2])>,
) -> std::io::Result<()> {
    let velhos = arquivos_da_copia(guarda, registro);
    registro.versao += 1;
    registro.sessoes.clear();
    for (indice, (sessao, par)) in sessoes.into_iter().enumerate() {
        for (lado, bytes) in LADOS.into_iter().zip(&par) {
            write_bytes(&copia(guarda, registro.versao, indice, lado), bytes)?;
        }
        registro.sessoes.push(sessao);
    }
    gravar_registro(guarda, registro)?;
    for velho in velhos {
        let _ = remover(&velho);
    }
    Ok(())
}

fn arquivos_da_copia(guarda: &Path, registro: &Registro) -> Vec<PathBuf> {
    (0..registro.sessoes.len())
        .flat_map(|indice| LADOS.map(|lado| copia(guarda, registro.versao, indice, lado)))
        .collect()
}

fn par_da_copia(guarda: &Path, registro: &Registro, indice: usize) -> [PathBuf; 2] {
    LADOS.map(|lado| copia(guarda, registro.versao, indice, lado))
}

/// Uma marca ilegível não prova nada: vale como ausente.
fn ler_marca(guarda: &Path) -> std::io::Result<Option<Marca>> {
    match std::fs::read(guarda.join(MARCA)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
        Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(None),
        Err(erro) => Err(erro),
    }
}

/// Só grava quando muda.
fn marcar_confiavel(
    guarda: &Path,
    dir: &Path,
    (nuvem, computador): &(String, String),
) -> std::io::Result<()> {
    let marca = Marca {
        nuvem: nuvem.clone(),
        computador: computador.clone(),
        listas: identidade(dir, nuvem, computador)?,
    };
    if ler_marca(guarda)?.is_some_and(|atual| atual == marca) {
        return Ok(());
    }
    std::fs::create_dir_all(guarda)?;
    write_text(&guarda.join(MARCA), &serde_json::to_string_pretty(&marca)?)
}

/// As listas do par ainda são as que uma rodada desta versão conferiu?
fn marca_vale(guarda: &Path, dir: &Path, nuvem: &str, computador: &str) -> std::io::Result<bool> {
    let Some(marca) = ler_marca(guarda)? else {
        return Ok(false);
    };
    let sessoes = nomes_possiveis_da_sessao(nuvem, computador);
    Ok(
        nomes_possiveis_da_sessao(&marca.nuvem, &marca.computador) == sessoes
            && marca.listas == identidade(dir, nuvem, computador)?,
    )
}

/// `tirar_das_listas_em_uso` do par, que continua com a marca se a tinha. Cair no meio
/// só deixa a próxima rodada mais desconfiada.
fn tirar_do_par(
    guarda: &Path,
    dir: &Path,
    par: &(String, String),
    sessoes: &[String],
    sai: &dyn Fn(&str) -> bool,
) -> std::io::Result<bool> {
    let valia = marca_vale(guarda, dir, &par.0, &par.1)?;
    let esvaziou = tirar_das_listas_em_uso(dir, sessoes, sai)?;
    if valia {
        marcar_confiavel(guarda, dir, par)?;
    }
    Ok(esvaziou)
}

/// De onde a primeira rodada depois da 1.2.1 pode partir.
#[derive(Debug, PartialEq)]
enum Base {
    Pronta,
    /// Nada em comum entre as duas gerações: não há exclusão a aplicar, e
    /// ressincronizar sozinha dá no mesmo.
    SemNada,
    /// Alguma lista não deu para entender.
    Ilegivel,
}

/// Troca as listas pelo que as `-old` têm em comum com elas, em cada sessão
/// possível do par que tenha as duas gerações dos dois lados:
///
/// * o que só está na atual pode não ter sido copiado (a parada ruim);
/// * o que só está na `-old` a última rodada apagou, e pode ter sido restaurado.
///
/// As `-old` ficam, então repetir dá no mesmo. Sem uma das gerações, não mexe: o
/// rclone segue com a que há.
fn partir_do_que_e_comum(dir: &Path, nuvem: &str, computador: &str) -> std::io::Result<Base> {
    let _trava = trava();
    let mut base = Base::Pronta;
    for sessao in nomes_possiveis_da_sessao(nuvem, computador) {
        let geracao = |fim: &str| LADOS.map(|lado| lista(dir, &sessao, lado, fim));
        let (atuais, anteriores) = (geracao(""), geracao("-old"));
        if !atuais.iter().chain(&anteriores).all(|a| a.is_file()) {
            continue;
        }
        let lidas = (
            interpretar(&ler_par(&anteriores)?),
            interpretar(&ler_par(&atuais)?),
        );
        let (Some(velhas), Some(novas)) = lidas else {
            return Ok(Base::Ilegivel);
        };
        let comum = Lista::em_comum(velhas, &novas);
        if comum[0].vazia() {
            base = Base::SemNada;
            continue;
        }
        for (arquivo, lado) in atuais.iter().zip(&comum) {
            write_bytes(arquivo, &lado.bytes())?;
        }
    }
    Ok(base)
}

/// Apaga a cópia; a `MARCA` fica.
fn apagar_guarda(guarda: &Path) -> std::io::Result<()> {
    remover(&guarda.join(REGISTRO))?;
    if let Ok(entradas) = std::fs::read_dir(guarda) {
        for entrada in entradas.flatten() {
            if entrada.file_name() != MARCA {
                let _ = std::fs::remove_file(entrada.path());
            }
        }
        let _ = std::fs::remove_dir(guarda);
    }
    Ok(())
}

/// O par de que o rclone partiria agora: as listas ou, sem as duas, as `-old`
/// (é o que o `recover` dele usa).
fn par_vigente(dir: &Path, sessao: &str) -> Option<[PathBuf; 2]> {
    ["", "-old"]
        .into_iter()
        .map(|fim| LADOS.map(|lado| lista(dir, sessao, lado, fim)))
        .find(|par| par.iter().all(|arquivo| arquivo.is_file()))
}

/// O par de antes de uma rodada já terminada, começada em `inicio`, sempre da
/// mesma geração nos dois lados. O rclone renomeia a lista anterior para `-old` ao
/// gravar a nova, e para `-err` ao abortar; a data dela fica.
///
/// Quem diz qual é a anterior é o fim da rodada, e não a comparação das datas: com o
/// relógio mexido, uma sobra antiga pareceria a mais nova. As datas só servem para
/// duvidar. Na dúvida, `None`: a pasta espera a ressincronização.
fn par_de_antes(dir: &Path, sessao: &str, inicio: u64, sucesso: bool) -> Option<[PathBuf; 2]> {
    let data = |arquivo: &PathBuf| {
        let quando = std::fs::metadata(arquivo).ok()?.modified().ok()?;
        quando.duration_since(std::time::UNIX_EPOCH).ok()
    };
    let geracao = |fim: &str| {
        let par = LADOS.map(|lado| lista(dir, sessao, lado, fim));
        let datas = [data(&par[0]), data(&par[1])];
        (par, datas)
    };
    let existe = |datas: &[Option<Duration>; 2]| datas.iter().any(Option::is_some);
    let de_antes = |data: &Duration| data.as_millis() < u128::from(inicio);
    let (atual, da_atual) = geracao("");
    let (antiga, da_antiga) = geracao("-old");
    let (abortada, da_abortada) = geracao("-err");
    let atual_e_de_antes = da_atual.iter().flatten().any(de_antes);
    let (par, datas) = if sucesso || (existe(&da_atual) && !atual_e_de_antes) {
        // A nova foi gravada.
        (antiga, da_antiga)
    } else if existe(&da_atual) {
        // Só serve se nada foi posto de lado: ao lado de uma `-old` ou `-err`, ela
        // pode ser a nova, com o relógio atrasado.
        if existe(&da_antiga) || existe(&da_abortada) {
            return None;
        }
        (atual, da_atual)
    } else if existe(&da_abortada) {
        // Abortou. Uma `-old` mais nova diria que não foi agora.
        if [0, 1]
            .iter()
            .any(|lado| da_antiga[*lado] >= da_abortada[*lado])
        {
            return None;
        }
        (abortada, da_abortada)
    } else {
        (antiga, da_antiga)
    };
    datas
        .iter()
        .all(|data| data.as_ref().is_some_and(de_antes))
        .then_some(par)
}

fn guardar_em(guarda: &Path, dir: &Path, mut registro: Registro) -> std::io::Result<()> {
    let _trava = trava();
    apagar_guarda(guarda)?;
    std::fs::create_dir_all(guarda)?;
    let mut candidatas = nomes_possiveis_da_sessao(&registro.nuvem, &registro.computador).to_vec();
    candidatas.dedup();
    let mut sessoes = Vec::new();
    for sessao in candidatas {
        if let Some(par) = par_vigente(dir, &sessao) {
            sessoes.push((sessao, ler_par(&par)?));
        }
    }
    trocar_copia(guarda, &mut registro, sessoes)
}

/// Põe as listas guardadas no lugar das que a rodada parada deixou. Pode ser
/// repetida: a cópia continua onde está.
fn repor_em(guarda: &Path, dir: &Path, registro: &Registro) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let derivadas = nomes_possiveis_da_sessao(&registro.nuvem, &registro.computador);
    // Listas de um nome que não tinha nenhuma antes são as da rodada parada.
    for sessao in derivadas.iter().filter(|s| !registro.sessoes.contains(s)) {
        for lado in LADOS {
            remover(&lista(dir, sessao, lado, ""))?;
        }
    }
    for (indice, sessao) in registro.sessoes.iter().enumerate() {
        let par = ler_par(&par_da_copia(guarda, registro, indice))?;
        for (lado, bytes) in LADOS.into_iter().zip(&par) {
            write_bytes(&lista(dir, sessao, lado, ""), bytes)?;
        }
    }
    for sessao in derivadas.iter().chain(&registro.sessoes) {
        for lado in LADOS {
            for fim in ["-new", "-err", "-old"] {
                remover(&lista(dir, sessao, lado, fim))?;
            }
        }
    }
    Ok(())
}

/// O nome não é o que o app deriva: guarda as listas de antes da rodada com que
/// a cópia deveria ter começado. Ver `completar_guarda`.
fn completar_em(guarda: &Path, inicio: u64, sucesso: bool, listagem: &Path) -> std::io::Result<()> {
    let _trava = trava();
    let Some(mut registro) = ler_registro(guarda)? else {
        return Ok(());
    };
    let sessao = listagem
        .file_name()
        .and_then(|nome| nome.to_str())
        .and_then(|nome| nome.strip_suffix(".path1.lst"));
    let (Some(sessao), Some(dir)) = (sessao, listagem.parent()) else {
        return Ok(());
    };
    if registro.iniciada_em != inicio || registro.sessoes.iter().any(|nome| nome == sessao) {
        return Ok(());
    }
    // O que foi copiado (se algo foi) é de outra sessão: não serve.
    let par = if registro.ressincroniza {
        None
    } else {
        par_de_antes(dir, sessao, inicio, sucesso)
    };
    let sessoes = match par {
        Some(par) => vec![(sessao.to_string(), ler_par(&par)?)],
        None if registro.sessoes.is_empty() => return Ok(()),
        None => Vec::new(),
    };
    trocar_copia(guarda, &mut registro, sessoes)
}

/// Tira os arquivos que `sai` aponta da cópia pendente, nos dois lados. Com `inicio`,
/// só se a cópia é da rodada que começou ali.
fn esquecer_em(
    guarda: &Path,
    inicio: Option<u64>,
    sai: &dyn Fn(&str) -> bool,
) -> std::io::Result<()> {
    let _trava = trava();
    let Some(mut registro) = ler_registro(guarda)? else {
        return Ok(());
    };
    if inicio.is_some_and(|inicio| inicio != registro.iniciada_em) {
        return Ok(());
    }
    let mut sessoes = Vec::new();
    let (mut mudou, mut esvaziou) = (false, false);
    for (indice, sessao) in registro.sessoes.iter().enumerate() {
        let mut par = ler_par(&par_da_copia(guarda, &registro, indice))?;
        if let Some(mut listas) = interpretar(&par) {
            if Lista::tirar(&mut listas, sai) {
                mudou = true;
                esvaziou |= listas.iter().any(Lista::vazia);
                par = [listas[0].bytes(), listas[1].bytes()];
            }
        }
        sessoes.push((sessao.clone(), par));
    }
    if !mudou {
        return Ok(());
    }
    if esvaziou {
        // Não sobrou nada para comparar, e o rclone recusa lista vazia. Sem nada
        // nela não há exclusão a aplicar: ressincronizar dá no mesmo.
        registro.ressincroniza = true;
        sessoes.clear();
    }
    trocar_copia(guarda, &mut registro, sessoes)
}

/// Tira os arquivos que `sai` aponta das listas em uso do par (e das `-old`, de que o rclone parte sem
/// elas), nos dois lados. `true` = a lista ficaria vazia e foi deixada como está: o
/// rclone recusa uma assim, e a pasta precisa ressincronizar.
///
/// O lado do computador vai primeiro. Cair entre os dois deixa a linha só no da
/// nuvem, e o rclone trata o arquivo como novo e o envia (conferido); ao contrário,
/// ele abortaria.
fn tirar_das_listas_em_uso(
    dir: &Path,
    sessoes: &[String],
    sai: &dyn Fn(&str) -> bool,
) -> std::io::Result<bool> {
    let _trava = trava();
    let mut esvaziou = false;
    for sessao in sessoes {
        let mut em_uso = true;
        for fim in ["", "-old"] {
            let par = LADOS.map(|lado| lista(dir, sessao, lado, fim));
            if !par.iter().all(|arquivo| arquivo.is_file()) {
                continue;
            }
            let lido = ler_par(&par)?;
            if !lido.iter().any(|lado| tem_algum(lado, sai)) {
                em_uso = false;
                continue;
            }
            let Some(mut listas) = interpretar(&lido) else {
                em_uso = false;
                continue;
            };
            if Lista::tirar(&mut listas, sai) {
                if listas.iter().any(Lista::vazia) {
                    // Uma `-old` ao lado das listas é só reserva.
                    esvaziou |= em_uso;
                } else {
                    for (arquivo, lado) in par.iter().zip(&listas).rev() {
                        write_bytes(arquivo, &lado.bytes())?;
                    }
                }
            }
            em_uso = false;
        }
    }
    Ok(esvaziou)
}

/// Quanto a restauração espera pelo motor para ajustar as listas em uso.
const PRAZO_DO_MOTOR: Duration = Duration::from_secs(10);

/// O app pôs `alvo` de volta numa das pastas `ids` (já reservadas). Uma lista
/// antiga ainda pode ter o arquivo com a mesma data, e a próxima rodada o leria
/// como apagado na nuvem. Sem ele na lista, é um arquivo novo.
///
/// Sai da cópia pendente e também das listas em uso: uma rodada que falhou depois
/// da queda já gastou a cópia e deixou as antigas no lugar. Uma falha aqui não
/// desfaz a restauração.
pub(super) async fn esquecer_caminho(state: &AppState, ids: &[String], alvo: &Path) {
    for profile in com_listas(state, ids).await {
        let (pasta, alvo) = (PathBuf::from(&profile.local_path), alvo.to_path_buf());
        let nomes = fora_do_executor(move || nome_na_lista(&pasta, &alvo)).await;
        let Ok(Some(nome)) = nomes else {
            continue;
        };
        let (fim, nomes) = (fim_da_linha(&nome), nomes_na_lista(&nome));
        esquecer_na_pasta(state, &profile, fim, move |nome| nomes.contains(nome)).await;
    }
}

/// O mesmo para arquivos que o app pôs na nuvem, em `lugar` da conta: um arquivo, ou
/// uma pasta com os que `chegou` reconhece pelo caminho dentro dela (`""` = o próprio
/// `lugar`; `so_ele` = nada além disso). Só saem os que não estão no computador: para
/// os outros, a linha é o que diz de que lado veio a mudança, e sem ela uma troca
/// viraria conflito. Uma passada pelas listas, por maior que seja a cópia.
pub(super) async fn esquecer_o_que_chegou_na_nuvem(
    state: &AppState,
    ids: &[String],
    lugar: &str,
    so_ele: bool,
    chegou: impl Fn(&str) -> bool + Send + Sync + 'static,
) {
    let chegou = Arc::new(chegou);
    let fim = fim_da_linha(lugar).filter(|_| so_ele);
    // A caixa só importa para achar a pasta: `chegou` confere o resto.
    let lugar = lugar.trim_matches('/').to_lowercase();
    for profile in com_listas(state, ids).await {
        let (lugar, chegou) = (lugar.clone(), chegou.clone());
        let raiz = profile.remote_path.trim_matches('/').to_string();
        let local = PathBuf::from(&profile.local_path);
        esquecer_na_pasta(state, &profile, fim.clone(), move |nome| {
            let na_conta = if raiz.is_empty() {
                nome.to_string()
            } else {
                format!("{raiz}/{nome}")
            };
            let partes = lugar.split('/').filter(|parte| !parte.is_empty());
            let mut resto = na_conta.split('/');
            if !partes
                .into_iter()
                .all(|parte| resto.next().is_some_and(|r| r.to_lowercase() == parte))
            {
                return false;
            }
            let dentro = resto.collect::<Vec<_>>().join("/");
            // Com um símbolo destes, o nome no disco pode ser outro (`links::jeitos`).
            let duvidoso = nome.contains(|c| matches!(c, '\u{201b}' | '\u{2400}'..='\u{2421}'));
            let ausente = || match std::fs::symlink_metadata(local.join(nome)) {
                Err(erro) => erro.kind() == ErrorKind::NotFound,
                Ok(_) => false,
            };
            !duvidoso && chegou(&dentro) && ausente()
        })
        .await;
    }
}

/// As pastas `ids` que têm listas: backup não tem.
async fn com_listas(state: &AppState, ids: &[String]) -> Vec<Profile> {
    let pastas = state.profiles.lock().await;
    let com_listas = |profile: &&Profile| ids.contains(&profile.id) && !profile.modo.e_backup();
    pastas.iter().filter(com_listas).cloned().collect()
}

async fn esquecer_na_pasta(
    state: &AppState,
    profile: &Profile,
    fim: Option<String>,
    sai: impl Fn(&str) -> bool + Send + Sync + 'static,
) {
    if let Err(erro) = tirar_da_pasta(state, profile, fim, Arc::new(sai)).await {
        eprintln!("listas: o arquivo que voltou pode continuar na lista: {erro}");
    }
}

/// `fim`: ver `fim_da_linha`. Enviar muitos arquivos, um a um, não pode entender as
/// listas a cada um.
async fn tirar_da_pasta(
    state: &AppState,
    profile: &Profile,
    fim: Option<String>,
    sai: Arc<dyn Fn(&str) -> bool + Send + Sync>,
) -> AppResult<()> {
    let guarda = pasta_da_guarda(&state.dir, &profile.id);
    let par = (profile.remote(), profile.local_path.clone());
    let mut sessoes = nomes_possiveis_da_sessao(&profile.remote(), &profile.local_path).to_vec();
    let (da_marca, da_copia) = (guarda.clone(), sai.clone());
    let copiadas = fora_do_executor(move || {
        esquecer_em(&guarda, None, &*da_copia)?;
        let registro = ler_registro(&guarda)?;
        std::io::Result::Ok(registro.map(|registro| registro.sessoes))
    });
    let copiadas = copiadas.await??.unwrap_or_default();
    sessoes.extend(copiadas);
    sessoes.sort();
    sessoes.dedup();
    let dir = async {
        // Sob a admissão: uma atualização não começa entre a conferência e a
        // subida do motor. Com ela em curso, ele fica parado (ver
        // `system::parar_tudo_para_atualizar`), e a pasta reservada garante que
        // ninguém mexe nas listas.
        let _admissao = state.admissao.lock().await;
        if state.em_manutencao.load(Ordering::SeqCst) {
            return pasta_das_listas_sem_o_motor(state).ok_or_else(erro_sem_pasta);
        }
        state.rclone.ensure().await?;
        pasta_das_listas(state).await.ok_or_else(erro_sem_pasta)
    };
    let dir = tokio::time::timeout(PRAZO_DO_MOTOR, dir)
        .await
        .map_err(|_| erro_sem_pasta())??;
    let esvaziou = fora_do_executor(move || {
        if let Some(fim) = fim {
            if !tem_trecho(&dir, &sessoes, &fim)? {
                return Ok(false);
            }
        }
        tirar_do_par(&da_marca, &dir, &par, &sessoes, &*sai)
    });
    if esvaziou.await?? {
        marcar_para_ressincronizar(state, &profile.id, false).await?;
    }
    Ok(())
}

/// `trecho` aparece em alguma lista em uso? Muito mais rápido do que entender as
/// listas, que podem ter centenas de milhares de linhas.
fn tem_trecho(dir: &Path, sessoes: &[String], trecho: &str) -> std::io::Result<bool> {
    for sessao in sessoes {
        for fim in ["", "-old"] {
            for lado in LADOS {
                let bytes = match std::fs::read(lista(dir, sessao, lado, fim)) {
                    Err(erro) if erro.kind() == ErrorKind::NotFound => continue,
                    lida => lida?,
                };
                if String::from_utf8_lossy(&bytes).contains(trecho) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// Como termina, nas listas, a linha de um arquivo com este nome. `None` = o rclone
/// pode escrevê-lo de outro jeito, e só entendendo a lista se sabe.
fn fim_da_linha(caminho: &str) -> Option<String> {
    let nome = caminho.rsplit('/').next()?;
    let comum = |c: char| c.is_alphanumeric() || " -_.,()[]{}!@#$%&+=;~^".contains(c);
    (!nome.is_empty() && nome.chars().all(comum)).then(|| format!("{nome}\""))
}

/// Tira das listas em uso o que a rodada vai deixar de fora sem que as regras da pasta
/// tenham mudado: o que está debaixo de `links` e as sobras de cópias interrompidas
/// que uma versão anterior sincronizou. Lido como apagado, contaria no limite de
/// exclusões. Só com a vez e depois de `retomar_listas`. `false` = não sobrou nada nas
/// listas, e a pasta ficou marcada para ressincronizar: refaça o preparo.
///
/// Listas de nome que o app não deriva ficam como estão: no pior caso a rodada pede
/// a confirmação de exclusões, e nada é apagado (conferido).
pub(super) async fn esquecer_o_que_fica_de_fora(
    state: &AppState,
    profile: &Profile,
    links: &[String],
) -> AppResult<bool> {
    let dir = pasta_das_listas(state).await.ok_or_else(erro_sem_pasta)?;
    let sessoes = nomes_possiveis_da_sessao(&profile.remote(), &profile.local_path);
    let par = (profile.remote(), profile.local_path.clone());
    let guarda = pasta_da_guarda(&state.dir, &profile.id);
    let sob_links = (!links.is_empty()).then(|| SobLinks::novo(links));
    let esvaziou = fora_do_executor(move || {
        if sob_links.is_none() && !tem_trecho(&dir, &sessoes, ".partial\"")? {
            return Ok(false);
        }
        tirar_do_par(&guarda, &dir, &par, &sessoes, &|nome| {
            e_sobra_de_copia(nome) || sob_links.as_ref().is_some_and(|links| links.tem(nome))
        })
    })
    .await?
    .map_err(erro_de_disco)?;
    if esvaziou {
        marcar_para_ressincronizar(state, &profile.id, false).await?;
    }
    Ok(!esvaziou)
}

/// `alvo` relativo à pasta, com `/`, como nas listas. A pasta e o destino podem
/// ter sido escritos por caminhos diferentes (link, `..`).
fn nome_na_lista(pasta: &Path, alvo: &Path) -> Option<String> {
    let pasta = pasta.canonicalize().ok()?;
    let alvo = alvo.parent()?.canonicalize().ok()?.join(alvo.file_name()?);
    let partes: Option<Vec<&str>> = alvo
        .strip_prefix(&pasta)
        .ok()?
        .components()
        .map(|parte| parte.as_os_str().to_str())
        .collect();
    partes.map(|partes| partes.join("/"))
}

/// Copia as listas vigentes da pasta, já com a vez e logo antes de disparar a
/// rodada. Devolve o início da rodada, que vai no `JobRecord::started_at`. Sem
/// cópia não há rodada: ela poderia ser parada no meio.
pub(super) async fn guardar_listas(
    state: &AppState,
    profile: &Profile,
    ressincroniza: bool,
) -> AppResult<u64> {
    let dir = pasta_das_listas(state).await.ok_or_else(erro_sem_pasta)?;
    let guarda = pasta_da_guarda(&state.dir, &profile.id);
    let iniciada_em = now_ms();
    let registro = Registro {
        nuvem: profile.remote(),
        computador: profile.local_path.clone(),
        iniciada_em,
        versao: 0,
        ressincroniza,
        sessoes: Vec::new(),
    };
    fora_do_executor(move || guardar_em(&guarda, &dir, registro))
        .await?
        .map_err(erro_de_disco)?;
    Ok(iniciada_em)
}

/// O resultado da rodada do par `alvo` vale: as listas, que estão em `dir`, passam a
/// ser confiáveis e a cópia sai, nesta ordem.
pub(crate) fn confirmar_listas(
    dados: &Path,
    id: &str,
    dir: Option<&Path>,
    alvo: &(String, String),
) {
    let marcada = {
        let _trava = trava();
        // Sem saber onde estão, a próxima rodada desconfia delas.
        dir.map_or(Ok(()), |dir| {
            marcar_confiavel(&pasta_da_guarda(dados, id), dir, alvo)
        })
    };
    if let Err(erro) = marcada {
        eprintln!("listas: não foi possível marcar as de {id}: {erro}");
    }
    descartar_guarda(dados, id);
}

/// A pasta foi editada: a próxima rodada que valer marca de novo.
pub(super) fn esquecer_marca(dados: &Path, id: &str) {
    let _trava = trava();
    let guarda = pasta_da_guarda(dados, id);
    if let Err(erro) = remover(&guarda.join(MARCA)) {
        eprintln!("listas: não foi possível apagar a marca de {id}: {erro}");
    }
    // Só sai se estiver vazia.
    let _ = std::fs::remove_dir(guarda);
}

/// A cópia não serve mais. Se não der para apagá-la, a próxima rodada só parte de
/// listas mais antigas.
pub(crate) fn descartar_guarda(dados: &Path, id: &str) {
    let _trava = trava();
    if let Err(erro) = apagar_guarda(&pasta_da_guarda(dados, id)) {
        eprintln!("listas: não foi possível apagar a cópia de {id}: {erro}");
    }
}

/// A tarefa terminou, e o `status` dela diz o que a cópia não sabia. Precisa vir
/// antes de a tarefa ser dada como concluída.
///
/// * O nome verdadeiro das listas. Se não é o que o app deriva (contas `alias`,
///   por exemplo), a cópia de antes da rodada ficou sem elas: completa com as que
///   o rclone pôs de lado.
/// * Se o app a parou, o que ela apagou, que sai da cópia.
pub(crate) async fn completar_guarda(
    state: &AppState,
    (job_id, geracao): (u64, u64),
    status: &Value,
) {
    let Some(record) = state.registro_do_job(job_id, geracao).await else {
        return;
    };
    let listagem = status.pointer("/output/listing1").and_then(Value::as_str);
    let (Some(listagem), false) = (listagem.map(PathBuf::from), record.done) else {
        return;
    };
    let sucesso = status["success"].as_bool() == Some(true);
    let log = status.pointer("/output/output").and_then(Value::as_str);
    let log = log.filter(|_| record.parada_pedida).map(str::to_string);
    let guarda = pasta_da_guarda(&state.dir, &record.profile_id);
    let feito = fora_do_executor(move || {
        completar_em(&guarda, record.started_at, sucesso, &listagem)?;
        let apagados = log.map(|log| apagados_no_log(&log)).unwrap_or_default();
        if apagados.is_empty() {
            return Ok(());
        }
        esquecer_em(&guarda, Some(record.started_at), &|nome| {
            apagados.contains(nome)
        })
    });
    if let Ok(Err(erro)) = feito.await {
        // A cópia segue como estava.
        eprintln!("listas: não foi possível completar a cópia: {erro}");
    }
}

/// Se a rodada anterior da pasta não terminou de forma confiável, ou é de uma
/// versão que não fazia a cópia, devolve as listas ao estado de antes dela. Só com
/// a vez e com o motor ligado.
///
/// `false` = não há de onde partir, ou a interrompida era uma ressincronização, e a
/// pasta ficou marcada para ressincronizar: refaça o preparo. Quando a escolha é do
/// usuário, o erro é o de pasta que espera a ressincronização.
pub(super) async fn retomar_listas(
    state: &AppState,
    profile: &Profile,
    ressincroniza: bool,
    confirmar_exclusoes: bool,
) -> AppResult<bool> {
    let guarda = pasta_da_guarda(&state.dir, &profile.id);
    let lida = {
        let guarda = guarda.clone();
        fora_do_executor(move || ler_registro(&guarda)).await?
    };
    let Some(registro) = lida.map_err(erro_de_disco)? else {
        if !ressincroniza && profile.last_sync.is_some() {
            return conferir_marca(state, profile, guarda).await;
        }
        return Ok(true);
    };
    let do_par = registro.do_par(&profile.remote(), &profile.local_path);
    let era_ressincronizacao = do_par && registro.ressincroniza;
    let tem_listas = !registro.sessoes.is_empty();

    if do_par {
        let dir = pasta_das_listas(state).await.ok_or_else(erro_sem_pasta)?;
        let mut sessoes = nomes_possiveis_da_sessao(&registro.nuvem, &registro.computador).to_vec();
        sessoes.extend(registro.sessoes.iter().cloned());
        let travas = tirar_travas_mortas(state, &dir, sessoes)
            .await?
            .ok_or_else(erro_ainda_em_andamento)?;
        if travas > 0 {
            // Como em `limpar_travas_se_nada_roda`: a atividade da próxima conta.
            state.guardar_rodada_perdida(&profile.id, RodadaPerdida::default());
        }
        let guarda = guarda.clone();
        let reposta = fora_do_executor(move || {
            let _trava = trava();
            repor_em(&guarda, &dir, &registro)
        })
        .await?;
        match reposta {
            // A cópia fica: a prévia também passa por aqui e não pode gastá-la. A
            // rodada a troca pela dela, em `guardar_listas`.
            Ok(()) if tem_listas => {
                // Com as listas de antes, uma rodada comum leria o que a
                // ressincronização ainda não trouxe como apagado. Só a escolha de
                // confirmar as exclusões passa na frente.
                if era_ressincronizacao && !ressincroniza && !confirmar_exclusoes {
                    marcar_para_ressincronizar(state, &profile.id, false).await?;
                    return Ok(false);
                }
                return Ok(true);
            }
            // Falta um arquivo da própria cópia: ela não serve.
            Err(erro) if tem_listas && erro.kind() != ErrorKind::NotFound => {
                return Err(erro_de_disco(erro))
            }
            Err(erro) if !tem_listas => return Err(erro_de_disco(erro)),
            _ => {}
        }
    }

    // Sem listas de antes. A marca vai para o disco antes de a cópia sair.
    let espera_o_usuario = !era_ressincronizacao && !ressincroniza;
    let marcou = if espera_o_usuario {
        marcar_e_avisar(state, &profile.id).await?
    } else {
        marcar_para_ressincronizar(state, &profile.id, false).await?
    };
    descartar_guarda(&state.dir, &profile.id);
    if ressincroniza {
        return Ok(true);
    }
    if marcou && espera_o_usuario {
        return Err(erro_ressincronizar_pendente());
    }
    Ok(false)
}

/// Sem a marca do par, a primeira rodada desta versão parte só do que as duas
/// últimas gerações das listas têm em comum. Devolve o mesmo que `retomar_listas`.
async fn conferir_marca(state: &AppState, profile: &Profile, guarda: PathBuf) -> AppResult<bool> {
    let (nuvem, computador) = (profile.remote(), profile.local_path.clone());
    let sessoes = nomes_possiveis_da_sessao(&nuvem, &computador);
    let dir = pasta_das_listas(state).await.ok_or_else(erro_sem_pasta)?;
    let vale = {
        let (dir, nuvem, computador) = (dir.clone(), nuvem.clone(), computador.clone());
        fora_do_executor(move || marca_vale(&guarda, &dir, &nuvem, &computador))
    };
    if vale.await?.map_err(erro_de_disco)? {
        return Ok(true);
    }
    tirar_travas_mortas(state, &dir, sessoes.to_vec())
        .await?
        .ok_or_else(erro_ainda_em_andamento)?;
    let base = fora_do_executor(move || partir_do_que_e_comum(&dir, &nuvem, &computador))
        .await?
        .map_err(erro_de_disco)?;
    match base {
        Base::Pronta => Ok(true),
        Base::SemNada => {
            marcar_para_ressincronizar(state, &profile.id, false).await?;
            Ok(false)
        }
        Base::Ilegivel => {
            marcar_e_avisar(state, &profile.id).await?;
            Err(erro_ressincronizar_pendente())
        }
    }
}

/// Marca a pasta à espera da pessoa e conta o motivo na atividade. `false` = já
/// estava marcada.
async fn marcar_e_avisar(state: &AppState, id: &str) -> AppResult<bool> {
    let marcou = marcar_para_ressincronizar(state, id, true).await?;
    if marcou {
        state
            .push_activity(
                "error",
                crate::idioma::texto("Falha na sincronização", "Sync failed"),
                texto_da_ressincronizacao(),
                Some(id),
            )
            .await;
    }
    Ok(marcou)
}

/// Tira as travas das sessões deixadas por um motor que não existe mais, ou pelo
/// do app sem tarefa. `None` = há uma de motor vivo, e as listas são dele.
async fn tirar_travas_mortas(
    state: &AppState,
    dir: &Path,
    sessoes: Vec<String>,
) -> AppResult<Option<usize>> {
    let travas: Vec<(String, PathBuf)> = sessoes
        .into_iter()
        .map(|sessao| (sessao.clone(), dir.join(format!("{sessao}.lck"))))
        .filter(|(_, trava)| trava.exists())
        .collect();
    if travas.is_empty() {
        return Ok(Some(0));
    }
    let com_tarefa = daemon_tem_job(state).await;
    let daemon = pid_do_daemon_ocioso(state.rclone.pid().await, com_tarefa);
    fora_do_executor(move || {
        let mut tiradas = 0;
        for (sessao, trava) in travas {
            let conteudo = match std::fs::read_to_string(&trava) {
                Ok(conteudo) => conteudo,
                Err(erro) if erro.kind() == ErrorKind::NotFound => continue,
                Err(_) => return None,
            };
            let sem_dono_legivel = pid_da_trava(&conteudo).is_none();
            let nossas = [sessao.clone()].into();
            if (com_tarefa && sem_dono_legivel)
                || !trava_pode_sair(&sessao, &conteudo, &nossas, daemon, processo_vivo)
                || remover(&trava).is_err()
            {
                return None;
            }
            tiradas += 1;
        }
        Some(tiradas)
    })
    .await
}

/// `false` = a pasta já estava marcada (ou não existe mais). Com
/// `espera_o_usuario`, nenhuma rodada automática a ressincroniza: isso traria de
/// volta o que ele apagou.
pub(super) async fn marcar_para_ressincronizar(
    state: &AppState,
    id: &str,
    espera_o_usuario: bool,
) -> AppResult<bool> {
    let ja_marcada = state
        .profiles
        .lock()
        .await
        .iter()
        .find(|profile| profile.id == id)
        .is_none_or(|profile| profile.resync_needed);
    if ja_marcada {
        return Ok(false);
    }
    state
        .editar_perfis(|perfis| {
            if let Some(profile) = perfis.iter_mut().find(|profile| profile.id == id) {
                profile.resync_needed = true;
                if espera_o_usuario {
                    profile.last_error = Some(texto_da_ressincronizacao().to_string());
                    profile.last_error_code = Some(CODIGO_RESSINCRONIZAR.to_string());
                }
            }
            Ok(())
        })
        .await?;
    Ok(true)
}

fn texto_da_ressincronizacao() -> &'static str {
    crate::idioma::texto(
        "a última sincronização foi interrompida e não deu para saber até onde ela foi; para não apagar nada por engano, ressincronize esta pasta",
        "the last sync was interrupted and there is no way to tell how far it got; to avoid deleting anything by mistake, resync this folder",
    )
}

fn erro_sem_pasta() -> AppError {
    AppError::new(crate::idioma::texto(
        "o motor de sincronização não respondeu; a rodada não começou e nada foi alterado",
        "the sync engine did not respond; the run did not start and nothing was changed",
    ))
}

fn erro_ainda_em_andamento() -> AppError {
    AppError::com_codigo(
        "trava",
        crate::idioma::texto(
            "a sincronização anterior desta pasta ainda não terminou; tente de novo em instantes",
            "the previous sync of this folder has not finished yet; try again in a moment",
        ),
    )
}

fn erro_de_disco(erro: std::io::Error) -> AppError {
    AppError::new(crate::idioma::escolhe(
        format!("não foi possível proteger a pasta contra uma interrupção, então a rodada não começou e nada foi alterado. Confira o espaço em disco ({erro})"),
        format!("could not protect the folder against an interruption, so the run did not start and nothing was changed. Check the disk space ({erro})"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const NUVEM: &str = "conta:nuvem";
    const LOCAL: &str = "/casa/local";
    const SESSAO: &str = "conta_nuvem..casa_local";

    struct Pastas {
        raiz: PathBuf,
        guarda: PathBuf,
        dir: PathBuf,
    }

    impl Pastas {
        fn novas(nome: &str) -> Self {
            let raiz = std::env::temp_dir()
                .join(format!("brisasync-guarda-{nome}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&raiz);
            let (guarda, dir) = (raiz.join("listas/p"), raiz.join("bisync"));
            std::fs::create_dir_all(&dir).unwrap();
            Self { raiz, guarda, dir }
        }

        fn escrever(&self, sessao: &str, fim: &str, texto: &str) {
            for lado in LADOS {
                std::fs::write(lista(&self.dir, sessao, lado, fim), texto).unwrap();
            }
        }

        fn ler(&self, sessao: &str, fim: &str) -> [Option<String>; 2] {
            LADOS.map(|lado| std::fs::read_to_string(lista(&self.dir, sessao, lado, fim)).ok())
        }

        fn guardar(&self, ressincroniza: bool, iniciada_em: u64) {
            let registro = Registro {
                nuvem: NUVEM.into(),
                computador: LOCAL.into(),
                iniciada_em,
                versao: 0,
                ressincroniza,
                sessoes: vec![],
            };
            guardar_em(&self.guarda, &self.dir, registro).unwrap();
        }

        fn registro(&self) -> Registro {
            ler_registro(&self.guarda).unwrap().unwrap()
        }
    }

    impl Drop for Pastas {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.raiz);
        }
    }

    fn dois(texto: &str) -> [Option<String>; 2] {
        [Some(texto.into()), Some(texto.into())]
    }

    #[test]
    fn repor_volta_ao_estado_de_antes_e_pode_ser_repetido() {
        let p = Pastas::novas("repor");
        p.escrever(SESSAO, "", "antes");
        p.escrever("alheia", "", "alheia");
        p.guardar(false, 1);
        for fim in ["", "-new", "-err", "-old"] {
            p.escrever(SESSAO, fim, "da rodada parada");
        }
        for _ in 0..2 {
            // Como se tivesse caído com só um dos lados no lugar.
            std::fs::write(lista(&p.dir, SESSAO, "path2", ""), "pela metade").unwrap();
            repor_em(&p.guarda, &p.dir, &p.registro()).unwrap();
            assert_eq!(p.ler(SESSAO, ""), dois("antes"));
            for fim in ["-new", "-err", "-old"] {
                assert_eq!(p.ler(SESSAO, fim), [None, None]);
            }
        }
        assert_eq!(p.ler("alheia", ""), dois("alheia"));
        apagar_guarda(&p.guarda).unwrap();
        assert!(!p.guarda.exists());
        assert!(ler_registro(&p.guarda).unwrap().is_none());
    }

    #[test]
    fn sem_as_listas_guarda_as_que_o_rclone_retomaria() {
        let p = Pastas::novas("old");
        p.escrever(SESSAO, "-old", "reserva");
        std::fs::write(lista(&p.dir, SESSAO, "path1", ""), "só um lado").unwrap();
        p.guardar(false, 1);
        repor_em(&p.guarda, &p.dir, &p.registro()).unwrap();
        assert_eq!(p.ler(SESSAO, ""), dois("reserva"));
    }

    #[test]
    fn listas_que_nao_existiam_saem_ao_repor() {
        let p = Pastas::novas("primeira");
        p.guardar(true, 1);
        assert!(p.registro().sessoes.is_empty());
        p.escrever(SESSAO, "", "parcial");
        repor_em(&p.guarda, &p.dir, &p.registro()).unwrap();
        assert_eq!(p.ler(SESSAO, ""), [None, None]);
    }

    #[test]
    fn registro_ilegivel_e_copia_que_nao_serve() {
        let p = Pastas::novas("ilegivel");
        p.guardar(false, 1);
        std::fs::write(p.guarda.join(REGISTRO), "{").unwrap();
        let registro = p.registro();
        assert!(!registro.do_par(NUVEM, LOCAL) && registro.sessoes.is_empty());
    }

    #[test]
    fn copia_vale_para_o_mesmo_par_escrito_de_outro_jeito() {
        let registro = Registro {
            nuvem: NUVEM.into(),
            computador: "/casa/local/".into(),
            ..Default::default()
        };
        assert!(registro.do_par(NUVEM, LOCAL));
        assert!(!registro.do_par(NUVEM, "/casa/outra"));
        assert!(!registro.do_par("conta2:nuvem", LOCAL));
    }

    #[test]
    fn marca_sobrevive_a_copia_e_sai_na_edicao() {
        let p = Pastas::novas("marca");
        let alvo = (NUVEM.to_string(), LOCAL.to_string());
        assert!(ler_marca(&p.guarda).unwrap().is_none());
        confirmar_listas(&p.raiz, "p", Some(&p.dir), &alvo);
        p.guardar(false, 1);
        assert!(ler_registro(&p.guarda).unwrap().is_some());
        confirmar_listas(&p.raiz, "p", Some(&p.dir), &alvo);
        assert!(ler_registro(&p.guarda).unwrap().is_none());
        assert!(ler_marca(&p.guarda).unwrap().is_some());
        // Editada com cópia pendente: só a marca sai.
        p.guardar(false, 2);
        esquecer_marca(&p.raiz, "p");
        assert!(ler_marca(&p.guarda).unwrap().is_none());
        assert_eq!(p.registro().iniciada_em, 2);
        // Removida: não sobra nada.
        confirmar_listas(&p.raiz, "p", Some(&p.dir), &alvo);
        descartar_guarda(&p.raiz, "p");
        esquecer_marca(&p.raiz, "p");
        assert!(!p.guarda.exists());
    }

    #[test]
    fn depois_da_1_2_1_parte_do_que_e_comum() {
        let p = Pastas::novas("comum");
        let partir = || partir_do_que_e_comum(&p.dir, NUVEM, LOCAL).unwrap();
        let atual = linhas_de(&["fica", "mentira"]);
        p.escrever(SESSAO, "", &atual);
        assert_eq!(partir(), Base::Pronta, "sem as anteriores");
        let velha = linhas_de(&["fica", "restaurado"]);
        std::fs::write(lista(&p.dir, SESSAO, "path1", "-old"), &velha).unwrap();
        assert_eq!(partir(), Base::Pronta, "só um lado das anteriores");
        assert_eq!(p.ler(SESSAO, ""), dois(&atual));
        p.escrever(SESSAO, "-old", &velha);
        for _ in 0..2 {
            assert_eq!(partir(), Base::Pronta);
            assert_eq!(p.ler(SESSAO, ""), dois(&linhas_de(&["fica"])));
            assert_eq!(p.ler(SESSAO, "-old"), dois(&velha));
        }
        for (texto, base) in [
            (linhas_de(&["outro"]), Base::SemNada),
            ("lixo".to_string(), Base::Ilegivel),
        ] {
            p.escrever(SESSAO, "", &texto);
            assert_eq!(partir(), base);
            assert_eq!(p.ler(SESSAO, ""), dois(&texto), "nada é trocado");
        }
    }

    /// Lista de `fim` com data de `ms`, nos `lados`.
    fn com_data(p: &Pastas, sessao: &str, lados: &[&str], fim: &str, ms: u64) {
        for lado in lados {
            let caminho = lista(&p.dir, sessao, lado, fim);
            std::fs::write(&caminho, fim).unwrap();
            let arquivo = std::fs::File::options().write(true).open(caminho).unwrap();
            let quando = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms);
            arquivo.set_modified(quando).unwrap();
        }
    }

    /// Como o rclone deixa as listas em cada fim, com a rodada começada em 5000. Os
    /// arquivos de um lado só vêm como `path1:-old`.
    #[test]
    fn nome_desconhecido_usa_as_listas_que_o_rclone_pos_de_lado() {
        type Caso<'a> = (&'a str, &'a [(&'a str, u64)], bool, Option<&'a str>);
        let casos: [Caso; 15] = [
            // O relógio andou para trás em algum momento: a data de uma sobra não
            // pode passar na frente do que o fim da rodada diz.
            (
                "terminou, com -err velha de data maior",
                &[("", 6000), ("-old", 4000), ("-err", 4500)],
                true,
                Some("-old"),
            ),
            (
                "parou com a nova gravada e -err velha de data maior",
                &[("", 6000), ("-old", 4000), ("-err", 4500)],
                false,
                Some("-old"),
            ),
            (
                "-old com data no futuro",
                &[("", 6000), ("-old", 7000), ("-err", 2000)],
                true,
                None,
            ),
            (
                "-err com data no futuro",
                &[("-err", 7000), ("-old", 2000)],
                false,
                None,
            ),
            (
                "sem a atual, -old depois de -err",
                &[("-old", 4000), ("-err", 3000)],
                false,
                None,
            ),
            ("nem mexeu", &[("", 4000)], false, Some("")),
            // Pode ser a nova, com o relógio atrasado: não dá para saber.
            ("dúvida", &[("", 4000), ("-old", 3000)], false, None),
            (
                "dúvida com -err",
                &[("", 4000), ("-err", 3000)],
                false,
                None,
            ),
            (
                "terminou",
                &[("", 6000), ("-old", 4000), ("-err", 2000)],
                true,
                Some("-old"),
            ),
            (
                "abortou",
                &[("-new", 6000), ("-err", 4000), ("-old", 3000)],
                false,
                Some("-err"),
            ),
            (
                "relógio atrasou",
                &[("", 4500), ("-old", 4000)],
                true,
                Some("-old"),
            ),
            ("sem reserva", &[("", 6000)], true, None),
            ("só novas", &[("", 6000), ("-err", 7000)], false, None),
            (
                "gerações trocadas",
                &[("path1:", 4000), ("path2:-old", 3000)],
                false,
                None,
            ),
            (
                "um lado abortou",
                &[
                    ("path1:-err", 4000),
                    ("path1:-old", 3000),
                    ("path2:-old", 3000),
                ],
                false,
                None,
            ),
        ];
        for (caso, arquivos, sucesso, esperado) in casos {
            let p = Pastas::novas("aliases");
            p.guardar(false, 5000);
            for (fim, ms) in arquivos {
                match fim.split_once(':') {
                    None => com_data(&p, "outro..nome", &LADOS, fim, *ms),
                    Some((lado, fim)) => com_data(&p, "outro..nome", &[lado], fim, *ms),
                }
            }
            let listagem = lista(&p.dir, "outro..nome", "path1", "");
            // De outra rodada: não mexe.
            completar_em(&p.guarda, 4999, sucesso, &listagem).unwrap();
            assert!(p.registro().sessoes.is_empty(), "{caso}");
            completar_em(&p.guarda, 5000, sucesso, &listagem).unwrap();
            let registro = p.registro();
            assert_eq!(
                registro.sessoes.len(),
                usize::from(esperado.is_some()),
                "{caso}"
            );
            if let Some(fim) = esperado {
                repor_em(&p.guarda, &p.dir, &registro).unwrap();
                assert_eq!(p.ler("outro..nome", ""), dois(fim), "{caso}");
            }
        }
    }

    #[test]
    fn fim_da_linha_so_de_nome_que_o_rclone_escreve_igual() {
        assert_eq!(fim_da_linha("a/b é.txt").as_deref(), Some("b é.txt\""));
        for outro in ["a/as\"pas", "a/b\\c", "a/tab\t", "a/nbsp\u{a0}", "a/"] {
            assert_eq!(fim_da_linha(outro), None, "{outro:?}");
        }
    }

    fn linhas_de(nomes: &[&str]) -> String {
        let mut texto = String::from("# bisync listing v1 from x\n");
        for nome in nomes {
            texto.push_str(&format!(
                "-        1 - - 2026-12-23T19:44:13+0000 \"{nome}\"\n"
            ));
        }
        texto
    }

    /// O que a rodada parada apagou sai; nada entra nem muda, digam o que disserem
    /// as listas novas.
    #[test]
    fn copia_so_perde_o_que_a_parada_apagou() {
        let p = Pastas::novas("perde");
        p.escrever(SESSAO, "", &linhas_de(&["fica", "foi"]));
        p.guardar(false, 5000);
        p.escrever(SESSAO, "", &linhas_de(&["fica", "novo", "mentira"]));
        let foi: HashSet<String> = ["foi", "novo"].map(String::from).into();
        let foi = |nome: &str| foi.contains(nome);
        esquecer_em(&p.guarda, Some(4999), &foi).unwrap();
        assert_eq!(p.registro().versao, 1, "cópia de outra rodada: não mexe");
        for _ in 0..2 {
            esquecer_em(&p.guarda, Some(5000), &foi).unwrap();
        }
        repor_em(&p.guarda, &p.dir, &p.registro()).unwrap();
        assert_eq!(p.ler(SESSAO, ""), dois(&linhas_de(&["fica"])));
    }

    #[test]
    fn restaurado_sai_das_listas_em_uso() {
        let p = Pastas::novas("emuso");
        let nomes: HashSet<String> = ["foi".to_string()].into();
        let sessoes = ["sem-listas".to_string(), SESSAO.to_string()];
        let tirar = || tirar_das_listas_em_uso(&p.dir, &sessoes, &|n| nomes.contains(n)).unwrap();
        assert!(!tirar());
        p.escrever(SESSAO, "", &linhas_de(&["fica", "foi"]));
        p.escrever(SESSAO, "-old", &linhas_de(&["foi", "velho"]));
        p.escrever(SESSAO, "-err", &linhas_de(&["foi"]));
        assert!(!tirar());
        assert_eq!(p.ler(SESSAO, ""), dois(&linhas_de(&["fica"])));
        assert_eq!(p.ler(SESSAO, "-old"), dois(&linhas_de(&["velho"])));
        assert_eq!(p.ler(SESSAO, "-err"), dois(&linhas_de(&["foi"])));
        // A reserva esvaziada não importa; a lista em uso, sim.
        p.escrever(SESSAO, "-old", &linhas_de(&["foi"]));
        assert!(!tirar());
        p.escrever(SESSAO, "", &linhas_de(&["foi"]));
        assert!(tirar());
        assert_eq!(p.ler(SESSAO, ""), dois(&linhas_de(&["foi"])));
        for lado in LADOS {
            std::fs::remove_file(lista(&p.dir, SESSAO, lado, "")).unwrap();
        }
        assert!(tirar(), "sem as listas, o rclone partiria da reserva");
    }

    #[test]
    fn restaurado_sai_dos_dois_lados_da_copia() {
        let p = Pastas::novas("restaurado");
        let casa = p.raiz.join("casa");
        std::fs::create_dir_all(casa.join("sub")).unwrap();
        let nome = nome_na_lista(&casa.join("sub/.."), &casa.join("sub/foi")).unwrap();
        assert_eq!(nome, "sub/foi");
        assert_eq!(nome_na_lista(&casa.join("sub"), &casa.join("foi")), None);

        esquecer_em(&p.guarda, None, &|n| n == nome).unwrap(); // sem cópia pendente
        p.escrever(SESSAO, "", &linhas_de(&["foi", "sub/foi"]));
        p.guardar(false, 1);
        esquecer_em(&p.guarda, None, &|n| n == nome).unwrap();
        repor_em(&p.guarda, &p.dir, &p.registro()).unwrap();
        assert_eq!(p.ler(SESSAO, ""), dois(&linhas_de(&["foi"])));
        // O último da lista: não dá para comparar com nada.
        esquecer_em(&p.guarda, None, &|n| n == "foi").unwrap();
        assert!(p.registro().ressincroniza && p.registro().sessoes.is_empty());

        p.escrever(SESSAO, "", "lixo");
        p.guardar(false, 1);
        esquecer_em(&p.guarda, None, &|n| n == nome).unwrap();
        repor_em(&p.guarda, &p.dir, &p.registro()).unwrap();
        assert_eq!(p.ler(SESSAO, ""), dois("lixo"));
    }

    /// Cair entre os arquivos novos e o registro deixa a cópia velha valendo.
    #[test]
    fn troca_interrompida_deixa_a_copia_anterior() {
        let p = Pastas::novas("troca");
        p.escrever(SESSAO, "", "antes");
        p.guardar(false, 1);
        let registro = p.registro();
        let nova = copia(&p.guarda, registro.versao + 1, 0, "path1");
        std::fs::write(nova, "pela metade").unwrap();
        repor_em(&p.guarda, &p.dir, &registro).unwrap();
        assert_eq!(p.ler(SESSAO, ""), dois("antes"));
        let mut registro = p.registro();
        let par = [b"depois".to_vec(), b"depois".to_vec()];
        trocar_copia(&p.guarda, &mut registro, vec![(SESSAO.into(), par)]).unwrap();
        repor_em(&p.guarda, &p.dir, &p.registro()).unwrap();
        assert_eq!(p.ler(SESSAO, ""), dois("depois"));
    }

    /// Havia listas velhas com o nome derivado, mas o rclone usa outro.
    #[test]
    fn copia_de_outra_sessao_nao_conta() {
        let p = Pastas::novas("trocada");
        p.escrever(SESSAO, "", "velha");
        p.guardar(false, 5000);
        completar_em(&p.guarda, 5000, true, &lista(&p.dir, SESSAO, "path1", "")).unwrap();
        assert_eq!(p.registro().sessoes, [SESSAO]);
        completar_em(&p.guarda, 5000, true, &lista(&p.dir, "x", "path1", "")).unwrap();
        assert!(p.registro().sessoes.is_empty());
    }

    #[tokio::test]
    async fn trava_de_motor_vivo_segura_e_a_morta_sai() {
        let p = Pastas::novas("trava");
        let state = AppState::load(p.raiz.join("dados"));
        let trava = p.dir.join(format!("{SESSAO}.lck"));
        let tirar = || tirar_travas_mortas(&state, &p.dir, vec![SESSAO.to_string()]);
        assert_eq!(tirar().await.unwrap(), Some(0));
        std::fs::write(&trava, format!(r#"{{"PID":"{}"}}"#, std::process::id())).unwrap();
        assert_eq!(tirar().await.unwrap(), None);
        assert!(trava.exists());
        #[cfg(any(target_os = "linux", windows))]
        {
            std::fs::write(&trava, r#"{"PID":"4294967294"}"#).unwrap();
            assert_eq!(tirar().await.unwrap(), Some(1));
            assert!(!trava.exists());
        }
    }
}

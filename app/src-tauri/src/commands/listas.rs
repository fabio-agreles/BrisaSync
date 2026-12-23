//! Guarda das listas do bisync durante uma rodada.
//!
//! Parado no meio (`job/stop`), o rclone 1.75.2 às vezes grava as listas como se
//! tudo tivesse sido copiado. A rodada seguinte lê o que faltou copiar como
//! arquivo apagado e o apaga do outro lado. O sucesso informado pela tarefa não
//! distingue os casos; por isso, antes de cada rodada as listas vigentes são
//! copiadas para `<dados>/listas/<id da pasta>/`, e a cópia só sai quando o
//! resultado da rodada vale (`AppState::concluir_job`). Se sobrou cópia, a rodada
//! anterior não terminou de forma confiável, seja por pausa, edição, saída,
//! atualização ou queda: a próxima parte das listas guardadas.
//!
//! Partir de listas antigas é seguro: o que a rodada parada já copiou está igual
//! dos dois lados.
//!
//! Até a 1.2.1 não havia cópia, e a última rodada pode ter sido parada (até para
//! instalar a atualização). Por isso, enquanto nenhuma rodada desta versão em
//! diante valer para a pasta (`MARCA`), ela parte das `-old`, que o rclone deixa
//! com a lista de antes da última rodada.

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
    sync::{Mutex, MutexGuard},
};

const LADOS: [&str; 2] = ["path1", "path2"];
/// Gravado por último e apagado primeiro: com ele, a cópia está completa.
const REGISTRO: &str = "registro.json";
/// As listas do par gravado aqui são confiáveis: uma rodada com cópia já valeu.
const MARCA: &str = "confiavel.json";

/// Serializa quem mexe nas cópias: a tarefa que termina pode ser lida pelo
/// monitor e por quem a parou ao mesmo tempo. Só E/S curta, sem `await`.
static TRAVA: Mutex<()> = Mutex::new(());

fn trava() -> MutexGuard<'static, ()> {
    TRAVA.lock().unwrap_or_else(|e| e.into_inner())
}

/// O que foi copiado e de que rodada.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Registro {
    nuvem: String,
    computador: String,
    /// `JobRecord::started_at` da rodada.
    iniciada_em: u64,
    ressincroniza: bool,
    /// Sessões copiadas, na ordem dos arquivos (`0.path1.lst`…). Vazio = não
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
}

fn pasta_da_guarda(dados: &Path, id: &str) -> PathBuf {
    dados.join("listas").join(id)
}

fn lista(dir: &Path, sessao: &str, lado: &str, fim: &str) -> PathBuf {
    dir.join(format!("{sessao}.{lado}.lst{fim}"))
}

fn copia(guarda: &Path, indice: usize, lado: &str) -> PathBuf {
    lista(guarda, &indice.to_string(), lado, "")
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

/// Copia o par de listas para a guarda, na posição `indice`.
fn copiar_par(guarda: &Path, indice: usize, par: [PathBuf; 2]) -> std::io::Result<()> {
    for (lado, origem) in LADOS.into_iter().zip(par) {
        write_bytes(&copia(guarda, indice, lado), &std::fs::read(origem)?)?;
    }
    Ok(())
}

/// Uma marca ilegível não prova nada: vale como ausente.
fn ler_marca(guarda: &Path) -> std::io::Result<Option<Marca>> {
    match std::fs::read(guarda.join(MARCA)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
        Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(None),
        Err(erro) => Err(erro),
    }
}

/// Só grava quando muda: a rodada automática passa aqui o tempo todo.
fn marcar_confiavel(guarda: &Path, (nuvem, computador): &(String, String)) -> std::io::Result<()> {
    let marca = Marca {
        nuvem: nuvem.clone(),
        computador: computador.clone(),
    };
    if ler_marca(guarda)?.is_some_and(|atual| atual == marca) {
        return Ok(());
    }
    std::fs::create_dir_all(guarda)?;
    write_text(&guarda.join(MARCA), &serde_json::to_string_pretty(&marca)?)
}

/// Põe as `-old` no lugar das listas, em cada sessão possível do par que as tenha
/// dos dois lados. As `-old` ficam, então repetir dá no mesmo.
fn partir_das_anteriores(dir: &Path, nuvem: &str, computador: &str) -> std::io::Result<()> {
    let _trava = trava();
    for sessao in nomes_possiveis_da_sessao(nuvem, computador) {
        let anteriores = LADOS.map(|lado| lista(dir, &sessao, lado, "-old"));
        if !anteriores.iter().all(|arquivo| arquivo.is_file()) {
            continue;
        }
        for (lado, anterior) in LADOS.into_iter().zip(anteriores) {
            write_bytes(&lista(dir, &sessao, lado, ""), &std::fs::read(anterior)?)?;
        }
    }
    Ok(())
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

/// O par de antes de uma rodada já terminada, começada em `inicio`. O rclone
/// renomeia a lista anterior para `-old` ao terminar e para `-err` ao abortar, e
/// a data dela fica: vale a mais recente entre as de antes da rodada. Se a
/// tarefa informou sucesso, a lista sem sufixo é a nova, diga o relógio o que
/// disser.
fn par_de_antes(dir: &Path, sessao: &str, inicio: u64, sucesso: bool) -> Option<[PathBuf; 2]> {
    let fins: &[&str] = if sucesso {
        &["-old", "-err"]
    } else {
        &["", "-old", "-err"]
    };
    let do_lado = |lado: &str| {
        fins.iter()
            .filter_map(|fim| {
                let arquivo = lista(dir, sessao, lado, fim);
                let quando = std::fs::metadata(&arquivo).ok()?.modified().ok()?;
                let quando = quando.duration_since(std::time::UNIX_EPOCH).ok()?;
                (quando.as_millis() < u128::from(inicio)).then_some((quando, arquivo))
            })
            .max()
            .map(|(_, arquivo)| arquivo)
    };
    Some([do_lado(LADOS[0])?, do_lado(LADOS[1])?])
}

fn guardar_em(guarda: &Path, dir: &Path, mut registro: Registro) -> std::io::Result<()> {
    let _trava = trava();
    apagar_guarda(guarda)?;
    std::fs::create_dir_all(guarda)?;
    let mut candidatas = nomes_possiveis_da_sessao(&registro.nuvem, &registro.computador).to_vec();
    candidatas.dedup();
    for sessao in candidatas {
        if let Some(par) = par_vigente(dir, &sessao) {
            copiar_par(guarda, registro.sessoes.len(), par)?;
            registro.sessoes.push(sessao);
        }
    }
    gravar_registro(guarda, &registro)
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
        for lado in LADOS {
            let bytes = std::fs::read(copia(guarda, indice, lado))?;
            write_bytes(&lista(dir, sessao, lado, ""), &bytes)?;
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

/// Ver `completar_guarda`.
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
    if !registro.sessoes.is_empty() {
        registro.sessoes.clear();
        gravar_registro(guarda, &registro)?;
    }
    if registro.ressincroniza {
        return Ok(());
    }
    if let Some(par) = par_de_antes(dir, sessao, inicio, sucesso) {
        copiar_par(guarda, 0, par)?;
        registro.sessoes.push(sessao.to_string());
        gravar_registro(guarda, &registro)?;
    }
    Ok(())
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
        ressincroniza,
        sessoes: Vec::new(),
    };
    fora_do_executor(move || guardar_em(&guarda, &dir, registro))
        .await?
        .map_err(erro_de_disco)?;
    Ok(iniciada_em)
}

/// O resultado da rodada do par `alvo` vale: as listas passam a ser confiáveis e a
/// cópia sai, nesta ordem.
pub(crate) fn confirmar_listas(dados: &Path, id: &str, alvo: &(String, String)) {
    let marcada = {
        let _trava = trava();
        marcar_confiavel(&pasta_da_guarda(dados, id), alvo)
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

/// A cópia não serve mais. Se não der para apagá-la, a próxima rodada só parte de listas mais antigas.
pub(crate) fn descartar_guarda(dados: &Path, id: &str) {
    let _trava = trava();
    if let Err(erro) = apagar_guarda(&pasta_da_guarda(dados, id)) {
        eprintln!("listas: não foi possível apagar a cópia de {id}: {erro}");
    }
}

/// A tarefa terminou e o `status` dela traz o nome verdadeiro das listas. Se ele
/// não é o que o app deriva (contas `alias`, por exemplo), a cópia de antes da
/// rodada ficou sem elas: completa com as que o rclone pôs de lado. Precisa vir
/// antes de a tarefa ser dada como concluída.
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
    let guarda = pasta_da_guarda(&state.dir, &record.profile_id);
    let feito =
        fora_do_executor(move || completar_em(&guarda, record.started_at, sucesso, &listagem));
    if let Ok(Err(erro)) = feito.await {
        // A cópia segue sem as listas: a pasta pede a ressincronização.
        eprintln!("listas: não foi possível completar a cópia: {erro}");
    }
}

/// Se a rodada anterior da pasta não terminou de forma confiável, ou é de uma
/// versão que não fazia a cópia, devolve as listas ao estado de antes dela. Só com a vez e com o motor ligado.
///
/// `false` = não há de onde partir e a pasta ficou marcada para ressincronizar:
/// refaça o preparo. Quando a escolha é do usuário, o erro é o de pasta que
/// espera a ressincronização.
pub(super) async fn retomar_listas(
    state: &AppState,
    profile: &Profile,
    ressincroniza: bool,
) -> AppResult<bool> {
    let guarda = pasta_da_guarda(&state.dir, &profile.id);
    let lida = {
        let guarda = guarda.clone();
        fora_do_executor(move || ler_registro(&guarda)).await?
    };
    let Some(registro) = lida.map_err(erro_de_disco)? else {
        if !ressincroniza && profile.last_sync.is_some() {
            conferir_marca(state, profile, guarda).await?;
        }
        return Ok(true);
    };
    let do_par = registro.do_par(&profile.remote(), &profile.local_path);
    let primeira_vez = do_par && registro.ressincroniza;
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
            Ok(()) if tem_listas => {
                descartar_guarda(&state.dir, &profile.id);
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
    let espera_o_usuario = !primeira_vez && !ressincroniza;
    let marcou = marcar_para_ressincronizar(state, &profile.id, espera_o_usuario).await?;
    descartar_guarda(&state.dir, &profile.id);
    if ressincroniza {
        return Ok(true);
    }
    if marcou && espera_o_usuario {
        state
            .push_activity(
                "error",
                crate::idioma::texto("Falha na sincronização", "Sync failed"),
                texto_da_ressincronizacao(),
                Some(&profile.id),
            )
            .await;
        return Err(erro_ressincronizar_pendente());
    }
    Ok(false)
}

/// Sem a marca do par, a primeira rodada desta versão parte das `-old`.
async fn conferir_marca(state: &AppState, profile: &Profile, guarda: PathBuf) -> AppResult<()> {
    let (nuvem, computador) = (profile.remote(), profile.local_path.clone());
    let sessoes = nomes_possiveis_da_sessao(&nuvem, &computador);
    let marca = fora_do_executor(move || ler_marca(&guarda))
        .await?
        .map_err(erro_de_disco)?;
    if marca.is_some_and(|m| nomes_possiveis_da_sessao(&m.nuvem, &m.computador) == sessoes) {
        return Ok(());
    }
    let dir = pasta_das_listas(state).await.ok_or_else(erro_sem_pasta)?;
    tirar_travas_mortas(state, &dir, sessoes.to_vec())
        .await?
        .ok_or_else(erro_ainda_em_andamento)?;
    fora_do_executor(move || partir_das_anteriores(&dir, &nuvem, &computador))
        .await?
        .map_err(erro_de_disco)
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
async fn marcar_para_ressincronizar(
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
        confirmar_listas(&p.raiz, "p", &alvo);
        p.guardar(false, 1);
        assert!(ler_registro(&p.guarda).unwrap().is_some());
        confirmar_listas(&p.raiz, "p", &alvo);
        assert!(ler_registro(&p.guarda).unwrap().is_none());
        assert!(ler_marca(&p.guarda).unwrap().is_some());
        // Editada com cópia pendente: só a marca sai.
        p.guardar(false, 2);
        esquecer_marca(&p.raiz, "p");
        assert!(ler_marca(&p.guarda).unwrap().is_none());
        assert_eq!(p.registro().iniciada_em, 2);
        // Removida: não sobra nada.
        confirmar_listas(&p.raiz, "p", &alvo);
        descartar_guarda(&p.raiz, "p");
        esquecer_marca(&p.raiz, "p");
        assert!(!p.guarda.exists());
    }

    #[test]
    fn so_parte_das_anteriores_com_os_dois_lados() {
        let p = Pastas::novas("anteriores");
        p.escrever(SESSAO, "", "atual");
        partir_das_anteriores(&p.dir, NUVEM, LOCAL).unwrap();
        assert_eq!(p.ler(SESSAO, ""), dois("atual"));
        std::fs::write(lista(&p.dir, SESSAO, "path1", "-old"), "anterior").unwrap();
        partir_das_anteriores(&p.dir, NUVEM, LOCAL).unwrap();
        assert_eq!(p.ler(SESSAO, ""), dois("atual"));
        p.escrever(SESSAO, "-old", "anterior");
        for _ in 0..2 {
            partir_das_anteriores(&p.dir, NUVEM, LOCAL).unwrap();
            assert_eq!(p.ler(SESSAO, ""), dois("anterior"));
            assert_eq!(p.ler(SESSAO, "-old"), dois("anterior"));
        }
    }

    /// Lista de `fim` com data de `ms`.
    fn com_data(p: &Pastas, sessao: &str, fim: &str, ms: u64) {
        p.escrever(sessao, fim, fim);
        for lado in LADOS {
            let arquivo = std::fs::File::options()
                .write(true)
                .open(lista(&p.dir, sessao, lado, fim))
                .unwrap();
            let quando = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms);
            arquivo.set_modified(quando).unwrap();
        }
    }

    /// Como o rclone deixa as listas em cada fim, com a rodada começada em 5000.
    #[test]
    fn nome_desconhecido_usa_as_listas_que_o_rclone_pos_de_lado() {
        type Caso<'a> = (&'a str, &'a [(&'a str, u64)], bool, Option<&'a str>);
        let casos: [Caso; 6] = [
            ("nem mexeu", &[("", 4000), ("-old", 3000)], false, Some("")),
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
        ];
        for (caso, arquivos, sucesso, esperado) in casos {
            let p = Pastas::novas("aliases");
            p.guardar(false, 5000);
            for (fim, ms) in arquivos {
                com_data(&p, "outro..nome", fim, *ms);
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

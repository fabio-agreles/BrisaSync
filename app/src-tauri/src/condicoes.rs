//! Quando o app pode sincronizar sozinho: horário, bateria e rede limitada.
//!
//! Só o automático espera; o pedido da pessoa nunca passa por aqui, e uma rodada
//! em andamento não é parada porque a condição mudou. Na dúvida, libera: uma
//! leitura que falha, demora ou não existe não pode deixar as pastas paradas em
//! silêncio.

use crate::models::Settings;
use serde::Serialize;
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// Uma leitura do sistema vale por este tempo.
const VALIDADE_DA_LEITURA: Duration = Duration::from_secs(30);
/// Curto: quem pergunta é o agendador e a fila. Sem resposta, "não sei".
const PRAZO_DA_LEITURA: Duration = Duration::from_millis(500);
const MINUTOS_DO_DIA: u16 = 24 * 60;

/// Código da rodada automática que não começou por causa de uma destas condições.
/// Não é falha: a pasta fica guardada em `Condicoes::adiar` e roda ao liberar.
pub(crate) const FORA_DAS_CONDICOES: &str = "fora_das_condicoes";

/// O que falta para o automático voltar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Motivo {
    Horario,
    Bateria,
    Rede,
}

impl Motivo {
    /// Para a dica da bandeja.
    pub fn texto(self) -> &'static str {
        match self {
            Self::Horario => {
                crate::idioma::texto("esperando o horário", "waiting for the scheduled time")
            }
            Self::Bateria => crate::idioma::texto("esperando a tomada", "waiting for power"),
            Self::Rede => crate::idioma::texto("rede limitada", "metered network"),
        }
    }
}

/// Minutos desde a meia-noite, no relógio do computador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoraLocal(pub u16);

/// A bateria do computador (sem bateria, não há leitura).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bateria {
    /// Porcentagem, de 0 a 100.
    pub carga: u8,
    pub na_tomada: bool,
}

/// O automático pode começar uma rodada? `None` em qualquer leitura = não se sabe,
/// e isso libera. Um ajuste estragado no arquivo é ignorado.
pub fn liberado(
    cfg: &Settings,
    agora: Option<HoraLocal>,
    bateria: Option<Bateria>,
    rede: Option<bool>,
) -> Result<(), Motivo> {
    if let (Some((inicio, fim)), Some(HoraLocal(agora))) = (janela(cfg), agora) {
        let dentro = if inicio < fim {
            (inicio..fim).contains(&agora)
        } else {
            agora >= inicio || agora < fim
        };
        if !dentro {
            return Err(Motivo::Horario);
        }
    }
    if let (Some(limite), Some(bateria)) = (limite_da_bateria(cfg), bateria) {
        if !bateria.na_tomada && bateria.carga < limite {
            return Err(Motivo::Bateria);
        }
    }
    if cfg.pausar_em_rede_limitada && rede == Some(true) {
        return Err(Motivo::Rede);
    }
    Ok(())
}

/// Os dois horários, ou nenhum, e de um dia só.
pub fn janela_vale(inicio: Option<u16>, fim: Option<u16>) -> bool {
    match (inicio, fim) {
        (None, None) => true,
        (Some(inicio), Some(fim)) => inicio < MINUTOS_DO_DIA && fim < MINUTOS_DO_DIA,
        _ => false,
    }
}

pub fn limite_da_bateria_vale(limite: Option<u8>) -> bool {
    limite.is_none_or(|limite| (1..=100).contains(&limite))
}

/// O horário em vigor; início igual ao fim é o dia inteiro.
pub fn janela(cfg: &Settings) -> Option<(u16, u16)> {
    let janela = cfg.janela_inicio.zip(cfg.janela_fim)?;
    (janela_vale(Some(janela.0), Some(janela.1)) && janela.0 != janela.1).then_some(janela)
}

pub fn limite_da_bateria(cfg: &Settings) -> Option<u8> {
    cfg.pausar_na_bateria
        .filter(|limite| limite_da_bateria_vale(Some(*limite)))
}

/// As condições em vigor, para o relatório de suporte.
pub fn para_o_diagnostico(cfg: &Settings) -> String {
    let mut condicoes = Vec::new();
    if let Some((inicio, fim)) = janela(cfg) {
        let hora = |minuto: u16| format!("{:02}:{:02}", minuto / 60, minuto % 60);
        condicoes.push(format!("das {} às {}", hora(inicio), hora(fim)));
    }
    if let Some(limite) = limite_da_bateria(cfg) {
        condicoes.push(format!("na tomada ou com {limite}% de bateria"));
    }
    if cfg.pausar_em_rede_limitada {
        condicoes.push("fora de rede limitada".to_string());
    }
    if condicoes.is_empty() {
        return "sem condições".to_string();
    }
    condicoes.join(", ")
}

// ------------------------------------------------------------------ leituras ---

#[derive(Clone, Copy)]
struct Tempos {
    /// Até quando uma resposta dispensa outra leitura.
    validade: Duration,
    /// Até quando ela ainda serve, se a leitura seguinte não chega.
    conhecida: Duration,
    /// Quanto quem pergunta espera.
    prazo: Duration,
}

const TEMPOS: Tempos = Tempos {
    validade: VALIDADE_DA_LEITURA,
    conhecida: Duration::from_secs(2 * 60),
    prazo: PRAZO_DA_LEITURA,
};

/// A última resposta e quando veio; `None` = ainda não perguntou.
type Lida<T> = Option<(Instant, Option<T>)>;

/// Uma pergunta ao sistema, feita numa thread própria: `/sys` e o D-Bus podem não
/// responder. Uma leitura por vez, mesmo travada, e a resposta fica guardada.
struct Leitura<T> {
    tempos: Tempos,
    ler: Arc<dyn Fn() -> Option<T> + Send + Sync>,
    lida: Arc<watch::Sender<Lida<T>>>,
    lendo: Arc<AtomicBool>,
    /// Quando alguém esperou o prazo inteiro à toa: até a próxima validade ninguém
    /// espera de novo.
    desistiu: Mutex<Option<Instant>>,
}

impl<T: Copy + Send + Sync + 'static> Leitura<T> {
    fn nova(ler: impl Fn() -> Option<T> + Send + Sync + 'static) -> Self {
        Self::com_tempos(TEMPOS, ler)
    }

    fn com_tempos(tempos: Tempos, ler: impl Fn() -> Option<T> + Send + Sync + 'static) -> Self {
        Self {
            tempos,
            ler: Arc::new(ler),
            lida: Arc::new(watch::Sender::new(None)),
            lendo: Arc::default(),
            desistiu: Mutex::default(),
        }
    }

    async fn valor(&self) -> Option<T> {
        let nova = |lida: &Lida<T>| {
            lida.is_some_and(|(quando, _)| quando.elapsed() < self.tempos.validade)
        };
        let mut leitor = self.lida.subscribe();
        if !nova(&leitor.borrow()) && !self.lendo.swap(true, Ordering::SeqCst) {
            let (ler, lida, lendo) = (self.ler.clone(), self.lida.clone(), self.lendo.clone());
            let leitura = std::thread::Builder::new().spawn(move || {
                let valor = ler();
                lida.send_replace(Some((Instant::now(), valor)));
                lendo.store(false, Ordering::SeqCst);
            });
            if leitura.is_err() {
                self.lendo.store(false, Ordering::SeqCst);
            }
        }
        let desistiu = *travar(&self.desistiu);
        if desistiu.is_none_or(|quando| quando.elapsed() >= self.tempos.validade) {
            let espera = tokio::time::timeout(self.tempos.prazo, leitor.wait_for(nova)).await;
            if let Ok(Ok(lida)) = espera {
                return lida.and_then(|(_, valor)| valor);
            }
            *travar(&self.desistiu) = Some(Instant::now());
        }
        // A resposta nova não chegou: a última ainda serve por um tempo, para uma
        // leitura lenta não abrir a condição a cada vencimento. Depois, "não sei".
        let ultima = *self.lida.borrow();
        ultima
            .filter(|(quando, _)| quando.elapsed() < self.tempos.conhecida)
            .and_then(|(_, valor)| valor)
    }
}

/// O que a tela mostra: por que o automático espera e quais pastas esperam (`None` =
/// todas).
type Espera = (Option<Motivo>, Option<Vec<String>>);

/// As leituras do sistema, por que o automático espera agora e as pastas que
/// deixaram de rodar por isso.
pub struct Condicoes {
    bateria: Leitura<Bateria>,
    rede: Leitura<bool>,
    espera: Mutex<Espera>,
    adiadas: Mutex<HashMap<String, bool>>,
    /// Automáticas preparando ou na fila; `true` = a pessoa também pediu.
    a_caminho: Mutex<HashMap<String, bool>>,
}

/// Uma rodada automática a caminho; sair de escopo a esquece.
pub struct ACaminho<'a>(&'a Condicoes, String);

impl Drop for ACaminho<'_> {
    fn drop(&mut self) {
        travar(&self.0.a_caminho).remove(&self.1);
    }
}

impl Default for Condicoes {
    fn default() -> Self {
        Self {
            bateria: Leitura::nova(ler_bateria),
            rede: Leitura::nova(ler_rede_limitada),
            espera: Mutex::default(),
            adiadas: Mutex::default(),
            a_caminho: Mutex::default(),
        }
    }
}

fn travar<T>(trava: &Mutex<T>) -> MutexGuard<'_, T> {
    trava.lock().unwrap_or_else(|e| e.into_inner())
}

impl Condicoes {
    /// Por que o automático não pode começar agora. Só lê o que os ajustes pedem;
    /// pode esperar `PRAZO_DA_LEITURA`, então nunca com uma trava na mão.
    pub async fn avaliar(&self, cfg: &Settings) -> Option<Motivo> {
        let agora = janela(cfg)
            .and_then(|_| crate::volume::minuto_local_em((crate::models::now_ms() / 1000) as i64))
            .map(HoraLocal);
        if let Err(motivo) = liberado(cfg, agora, None, None) {
            return Some(motivo);
        }
        let bateria = match limite_da_bateria(cfg) {
            Some(_) => self.bateria.valor().await,
            None => None,
        };
        let rede = match cfg.pausar_em_rede_limitada {
            true => self.rede.valor().await,
            false => None,
        };
        liberado(cfg, agora, bateria, rede).err()
    }

    /// O sistema sabe dizer se a rede é limitada?
    pub async fn sabe_da_rede(&self) -> bool {
        self.rede.valor().await.is_some()
    }

    /// O que a tela mostra, visto pelo agendador no último tique.
    pub fn espera(&self) -> Espera {
        travar(&self.espera).clone()
    }

    /// Por que todas as pastas esperam.
    pub fn motivo_geral(&self) -> Option<Motivo> {
        match &*travar(&self.espera) {
            (motivo, None) => *motivo,
            _ => None,
        }
    }

    /// `so_estas` = com o automático desligado, só as adiadas esperam. `true` = mudou.
    pub fn mostrar(&self, motivo: Option<Motivo>, so_estas: Option<Vec<String>>) -> bool {
        let nova = (motivo, so_estas.filter(|_| motivo.is_some()));
        let mut espera = travar(&self.espera);
        let mudou = *espera != nova;
        *espera = nova;
        mudou
    }

    pub fn a_caminho(&self, id: &str) -> ACaminho<'_> {
        travar(&self.a_caminho).insert(id.to_string(), false);
        ACaminho(self, id.to_string())
    }

    /// A pessoa pediu a pasta que já ia rodar sozinha: essa rodada não espera mais.
    pub fn pedir(&self, id: &str) {
        if let Some(pedida) = travar(&self.a_caminho).get_mut(id) {
            *pedida = true;
        }
    }

    pub fn pedida(&self, id: &str) -> bool {
        travar(&self.a_caminho).get(id) == Some(&true)
    }

    /// Guarda a pasta cuja rodada não pôde começar, para o agendador pedi-la ao
    /// liberar. `segue_o_automatico`: só com a sincronização automática ligada.
    pub fn adiar(&self, id: &str, segue_o_automatico: bool) {
        let mut adiadas = travar(&self.adiadas);
        let segue = adiadas.entry(id.to_string()).or_insert(true);
        *segue = *segue && segue_o_automatico;
    }

    /// Uma rodada da pasta começou: leva o que a adiada levaria.
    pub fn comecou(&self, id: &str) {
        travar(&self.adiadas).remove(id);
    }

    pub fn adiadas(&self) -> Vec<String> {
        let mut ids: Vec<String> = travar(&self.adiadas).keys().cloned().collect();
        ids.sort();
        ids
    }

    pub fn ha_adiadas(&self) -> bool {
        !travar(&self.adiadas).is_empty()
    }

    pub fn tomar_adiadas(&self) -> Vec<String> {
        travar(&self.adiadas).drain().map(|(id, _)| id).collect()
    }

    /// A sincronização automática foi desligada: sobram as que não dependem dela.
    pub fn esquecer_as_do_automatico(&self) {
        travar(&self.adiadas).retain(|_, segue| !*segue);
    }

    #[cfg(test)]
    pub(crate) fn com_bateria(ler: impl Fn() -> Option<Bateria> + Send + Sync + 'static) -> Self {
        Self {
            bateria: Leitura::nova(ler),
            ..Self::default()
        }
    }

    /// Leituras fixas, que não vencem.
    #[cfg(test)]
    pub(crate) fn fixar(&self, bateria: Option<Bateria>, rede: Option<bool>) {
        let sempre = Instant::now() + Duration::from_secs(3600);
        self.bateria.lida.send_replace(Some((sempre, bateria)));
        self.rede.lida.send_replace(Some((sempre, rede)));
    }
}

#[cfg(target_os = "linux")]
fn ler_bateria() -> Option<Bateria> {
    ler_energia(Path::new("/sys/class/power_supply"))
}

/// A bateria do computador, das que o kernel lista em `dir`.
#[cfg(target_os = "linux")]
fn ler_energia(dir: &Path) -> Option<Bateria> {
    let (mut externa, mut carregando, mut gastando, mut parada) = (false, false, false, false);
    let mut fora_da_tomada = false;
    // Carga e tamanho de cada bateria; o tamanho em energia e em corrente.
    let mut cargas: Vec<(f64, Option<f64>, Option<f64>)> = Vec::new();
    for aparelho in std::fs::read_dir(dir).ok()?.flatten() {
        let campo = |nome: &str| {
            let texto = std::fs::read_to_string(aparelho.path().join(nome)).ok()?;
            Some(texto.trim().to_string())
        };
        let numero = |nome: &str| campo(nome)?.parse::<f64>().ok().filter(|n| *n >= 0.0);
        // Bateria de mouse, teclado, fone.
        if campo("scope").as_deref() == Some("Device") {
            continue;
        }
        match campo("type").as_deref() {
            Some("Mains" | "USB") => match numero("online") {
                Some(ligada) if ligada > 0.0 => externa = true,
                Some(_) => fora_da_tomada = true,
                None => {}
            },
            Some("Battery") if campo("present").as_deref() != Some("0") => {
                match campo("status").as_deref() {
                    Some("Charging") => carregando = true,
                    Some("Discharging") => gastando = true,
                    Some("Full" | "Not charging") => parada = true,
                    _ => {}
                }
                if let Some(carga) = numero("capacity").filter(|carga| *carga <= 100.0) {
                    let tamanho = |nome: &str| numero(nome).filter(|n| *n > 0.0);
                    cargas.push((carga, tamanho("energy_full"), tamanho("charge_full")));
                }
            }
            _ => {}
        }
    }
    // Com duas baterias, a que espera a vez diz "Not charging" enquanto a outra
    // gasta: parada só quer dizer tomada se nenhuma estiver gastando.
    let na_tomada = externa || carregando || (parada && !gastando);
    if cargas.is_empty() || (!na_tomada && !gastando && !fora_da_tomada) {
        return None;
    }
    let pesos: Vec<f64> = cargas
        .iter()
        .map(|(_, energia, _)| *energia)
        .collect::<Option<_>>()
        .or_else(|| cargas.iter().map(|(_, _, corrente)| *corrente).collect())
        .unwrap_or_else(|| vec![1.0; cargas.len()]);
    let soma: f64 = cargas.iter().zip(&pesos).map(|(c, peso)| c.0 * peso).sum();
    Some(Bateria {
        carga: (soma / pesos.iter().sum::<f64>()).round() as u8,
        na_tomada,
    })
}

#[cfg(windows)]
fn ler_bateria() -> Option<Bateria> {
    /// `SYSTEM_POWER_STATUS`.
    #[repr(C)]
    #[derive(Default)]
    struct Energia {
        tomada: u8,
        bateria: u8,
        carga: u8,
        economia: u8,
        segundos_restantes: u32,
        segundos_cheia: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemPowerStatus(saida: *mut Energia) -> i32;
    }
    let mut energia = Energia::default();
    // SAFETY: ponteiro de variável viva, do tamanho que a função preenche.
    let leu = unsafe { GetSystemPowerStatus(&mut energia) != 0 };
    leu.then(|| do_windows(energia.tomada, energia.bateria, energia.carga))?
}

/// Os três primeiros campos de `SYSTEM_POWER_STATUS`; 255 = desconhecido.
#[cfg(any(windows, test))]
fn do_windows(tomada: u8, bateria: u8, carga: u8) -> Option<Bateria> {
    const CARREGANDO: u8 = 8;
    const SEM_BATERIA: u8 = 128;
    if tomada > 1 || bateria & SEM_BATERIA != 0 || carga > 100 {
        return None;
    }
    Some(Bateria {
        carga,
        na_tomada: tomada == 1 || bateria & CARREGANDO != 0,
    })
}

#[cfg(not(any(windows, target_os = "linux")))]
fn ler_bateria() -> Option<Bateria> {
    None
}

/// Pelo portal, que responde também dentro do Flatpak. A conexão fica aberta entre
/// as leituras; se cair, a leitura seguinte abre outra.
#[cfg(target_os = "linux")]
fn ler_rede_limitada() -> Option<bool> {
    use zbus::blocking::{connection::Builder, Connection};
    static CONEXAO: Mutex<Option<Connection>> = Mutex::new(None);
    const PRAZO_DO_PORTAL: Duration = Duration::from_secs(5);

    let mut guardada = travar(&CONEXAO);
    let conexao = match guardada.take() {
        Some(conexao) => conexao,
        None => Builder::session()
            .ok()?
            .method_timeout(PRAZO_DO_PORTAL)
            .build()
            .ok()?,
    };
    let resposta = conexao.call_method(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.portal.NetworkMonitor"),
        "GetMetered",
        &(),
    );
    // Um erro do portal (não tem a pergunta) não é da conexão.
    if matches!(resposta, Ok(_) | Err(zbus::Error::MethodError(..))) {
        *guardada = Some(conexao);
    }
    resposta.ok()?.body().deserialize().ok()
}

/// No Windows a resposta exigiria o WinRT, que ainda não está no app.
#[cfg(not(target_os = "linux"))]
fn ler_rede_limitada() -> Option<bool> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn das(inicio: u16, fim: u16) -> Settings {
        Settings {
            janela_inicio: Some(inicio),
            janela_fim: Some(fim),
            ..Settings::default()
        }
    }

    fn na_hora(cfg: &Settings, hora: u16, minuto: u16) -> bool {
        liberado(cfg, Some(HoraLocal(hora * 60 + minuto)), None, None).is_ok()
    }

    #[test]
    fn desligado_por_padrao_nada_barra() {
        let baixa = Some(Bateria {
            carga: 0,
            na_tomada: false,
        });
        for minuto in 0..1440 {
            let agora = Some(HoraLocal(minuto));
            assert_eq!(
                liberado(&Settings::default(), agora, baixa, Some(true)),
                Ok(())
            );
        }
        // Os ajustes da 1.2.1 não têm os campos.
        let antigo: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(antigo.janela_inicio, None);
        assert_eq!(antigo.pausar_na_bateria, None);
        assert!(!antigo.pausar_em_rede_limitada);
    }

    /// Um número absurdo no arquivo não derruba os outros ajustes nem barra nada.
    #[test]
    fn valor_que_nao_cabe_e_ignorado_sem_perder_os_ajustes() {
        let lido: Settings = serde_json::from_str(
            r#"{"theme":"dark","janelaInicio":70000,"janelaFim":-1,"pausarNaBateria":"x"}"#,
        )
        .unwrap();
        assert_eq!(lido.theme, "dark");
        assert_eq!((janela(&lido), limite_da_bateria(&lido)), (None, None));
        assert!(!janela_vale(lido.janela_inicio, lido.janela_fim));
        assert!(!limite_da_bateria_vale(lido.pausar_na_bateria));
    }

    #[test]
    fn horario_do_dia_e_o_que_atravessa_a_meia_noite() {
        let dia = das(8 * 60, 18 * 60);
        for (hora, minuto, livre) in [(7, 59, false), (8, 0, true), (17, 59, true), (18, 0, false)]
        {
            assert_eq!(na_hora(&dia, hora, minuto), livre, "{hora}:{minuto}");
        }
        let noite = das(22 * 60, 6 * 60);
        for (hora, minuto, livre) in [
            (21, 59, false),
            (22, 0, true),
            (23, 59, true),
            (0, 0, true),
            (5, 59, true),
            (6, 0, false),
            (12, 0, false),
        ] {
            assert_eq!(na_hora(&noite, hora, minuto), livre, "{hora}:{minuto}");
        }
        assert_eq!(
            liberado(&noite, Some(HoraLocal(720)), None, None),
            Err(Motivo::Horario)
        );
    }

    #[test]
    fn horario_igual_incompleto_ou_estragado_libera_sempre() {
        for (inicio, fim) in [
            (Some(480), Some(480)),
            (Some(0), Some(0)),
            (Some(480), None),
            (None, Some(480)),
            (Some(1440), Some(60)),
            (Some(60), Some(u16::MAX)),
        ] {
            let cfg = Settings {
                janela_inicio: inicio,
                janela_fim: fim,
                ..Settings::default()
            };
            for hora in 0..24 {
                assert!(na_hora(&cfg, hora, 30), "{inicio:?}–{fim:?} {hora}h");
            }
        }
        // Sem saber as horas.
        assert!(liberado(&das(60, 120), None, None, None).is_ok());
    }

    #[test]
    fn bateria_so_barra_fora_da_tomada_e_abaixo_do_limite() {
        let cfg = |limite| Settings {
            pausar_na_bateria: Some(limite),
            ..Settings::default()
        };
        let com = |limite, carga, na_tomada| {
            liberado(&cfg(limite), None, Some(Bateria { carga, na_tomada }), None)
        };
        assert_eq!(com(30, 29, false), Err(Motivo::Bateria));
        assert_eq!(com(30, 30, false), Ok(()));
        assert_eq!(com(30, 1, true), Ok(()));
        assert_eq!(liberado(&cfg(30), None, None, None), Ok(()));
        // Estragado no arquivo.
        assert_eq!(com(0, 0, false), Ok(()));
        assert_eq!(com(101, 50, false), Ok(()));
    }

    #[test]
    fn rede_so_barra_quando_o_sistema_diz_que_e_limitada() {
        let cfg = Settings {
            pausar_em_rede_limitada: true,
            ..Settings::default()
        };
        assert_eq!(liberado(&cfg, None, None, Some(true)), Err(Motivo::Rede));
        assert_eq!(liberado(&cfg, None, None, Some(false)), Ok(()));
        assert_eq!(liberado(&cfg, None, None, None), Ok(()));
    }

    #[test]
    fn relatorio_diz_as_condicoes_em_vigor() {
        assert_eq!(para_o_diagnostico(&Settings::default()), "sem condições");
        let cfg = Settings {
            pausar_na_bateria: Some(30),
            pausar_em_rede_limitada: true,
            ..das(1325, 360)
        };
        assert_eq!(
            para_o_diagnostico(&cfg),
            "das 22:05 às 06:00, na tomada ou com 30% de bateria, fora de rede limitada"
        );
    }

    #[test]
    fn valores_recusados_ao_gravar() {
        assert!(janela_vale(None, None));
        assert!(janela_vale(Some(0), Some(1439)));
        assert!(janela_vale(Some(60), Some(60)));
        for (inicio, fim) in [
            (Some(1440), Some(0)),
            (Some(0), Some(1440)),
            (Some(0), None),
            (None, Some(0)),
        ] {
            assert!(!janela_vale(inicio, fim), "{inicio:?}–{fim:?}");
        }
        assert!(limite_da_bateria_vale(None));
        assert!(limite_da_bateria_vale(Some(1)) && limite_da_bateria_vale(Some(100)));
        assert!(!limite_da_bateria_vale(Some(0)) && !limite_da_bateria_vale(Some(101)));
    }

    #[cfg(target_os = "linux")]
    /// Monta uma `/sys/class/power_supply` com os aparelhos dados.
    fn energia(nome: &str, aparelhos: &[&[(&str, &str)]]) -> Option<Bateria> {
        let dir = std::env::temp_dir().join(format!("brisasync-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (n, campos) in aparelhos.iter().enumerate() {
            let aparelho = dir.join(format!("AP{n}"));
            std::fs::create_dir_all(&aparelho).unwrap();
            for (campo, valor) in *campos {
                std::fs::write(aparelho.join(campo), format!("{valor}\n")).unwrap();
            }
        }
        let lida = ler_energia(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        lida
    }

    #[cfg(target_os = "linux")]
    const FORA: &[(&str, &str)] = &[("type", "Mains"), ("online", "0")];
    #[cfg(target_os = "linux")]
    const LIGADA: &[(&str, &str)] = &[("type", "Mains"), ("online", "1")];

    #[cfg(target_os = "linux")]
    fn bateria<'a>(carga: &'a str, estado: &'a str) -> [(&'a str, &'a str); 3] {
        [("type", "Battery"), ("capacity", carga), ("status", estado)]
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn energia_do_notebook() {
        let lida = |carga, na_tomada| Some(Bateria { carga, na_tomada });
        let gasta = bateria("42", "Discharging");
        assert_eq!(energia("gasta", &[FORA, &gasta]), lida(42, false));
        assert_eq!(energia("sem-mains", &[&gasta]), lida(42, false));
        assert_eq!(energia("ligada", &[LIGADA, &gasta]), lida(42, true));
        let usb: &[(&str, &str)] = &[("type", "USB"), ("online", "1")];
        assert_eq!(energia("usb", &[FORA, usb, &gasta]), lida(42, true));
        for estado in ["Charging", "Full", "Not charging"] {
            let parada = bateria("42", estado);
            assert_eq!(energia("estado", &[&parada]), lida(42, true), "{estado}");
        }
        // "Unknown": só com a tomada dizendo que está fora.
        let duvida = bateria("42", "Unknown");
        assert_eq!(energia("duvida", &[&duvida]), None);
        assert_eq!(energia("duvida2", &[FORA, &duvida]), lida(42, false));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn energia_sem_bateria_ou_de_outro_aparelho_nao_conta() {
        assert_eq!(energia("nada", &[]), None);
        assert_eq!(ler_energia(Path::new("/nao/existe")), None);
        assert_eq!(energia("mesa", &[FORA]), None);
        let mouse: &[(&str, &str)] = &[
            ("type", "Battery"),
            ("scope", "Device"),
            ("capacity", "3"),
            ("status", "Discharging"),
        ];
        assert_eq!(energia("mouse", &[mouse]), None);
        let nobreak: &[(&str, &str)] = &[
            ("type", "UPS"),
            ("capacity", "3"),
            ("status", "Discharging"),
        ];
        assert_eq!(energia("nobreak", &[nobreak]), None);
        let boa = bateria("80", "Discharging");
        let certa = Some(Bateria {
            carga: 80,
            na_tomada: false,
        });
        assert_eq!(energia("com-mouse", &[mouse, &boa]), certa);
        // Sem carga legível, ou retirada.
        assert_eq!(energia("ilegivel", &[&bateria("??", "Discharging")]), None);
        let mut fora = boa.to_vec();
        fora.push(("present", "0"));
        assert_eq!(energia("retirada", &[&fora]), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn varias_baterias_pesam_pela_capacidade() {
        let com = |carga, cheia| {
            let mut campos = bateria(carga, "Discharging").to_vec();
            campos.push(("energy_full", cheia));
            campos
        };
        let grande = com("10", "90000000");
        let pequena = com("90", "10000000");
        let lida = energia("duas", &[FORA, &grande, &pequena]).unwrap();
        assert_eq!((lida.carga, lida.na_tomada), (18, false));
        // Sem a capacidade de uma delas, média simples.
        let sem = bateria("90", "Discharging");
        assert_eq!(energia("duas2", &[&grande, &sem]).unwrap().carga, 50);
        // Uma gasta por vez: a parada não quer dizer tomada.
        let parada = bateria("100", "Not charging");
        let gasta = bateria("20", "Discharging");
        let lida = energia("reveza", &[FORA, &gasta, &parada]).unwrap();
        assert_eq!((lida.carga, lida.na_tomada), (60, false));
    }

    #[test]
    fn energia_do_windows() {
        let lida = |carga, na_tomada| Some(Bateria { carga, na_tomada });
        assert_eq!(do_windows(0, 0, 40), lida(40, false));
        assert_eq!(do_windows(0, 4, 3), lida(3, false));
        assert_eq!(do_windows(1, 0, 40), lida(40, true));
        assert_eq!(do_windows(0, 8, 40), lida(40, true));
        // Desconhecido em qualquer campo, ou sem bateria.
        for (tomada, bateria, carga) in [(255, 0, 40), (0, 255, 40), (0, 0, 255), (0, 128, 40)] {
            assert_eq!(do_windows(tomada, bateria, carga), None);
        }
    }

    #[tokio::test]
    async fn leitura_e_guardada_e_nao_se_repete_a_cada_pergunta() {
        let vezes = Arc::new(AtomicUsize::new(0));
        let conta = vezes.clone();
        let leitura = Leitura::nova(move || {
            conta.fetch_add(1, Ordering::SeqCst);
            Some(7)
        });
        for _ in 0..50 {
            assert_eq!(leitura.valor().await, Some(7));
        }
        assert_eq!(vezes.load(Ordering::SeqCst), 1);
    }

    /// A que não responde vale "não sei", sem segurar quem pergunta de novo nem
    /// abrir outra leitura por cima.
    #[tokio::test]
    async fn leitura_que_trava_libera_e_nao_acumula() {
        let vezes = Arc::new(AtomicUsize::new(0));
        let conta = vezes.clone();
        let leitura = Leitura::nova(move || {
            conta.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(PRAZO_DA_LEITURA * 2);
            Some(7)
        });
        let inicio = Instant::now();
        assert_eq!(leitura.valor().await, None);
        for _ in 0..20 {
            assert_eq!(leitura.valor().await, None);
        }
        assert!(inicio.elapsed() < PRAZO_DA_LEITURA * 2);
        assert_eq!(vezes.load(Ordering::SeqCst), 1);
        // A resposta atrasada passa a valer.
        tokio::time::sleep(PRAZO_DA_LEITURA * 2).await;
        assert_eq!(leitura.valor().await, Some(7));
    }

    /// Uma leitura sempre mais lenta que o prazo não abre a condição a cada vez que
    /// vence: vale a última resposta, até ela ficar velha demais.
    #[tokio::test]
    async fn enquanto_a_leitura_nova_nao_chega_vale_a_ultima() {
        let ms = Duration::from_millis;
        let tempos = Tempos {
            validade: ms(100),
            conhecida: ms(1500),
            prazo: ms(40),
        };
        let travar = Arc::new(AtomicBool::new(false));
        let travada = travar.clone();
        let leitura = Leitura::com_tempos(tempos, move || {
            let espera = if travada.load(Ordering::SeqCst) {
                ms(4000)
            } else {
                ms(120)
            };
            std::thread::sleep(espera);
            Some(7)
        });
        assert_eq!(leitura.valor().await, None, "ainda não há resposta");
        tokio::time::sleep(ms(150)).await;
        let inicio = Instant::now();
        while inicio.elapsed() < ms(900) {
            assert_eq!(leitura.valor().await, Some(7), "piscou");
            tokio::time::sleep(ms(10)).await;
        }
        // Não responde mais: depois do tempo da última conhecida, libera.
        travar.store(true, Ordering::SeqCst);
        tokio::time::sleep(ms(1000)).await;
        assert_eq!(leitura.valor().await, Some(7));
        tokio::time::sleep(ms(1000)).await;
        assert_eq!(leitura.valor().await, None);
    }

    /// Com o automático desligado, só as novas tentativas adiadas esperam: a tela as
    /// nomeia, e a bandeja, que fala de todas, não diz nada.
    #[test]
    fn espera_de_todas_ou_so_das_adiadas() {
        let condicoes = Condicoes::default();
        assert!(!condicoes.mostrar(None, None));
        assert!(condicoes.mostrar(Some(Motivo::Rede), None));
        assert!(!condicoes.mostrar(Some(Motivo::Rede), None));
        assert_eq!(condicoes.motivo_geral(), Some(Motivo::Rede));
        condicoes.adiar("b", false);
        condicoes.adiar("a", false);
        assert_eq!(condicoes.adiadas(), ["a", "b"]);
        assert!(condicoes.mostrar(Some(Motivo::Rede), Some(condicoes.adiadas())));
        assert!(!condicoes.mostrar(Some(Motivo::Rede), Some(condicoes.adiadas())));
        assert_eq!(condicoes.motivo_geral(), None);
        let so_estas = Some(vec!["a".to_string(), "b".to_string()]);
        assert_eq!(condicoes.espera(), (Some(Motivo::Rede), so_estas));
    }

    #[tokio::test]
    async fn so_le_o_que_os_ajustes_pedem() {
        let condicoes = Condicoes::default();
        condicoes.fixar(
            Some(Bateria {
                carga: 5,
                na_tomada: false,
            }),
            Some(true),
        );
        let mut cfg = Settings::default();
        assert_eq!(condicoes.avaliar(&cfg).await, None);
        cfg.pausar_em_rede_limitada = true;
        assert_eq!(condicoes.avaliar(&cfg).await, Some(Motivo::Rede));
        cfg.pausar_na_bateria = Some(20);
        assert_eq!(condicoes.avaliar(&cfg).await, Some(Motivo::Bateria));
        condicoes.fixar(None, None);
        assert_eq!(condicoes.avaliar(&cfg).await, None);
    }

    /// Com um portal de mentira num barramento próprio (este teste, refeito dentro
    /// do `dbus-run-session`): a resposta dele, a conexão que cai e volta, e a falta
    /// do portal ou do barramento.
    #[cfg(target_os = "linux")]
    #[test]
    fn portal_diz_se_a_rede_e_limitada() {
        const VARIAVEL: &str = "BRISASYNC_TESTE_DO_PORTAL";
        struct Portal(bool);
        #[zbus::interface(name = "org.freedesktop.portal.NetworkMonitor")]
        impl Portal {
            fn get_metered(&self) -> bool {
                self.0
            }
        }
        let servir = |limitada| {
            zbus::blocking::connection::Builder::session()
                .unwrap()
                .name("org.freedesktop.portal.Desktop")
                .unwrap()
                .serve_at("/org/freedesktop/portal/desktop", Portal(limitada))
                .unwrap()
                .build()
                .unwrap()
        };
        if std::env::var_os(VARIAVEL).is_some() {
            assert_eq!(ler_rede_limitada(), None, "sem portal");
            for limitada in [true, false] {
                let portal = servir(limitada);
                for _ in 0..3 {
                    assert_eq!(ler_rede_limitada(), Some(limitada));
                }
                portal.close().unwrap();
                assert_eq!(ler_rede_limitada(), None, "o portal saiu");
            }
            return;
        }
        // Um barramento sem os serviços instalados, que subiriam o portal real.
        let config =
            std::env::temp_dir().join(format!("brisasync-dbus-{}.conf", std::process::id()));
        let regras = r#"<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen>
            <policy context="default"><allow send_destination="*" eavesdrop="true"/>
            <allow eavesdrop="true"/><allow own="*"/></policy></busconfig>"#;
        std::fs::write(&config, regras).unwrap();
        let saida = std::process::Command::new("dbus-run-session")
            .arg("--config-file")
            .arg(&config)
            .arg("--")
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "condicoes::tests::portal_diz_se_a_rede_e_limitada",
            ])
            .env(VARIAVEL, "1")
            .output();
        let _ = std::fs::remove_file(&config);
        let Ok(saida) = saida else {
            eprintln!("dbus-run-session não encontrado: teste pulado");
            return;
        };
        let texto = String::from_utf8_lossy(&saida.stdout).into_owned();
        assert!(saida.status.success(), "{texto}");
        assert!(texto.contains("1 passed"), "{texto}");
    }

    /// O horário acompanha o relógio do computador agora, também depois de uma
    /// mudança de fuso ou de horário de verão: nada fica guardado.
    #[cfg(unix)]
    #[test]
    fn a_hora_e_a_do_fuso_do_computador() {
        const VARIAVEL: &str = "BRISASYNC_TESTE_DA_HORA";
        if let Ok(casos) = std::env::var(VARIAVEL) {
            for caso in casos.split(',') {
                let (segundos, esperado) = caso.split_once('=').unwrap();
                let lido = crate::volume::minuto_local_em(segundos.parse().unwrap());
                assert_eq!(lido, Some(esperado.parse().unwrap()), "{segundos}");
            }
            return;
        }
        // 1798081200 = 2026-12-24T03:00Z. Nova York sai do horário de verão em
        // 2026-11-01, às 06:00Z: 01:59 é seguida de 01:00.
        for (fuso, lista) in [
            ("BRT3", "1798081199=1439,1798081200=0"),
            ("UTC0", "1798081200=180"),
            ("IST-5:30", "1798081200=510"),
            (
                "EST5EDT,M3.2.0,M11.1.0",
                "1793512799=119,1793512800=60,1793516400=120",
            ),
        ] {
            let saida = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "condicoes::tests::a_hora_e_a_do_fuso_do_computador",
                ])
                .env("TZ", fuso)
                .env(VARIAVEL, lista)
                .output()
                .unwrap();
            let texto = String::from_utf8_lossy(&saida.stdout).into_owned();
            assert!(saida.status.success(), "{fuso}: {texto}");
            assert!(texto.contains("1 passed"), "{fuso}: {texto}");
        }
    }
}

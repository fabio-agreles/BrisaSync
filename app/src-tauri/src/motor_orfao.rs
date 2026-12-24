//! O motor que sobrou de uma execução anterior.
//!
//! Morto o app (falta de memória, travamento), o rclone que ele iniciou pode
//! seguir copiando por mais um tempo e gravar por cima do que a pessoa editou
//! depois de reabrir. Cada motor fica anotado em disco, com o app que o iniciou.
//! Antes de subir outro (e portanto antes de qualquer rodada ou devolução), o
//! anterior é encerrado e o app espera ele sair.
//!
//! Só é encerrado o processo que com certeza é aquele: mesmo pid, mesmo início e
//! programa de mesmo nome, de um app que já não existe. Na dúvida ninguém é morto:
//! o motor novo sobe assim mesmo, e só o backup espera (`Rclone::sem_motor_anterior`).
//! Nada daqui impede o motor de subir, nem um disco cheio.

use crate::error::AppError;
use serde::{Deserialize, Serialize};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Código do erro de quem não pôde começar por causa do motor anterior.
pub(crate) const MOTOR_ANTERIOR: &str = "motor_anterior";

/// Quanto o motor tem para sair sozinho e, depois, para sumir.
const PRAZO_PARA_SAIR: Duration = Duration::from_secs(3);
/// Entre uma tentativa de encerrar e outra: enquanto ela dura, o app todo espera.
const ENTRE_TENTATIVAS: Duration = Duration::from_secs(60);
const PRAZO_PARA_SUMIR: Duration = Duration::from_secs(5);

/// Um processo, de modo que outro com o mesmo pid não passe por ele.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Processo {
    pid: u32,
    /// Quando começou, no formato do sistema.
    inicio: String,
    programa: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Registro {
    motor: Processo,
    app: Processo,
}

/// `motor.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Arquivo {
    /// O motor em uso, ou o que sobrou da última execução.
    motor: Option<Registro>,
    /// Os de antes dele que talvez ainda estejam vivos.
    anteriores: Vec<Registro>,
}

/// O que deu para saber de um processo que existe.
#[derive(Debug, Default, PartialEq)]
struct Visto {
    inicio: Option<String>,
    /// Caminho do programa ou, sem ele, só o nome.
    programa: Option<String>,
}

/// O que o sistema diz de um pid.
#[derive(Debug, PartialEq)]
enum Exame {
    /// Não existe, ou já terminou.
    Morto,
    Existe(Visto),
}

#[derive(Debug, PartialEq)]
enum Presenca {
    Saiu,
    EstaLa,
    Incerta,
}

/// O nome do programa, sem a pasta: a de uma AppImage muda a cada execução.
fn nome(programa: &str) -> Option<String> {
    let nome = programa.rsplit(['/', '\\']).next()?.to_lowercase();
    let nome = nome.strip_suffix(".exe").unwrap_or(&nome);
    (!nome.is_empty()).then(|| nome.to_string())
}

fn comparar(anotado: &Processo, exame: &Exame) -> Presenca {
    let Exame::Existe(visto) = exame else {
        return Presenca::Saiu;
    };
    // `None` = um dos lados não se sabe.
    let mesmo_nome = nome(&anotado.programa)
        .zip(visto.programa.as_deref().and_then(nome))
        .map(|(a, b)| a == b);
    let mesmo_inicio = Some(anotado.inicio.as_str())
        .filter(|inicio| !inicio.is_empty())
        .zip(visto.inicio.as_deref())
        .map(|(a, b)| a == b);
    match (mesmo_nome, mesmo_inicio) {
        (Some(false), _) | (_, Some(false)) => Presenca::Saiu,
        (Some(true), Some(true)) => Presenca::EstaLa,
        _ => Presenca::Incerta,
    }
}

/// `programa` é o que foi iniciado, para quando o sistema não diz qual é.
fn anotar(pid: u32, programa: &Path) -> Processo {
    let visto = match sistema::examinar(pid) {
        Exame::Existe(visto) => visto,
        Exame::Morto => Visto::default(),
    };
    Processo {
        pid,
        inicio: visto.inicio.unwrap_or_default(),
        programa: visto.programa.unwrap_or_else(|| {
            let real = std::fs::canonicalize(programa);
            let programa = real.as_deref().unwrap_or(programa);
            programa.to_string_lossy().into_owned()
        }),
    }
}

fn presenca(processo: &Processo) -> Presenca {
    comparar(processo, &sistema::examinar(processo.pid))
}

fn gravar(arquivo: &Path, conteudo: &Arquivo) -> std::io::Result<()> {
    if let Some(pasta) = arquivo.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    crate::state::write_bytes(arquivo, &serde_json::to_vec(conteudo)?)
}

/// Anota o motor que acabou de subir, sem esquecer as `duvidas` sobre os outros.
pub(crate) fn registrar(
    arquivo: &Path,
    pid: u32,
    programa: &Path,
    duvidas: &[Registro],
) -> std::io::Result<()> {
    let app = std::env::current_exe().unwrap_or_else(|_| PathBuf::new());
    let conteudo = Arquivo {
        motor: Some(Registro {
            motor: anotar(pid, programa),
            app: anotar(std::process::id(), &app),
        }),
        anteriores: duvidas.to_vec(),
    };
    gravar(arquivo, &conteudo)
}

/// O motor anotado saiu: ficam só as `duvidas`.
pub(crate) fn saiu(arquivo: &Path, duvidas: &[Registro]) {
    let resultado = if duvidas.is_empty() {
        std::fs::remove_file(arquivo)
    } else {
        let conteudo = Arquivo {
            motor: None,
            anteriores: duvidas.to_vec(),
        };
        gravar(arquivo, &conteudo)
    };
    // Se ficar, a próxima abertura vê que ninguém ali está vivo.
    if let Err(erro) = resultado.or_else(|e| match e.kind() {
        ErrorKind::NotFound => Ok(()),
        _ => Err(e),
    }) {
        eprintln!("registro do motor: {erro}");
    }
}

/// O que está em `arquivo`; ilegível, nada.
#[cfg(test)]
pub(crate) fn anotados(arquivo: &Path) -> Vec<Registro> {
    let lido: Arquivo = serde_json::from_slice(&std::fs::read(arquivo).unwrap()).unwrap();
    lido.anteriores.into_iter().chain(lido.motor).collect()
}

/// Encerra o que com certeza sobrou, do que está anotado em `arquivo` e em
/// `lembrados`, e devolve os que talvez ainda estejam vivos. `tentou` = quando se
/// tentou encerrar um pela última vez.
pub(crate) async fn resolver(
    arquivo: &Path,
    lembrados: &[Registro],
    tentou: &mut Option<Instant>,
) -> Vec<Registro> {
    let lido = match std::fs::read(arquivo) {
        // Gravado por troca atômica: ilegível só se mexeram nele, e aí não diz
        // nada sobre processo nenhum.
        Ok(bytes) => serde_json::from_slice::<Arquivo>(&bytes).map_err(|e| e.to_string()),
        Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(Arquivo::default()),
        Err(erro) => Err(erro.to_string()),
    };
    let lido = lido.unwrap_or_else(|erro| {
        eprintln!("registro do motor anterior ilegível: {erro}");
        Arquivo::default()
    });
    let mut todos = lembrados.to_vec();
    for registro in lido.anteriores.into_iter().chain(lido.motor) {
        if !todos.contains(&registro) {
            todos.push(registro);
        }
    }
    resolver_estes(todos, tentou).await
}

pub(crate) async fn resolver_estes(
    registros: Vec<Registro>,
    tentou: &mut Option<Instant>,
) -> Vec<Registro> {
    let pode = tentou.is_none_or(|quando| quando.elapsed() >= ENTRE_TENTATIVAS);
    let mut duvidas = Vec::new();
    for registro in registros {
        if !encerrado(&registro, pode, tentou).await {
            duvidas.push(registro);
        }
    }
    duvidas
}

/// Encerra o motor se é com certeza ele, sem dono, e espera sair, se `pode` tentar.
/// `false` = pode estar vivo.
async fn encerrado(registro: &Registro, pode: bool, tentou: &mut Option<Instant>) -> bool {
    let motor = &registro.motor;
    match presenca(motor) {
        Presenca::Saiu => return true,
        Presenca::Incerta => return false,
        Presenca::EstaLa => {}
    }
    // Outro BrisaSync, aberto com estes mesmos dados, ainda o usa.
    if registro.app.pid != std::process::id() && presenca(&registro.app) != Presenca::Saiu {
        return false;
    }
    if !pode {
        return false;
    }
    *tentou = Some(Instant::now());
    for (forcar, prazo) in [(false, PRAZO_PARA_SAIR), (true, PRAZO_PARA_SUMIR)] {
        sistema::encerrar(motor, forcar);
        let limite = tokio::time::Instant::now() + prazo;
        while tokio::time::Instant::now() < limite {
            if presenca(motor) == Presenca::Saiu {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    false
}

/// O que o backup diz enquanto espera a dúvida se desfazer.
pub(crate) fn erro_da_duvida() -> AppError {
    AppError::com_codigo(
        MOTOR_ANTERIOR,
        crate::idioma::texto(
            "uma cópia iniciada na última vez que o BrisaSync abriu pode ainda estar em andamento. Para não misturar as duas, os backups esperam ela terminar. Se houver outro BrisaSync aberto, feche-o; se continuar, reinicie o computador",
            "a copy started the last time BrisaSync was open may still be running. To avoid mixing the two, backups wait for it to finish. If another BrisaSync is open, close it; if this persists, restart the computer",
        ),
    )
}

#[cfg(unix)]
fn sinalizar(pid: u32, forcar: bool) {
    extern "C" {
        fn kill(pid: i32, sinal: i32) -> i32;
    }
    const SIGTERM: i32 = 15;
    const SIGKILL: i32 = 9;
    // Zero e negativos alcançariam grupos inteiros de processos.
    let Some(pid) = i32::try_from(pid).ok().filter(|pid| *pid > 1) else {
        return;
    };
    // SAFETY: `kill` só recebe dois inteiros.
    unsafe { kill(pid, if forcar { SIGKILL } else { SIGTERM }) };
}

#[cfg(target_os = "linux")]
mod sistema {
    use super::{comparar, Exame, Presenca, Processo, Visto};
    use std::io::ErrorKind;

    pub fn examinar(pid: u32) -> Exame {
        let stat = match std::fs::read(format!("/proc/{pid}/stat")) {
            Ok(stat) => String::from_utf8_lossy(&stat).into_owned(),
            Err(erro) if erro.kind() == ErrorKind::NotFound => return Exame::Morto,
            // `ESRCH`: terminou durante a leitura.
            Err(erro) if erro.raw_os_error() == Some(3) => return Exame::Morto,
            Err(_) => return Exame::Existe(Visto::default()),
        };
        // O nome do programa, entre parênteses, pode ter espaços e parênteses.
        let campos: Vec<&str> = match stat.rsplit_once(')') {
            Some((_, resto)) => resto.split_whitespace().collect(),
            None => return Exame::Existe(Visto::default()),
        };
        if matches!(campos.first(), Some(&"Z" | &"X")) {
            return Exame::Morto;
        }
        // O início conta desde que o computador ligou.
        let ligado = std::fs::read_to_string("/proc/sys/kernel/random/boot_id");
        let (Some(inicio), Ok(ligado)) = (campos.get(19), ligado) else {
            return Exame::Existe(Visto::default());
        };
        let inicio = format!("{}:{inicio}", ligado.trim());
        // Sem poder ler o caminho, vale o nome que o sistema mostra a todos.
        let nome = stat.split_once('(').and_then(|(_, r)| r.rsplit_once(')'));
        let programa = match std::fs::read_link(format!("/proc/{pid}/exe")) {
            Ok(programa) => {
                let programa = programa.to_string_lossy();
                // Trocado por uma atualização com o processo vivo.
                let programa = programa.strip_suffix(" (deleted)").unwrap_or(&programa);
                Some(programa.to_string())
            }
            // O sistema corta em 15 bytes: cortado, não diz qual é.
            Err(_) => nome
                .map(|(nome, _)| nome.to_string())
                .filter(|nome| nome.len() < 15),
        };
        Exame::Existe(Visto {
            inicio: Some(inicio),
            programa,
        })
    }

    pub fn encerrar(processo: &Processo, forcar: bool) {
        // De novo, colado ao sinal: o pid pode ter mudado de dono.
        if comparar(processo, &examinar(processo.pid)) == Presenca::EstaLa {
            super::sinalizar(processo.pid, forcar);
        }
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
mod sistema {
    use super::{comparar, Exame, Presenca, Processo, Visto};

    /// Um campo do `ps`; `None` = não rodou, vazio = não há esse processo.
    fn campo(pid: u32, nome: &str) -> Option<String> {
        let saida = std::process::Command::new("/bin/ps")
            .env("LC_ALL", "C")
            .args(["-ww", "-o", &format!("{nome}="), "-p", &pid.to_string()])
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&saida.stdout).trim().to_string())
    }

    pub fn examinar(pid: u32) -> Exame {
        let (Some(estado), Some(inicio), Some(programa)) =
            (campo(pid, "stat"), campo(pid, "lstart"), campo(pid, "comm"))
        else {
            return Exame::Existe(Visto::default());
        };
        if estado.is_empty() || estado.starts_with('Z') {
            return Exame::Morto;
        }
        Exame::Existe(Visto {
            inicio: Some(inicio).filter(|texto| !texto.is_empty()),
            programa: Some(programa).filter(|texto| !texto.is_empty()),
        })
    }

    pub fn encerrar(processo: &Processo, forcar: bool) {
        if comparar(processo, &examinar(processo.pid)) == Presenca::EstaLa {
            super::sinalizar(processo.pid, forcar);
        }
    }
}

#[cfg(windows)]
mod sistema {
    use super::{comparar, Exame, Presenca, Processo, Visto};
    use std::ffi::c_void;

    type Handle = *mut c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(acesso: u32, herda: i32, pid: u32) -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn WaitForSingleObject(handle: Handle, prazo_ms: u32) -> u32;
        fn TerminateProcess(handle: Handle, codigo: u32) -> i32;
        fn GetProcessTimes(
            handle: Handle,
            criado: *mut u64,
            saiu: *mut u64,
            nucleo: *mut u64,
            usuario: *mut u64,
        ) -> i32;
        fn QueryFullProcessImageNameW(
            handle: Handle,
            formato: u32,
            nome: *mut u16,
            tamanho: *mut u32,
        ) -> i32;
        fn CreateToolhelp32Snapshot(opcoes: u32, pid: u32) -> Handle;
        fn Process32FirstW(lista: Handle, entrada: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(lista: Handle, entrada: *mut ProcessEntry32W) -> i32;
    }

    /// `PROCESSENTRY32W`.
    #[repr(C)]
    struct ProcessEntry32W {
        tamanho: u32,
        usos: u32,
        pid: u32,
        heap: usize,
        modulo: u32,
        threads: u32,
        pai: u32,
        prioridade: i32,
        opcoes: u32,
        nome: [u16; 260],
    }

    const TH32CS_SNAPPROCESS: u32 = 0x2;
    const INVALID_HANDLE_VALUE: isize = -1;

    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    /// `OpenProcess` de um pid que não existe.
    const ERROR_INVALID_PARAMETER: i32 = 87;

    struct Aberto(Handle);

    impl Drop for Aberto {
        fn drop(&mut self) {
            // SAFETY: o handle veio de `OpenProcess` e só é fechado aqui.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Com o processo aberto, o pid não muda de dono.
    fn abrir(pid: u32, acesso: u32) -> std::io::Result<Aberto> {
        let acesso = acesso | PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE;
        // SAFETY: só inteiros; o retorno nulo é conferido.
        let handle = unsafe { OpenProcess(acesso, 0, pid) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Aberto(handle))
    }

    fn descrever(pid: u32, aberto: &Aberto) -> Exame {
        // SAFETY: o handle está aberto; os ponteiros são de variáveis locais (um
        // `FILETIME` tem 64 bits) e o tamanho informado é o do vetor.
        unsafe {
            if WaitForSingleObject(aberto.0, 0) == 0 {
                return Exame::Morto;
            }
            let (mut criado, mut a, mut b, mut c) = (0u64, 0u64, 0u64, 0u64);
            let leu = GetProcessTimes(aberto.0, &mut criado, &mut a, &mut b, &mut c) != 0;
            let mut nome = vec![0u16; 32_768];
            let mut tamanho = nome.len() as u32;
            let programa =
                if QueryFullProcessImageNameW(aberto.0, 0, nome.as_mut_ptr(), &mut tamanho) != 0 {
                    Some(String::from_utf16_lossy(&nome[..tamanho as usize]))
                } else {
                    nome_na_lista(pid).unwrap_or_default()
                };
            Exame::Existe(Visto {
                inicio: leu.then(|| criado.to_string()),
                programa,
            })
        }
    }

    /// O nome do programa pela lista de processos, que não pede acesso a ele: de um
    /// serviço ou de outro usuário o Windows não deixa abrir. `Some(None)` = o pid
    /// não está na lista; `None` = não deu para ler a lista.
    fn nome_na_lista(pid: u32) -> Option<Option<String>> {
        // SAFETY: a estrutura vai com o próprio tamanho, como a API exige, e o
        // handle da lista é fechado por `Aberto`.
        unsafe {
            let lista = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if lista as isize == INVALID_HANDLE_VALUE {
                return None;
            }
            let lista = Aberto(lista);
            let mut entrada: ProcessEntry32W = std::mem::zeroed();
            entrada.tamanho = std::mem::size_of::<ProcessEntry32W>() as u32;
            let mut tem = Process32FirstW(lista.0, &mut entrada) != 0;
            if !tem {
                return None;
            }
            while tem {
                if entrada.pid == pid {
                    let fim = entrada.nome.iter().position(|c| *c == 0);
                    let nome = &entrada.nome[..fim.unwrap_or(entrada.nome.len())];
                    return Some(Some(String::from_utf16_lossy(nome)));
                }
                tem = Process32NextW(lista.0, &mut entrada) != 0;
            }
            Some(None)
        }
    }

    pub fn examinar(pid: u32) -> Exame {
        match abrir(pid, 0) {
            Ok(aberto) => descrever(pid, &aberto),
            Err(erro) if erro.raw_os_error() == Some(ERROR_INVALID_PARAMETER) => Exame::Morto,
            Err(_) => match nome_na_lista(pid) {
                Some(None) => Exame::Morto,
                nome => Exame::Existe(Visto {
                    inicio: None,
                    programa: nome.flatten(),
                }),
            },
        }
    }

    pub fn encerrar(processo: &Processo, _forcar: bool) {
        let Ok(aberto) = abrir(processo.pid, PROCESS_TERMINATE) else {
            return;
        };
        if comparar(processo, &descrever(processo.pid, &aberto)) == Presenca::EstaLa {
            // SAFETY: o handle está aberto, com o direito de encerrar.
            unsafe { TerminateProcess(aberto.0, 1) };
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::{Child, Command};

    fn dormir() -> Child {
        Command::new("sleep").arg("60").spawn().unwrap()
    }

    fn arquivo(nome: &str, motor: Processo, app: Processo) -> std::path::PathBuf {
        let nome = format!("brisasync-motor-{nome}-{}.json", std::process::id());
        let caminho = std::env::temp_dir().join(nome);
        let conteudo = Arquivo {
            motor: Some(Registro { motor, app }),
            anteriores: Vec::new(),
        };
        std::fs::write(&caminho, serde_json::to_vec(&conteudo).unwrap()).unwrap();
        caminho
    }

    /// O app de uma execução anterior, que já não existe.
    fn app_morto() -> Processo {
        let mut filho = Command::new("true").spawn().unwrap();
        let pid = filho.id();
        filho.wait().unwrap();
        Processo {
            pid,
            inicio: "antes".into(),
            programa: "/x/brisasync".into(),
        }
    }

    fn vivo(filho: &mut Child) -> bool {
        filho.try_wait().unwrap().is_none()
    }

    fn no_disco(caminho: &Path) -> Option<Arquivo> {
        serde_json::from_slice(&std::fs::read(caminho).ok()?).ok()
    }

    /// Toda combinação do que foi anotado com o que o sistema responde.
    #[test]
    fn so_o_mesmo_processo_esta_la_e_a_duvida_exige_o_nome_do_motor() {
        let anotado = |inicio: &str| Processo {
            pid: 7,
            inicio: inicio.into(),
            programa: "/tmp/.mount_a/usr/lib/BrisaSync/rclone".into(),
        };
        let visto = |inicio: Option<&str>, programa: Option<&str>| {
            Exame::Existe(Visto {
                inicio: inicio.map(str::to_string),
                programa: programa.map(str::to_string),
            })
        };
        use Presenca::*;
        let mesmo = "/tmp/.mount_a/usr/lib/BrisaSync/rclone";
        let casos = [
            // (início visto, programa visto, com início anotado, sem ele)
            (Some("i"), Some(mesmo), EstaLa, Incerta),
            // A AppImage desmontada muda o caminho; o nome fica.
            (
                Some("i"),
                Some("/usr/lib/BrisaSync/rclone"),
                EstaLa,
                Incerta,
            ),
            (Some("i"), Some("RCLONE.EXE"), EstaLa, Incerta),
            (Some("i"), Some("/usr/bin/outro"), Saiu, Saiu),
            (Some("i"), None, Incerta, Incerta),
            // O pid foi reaproveitado.
            (Some("outro"), Some(mesmo), Saiu, Incerta),
            (Some("outro"), Some("/usr/bin/outro"), Saiu, Saiu),
            (Some("outro"), None, Saiu, Incerta),
            // Windows, acesso negado: só o nome, sem abrir o processo.
            (None, Some("rclone.exe"), Incerta, Incerta),
            (None, Some("svchost.exe"), Saiu, Saiu),
            (None, None, Incerta, Incerta),
        ];
        for (inicio, programa, com, sem) in casos {
            let caso = format!("{inicio:?} {programa:?}");
            assert_eq!(
                comparar(&anotado("i"), &visto(inicio, programa)),
                com,
                "{caso}"
            );
            assert_eq!(
                comparar(&anotado(""), &visto(inicio, programa)),
                sem,
                "{caso}"
            );
        }
        // Sem saber o que foi iniciado, o nome não prova que ele saiu.
        let sem_nome = Processo {
            programa: String::new(),
            ..anotado("i")
        };
        let outro = visto(Some("i"), Some("/usr/bin/outro"));
        assert_eq!(comparar(&sem_nome, &outro), Incerta);
        for inicio in ["i", ""] {
            assert_eq!(comparar(&anotado(inicio), &Exame::Morto), Saiu);
        }
    }

    #[tokio::test]
    async fn encerra_o_motor_de_um_app_que_ja_nao_existe() {
        let mut motor = dormir();
        let caminho = arquivo("orfao", anotar(motor.id(), Path::new("")), app_morto());
        assert!(resolver(&caminho, &[], &mut None).await.is_empty());
        assert!(!vivo(&mut motor));
        // Já morto, sem registro ou com um que não diz nada: nada a esperar.
        assert!(resolver(&caminho, &[], &mut None).await.is_empty());
        std::fs::write(&caminho, b"lixo").unwrap();
        assert!(resolver(&caminho, &[], &mut None).await.is_empty());
        std::fs::remove_file(&caminho).unwrap();
        assert!(resolver(&caminho, &[], &mut None).await.is_empty());
        // Nem dá para ler.
        std::fs::create_dir(&caminho).unwrap();
        assert!(resolver(&caminho, &[], &mut None).await.is_empty());
        let _ = std::fs::remove_dir(&caminho);
    }

    #[tokio::test]
    async fn nunca_mata_na_duvida_e_se_lembra_dela() {
        let (mut motor, mut outro_app) = (dormir(), dormir());
        let certo = anotar(motor.id(), Path::new(""));
        let com = |muda: fn(&mut Processo)| {
            let mut processo = certo.clone();
            muda(&mut processo);
            processo
        };
        // (motor anotado, app anotado, fica em dúvida)
        let casos = [
            (com(|p| p.inicio = "outro".into()), app_morto(), false),
            (
                com(|p| p.programa = "/bin/rclone".into()),
                app_morto(),
                false,
            ),
            (com(|p| p.inicio.clear()), app_morto(), true),
            // O app que o iniciou segue aberto.
            (certo.clone(), anotar(outro_app.id(), Path::new("")), true),
        ];
        for (i, (anotado, app, duvida)) in casos.into_iter().enumerate() {
            let caminho = arquivo(&format!("caso{i}"), anotado, app);
            let ficaram = resolver(&caminho, &[], &mut None).await;
            assert_eq!(!ficaram.is_empty(), duvida, "caso {i}");
            assert!(vivo(&mut motor), "caso {i} matou o processo");
            assert!(vivo(&mut outro_app));
            // O motor novo é anotado sem apagar a dúvida; a saída dele também não.
            registrar(
                &caminho,
                std::process::id(),
                Path::new("/x/rclone"),
                &ficaram,
            )
            .unwrap();
            assert_eq!(no_disco(&caminho).unwrap().anteriores.len(), ficaram.len());
            assert!(no_disco(&caminho).unwrap().motor.is_some());
            saiu(&caminho, &ficaram);
            assert_eq!(caminho.exists(), duvida, "caso {i}");
            assert_eq!(!resolver(&caminho, &[], &mut None).await.is_empty(), duvida);
            let _ = std::fs::remove_file(&caminho);
        }
        for mut filho in [motor, outro_app] {
            let _ = filho.kill();
            let _ = filho.wait();
        }
    }
}

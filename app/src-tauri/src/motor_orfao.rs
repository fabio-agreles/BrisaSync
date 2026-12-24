//! O motor que sobrou de uma execução anterior.
//!
//! Morto o app (falta de memória, travamento), o rclone que ele iniciou pode
//! seguir copiando por mais um tempo e gravar por cima do que a pessoa editou
//! depois de reabrir. Cada motor fica anotado em disco, com o app que o iniciou.
//! Antes de subir outro (e portanto antes de qualquer rodada ou devolução), o
//! anterior é encerrado e o app espera ele sair.
//!
//! Só é encerrado o processo que com certeza é aquele: mesmo pid, mesmo início e
//! mesmo programa, de um app que já não existe. Na dúvida ninguém é morto, e o
//! motor novo não sobe.

use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};

/// Código do erro de quem não pôde começar por causa do motor anterior.
pub(crate) const MOTOR_ANTERIOR: &str = "motor_anterior";

/// Quanto o motor tem para sair sozinho e, depois, para sumir.
const PRAZO_PARA_SAIR: Duration = Duration::from_secs(3);
const PRAZO_PARA_SUMIR: Duration = Duration::from_secs(5);

/// Um processo, de modo que outro com o mesmo pid não passe por ele.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Processo {
    pid: u32,
    /// Quando começou, no formato do sistema.
    inicio: String,
    programa: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Registro {
    motor: Processo,
    app: Processo,
}

/// O que o sistema diz de um pid.
#[derive(Debug, PartialEq)]
enum Exame {
    /// Não existe, ou já terminou.
    Morto,
    Vivo(Processo),
    /// Existe, mas não deu para saber quem é. O início, se foi lido.
    Incerto(Option<String>),
}

#[derive(Debug, PartialEq)]
enum Presenca {
    Saiu,
    EstaLa,
    Incerta,
}

fn comparar(anotado: &Processo, exame: Exame) -> Presenca {
    let inicio = match &exame {
        Exame::Morto => return Presenca::Saiu,
        Exame::Vivo(atual) => Some(&atual.inicio),
        Exame::Incerto(inicio) => inicio.as_ref(),
    };
    // Sem o início anotado não há como distinguir de um pid reaproveitado.
    if anotado.inicio.is_empty() {
        return Presenca::Incerta;
    }
    if inicio.is_some_and(|inicio| *inicio != anotado.inicio) {
        return Presenca::Saiu;
    }
    match exame {
        Exame::Vivo(atual) if atual.programa == anotado.programa => Presenca::EstaLa,
        _ => Presenca::Incerta,
    }
}

fn presenca(anotado: &Processo) -> Presenca {
    comparar(anotado, sistema::examinar(anotado.pid))
}

fn anotar(pid: u32) -> Processo {
    match sistema::examinar(pid) {
        Exame::Vivo(processo) => processo,
        _ => Processo {
            pid,
            inicio: String::new(),
            programa: String::new(),
        },
    }
}

/// Anota o motor recém-iniciado.
pub(crate) fn registrar(arquivo: &Path, pid: u32) -> std::io::Result<()> {
    let registro = Registro {
        motor: anotar(pid),
        app: anotar(std::process::id()),
    };
    if let Some(pasta) = arquivo.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    crate::state::write_bytes(arquivo, &serde_json::to_vec(&registro)?)
}

/// Encerra o motor anotado em `arquivo`, se ele sobrou, e espera ele sair. Erro =
/// ele pode estar vivo ainda: não suba outro.
pub(crate) async fn encerrar_anterior(arquivo: &Path) -> AppResult<()> {
    let registro: Registro = match std::fs::read(arquivo) {
        // Gravado por troca atômica: ilegível só se mexeram nele, e aí não diz
        // nada sobre processo nenhum.
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(registro) => registro,
            Err(_) => return Ok(()),
        },
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(erro) => return Err(erro_sem_certeza(&erro.to_string())),
    };
    let motor = &registro.motor;
    match presenca(motor) {
        Presenca::Saiu => return Ok(()),
        Presenca::Incerta => return Err(erro_sem_certeza(&motor.pid.to_string())),
        Presenca::EstaLa => {}
    }
    if registro.app.pid != std::process::id() && presenca(&registro.app) != Presenca::Saiu {
        return Err(AppError::com_codigo(
            MOTOR_ANTERIOR,
            crate::idioma::texto(
                "outro BrisaSync aberto está usando estes mesmos dados. Feche-o e tente de novo; nada foi iniciado",
                "another open BrisaSync is using this same data. Close it and try again; nothing was started",
            ),
        ));
    }
    for (forcar, prazo) in [(false, PRAZO_PARA_SAIR), (true, PRAZO_PARA_SUMIR)] {
        sistema::encerrar(motor, forcar);
        let limite = tokio::time::Instant::now() + prazo;
        while tokio::time::Instant::now() < limite {
            if presenca(motor) == Presenca::Saiu {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    Err(erro_sem_certeza(&motor.pid.to_string()))
}

fn erro_sem_certeza(qual: &str) -> AppError {
    AppError::com_codigo(
        MOTOR_ANTERIOR,
        crate::idioma::escolhe(
            format!("o motor de sincronização da última vez que o BrisaSync abriu pode ainda estar copiando ({qual}), e não deu para encerrá-lo com segurança. Para não misturar os dois, nada foi iniciado. Espere alguns minutos e tente de novo ou reinicie o computador"),
            format!("the sync engine from the last time BrisaSync was open may still be copying ({qual}), and it could not be stopped safely. To avoid mixing the two, nothing was started. Wait a few minutes and try again, or restart the computer"),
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
    use super::{comparar, Exame, Presenca, Processo};
    use std::io::ErrorKind;

    pub fn examinar(pid: u32) -> Exame {
        let stat = match std::fs::read(format!("/proc/{pid}/stat")) {
            Ok(stat) => String::from_utf8_lossy(&stat).into_owned(),
            Err(erro) if erro.kind() == ErrorKind::NotFound => return Exame::Morto,
            // `ESRCH`: terminou durante a leitura.
            Err(erro) if erro.raw_os_error() == Some(3) => return Exame::Morto,
            Err(_) => return Exame::Incerto(None),
        };
        // O nome do programa, entre parênteses, pode ter espaços e parênteses.
        let campos: Vec<&str> = match stat.rsplit_once(')') {
            Some((_, resto)) => resto.split_whitespace().collect(),
            None => return Exame::Incerto(None),
        };
        if matches!(campos.first(), Some(&"Z" | &"X")) {
            return Exame::Morto;
        }
        // O início conta desde que o computador ligou.
        let ligado = std::fs::read_to_string("/proc/sys/kernel/random/boot_id");
        let (Some(inicio), Ok(ligado)) = (campos.get(19), ligado) else {
            return Exame::Incerto(None);
        };
        let inicio = format!("{}:{inicio}", ligado.trim());
        match std::fs::read_link(format!("/proc/{pid}/exe")) {
            Ok(programa) => {
                let programa = programa.to_string_lossy();
                // Trocado por uma atualização com o processo vivo.
                let programa = programa.strip_suffix(" (deleted)").unwrap_or(&programa);
                Exame::Vivo(Processo {
                    pid,
                    inicio,
                    programa: programa.to_string(),
                })
            }
            Err(_) => Exame::Incerto(Some(inicio)),
        }
    }

    pub fn encerrar(processo: &Processo, forcar: bool) {
        // De novo, colado ao sinal: o pid pode ter mudado de dono.
        if comparar(processo, examinar(processo.pid)) == Presenca::EstaLa {
            super::sinalizar(processo.pid, forcar);
        }
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
mod sistema {
    use super::{comparar, Exame, Presenca, Processo};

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
            return Exame::Incerto(None);
        };
        if estado.is_empty() || estado.starts_with('Z') {
            return Exame::Morto;
        }
        if inicio.is_empty() || programa.is_empty() {
            return Exame::Incerto(None);
        }
        Exame::Vivo(Processo {
            pid,
            inicio,
            programa,
        })
    }

    pub fn encerrar(processo: &Processo, forcar: bool) {
        if comparar(processo, examinar(processo.pid)) == Presenca::EstaLa {
            super::sinalizar(processo.pid, forcar);
        }
    }
}

#[cfg(windows)]
mod sistema {
    use super::{comparar, Exame, Presenca, Processo};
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
    }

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
            if GetProcessTimes(aberto.0, &mut criado, &mut a, &mut b, &mut c) == 0 {
                return Exame::Incerto(None);
            }
            let inicio = criado.to_string();
            let mut nome = vec![0u16; 32_768];
            let mut tamanho = nome.len() as u32;
            if QueryFullProcessImageNameW(aberto.0, 0, nome.as_mut_ptr(), &mut tamanho) == 0 {
                return Exame::Incerto(Some(inicio));
            }
            Exame::Vivo(Processo {
                pid,
                inicio,
                programa: String::from_utf16_lossy(&nome[..tamanho as usize]),
            })
        }
    }

    pub fn examinar(pid: u32) -> Exame {
        match abrir(pid, 0) {
            Ok(aberto) => descrever(pid, &aberto),
            Err(erro) if erro.raw_os_error() == Some(ERROR_INVALID_PARAMETER) => Exame::Morto,
            Err(_) => Exame::Incerto(None),
        }
    }

    pub fn encerrar(processo: &Processo, _forcar: bool) {
        let Ok(aberto) = abrir(processo.pid, PROCESS_TERMINATE) else {
            return;
        };
        if comparar(processo, descrever(processo.pid, &aberto)) == Presenca::EstaLa {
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
        let registro = serde_json::to_vec(&Registro { motor, app }).unwrap();
        std::fs::write(&caminho, registro).unwrap();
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

    #[tokio::test]
    async fn encerra_o_motor_de_um_app_que_ja_nao_existe() {
        let mut motor = dormir();
        let caminho = arquivo("orfao", anotar(motor.id()), app_morto());
        encerrar_anterior(&caminho).await.unwrap();
        assert!(!vivo(&mut motor));
        // Já morto, sem registro ou com um que não diz nada: nada a fazer.
        encerrar_anterior(&caminho).await.unwrap();
        std::fs::write(&caminho, b"lixo").unwrap();
        encerrar_anterior(&caminho).await.unwrap();
        std::fs::remove_file(&caminho).unwrap();
        encerrar_anterior(&caminho).await.unwrap();
    }

    #[tokio::test]
    async fn nunca_mata_o_que_nao_tem_certeza() {
        let (mut motor, mut outro_app) = (dormir(), dormir());
        let certo = anotar(motor.id());
        let com = |muda: fn(&mut Processo)| {
            let mut processo = certo.clone();
            muda(&mut processo);
            processo
        };
        let outro_programa = com(|p| p.programa = "/bin/outro".into());
        // (motor anotado, app anotado, pode subir outro)
        let casos = [
            // O pid foi reaproveitado por outro processo.
            (com(|p| p.inicio = "outro".into()), app_morto(), true),
            // Mesmo início e outro programa, ou motor que não deu para identificar.
            (outro_programa, app_morto(), false),
            (com(|p| p.inicio.clear()), app_morto(), false),
            // O app que o iniciou segue aberto.
            (certo.clone(), anotar(outro_app.id()), false),
        ];
        for (i, (anotado, app, pode)) in casos.into_iter().enumerate() {
            let caminho = arquivo(&format!("caso{i}"), anotado, app);
            let resultado = encerrar_anterior(&caminho).await;
            assert_eq!(resultado.is_ok(), pode, "caso {i}: {resultado:?}");
            if let Err(erro) = resultado {
                assert_eq!(erro.code.as_deref(), Some(MOTOR_ANTERIOR));
            }
            assert!(vivo(&mut motor), "caso {i} matou o processo");
            assert!(vivo(&mut outro_app));
            let _ = std::fs::remove_file(&caminho);
        }
        for mut filho in [motor, outro_app] {
            let _ = filho.kill();
            let _ = filho.wait();
        }
    }
}

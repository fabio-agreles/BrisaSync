//! Idioma dos textos que nascem no Rust.
//!
//! A interface é traduzida no frontend (`src/lib/i18n.ts`), mas três coisas
//! nascem deste lado e aparecem para o usuário mesmo com a janela fechada:
//! a bandeja do sistema, as notificações nativas e o registro de atividade.
//! Este módulo guarda o idioma escolhido em Ajustes e oferece o par
//! português/inglês para essas frases.
//!
//! A escolha vem do `settings.json` na abertura e muda quando o usuário troca
//! o idioma (`save_settings` chama `definir` e `tray::aplicar_idioma`).
use std::sync::atomic::{AtomicU8, Ordering};

const PT: u8 = 0;
const EN: u8 = 1;

static IDIOMA: AtomicU8 = AtomicU8::new(PT);

/// Guarda o idioma a partir do código salvo nos ajustes (`"pt"`/`"en"`).
pub fn definir(codigo: &str) {
    let valor = if codigo == "en" { EN } else { PT };
    IDIOMA.store(valor, Ordering::Relaxed);
}

/// `true` quando a interface está em inglês.
pub fn ingles() -> bool {
    IDIOMA.load(Ordering::Relaxed) == EN
}

/// Escolhe entre a versão em português e a em inglês.
pub fn texto(pt: &'static str, en: &'static str) -> &'static str {
    if ingles() {
        en
    } else {
        pt
    }
}

/// Mesma ideia de [`texto`], para frases montadas com `format!`.
pub fn escolhe(pt: String, en: String) -> String {
    if ingles() {
        en
    } else {
        pt
    }
}

#[cfg(test)]
pub(crate) static TRAVA: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::{definir, escolhe, ingles, texto, TRAVA};

    #[test]
    fn portugues_e_o_padrao() {
        let _guarda = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        definir("pt");
        assert!(!ingles());
        assert_eq!(texto("Sair", "Quit"), "Sair");
        definir("qualquer outra coisa");
        assert!(!ingles(), "código desconhecido volta para o português");
    }

    #[test]
    fn ingles_troca_as_frases() {
        let _guarda = TRAVA.lock().unwrap_or_else(|erro| erro.into_inner());
        definir("en");
        assert!(ingles());
        assert_eq!(texto("Sair", "Quit"), "Quit");
        assert_eq!(
            escolhe("2 arquivos".to_string(), "2 files".to_string()),
            "2 files"
        );
        definir("pt");
    }
}

/// Guarda: nenhuma mensagem de `AppError` pode ficar só em português.
#[cfg(test)]
mod guarda_mensagens {
    use std::path::{Path, PathBuf};

    /// Começos de mensagem aceitos sem `idioma::` (repasse de texto que não é
    /// nosso ou que já foi montado com `idioma::` antes). Cada um com o motivo.
    const EXCECOES: &[&str] = &[
        // Erro de biblioteca/sistema repassado como veio (`AppError::new(e.to_string())`).
        "error.to_string()",
        "erro.to_string()",
        // `friendly_error` traduz o erro externo pelo próprio idioma do app.
        "crate::monitor::texto::friendly_error(",
        // Só devolve frases de `idioma::texto` (motivos.rs).
        "motivos::",
        // `mensagem` foi montada com `idioma::escolhe` logo acima (files.rs).
        "mensagem)",
        // Os dois ramos usam `idioma::texto` (system.rs, atualização com sync viva).
        "if ja_instalada {",
        // Idem (files.rs, colisão de tipo).
        "if e_pasta {",
        // Texto do próprio rclone, igual nos dois idiomas (rclone.rs).
        "format!(\"rclone {method}:",
    ];

    fn fontes(dir: &Path, saida: &mut Vec<PathBuf>) {
        for entrada in std::fs::read_dir(dir).unwrap().flatten() {
            let caminho = entrada.path();
            if caminho.is_dir() {
                fontes(&caminho, saida);
            } else if caminho.extension().is_some_and(|e| e == "rs") {
                let nome = caminho.file_name().unwrap().to_string_lossy().to_string();
                if !nome.starts_with("teste_") {
                    saida.push(caminho);
                }
            }
        }
    }

    /// Avança até a vírgula de nível 0 e devolve o que vem depois (sem espaços).
    fn depois_da_virgula(s: &str) -> Option<&str> {
        let mut nivel = 0i32;
        let mut em_texto = false;
        let mut anterior = ' ';
        for (i, c) in s.char_indices() {
            if em_texto {
                if c == '"' && anterior != '\\' {
                    em_texto = false;
                }
            } else {
                match c {
                    '"' => em_texto = true,
                    '(' | '[' | '{' => nivel += 1,
                    ')' | ']' | '}' => {
                        nivel -= 1;
                        if nivel < 0 {
                            return None;
                        }
                    }
                    ',' if nivel == 0 => return Some(s[i + 1..].trim_start()),
                    _ => {}
                }
            }
            anterior = if anterior == '\\' && c == '\\' {
                ' '
            } else {
                c
            };
        }
        None
    }

    fn mensagem_fixa(msg: &str) -> bool {
        // Sem espaços, para o rustfmt quebrar a chamada onde quiser.
        let compacta: String = msg
            .chars()
            .filter(|c| !c.is_whitespace())
            .take(120)
            .collect();
        let sem_espaco = |e: &str| e.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        !(compacta.starts_with("crate::idioma::")
            || compacta.starts_with("idioma::")
            || EXCECOES
                .iter()
                .any(|e| compacta.starts_with(&sem_espaco(e))))
    }

    /// Corta no `#[cfg(test)]` que abre o módulo de testes (o seguinte é `mod `),
    /// não nos `#[cfg(test)]` de itens soltos.
    fn sem_testes(texto: &str) -> &str {
        let mut deslocamento = 0;
        for linha in texto.split_inclusive('\n') {
            if linha.trim() == "#[cfg(test)]" {
                let resto = &texto[deslocamento + linha.len()..];
                let proxima = resto.lines().map(str::trim).find(|l| !l.is_empty());
                if proxima.is_some_and(|l| l.starts_with("mod ")) {
                    return &texto[..deslocamento];
                }
            }
            deslocamento += linha.len();
        }
        texto
    }

    #[test]
    fn nenhum_apperror_fixo() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut arquivos = Vec::new();
        fontes(&raiz, &mut arquivos);
        let mut achados = Vec::new();
        for arquivo in arquivos {
            let texto = std::fs::read_to_string(&arquivo).unwrap();
            let codigo = sem_testes(&texto);
            for (padrao, tem_codigo) in [("AppError::new(", false), ("com_codigo(", true)] {
                for (pos, _) in codigo.match_indices(padrao) {
                    if codigo[..pos].ends_with("fn ") {
                        continue;
                    }
                    let resto = codigo[pos + padrao.len()..].trim_start();
                    let msg = if tem_codigo {
                        match depois_da_virgula(resto) {
                            Some(m) => m,
                            None => continue,
                        }
                    } else {
                        resto
                    };
                    if mensagem_fixa(msg) {
                        let linha = codigo[..pos].matches('\n').count() + 1;
                        let nome = arquivo
                            .strip_prefix(&raiz)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/");
                        let marca = format!("{nome}:{linha}");
                        achados.push(marca);
                    }
                }
            }
        }
        assert!(
            achados.is_empty(),
            "{} mensagens de AppError sem idioma::texto/escolhe:\n{}",
            achados.len(),
            achados.join("\n")
        );
    }

    /// O que a pessoa lê não cita o motor pelo nome (o diagnóstico cita, e não passa
    /// por aqui) e usa a grafia dos Estados Unidos.
    #[test]
    fn frases_sem_nome_do_motor_e_no_ingles_dos_eua() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut arquivos = Vec::new();
        fontes(&raiz, &mut arquivos);
        let mut achados = Vec::new();
        for arquivo in arquivos {
            let texto = std::fs::read_to_string(&arquivo).unwrap();
            let codigo = sem_testes(&texto);
            for padrao in ["idioma::texto(", "idioma::escolhe("] {
                for (pos, _) in codigo.match_indices(padrao) {
                    let chamada = argumentos(&codigo[pos + padrao.len()..]);
                    let proibidos = ["rclone", "RCLONE", "bisync", "ancelled", "ancelling"];
                    if proibidos.iter().any(|termo| chamada.contains(termo)) {
                        achados.push(format!("{}: {chamada}", arquivo.display()));
                    }
                }
            }
        }
        assert!(achados.is_empty(), "{}", achados.join("\n"));
    }

    /// Os argumentos de uma chamada, até o parêntese que a fecha.
    fn argumentos(s: &str) -> &str {
        let (mut nivel, mut em_texto, mut escapado) = (0, false, false);
        for (i, c) in s.char_indices() {
            match c {
                _ if escapado => escapado = false,
                '\\' => escapado = true,
                '"' => em_texto = !em_texto,
                '(' if !em_texto => nivel += 1,
                ')' if !em_texto && nivel == 0 => return &s[..i],
                ')' if !em_texto => nivel -= 1,
                _ => {}
            }
        }
        s
    }
}

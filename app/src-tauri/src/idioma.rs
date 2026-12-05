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

    /// Trechos que não são texto ao usuário (arquivo:trecho). Vazia de propósito.
    const EXCECOES: &[&str] = &[];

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
        msg.starts_with('"')
            || msg.starts_with("format!(")
            || msg.starts_with("&format!(")
            || msg.starts_with("String::from(\"")
    }

    #[test]
    fn nenhum_apperror_fixo() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut arquivos = Vec::new();
        fontes(&raiz, &mut arquivos);
        let mut achados = Vec::new();
        for arquivo in arquivos {
            let texto = std::fs::read_to_string(&arquivo).unwrap();
            let corte = texto.find("#[cfg(test)]").unwrap_or(texto.len());
            let codigo = &texto[..corte];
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
                        if !EXCECOES.iter().any(|e| marca.starts_with(e)) {
                            achados.push(marca);
                        }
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
}

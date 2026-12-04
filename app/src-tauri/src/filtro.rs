//! Avaliação das regras de filtro do rclone (`- padrão` / `+ padrão`) do lado
//! do app, para a trava de lado vazio contar só o que a rodada leva.
//!
//! Segue a sintaxe de glob do rclone (`fs/filter/glob.go`):
//!
//! * `*` casa qualquer sequência sem `/`; `**` casa qualquer sequência, com `/`;
//! * `?` casa um caractere que não seja `/`;
//! * `[abc]`, `[a-z]`, `[!a]`/`[^a]` são classes de caracteres;
//! * `{a,b}` são alternativas (podem conter curingas);
//! * `\x` torna `x` literal;
//! * padrão que começa com `/` é ancorado na raiz da sincronização; sem `/`,
//!   casa a partir de qualquer nível (`(^|/)` no regex do rclone);
//! * padrão que termina em `/` só casa pastas.
//!
//! A primeira regra que casa decide; sem nenhuma, o item entra. Linha que não
//! é `- ` nem `+ ` é ignorada.

#[derive(Debug, Clone, PartialEq)]
enum Peca {
    Letra(char),
    UmQualquer,
    Estrela,
    DuasEstrelas,
    Classe {
        negada: bool,
        itens: Vec<(char, char)>,
    },
    Alternativas(Vec<Vec<Peca>>),
}

#[derive(Debug, Clone)]
struct Regra {
    exclui: bool,
    ancorada: bool,
    so_pasta: bool,
    pecas: Vec<Peca>,
}

/// Regras de uma rodada, prontas para avaliar caminhos relativos à raiz da
/// sincronização (`Docs/nota.txt`, sem `/` no começo).
#[derive(Debug, Clone, Default)]
pub struct Filtro {
    regras: Vec<Regra>,
}

impl Filtro {
    pub fn novo(linhas: &[String]) -> Self {
        let regras = linhas
            .iter()
            .filter_map(|linha| {
                let (exclui, padrao) = if let Some(p) = linha.strip_prefix("- ") {
                    (true, p)
                } else {
                    (false, linha.strip_prefix("+ ")?)
                };
                let ancorada = padrao.starts_with('/');
                let padrao = padrao.strip_prefix('/').unwrap_or(padrao);
                let so_pasta = padrao.ends_with('/') && !padrao.ends_with("\\/");
                let padrao = if so_pasta {
                    &padrao[..padrao.len() - 1]
                } else {
                    padrao
                };
                let chars: Vec<char> = padrao.chars().collect();
                let (pecas, _) = analisar(&chars, 0, false);
                Some(Regra {
                    exclui,
                    ancorada,
                    so_pasta,
                    pecas,
                })
            })
            .collect();
        Self { regras }
    }

    /// O arquivo (ou a pasta, com `pasta = true`) fica fora da rodada?
    pub fn exclui(&self, caminho: &str, pasta: bool) -> bool {
        let caminho: Vec<char> = caminho.trim_matches('/').chars().collect();
        for regra in &self.regras {
            if regra.casa(&caminho, pasta) {
                return regra.exclui;
            }
        }
        false
    }

    /// A pasta inteira fica fora da rodada? Sai quando a primeira regra que a
    /// alcança é uma regra de pasta (`nome/`) que a casa, ou uma regra que casa
    /// *tudo* dentro dela (`/nome/**`). Uma regra que só casa parte do conteúdo
    /// (`/nome/*`, só os arquivos do primeiro nível) não decide pela pasta: aí
    /// quem chama desce e avalia arquivo por arquivo.
    pub fn exclui_pasta(&self, caminho: &str) -> bool {
        let base = caminho.trim_matches('/');
        let nome: Vec<char> = base.chars().collect();
        // Dois nomes de prova que nenhum padrão do usuário cita: um arquivo no
        // primeiro nível e outro mais fundo.
        let raso: Vec<char> = format!("{base}/\u{FFFF}").chars().collect();
        let fundo: Vec<char> = format!("{base}/\u{FFFF}/\u{FFFF}").chars().collect();
        for regra in &self.regras {
            if regra.so_pasta {
                if regra.casa(&nome, true) {
                    return regra.exclui;
                }
                continue;
            }
            let (r, f) = (regra.casa(&raso, false), regra.casa(&fundo, false));
            if r && f {
                return regra.exclui;
            }
            if r || f {
                return false;
            }
        }
        false
    }
}

impl Regra {
    fn casa(&self, caminho: &[char], pasta: bool) -> bool {
        if self.so_pasta && !pasta {
            return false;
        }
        if casa_em(&self.pecas, caminho) {
            return true;
        }
        if self.ancorada {
            return false;
        }
        caminho
            .iter()
            .enumerate()
            .filter(|(_, c)| **c == '/')
            .any(|(i, _)| casa_em(&self.pecas, &caminho[i + 1..]))
    }
}

/// Lê peças até o fim, ou até `,`/`}` quando dentro de `{…}`.
fn analisar(p: &[char], mut i: usize, em_chave: bool) -> (Vec<Peca>, usize) {
    let mut pecas = Vec::new();
    while i < p.len() {
        let c = p[i];
        match c {
            ',' | '}' if em_chave => return (pecas, i),
            '\\' => {
                if let Some(&prox) = p.get(i + 1) {
                    pecas.push(Peca::Letra(prox));
                    i += 2;
                } else {
                    pecas.push(Peca::Letra('\\'));
                    i += 1;
                }
            }
            '*' => {
                if p.get(i + 1) == Some(&'*') {
                    pecas.push(Peca::DuasEstrelas);
                    i += 2;
                } else {
                    pecas.push(Peca::Estrela);
                    i += 1;
                }
            }
            '?' => {
                pecas.push(Peca::UmQualquer);
                i += 1;
            }
            '[' => match classe(p, i) {
                Some((peca, fim)) => {
                    pecas.push(peca);
                    i = fim;
                }
                None => {
                    pecas.push(Peca::Letra('['));
                    i += 1;
                }
            },
            '{' => {
                let mut alternativas = Vec::new();
                let mut j = i + 1;
                let mut fechou = false;
                loop {
                    let (alt, parou) = analisar(p, j, true);
                    alternativas.push(alt);
                    match p.get(parou) {
                        Some(',') => j = parou + 1,
                        Some('}') => {
                            j = parou + 1;
                            fechou = true;
                            break;
                        }
                        _ => {
                            j = parou;
                            break;
                        }
                    }
                }
                if fechou {
                    pecas.push(Peca::Alternativas(alternativas));
                    i = j;
                } else {
                    pecas.push(Peca::Letra('{'));
                    i += 1;
                }
            }
            outro => {
                pecas.push(Peca::Letra(outro));
                i += 1;
            }
        }
    }
    (pecas, i)
}

/// `[…]` começando em `inicio`. `None` se não fecha (vira `[` literal).
fn classe(p: &[char], inicio: usize) -> Option<(Peca, usize)> {
    let mut i = inicio + 1;
    let negada = matches!(p.get(i), Some('!') | Some('^'));
    if negada {
        i += 1;
    }
    let mut itens = Vec::new();
    let mut primeiro = true;
    while i < p.len() {
        let mut c = p[i];
        if c == ']' && !primeiro {
            return Some((Peca::Classe { negada, itens }, i + 1));
        }
        primeiro = false;
        if c == '\\' {
            i += 1;
            c = *p.get(i)?;
        }
        if p.get(i + 1) == Some(&'-') && p.get(i + 2).is_some_and(|f| *f != ']') {
            let mut fim = p[i + 2];
            let mut salto = 3;
            if fim == '\\' {
                fim = *p.get(i + 3)?;
                salto = 4;
            }
            itens.push((c, fim));
            i += salto;
        } else {
            itens.push((c, c));
            i += 1;
        }
    }
    None
}

fn casa_em(pecas: &[Peca], texto: &[char]) -> bool {
    let Some((primeira, resto)) = pecas.split_first() else {
        return texto.is_empty();
    };
    match primeira {
        Peca::Letra(c) => texto.first() == Some(c) && casa_em(resto, &texto[1..]),
        Peca::UmQualquer => texto.first().is_some_and(|c| *c != '/') && casa_em(resto, &texto[1..]),
        Peca::Classe { negada, itens } => {
            texto.first().is_some_and(|c| {
                let dentro = itens.iter().any(|(a, b)| a <= c && c <= b);
                *c != '/' && dentro != *negada
            }) && casa_em(resto, &texto[1..])
        }
        Peca::Estrela => {
            let limite = texto.iter().position(|c| *c == '/').unwrap_or(texto.len());
            (0..=limite).any(|n| casa_em(resto, &texto[n..]))
        }
        Peca::DuasEstrelas => (0..=texto.len()).any(|n| casa_em(resto, &texto[n..])),
        Peca::Alternativas(alternativas) => alternativas.iter().any(|alt| {
            let mut junto = alt.clone();
            junto.extend_from_slice(resto);
            casa_em(&junto, texto)
        }),
    }
}

#[cfg(test)]
mod testes {
    use super::Filtro;

    fn filtro(regras: &[&str]) -> Filtro {
        Filtro::novo(&regras.iter().map(|r| r.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn curingas_seguem_o_rclone() {
        let f = filtro(&["- *.tmp"]);
        assert!(f.exclui("a.tmp", false));
        assert!(f.exclui("fundo/b/c.tmp", false));
        assert!(!f.exclui("a.tmp.txt", false));

        let f = filtro(&["- /raiz.txt"]);
        assert!(f.exclui("raiz.txt", false));
        assert!(!f.exclui("sub/raiz.txt", false));

        let f = filtro(&["- /Fotos/**"]);
        assert!(f.exclui("Fotos/2020/a.jpg", false));
        assert!(f.exclui_pasta("Fotos"));
        assert!(!f.exclui_pasta("Outra"));

        // Só os arquivos do primeiro nível: a pasta não sai inteira.
        let f = filtro(&["- /Fotos/*"]);
        assert!(f.exclui("Fotos/a.jpg", false));
        assert!(!f.exclui("Fotos/2020/a.jpg", false));
        assert!(!f.exclui_pasta("Fotos"));

        let f = filtro(&["- node_modules/"]);
        assert!(f.exclui_pasta("proj/node_modules"));
        assert!(!f.exclui("proj/node_modules", false));

        let f = filtro(&["- *.{log,bak}", "- arquivo?.txt", "- [ab]*.md"]);
        assert!(f.exclui("x/y.log", false));
        assert!(f.exclui("y.bak", false));
        assert!(!f.exclui("y.txt", false));
        assert!(f.exclui("arquivo1.txt", false));
        assert!(!f.exclui("arquivo12.txt", false));
        assert!(f.exclui("abc.md", false));
        assert!(!f.exclui("cba.md", false));

        let f = filtro(&["- sub/**/fundo.txt"]);
        assert!(f.exclui("a/sub/x/y/fundo.txt", false));
        assert!(f.exclui("sub/x/fundo.txt", false));
    }

    #[test]
    fn nome_escapado_vale_como_texto() {
        // `escapar_glob("Fotos [2020]")`.
        let f = filtro(&["- /Fotos \\[2020\\]/**"]);
        assert!(f.exclui_pasta("Fotos [2020]"));
        assert!(!f.exclui_pasta("Fotos 2"));
    }

    #[test]
    fn primeira_regra_que_casa_decide() {
        let f = filtro(&["+ importante.tmp", "- *.tmp"]);
        assert!(!f.exclui("importante.tmp", false));
        assert!(f.exclui("outro.tmp", false));
        assert!(!filtro(&[]).exclui("qualquer", false));
    }
}

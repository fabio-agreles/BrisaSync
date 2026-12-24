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

use std::collections::HashSet;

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
                Some(compilar(exclui, padrao).0)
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

/// Monta a regra de um padrão. O segundo valor diz o que o rclone recusaria no
/// padrão (colchete ou chave sem par); a avaliação local segue mesmo assim, com
/// o caractere sem par valendo como texto.
fn compilar(exclui: bool, padrao: &str) -> (Regra, Option<SemPar>) {
    let ancorada = padrao.starts_with('/');
    let padrao = padrao.strip_prefix('/').unwrap_or(padrao);
    let so_pasta = padrao.ends_with('/') && !padrao.ends_with("\\/");
    let padrao = if so_pasta {
        &padrao[..padrao.len() - 1]
    } else {
        padrao
    };
    let chars: Vec<char> = padrao.chars().collect();
    let mut problema = None;
    let (pecas, _) = analisar(&chars, 0, false, &mut problema);
    (
        Regra {
            exclui,
            ancorada,
            so_pasta,
            pecas,
        },
        problema,
    )
}

/// Confere uma regra de ignorar dos Ajustes (o padrão, sem o `- `) antes de
/// salvá-la. O rclone recusa a lista inteira de filtros por uma regra com
/// `[`/`]` ou `{`/`}` sem par — e aí nenhuma pasta sincroniza.
pub(crate) fn validar_regra(regra: &str) -> Result<(), String> {
    let padrao = regra.trim();
    if padrao.is_empty() {
        return Err(crate::idioma::texto("a regra está vazia", "the rule is empty").to_string());
    }
    match compilar(true, padrao).1 {
        None => Ok(()),
        Some(SemPar::Colchete) => Err(crate::idioma::escolhe(
            format!("regra inválida \"{padrao}\": colchete '[' ou ']' sem par"),
            format!("invalid rule \"{padrao}\": unmatched '[' or ']'"),
        )),
        Some(SemPar::Chave) => Err(crate::idioma::escolhe(
            format!("regra inválida \"{padrao}\": chave '{{' ou '}}' sem par"),
            format!("invalid rule \"{padrao}\": unmatched '{{' or '}}'"),
        )),
    }
}

/// O que o rclone recusa num padrão.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SemPar {
    Colchete,
    Chave,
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
fn analisar(
    p: &[char],
    mut i: usize,
    em_chave: bool,
    problema: &mut Option<SemPar>,
) -> (Vec<Peca>, usize) {
    let mut pecas = Vec::new();
    while i < p.len() {
        let c = p[i];
        match c {
            ',' | '}' if em_chave => return (pecas, i),
            '}' | ']' => {
                problema.get_or_insert(if c == '}' {
                    SemPar::Chave
                } else {
                    SemPar::Colchete
                });
                pecas.push(Peca::Letra(c));
                i += 1;
            }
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
                    problema.get_or_insert(SemPar::Colchete);
                    pecas.push(Peca::Letra('['));
                    i += 1;
                }
            },
            '{' => {
                let mut alternativas = Vec::new();
                let mut j = i + 1;
                let mut fechou = false;
                loop {
                    let (alt, parou) = analisar(p, j, true, problema);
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
                    problema.get_or_insert(SemPar::Chave);
                    // Dentro de outra chave, chegar ao fim sem fechar quer dizer
                    // que a de fora também não fecha e vai descartar isto: reler
                    // o resto a cada nível dobraria o trabalho por chave aberta.
                    if em_chave {
                        return (pecas, p.len());
                    }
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
    casa_desde(pecas, 0, texto, 0, &mut HashSet::new())
}

/// `pecas[p..]` casa `texto[t..]`? `falhas` guarda os pares (peça, posição)
/// que já não casaram: sem isso, padrões com vários `*` (`*a*a*a*b`) refazem o
/// mesmo trabalho um número exponencial de vezes e a trava fica minutos
/// presa num nome comprido.
fn casa_desde(
    pecas: &[Peca],
    p: usize,
    texto: &[char],
    t: usize,
    falhas: &mut HashSet<(usize, usize)>,
) -> bool {
    let Some(peca) = pecas.get(p) else {
        return t == texto.len();
    };
    if falhas.contains(&(p, t)) {
        return false;
    }
    let resto = &texto[t..];
    let casou = match peca {
        Peca::Letra(c) => {
            resto.first() == Some(c) && casa_desde(pecas, p + 1, texto, t + 1, falhas)
        }
        Peca::UmQualquer => {
            resto.first().is_some_and(|c| *c != '/')
                && casa_desde(pecas, p + 1, texto, t + 1, falhas)
        }
        Peca::Classe { negada, itens } => {
            resto.first().is_some_and(|c| {
                let dentro = itens.iter().any(|(a, b)| a <= c && c <= b);
                *c != '/' && dentro != *negada
            }) && casa_desde(pecas, p + 1, texto, t + 1, falhas)
        }
        Peca::Estrela => {
            let limite = resto.iter().position(|c| *c == '/').unwrap_or(resto.len());
            (0..=limite).any(|n| casa_desde(pecas, p + 1, texto, t + n, falhas))
        }
        Peca::DuasEstrelas => {
            (0..=resto.len()).any(|n| casa_desde(pecas, p + 1, texto, t + n, falhas))
        }
        // A alternativa casa um pedaço do começo e o resto do padrão, o que
        // sobra.
        Peca::Alternativas(alternativas) => (0..=resto.len()).any(|n| {
            alternativas.iter().any(|alt| casa_em(alt, &resto[..n]))
                && casa_desde(pecas, p + 1, texto, t + n, falhas)
        }),
    };
    if !casou {
        falhas.insert((p, t));
    }
    casou
}

#[cfg(test)]
mod testes {
    use super::{validar_regra, Filtro};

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

    #[test]
    fn glob_patologico_rapido() {
        let f = filtro(&["- *a*a*a*a*a*a*a*b"]);
        let nome = format!("{}.txt", "a".repeat(40));
        let inicio = std::time::Instant::now();
        assert!(!f.exclui(&nome, false));
        assert!(!f.exclui(&format!("x/y/{nome}"), false));
        assert!(
            inicio.elapsed() < std::time::Duration::from_millis(100),
            "levou {:?}",
            inicio.elapsed()
        );
    }

    #[test]
    fn regra_invalida_recusada() {
        for ruim in ["[", "{a,b", "a}", "]", "a]b", "[]", "", "   "] {
            assert!(
                validar_regra(ruim).is_err(),
                "{ruim:?} deveria ser recusada"
            );
        }
        for boa in [
            "*.tmp",
            "node_modules/",
            "/Fotos/**",
            "{a,{b,c}}",
            "[a-]",
            "x\\[",
            "*.{log,bak}",
            "Fotos \\[2020\\]",
        ] {
            assert!(validar_regra(boa).is_ok(), "{boa:?} deveria valer");
        }
    }

    #[test]
    fn modelos_prontos_valem_como_regras() {
        // Os mesmos valores de src/lib/modelosDeFiltro.ts: mude os dois juntos.
        let modelos = [
            "*.tmp",
            "*.temp",
            "*.part",
            "*.crdownload",
            "Thumbs.db",
            "desktop.ini",
            ".DS_Store",
            ".git/",
            "node_modules/",
            "__pycache__/",
            ".venv/",
            ".gradle/",
            "~$*",
            ".~lock.*#",
        ];
        for regra in modelos {
            assert!(validar_regra(regra).is_ok(), "{regra:?} deveria valer");
        }
        let linhas: Vec<String> = modelos.iter().map(|r| format!("- {r}")).collect();
        let f = Filtro::novo(&linhas);
        for arquivo in ["~$relatorio.docx", "Docs/~$relatorio.docx", ".~lock.a.odt#"] {
            assert!(f.exclui(arquivo, false), "{arquivo} deveria ficar de fora");
        }
        assert!(f.exclui_pasta("node_modules"));
        assert!(f.exclui_pasta("projeto/app/node_modules"));
        for pasta in ["build", "dist", "target", "projeto/build"] {
            assert!(!f.exclui_pasta(pasta), "{pasta} deveria entrar");
        }
        for arquivo in ["relatorio.docx", "build/saida.txt", "node_modules"] {
            assert!(!f.exclui(arquivo, false), "{arquivo} deveria entrar");
        }
    }

    /// Uma lista de regras pode vir de um arquivo importado: chaves abertas e
    /// nunca fechadas não podem prender a conferência.
    #[test]
    fn muitas_chaves_sem_par_sao_recusadas_na_hora() {
        let (avisar, resposta) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let recusou = validar_regra(&"{".repeat(500)).is_err()
                && validar_regra(&"{a,".repeat(300)).is_err();
            let _ = avisar.send(recusou);
        });
        let prazo = std::time::Duration::from_secs(10);
        assert_eq!(resposta.recv_timeout(prazo), Ok(true));
    }

    #[test]
    fn alternativas_seguem_casando_com_o_resto() {
        let f = filtro(&["- {a,ab}c*.txt", "- /x/{*,*/**}.bak"]);
        assert!(f.exclui("ac.txt", false));
        assert!(f.exclui("abc1.txt", false));
        assert!(f.exclui("sub/abc.txt", false));
        assert!(!f.exclui("abd.txt", false));
        assert!(f.exclui("x/1.bak", false));
        assert!(f.exclui("x/a/b/1.bak", false));
        assert!(!f.exclui("y/1.bak", false));
    }
}

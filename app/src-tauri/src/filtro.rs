//! Avaliação das regras de filtro do rclone (`- padrão` / `+ padrão`) do lado
//! do app, para a trava de lado vazio contar só o que a rodada leva.
//!
//! Segue a sintaxe de glob do rclone (`fs/filter/glob.go`):
//!
//! * `*` casa qualquer sequência sem `/`; `**` casa qualquer sequência, com `/`;
//! * `?` casa um caractere que não seja `/`;
//! * `[abc]`, `[a-z]` são classes de caracteres; `[!a]` e `[^a]` são a negada, que não
//!   casa com a `/` (o rclone põe uma `/` no começo da lista, e `[^-a]` vira a faixa
//!   de `/` a `a`);
//! * `{a,b}` são alternativas (podem conter curingas);
//! * `\x` torna `x` literal, menos nos conjuntos (`\d`, `\w`, `\s` e os negados) e
//!   nos códigos (`\t`, `\x41`);
//! * padrão que começa com `/` é ancorado na raiz da sincronização; sem `/`,
//!   casa a partir de qualquer nível (`(^|/)` no regex do rclone);
//! * excluir `nome/` é excluir `nome/**`;
//! * só as regras com `**` decidem por uma pasta inteira, lida como `nome/`.
//!
//! A primeira regra que casa decide; sem nenhuma, o item entra. Linha que não
//! é `- ` nem `+ ` é ignorada. A leitura é comparada com a do rclone real em
//! `commands/teste_filtro.rs`; expressões `{{…}}` ficam de fora.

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
    /// Vale também para pastas; as outras, só para arquivos.
    decide_pasta: bool,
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
        if pasta {
            return self.exclui_pasta(caminho);
        }
        let caminho: Vec<char> = caminho.trim_matches('/').chars().collect();
        let decide = self.regras.iter().find(|regra| regra.casa(&caminho));
        decide.is_some_and(|regra| regra.exclui)
    }

    /// A pasta inteira fica fora da rodada, sem o rclone entrar nela? Uma regra sem
    /// `**` (`/nome/*`, `?`) não decide pela pasta: aí quem chama desce e avalia
    /// arquivo por arquivo. Na dúvida (há uma de incluir antes), também.
    pub fn exclui_pasta(&self, caminho: &str) -> bool {
        let caminho: Vec<char> = format!("{}/", caminho.trim_matches('/')).chars().collect();
        self.regras
            .iter()
            .take_while(|regra| regra.exclui)
            .any(|regra| regra.decide_pasta && regra.casa(&caminho))
    }
}

/// Monta a regra de um padrão. O segundo valor diz o que o rclone recusaria no
/// padrão (colchete ou chave sem par); a avaliação local segue mesmo assim, com
/// o caractere sem par valendo como texto.
fn compilar(exclui: bool, padrao: &str) -> (Regra, Option<SemPar>) {
    let ancorada = padrao.starts_with('/');
    let de_pasta = if padrao.ends_with('/') { "**" } else { "" };
    let inteiro = format!("{padrao}{de_pasta}");
    let chars: Vec<char> = inteiro
        .strip_prefix('/')
        .unwrap_or(&inteiro)
        .chars()
        .collect();
    let mut problema = None;
    let (pecas, _) = analisar(&chars, 0, false, &mut problema);
    (
        Regra {
            exclui,
            ancorada,
            decide_pasta: inteiro.contains("**"),
            pecas,
        },
        problema,
    )
}

/// Confere uma regra de ignorar dos Ajustes (o padrão, sem o `- `) antes de
/// salvá-la. O rclone recusa a lista inteira de filtros por uma regra que ele não
/// entende — e aí nenhuma pasta sincroniza.
pub(crate) fn validar_regra(regra: &str) -> Result<(), String> {
    let padrao = regra.trim();
    if padrao.is_empty() {
        return Err(crate::idioma::texto("a regra está vazia", "the rule is empty").to_string());
    }
    // Só depois de `percorrer`, que é linear, a leitura completa: uma regra feita
    // para isso prenderia a segunda.
    let problema = match percorrer(padrao) {
        Err(problema) => Some(problema),
        Ok(_) => compilar(true, padrao).1.map(Problema::from),
    };
    let (pt, en) = match problema {
        None => return Ok(()),
        Some(Problema::Colchete) => ("colchete '[' ou ']' sem par", "unmatched '[' or ']'"),
        Some(Problema::Chave) => ("chave '{' ou '}' sem par", "unmatched '{' or '}'"),
        Some(Problema::Estrelas) => ("mais de dois '*' seguidos", "more than two '*' in a row"),
        Some(Problema::Faixa) => (
            "faixa ao contrário entre colchetes (use [a-z], não [z-a])",
            "reversed range inside brackets (use [a-z], not [z-a])",
        ),
        Some(Problema::Barra) => (
            "'\\' antes de uma letra que não precisa dele (para pastas, use '/')",
            "'\\' before a letter that does not need it (for folders, use '/')",
        ),
    };
    Err(crate::idioma::escolhe(
        format!("regra inválida \"{padrao}\": {pt}"),
        format!("invalid rule \"{padrao}\": {en}"),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Problema {
    Colchete,
    Chave,
    Estrelas,
    Faixa,
    Barra,
}

impl From<SemPar> for Problema {
    fn from(sem_par: SemPar) -> Self {
        match sem_par {
            SemPar::Colchete => Self::Colchete,
            SemPar::Chave => Self::Chave,
        }
    }
}

/// Quantas chaves a regra abre uma dentro da outra.
pub(crate) fn profundidade_das_chaves(regra: &str) -> usize {
    percorrer(regra.trim()).unwrap_or(usize::MAX)
}

/// Uma regra que já estava gravada derruba a lista do rclone?
pub(crate) fn recusada_pelo_rclone(regra: &str) -> bool {
    percorrer(regra.trim()).is_err()
}

/// Reescreve uma regra gravada até a 1.2.1 para continuar ignorando o mesmo. O motor
/// daquelas versões lia `[!a]` como "`!` ou `a`" e `[^-a]` como "menos `-` e `a`"; o de
/// agora nega a primeira e lê uma faixa na segunda. Com a `\` os dois leem igual.
pub(crate) fn com_a_leitura_antiga(regra: &str) -> String {
    if regra.contains("{{") {
        return regra.to_string();
    }
    let p: Vec<char> = regra.chars().collect();
    let mut nova = String::with_capacity(regra.len() + 1);
    let (mut i, mut na_classe) = (0, false);
    while i < p.len() {
        nova.push(p[i]);
        match p[i] {
            // Numa classe a `\` não protege o `]`.
            '\\' if !na_classe || p.get(i + 1) != Some(&']') => {
                nova.extend(p.get(i + 1));
                i += 1;
            }
            '[' if !na_classe => {
                na_classe = true;
                match &p[i + 1..] {
                    ['!', ..] => nova.push('\\'),
                    ['^', '-', depois, ..] if *depois != ']' => {
                        nova.push_str("^\\");
                        i += 1;
                    }
                    _ => {}
                }
            }
            ']' => na_classe = false,
            _ => {}
        }
        i += 1;
    }
    nova
}

/// Lê o padrão uma vez, do começo ao fim, atrás do que o rclone recusa, e diz
/// quantas chaves ele abre uma dentro da outra. O que há numa expressão regular
/// (`{{…}}`) não é conferido, só o par das chaves.
fn percorrer(padrao: &str) -> Result<usize, Problema> {
    let p: Vec<char> = padrao.chars().collect();
    let com_expressao = padrao.contains("{{");
    let (mut i, mut estrelas, mut abertas) = (0, 0, 0usize);
    let mut profundidade = 0;
    while i < p.len() {
        estrelas = if p[i] == '*' { estrelas + 1 } else { 0 };
        match p[i] {
            '*' if estrelas > 2 && !com_expressao => return Err(Problema::Estrelas),
            '\\' => {
                // Depois de `\Q` tudo é texto até o `\E`.
                let conferir = !com_expressao && !padrao.contains("\\Q");
                if conferir && !escape_vale(&p[i + 1..], false) {
                    return Err(Problema::Barra);
                }
                i += 1;
            }
            '[' => {
                let tamanho = p[i + 1..].iter().position(|c| *c == ']');
                let dentro = &p[i + 1..i + 1 + tamanho.ok_or(Problema::Colchete)?];
                if !com_expressao {
                    conferir_classe(dentro)?;
                }
                i += dentro.len() + 1;
            }
            ']' => return Err(Problema::Colchete),
            '{' => {
                abertas += 1;
                profundidade = profundidade.max(abertas);
            }
            '}' => abertas = abertas.checked_sub(1).ok_or(Problema::Chave)?,
            _ => {}
        }
        i += 1;
    }
    if abertas > 0 {
        return Err(Problema::Chave);
    }
    Ok(profundidade)
}

/// O que vai entre `[` e o primeiro `]`. Para o rclone a `\` não protege o `]`.
fn conferir_classe(dentro: &[char]) -> Result<(), Problema> {
    let c = match dentro {
        [] | ['!' | '^'] => return Err(Problema::Colchete),
        // A negada é lida com uma `/` na frente.
        ['!' | '^', resto @ ..] => &[&['/'], resto].concat(),
        _ => dentro,
    };
    if c.is_empty() || c.contains(&'[') {
        return Err(Problema::Colchete);
    }
    // Um caractere e quantas letras ele ocupa; `None` = um conjunto (`\d`).
    let ler = |i: usize| -> Result<(Option<char>, usize), Problema> {
        if c[i] != '\\' {
            return Ok((Some(c[i]), 1));
        }
        match c.get(i + 1) {
            None => Err(Problema::Colchete),
            Some(_) if !escape_vale(&c[i + 1..], true) => Err(Problema::Barra),
            Some(e) => Ok(((!e.is_ascii_alphanumeric()).then_some(*e), 2)),
        }
    };
    let mut i = 0;
    while i < c.len() {
        let (de, usados) = ler(i)?;
        i += usados;
        if de.is_some() && c.get(i) == Some(&'-') && i + 1 < c.len() {
            let (ate, usados) = ler(i + 1)?;
            if ate.is_none_or(|ate| Some(ate) < de) {
                return Err(Problema::Faixa);
            }
            i += 1 + usados;
        }
    }
    Ok(())
}

/// O que vem depois de uma `\`: o rclone (expressões do Go) aceita?
fn escape_vale(depois: &[char], em_classe: bool) -> bool {
    let Some((&c, resto)) = depois.split_first() else {
        return true;
    };
    let hexa = |n: usize| resto.get(n).is_some_and(char::is_ascii_hexdigit);
    match c {
        'd' | 'D' | 's' | 'S' | 'w' | 'W' | 'a' | 'f' | 'n' | 'r' | 't' | 'v' | '0' => true,
        'b' | 'B' | 'A' | 'z' | 'Q' => !em_classe,
        '1'..='7' => matches!(resto.first(), Some('0'..='7')),
        'x' => resto.first() == Some(&'{') || (hexa(0) && hexa(1)),
        'p' | 'P' => resto
            .first()
            .is_some_and(|n| "{CLMNPSZclmnpsz".contains(*n)),
        _ => c.is_ascii() && !c.is_ascii_alphanumeric(),
    }
}

/// O que o rclone recusa num padrão.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SemPar {
    Colchete,
    Chave,
}

impl Regra {
    fn casa(&self, caminho: &[char]) -> bool {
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
                if p.len() > i + 1 {
                    let (peca, usados) = escapada(&p[i + 1..]);
                    pecas.push(peca);
                    i += 1 + usados;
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

/// O que vem depois de uma `\`, e quantas letras ocupa: um conjunto, um código ou a
/// própria letra.
fn escapada(depois: &[char]) -> (Peca, usize) {
    let c = depois[0];
    if let Some(itens) = conjunto(c.to_ascii_lowercase()) {
        let negada = c.is_ascii_uppercase();
        return (Peca::Classe { negada, itens }, 1);
    }
    let numero = |digitos: &[char], base: u32| {
        let texto: String = digitos.iter().collect();
        let valor = u32::from_str_radix(&texto, base).ok()?;
        char::from_u32(valor).map(Peca::Letra)
    };
    let codigo = match c {
        'a' => Some((Peca::Letra('\u{7}'), 1)),
        'f' => Some((Peca::Letra('\u{c}'), 1)),
        'n' => Some((Peca::Letra('\n'), 1)),
        'r' => Some((Peca::Letra('\r'), 1)),
        't' => Some((Peca::Letra('\t'), 1)),
        'v' => Some((Peca::Letra('\u{b}'), 1)),
        '0'..='7' => {
            let tamanho = depois.iter().take(3).take_while(|d| d.is_digit(8)).count();
            numero(&depois[..tamanho], 8).map(|peca| (peca, tamanho))
        }
        'x' if depois.get(1) == Some(&'{') => {
            let fim = depois.iter().position(|d| *d == '}');
            fim.and_then(|fim| Some((numero(&depois[2..fim], 16)?, fim + 1)))
        }
        'x' if depois.len() > 2 => numero(&depois[1..3], 16).map(|peca| (peca, 3)),
        _ => None,
    };
    codigo.unwrap_or((Peca::Letra(c), 1))
}

/// Os caracteres de `\d`, `\s` e `\w`.
fn conjunto(letra: char) -> Option<Vec<(char, char)>> {
    match letra {
        'd' => Some(vec![('0', '9')]),
        's' => Some(vec![('\t', '\n'), ('\u{c}', '\r'), (' ', ' ')]),
        'w' => Some(vec![('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')]),
        _ => None,
    }
}

/// `[…]` começando em `inicio`. `None` se não fecha (vira `[` literal).
fn classe(p: &[char], inicio: usize) -> Option<(Peca, usize)> {
    let mut i = inicio + 1;
    let negada = matches!(p.get(i), Some('!' | '^'));
    let mut itens = Vec::new();
    let mut primeiro = true;
    if negada {
        i += 1;
        // Como se houvesse uma `/` antes do primeiro, que pode abrir uma faixa.
        match p.get(i..) {
            Some(['-', '\\', fim, ..]) => {
                itens.push(('/', *fim));
                primeiro = false;
                i += 3;
            }
            Some(['-', fim, ..]) if *fim != ']' => {
                itens.push(('/', *fim));
                primeiro = false;
                i += 2;
            }
            _ => itens.push(('/', '/')),
        }
    }
    while i < p.len() {
        let mut c = p[i];
        if c == ']' && !primeiro {
            return Some((Peca::Classe { negada, itens }, i + 1));
        }
        primeiro = false;
        if c == '\\' {
            i += 1;
            c = *p.get(i)?;
            if let Some(conjunto) = conjunto(c) {
                itens.extend(conjunto);
                i += 1;
                continue;
            }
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
    let mut inicio = vec![false; texto.len() + 1];
    inicio[0] = true;
    chegadas(pecas, texto, inicio)[texto.len()]
}

/// Dadas as posições de `texto` em que o padrão pode começar, as em que ele pode
/// terminar. Leva todas de uma vez, peça por peça: tentar cada caminho separado
/// (`*a*a*a*b`, chaves dentro de chaves) multiplica o trabalho e prende a trava
/// num nome comprido.
fn chegadas(pecas: &[Peca], texto: &[char], mut de: Vec<bool>) -> Vec<bool> {
    for peca in pecas {
        if !de.contains(&true) {
            break;
        }
        // Avança uma letra onde `serve` diz que sim.
        let uma = |serve: &dyn Fn(char) -> bool| {
            let mut ate = vec![false; de.len()];
            for (i, c) in texto.iter().enumerate() {
                ate[i + 1] = de[i] && serve(*c);
            }
            ate
        };
        // Fica onde está ou segue enquanto `passa` deixar.
        let varias = |passa: &dyn Fn(char) -> bool| {
            let mut ate = de.clone();
            for (i, c) in texto.iter().enumerate() {
                ate[i + 1] |= ate[i] && passa(*c);
            }
            ate
        };
        de = match peca {
            Peca::Letra(letra) => uma(&|c| c == *letra),
            Peca::UmQualquer => uma(&|c| c != '/'),
            Peca::Classe { negada, itens } => {
                uma(&|c| itens.iter().any(|(a, b)| *a <= c && c <= *b) != *negada)
            }
            Peca::Estrela => varias(&|c| c != '/'),
            Peca::DuasEstrelas => varias(&|_| true),
            Peca::Alternativas(alternativas) => {
                let mut ate = vec![false; de.len()];
                for alternativa in alternativas {
                    let chegou = chegadas(alternativa, texto, de.clone());
                    ate.iter_mut().zip(chegou).for_each(|(a, b)| *a |= b);
                }
                ate
            }
        };
    }
    de
}

#[cfg(test)]
pub(crate) mod testes {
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

    /// O rclone recusa a lista inteira por uma destas, e aí nenhuma pasta
    /// sincroniza. As que ele aceita têm de continuar valendo.
    pub(crate) const RECUSADAS: [&str; 31] = [
        "a\\1b",
        "C:\\pasta",
        "\\x4g",
        "[\\1]",
        "***",
        "a***b",
        "***{a}",
        "{a**,***}",
        "[z-a]",
        "[!z-a]",
        "[^z-a]",
        "[a-b-z-c]",
        "[é-a]",
        "[a--]",
        "[a-\\_]",
        "[a-\\d]",
        "[]",
        "[]a]",
        "[^]",
        "[!]",
        "[^-+]",
        "{b,[!]}",
        "[a[b]",
        "[\\]]",
        "[a\\]",
        "[\\q]",
        "\\q",
        "\\é",
        "{[a}",
        "{a,b",
        "a]",
    ];
    pub(crate) const ACEITAS: [&str; 35] = [
        "\\12",
        "\\x41",
        "\\pL",
        "[\\012]",
        "\\***",
        "*\\**",
        "a**b",
        "**/**",
        "[***]",
        "{**}*",
        "[a-z]",
        "[a-]",
        "[-a]",
        "[a\\-z]",
        "[z\\-a]",
        "[+--]",
        "[--a]",
        "[\\d-z]",
        "[é-ü]",
        "\\[a\\]",
        "{a\\}b}",
        "{[}]}",
        "{a{b}}",
        "{a,{b,c}}",
        "[{]",
        "a\\",
        "\\d",
        "[!a]*",
        "{b,[!a-c]}",
        "[!!]",
        "[^-]",
        "[!-a]",
        "[\\!a]",
        "~$*",
        ".~lock.*#",
    ];

    #[test]
    fn recusa_o_que_derruba_a_lista_do_rclone() {
        for regra in RECUSADAS {
            assert!(
                validar_regra(regra).is_err(),
                "{regra:?} deveria ser recusada"
            );
        }
        for regra in ACEITAS {
            assert_eq!(validar_regra(regra), Ok(()), "{regra:?}");
        }
    }

    /// `[!a]` e `[^a]` são a mesma coisa, e nenhuma das duas casa com a `/`, nem
    /// dentro de chaves.
    #[test]
    fn classe_negada_nao_passa_da_pasta() {
        for classe in ["[!a]", "[^a]", "{[!a],zz}", "{[^a],zz}"] {
            let f = filtro(&[&format!("- /x{classe}y")]);
            assert!(f.exclui("xby", false), "{classe}");
            assert!(!f.exclui("xay", false), "{classe}");
            assert!(!f.exclui("x/y", false), "{classe}");
        }
        // Só a negada ganha a `/`: de `-` em diante vira uma faixa a partir dela.
        let f = filtro(&["- /x[/]y", "- /[^-Z]"]);
        assert!(f.exclui("x/y", false));
        assert!(f.exclui("a", false) && f.exclui("-", false) && !f.exclui("B", false));
        // Longe do começo, ou com a `\\`, é um caractere como os outros.
        for classe in ["[a!]", "[\\!a]"] {
            let f = filtro(&[&format!("- /{classe}")]);
            assert!(f.exclui("a", false) && f.exclui("!", false), "{classe}");
            assert!(!f.exclui("b", false), "{classe}");
        }
    }

    /// Chaves dentro de chaves e curingas dentro delas: o trabalho cresce com o
    /// tamanho da regra e do nome, não com a combinação dos dois.
    #[test]
    fn chaves_aninhadas_nao_prendem_a_avaliacao() {
        let (avisar, resposta) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let fundo = format!("- {}b{}", "{a,".repeat(12), "}".repeat(12));
            let f = filtro(&[&fundo, "- *{*{*a*a*b,c},d}*{*a*b,e}x"]);
            let nome = format!("documento {}.txt", "a".repeat(230));
            let certo =
                !f.exclui(&nome, false) && f.exclui("b", false) && f.exclui("1cz2ex", false);
            let _ = avisar.send(certo);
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

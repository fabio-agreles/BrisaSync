//! Links dentro de uma pasta do computador em que o rclone grava: a que recebe um
//! backup e a dos dois sentidos.
//!
//! O rclone pula links ao listar o destino: acha que o arquivo não existe e grava
//! através do link, por cima do que está do outro lado, sem lixeira. O outro lado
//! pode ser outro disco, outra pasta cadastrada ou a própria origem. Por isso
//! todo link do destino (de pasta, de arquivo, junção do Windows) fica fora da
//! rodada, com o que há debaixo dele, por regras que vêm antes das demais.
//!
//! Nos dois sentidos há mais: como o link não aparece na listagem, a rodada
//! seguinte lia os arquivos debaixo dele como apagados neste computador e os
//! apagava da nuvem. E as listas de antes ainda podem tê-los: com a regra, contam
//! como exclusão no limite (nada é apagado), então saem delas antes da rodada
//! (`listas::esquecer_o_que_fica_de_fora`). Medido no rclone 1.75.2; quando o link sai, o que
//! está na nuvem é novo e desce.
//!
//! Um link criado depois da varredura, com a rodada em curso, não é visto.

use super::sincronia::{
    contar_itens_remotos, enquanto_o_pedido_vale, erro_pasta_local_sem_resposta, escapar_glob,
    fora_do_executor, Pedido, PRAZO_DA_RECONFERENCIA,
};
use crate::{
    error::{AppError, AppResult},
    filtro::Filtro,
    models::{now_ms, Profile},
    state::AppState,
};
use serde_json::json;
use std::{
    cell::RefCell,
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

/// Quanto a varredura pode ficar sem ler nenhuma pasta nova: um disco de rede que
/// parou de responder não pode prender a fila.
const PRAZO_SEM_ANDAR: Duration = Duration::from_secs(20);

/// O sistema do disco em que o nome está: cada um guarda de um jeito os
/// caracteres que não aceita, e o rclone os mostra traduzidos.
#[derive(Clone, Copy, PartialEq)]
enum Sistema {
    Linux,
    Windows,
    Mac,
}

const ESTE: Sistema = if cfg!(windows) {
    Sistema::Windows
} else if cfg!(target_os = "macos") {
    Sistema::Mac
} else {
    Sistema::Linux
};

fn exato(c: char) -> String {
    match c {
        '/' => c.to_string(),
        c if c.is_ascii_alphanumeric() => c.to_string(),
        c => format!("\\x{{{:x}}}", c as u32),
    }
}

/// Os jeitos de o rclone mostrar `c`, de um nome do disco: ele mesmo, o símbolo
/// que o representa e o símbolo com a marca `‛`, que diz que o símbolo já era do
/// nome. Medido no Linux; nos outros, pelo que cada sistema não aceita.
fn jeitos(c: char, sistema: Sistema) -> Vec<String> {
    const MARCA: char = '\u{201b}';
    let simbolo = |u: u32| char::from_u32(u).map(String::from).unwrap_or_default();
    let marcado = || format!("{MARCA}{c}");
    // No Windows o símbolo no disco é o caractere proibido, que o rclone mostra.
    let largo = |ascii: u32| vec![simbolo(ascii), c.into(), marcado()];
    match (c, sistema) {
        (MARCA, Sistema::Windows) => vec![String::new(), c.into(), marcado()],
        (MARCA, _) => vec![c.into(), marcado()],
        ('\u{1}'..='\u{1f}', _) => vec![c.into(), simbolo(c as u32 + 0x2400)],
        ('\u{7f}', _) => vec![c.into(), simbolo(0x2421)],
        ('\u{2400}'..='\u{241f}', Sistema::Windows) => largo(c as u32 - 0x2400),
        ('\u{2401}'..='\u{241f}' | '\u{2421}', _) => vec![marcado()],
        ('\u{2420}', Sistema::Windows) => largo(0x20),
        ('＜' | '＞' | '＂' | '：' | '？' | '＊' | '｜' | '＼' | '．', Sistema::Windows) => {
            largo(c as u32 - 0xfee0)
        }
        _ => vec![c.into()],
    }
}

/// Os `jeitos` de `c` como expressão regular.
fn formas(c: char, sistema: Sistema) -> String {
    let jeitos = jeitos(c, sistema);
    let exatos: Vec<String> = jeitos
        .iter()
        .map(|jeito| jeito.chars().map(exato).collect())
        .collect();
    match exatos.as_slice() {
        [unico] => unico.clone(),
        varios => format!("(?:{})", varios.join("|")),
    }
}

/// `mostrado` pelo rclone é o caminho `do_disco`, talvez escrito de outro jeito?
pub(super) fn mesmo_nome(do_disco: &str, mostrado: &str) -> bool {
    mesmo_nome_em(do_disco, mostrado, ESTE)
}

fn mesmo_nome_em(do_disco: &str, mostrado: &str, sistema: Sistema) -> bool {
    // O que ainda falta de `mostrado`, por cada jeito que serviu até aqui.
    let mut restos = vec![mostrado];
    for c in do_disco.chars() {
        let jeitos = jeitos(c, sistema);
        let mut novos: Vec<&str> = Vec::new();
        for resto in restos {
            for novo in jeitos
                .iter()
                .filter_map(|jeito| resto.strip_prefix(jeito.as_str()))
            {
                if !novos.contains(&novo) {
                    novos.push(novo);
                }
            }
        }
        restos = novos;
    }
    restos.contains(&"")
}

/// Um trecho de regra que casa o caminho `do_disco` em todos os jeitos dele.
pub(super) fn padrao_do_nome(do_disco: &str) -> String {
    let nome: String = do_disco.chars().map(|c| formas(c, ESTE)).collect();
    format!("{{{{{nome}}}}}")
}

/// Uma regra de exclusão para exatamente o que `nome` (uma expressão regular)
/// casa, e o que houver abaixo.
fn par(nome: &str) -> [String; 2] {
    let nome = format!("{{{{{nome}}}}}");
    [format!("- /{nome}"), format!("- /{nome}/**")]
}

/// Quantos links vão numa regra só: uma por link custa ao rclone meio segundo a
/// mais, a cada mil arquivos, com 500 links (medido).
const POR_REGRA: usize = 500;

/// A regra para os caminhos `relativos` do disco, em todas as formas deles e em
/// nenhuma outra.
fn regras_de<S: AsRef<str>>(relativos: &[S], sistema: Sistema) -> [String; 2] {
    let mut nomes: Vec<String> = Vec::new();
    for relativo in relativos {
        let inicio = nomes.len();
        for variante in variantes(relativo.as_ref()) {
            let nome = variante.chars().map(|c| formas(c, sistema)).collect();
            if !nomes[inicio..].contains(&nome) {
                nomes.push(nome);
            }
        }
    }
    // Onde o disco não diferencia maiúsculas, `Sub` é o mesmo link que `sub`.
    let caixa = match sistema {
        Sistema::Linux => "",
        Sistema::Windows | Sistema::Mac => "(?i)",
    };
    par(&format!("{caixa}(?:{})", nomes.join("|")))
}

/// No macOS o acento junto da letra ou separado dela é o mesmo nome.
#[cfg(target_os = "macos")]
fn variantes(relativo: &str) -> Vec<String> {
    let outras = normal::formas(relativo);
    std::iter::once(relativo.to_string())
        .chain(outras)
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn variantes(relativo: &str) -> [&str; 1] {
    [relativo]
}

#[cfg(target_os = "macos")]
mod normal {
    use std::ffi::c_void;

    #[repr(C)]
    struct Faixa {
        inicio: isize,
        tamanho: isize,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithBytes(
            alocador: *const c_void,
            bytes: *const u8,
            tamanho: isize,
            codificacao: u32,
            externa: u8,
        ) -> *const c_void;
        fn CFStringCreateMutableCopy(
            alocador: *const c_void,
            limite: isize,
            texto: *const c_void,
        ) -> *mut c_void;
        fn CFStringNormalize(texto: *mut c_void, forma: isize);
        fn CFStringGetLength(texto: *const c_void) -> isize;
        fn CFStringGetCharacters(texto: *const c_void, faixa: Faixa, destino: *mut u16);
        fn CFRelease(objeto: *const c_void);
    }

    const UTF8: u32 = 0x0800_0100;
    const FORMA_D: isize = 0;
    const FORMA_C: isize = 2;

    /// `texto` com os acentos separados e com eles juntos.
    pub fn formas(texto: &str) -> Vec<String> {
        // SAFETY: os objetos criados aqui são conferidos contra nulo e soltos uma
        // vez; o vetor tem o tamanho que a própria API informou.
        unsafe {
            let nulo = std::ptr::null();
            let original =
                CFStringCreateWithBytes(nulo, texto.as_ptr(), texto.len() as isize, UTF8, 0);
            if original.is_null() {
                return Vec::new();
            }
            let mut saida = Vec::new();
            for forma in [FORMA_D, FORMA_C] {
                let copia = CFStringCreateMutableCopy(nulo, 0, original);
                if copia.is_null() {
                    continue;
                }
                CFStringNormalize(copia, forma);
                let tamanho = CFStringGetLength(copia);
                let mut unidades = vec![0u16; tamanho as usize];
                let faixa = Faixa { inicio: 0, tamanho };
                CFStringGetCharacters(copia, faixa, unidades.as_mut_ptr());
                CFRelease(copia);
                saida.extend(String::from_utf16(&unidades));
            }
            CFRelease(original);
            saida
        }
    }
}

/// Um nome assim, dado pelo rclone, não diz qual é o arquivo: havia no lugar algo
/// que não é texto.
pub(super) fn ilegivel(nome: &str) -> bool {
    nome.contains('\u{fffd}')
}

/// Regras que tiram `caminhos` do disco, na frente de `demais`.
pub(super) fn com_exclusoes(caminhos: &[String], demais: &[String]) -> Vec<String> {
    caminhos
        .chunks(POR_REGRA)
        .flat_map(|caminhos| regras_de(caminhos, ESTE))
        .chain(demais.iter().cloned())
        .collect()
}

/// O mesmo para nomes que já vieram do rclone: casam só como estão.
pub(super) fn com_exclusoes_do_motor(nomes: &[String], demais: &[String]) -> Vec<String> {
    nomes
        .iter()
        .flat_map(|nome| par(&nome.chars().map(exato).collect::<String>()))
        .chain(demais.iter().cloned())
        .collect()
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Links {
    /// Todos os que precisam de regra.
    pub todos: Vec<String>,
    /// Os que a pessoa precisa saber que ficaram de fora.
    pub avisar: Vec<String>,
    /// Há algum arquivo comum que as regras deixam passar, ou algo que não se deixou
    /// ler e pode esconder um.
    pub tem_arquivo: bool,
}

/// O que fazer com uma pasta que não se deixa ler, que pode esconder um link, e com
/// um link cujo caminho não é texto válido, que nenhuma regra casa.
#[derive(Clone, Copy, PartialEq)]
enum Duvida {
    Erro,
    /// Nos dois sentidos o próprio rclone aborta, sem mexer em nada, se não lê uma
    /// pasta.
    Pular,
}

/// Os links em `raiz`, sem seguir nenhum e sem entrar no que `filtro` já exclui.
fn varrer(
    raiz: &Path,
    filtro: &Filtro,
    duvida: Duvida,
    andou: &AtomicU64,
) -> std::io::Result<Links> {
    let mut links = Links::default();
    let mut fila = vec![(raiz.to_path_buf(), String::new(), true)];
    while let Some((pasta, relativo, texto)) = fila.pop() {
        let com_nome = |erro: std::io::Error| {
            std::io::Error::new(erro.kind(), format!("{}: {erro}", pasta.display()))
        };
        let entradas = match std::fs::read_dir(&pasta) {
            Err(_) if duvida == Duvida::Pular => {
                links.tem_arquivo = true;
                continue;
            }
            entradas => entradas.map_err(com_nome)?,
        };
        for entrada in entradas {
            // Também aqui: uma pasta enorme num disco lento demora, mas anda.
            andou.fetch_add(1, Ordering::Relaxed);
            let entrada = match entrada {
                Err(_) if duvida == Duvida::Pular => {
                    links.tem_arquivo = true;
                    continue;
                }
                entrada => entrada.map_err(com_nome)?,
            };
            let texto = texto && entrada.file_name().to_str().is_some();
            let nome = entrada.file_name().to_string_lossy().into_owned();
            let caminho = if relativo.is_empty() {
                nome
            } else {
                format!("{relativo}/{nome}")
            };
            let tipo = match entrada.file_type() {
                Err(_) if duvida == Duvida::Pular => {
                    links.tem_arquivo = true;
                    continue;
                }
                tipo => tipo.map_err(com_nome)?,
            };
            // Inclui as junções do Windows (ver `files::e_link`).
            if tipo.is_symlink() {
                if !texto && duvida == Duvida::Pular {
                    continue;
                }
                if !texto {
                    let detalhe = crate::idioma::escolhe(
                        format!("o nome do link “{caminho}” tem caracteres inválidos; renomeie-o"),
                        format!(
                            "the name of the link “{caminho}” has invalid characters; rename it"
                        ),
                    );
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        detalhe,
                    ));
                }
                // Uma regra que só casa o nome (`*.tmp`) não vale para o que há
                // debaixo dele, e uma que só casa o conteúdo não vale para ele.
                let (como_arquivo, como_pasta) = (
                    filtro.exclui(&caminho, false),
                    filtro.exclui_pasta(&caminho),
                );
                if !(como_arquivo && como_pasta) {
                    let leva_a_pasta =
                        || std::fs::metadata(entrada.path()).is_ok_and(|m| m.is_dir());
                    if !como_pasta && (!como_arquivo || leva_a_pasta()) {
                        links.avisar.push(caminho.clone());
                    }
                    links.todos.push(caminho);
                }
            } else if tipo.is_dir() {
                if !(texto && filtro.exclui_pasta(&caminho)) {
                    fila.push((entrada.path(), caminho, texto));
                }
            } else {
                links.tem_arquivo |= !(texto && filtro.exclui(&caminho, false));
            }
        }
        andou.fetch_add(1, Ordering::Relaxed);
    }
    links.todos.sort();
    links.avisar.sort();
    Ok(links)
}

/// Uma varredura de `raiz`, que soma em `andou` a cada pasta e item lidos. Erro = parou de
/// andar.
pub(super) async fn enquanto_anda<T: Send + 'static>(
    raiz: &str,
    andou: &AtomicU64,
    varrer: impl FnOnce() -> T + Send + 'static,
) -> AppResult<T> {
    let mut varredura = std::pin::pin!(fora_do_executor(varrer));
    let mut antes = 0;
    loop {
        if let Ok(fim) = tokio::time::timeout(PRAZO_SEM_ANDAR, varredura.as_mut()).await {
            return fim;
        }
        let agora = andou.load(Ordering::Relaxed);
        if agora == antes {
            return Err(erro_pasta_local_sem_resposta(raiz));
        }
        antes = agora;
    }
}

async fn procurar_em(
    raiz: &str,
    filters: &[String],
    duvida: Duvida,
) -> AppResult<std::io::Result<Links>> {
    let andou = Arc::new(AtomicU64::new(0));
    let (pasta, filtro, contador) = (PathBuf::from(raiz), Filtro::novo(filters), andou.clone());
    enquanto_anda(raiz, &andou, move || {
        varrer(&pasta, &filtro, duvida, &contador)
    })
    .await
}

/// Os links de uma pasta de dois sentidos, em caminhos relativos.
pub(super) async fn procurar_nos_dois_sentidos(raiz: &str, filters: &[String]) -> AppResult<Links> {
    Ok(procurar_em(raiz, filters, Duvida::Pular).await??)
}

/// Os links da pasta `raiz` do computador, em caminhos relativos. Erro = a rodada
/// não pode começar.
pub(super) async fn procurar(raiz: &str, filters: &[String]) -> AppResult<Links> {
    let achados = procurar_em(raiz, filters, Duvida::Erro).await?;
    achados.map_err(|erro| {
        AppError::new(crate::idioma::escolhe(
            format!("não deu para conferir a pasta que recebe o backup, então ele não começou ({erro}). Confira a permissão dela ou tire-a do backup em Escolher subpastas"),
            format!("could not check the folder that receives the backup, so it did not start ({erro}). Check its permission or leave it out in Choose subfolders"),
        ))
    })
}

/// Um jeito só de escrever cada nome, para procurar na memória: o que o rclone
/// mostra e o que está no disco dão no mesmo. Junta também uns nomes parecidos.
fn chave(nome: std::str::Chars) -> String {
    let simples = nome.filter(|c| *c != '\u{201b}');
    if ESTE == Sistema::Linux {
        simples
            .map(|c| match c {
                '\u{2401}'..='\u{241f}' => char::from_u32(c as u32 - 0x2400).unwrap_or(c),
                '\u{2421}' => '\u{7f}',
                c => c,
            })
            .collect()
    } else {
        simples
            .map(|c| match c {
                '\u{2401}'..='\u{2420}' | '\u{ff01}'..='\u{ff5e}' => jeitos(c, Sistema::Windows)
                    .first()
                    .and_then(|jeito| jeito.chars().next())
                    .unwrap_or(c),
                '\u{2421}' => '\u{7f}',
                c => c,
            })
            .flat_map(char::to_lowercase)
            .collect()
    }
}

/// Os nomes que são de um destes links ou estão debaixo de um. Na dúvida, diz que
/// sim: serve para tirar linhas das listas, e uma a menos não apaga nada.
pub(super) struct SobLinks {
    links: HashSet<String>,
    /// As pastas em que eles estão.
    pais: HashSet<String>,
    /// A pasta do último nome visto, se está debaixo de um link e se tem algum: nas
    /// listas, em ordem, os vizinhos são da mesma pasta, e são centenas de milhares.
    ultima: RefCell<Option<(String, bool, bool)>>,
}

impl SobLinks {
    pub fn novo(links: &[String]) -> Self {
        let nomes = links.iter().flat_map(|link| variantes(link));
        let links: HashSet<String> = nomes.into_iter().map(|nome| chave(nome.chars())).collect();
        let pai = |link: &String| link.rsplit_once('/').map_or("", |(pai, _)| pai).to_string();
        Self {
            pais: links.iter().map(pai).collect(),
            links,
            ultima: RefCell::new(None),
        }
    }

    pub fn tem(&self, nome: &str) -> bool {
        let pasta = nome.rsplit_once('/').map_or("", |(pasta, _)| pasta);
        let mut ultima = self.ultima.borrow_mut();
        let (_, debaixo, tem_link) = match &mut *ultima {
            Some(ultima) if ultima.0 == pasta => ultima,
            ultima => {
                let chave = chave(pasta.chars());
                let pais = chave.match_indices('/').map(|(i, _)| &chave[..i]);
                let debaixo = pais.chain([&*chave]).any(|pai| self.links.contains(pai));
                ultima.insert((pasta.to_string(), debaixo, self.pais.contains(&chave)))
            }
        };
        *debaixo || (*tem_link && self.links.contains(&chave(nome.chars())))
    }
}

/// Quantos links são conferidos na nuvem, uma consulta cada um, e por quanto tempo.
const LINKS_A_CONFERIR: usize = 20;
const PRAZO_DA_CONFERENCIA: Duration = Duration::from_secs(10);
/// Com os mesmos links, a nuvem só é consultada de novo depois disto.
const CONFERIR_DE_NOVO: u64 = 24 * 60 * 60 * 1000;
/// E depois disto, se ela não respondeu: a cada rodada, seguraria a fila.
const TENTAR_DE_NOVO: u64 = 60 * 60 * 1000;

/// O que a varredura dos links decide de uma rodada de dois sentidos.
pub(super) enum SemLinks {
    /// As regras com os links do computador de fora, já fora também das listas. Sem
    /// links, são as da pasta.
    Regras(Vec<String>),
    /// Refaça o preparo (ver `listas::esquecer_o_que_fica_de_fora`).
    Refazer,
    /// Ver `nada_a_sincronizar`.
    Nada,
}

/// No computador só há links, e na nuvem nada além do que está debaixo deles? O rclone
/// gravaria listas vazias, que ele mesmo recusa na rodada seguinte. Na dúvida, não.
async fn nada_a_sincronizar(
    state: &AppState,
    profile: &Profile,
    filters: &[String],
    links: &Links,
) -> bool {
    if links.todos.is_empty() || links.tem_arquivo {
        return false;
    }
    let da_pasta = filters.iter().cloned();
    let dos_links = links.todos.iter().map(|link| escapar_glob(link));
    let regras: Vec<String> = dos_links
        .flat_map(|link| [format!("- /{link}"), format!("- /{link}/**")])
        .chain(da_pasta)
        .collect();
    let (conta, caminho) = (&profile.account, &profile.remote_path);
    let filtro = Filtro::novo(&regras);
    let itens = contar_itens_remotos(state, 1, conta, caminho, &filtro);
    // Com a vez na mão, as outras pastas esperam por isto. No estouro, não.
    let itens = tokio::time::timeout(PRAZO_DA_RECONFERENCIA, itens).await;
    itens.is_ok_and(|itens| itens.is_ok_and(|itens| itens == 0))
}

/// `nada_a_sincronizar`, para uma pasta que parece ter esvaziado de um lado.
pub(super) async fn so_ha_links(state: &AppState, profile: &Profile, filters: &[String]) -> bool {
    match procurar_nos_dois_sentidos(&profile.local_path, filters).await {
        Ok(links) => nada_a_sincronizar(state, profile, filters, &links).await,
        Err(_) => false,
    }
}

/// Tira da rodada de dois sentidos os links do computador. Só com a vez e depois de
/// `retomar_listas`.
pub(super) async fn tirar_dos_dois_sentidos(
    state: &AppState,
    profile: &Profile,
    filters: &[String],
    resync: bool,
    pedido: Pedido,
) -> AppResult<SemLinks> {
    // Só a varredura e a consulta à nuvem se deixam largar no meio: o resto usa as
    // travas do estado.
    let varredura = procurar_nos_dois_sentidos(&profile.local_path, filters);
    let links = enquanto_o_pedido_vale(state, &profile.id, pedido, varredura).await??;
    let nada = nada_a_sincronizar(state, profile, filters, &links);
    if enquanto_o_pedido_vale(state, &profile.id, pedido, nada).await? {
        avisar_dos_dois_lados(state, profile, &links.avisar).await;
        return Ok(SemLinks::Nada);
    }
    if super::memoria::ler(&state.dir, &profile.id).ressincronizar_ao_voltar {
        // Na pasta antes de sair da memória: esta pode ressincronizar só porque as
        // regras mudaram. A prévia não roda nada, e deixa a marca.
        super::listas::marcar_para_ressincronizar(state, &profile.id, false).await?;
        if !pedido.previa {
            super::memoria::mudar(&state.dir, &profile.id, |memoria| {
                memoria.ressincronizar_ao_voltar = false;
            });
        }
        if !resync {
            return Ok(SemLinks::Refazer);
        }
    }
    if !resync && !super::listas::esquecer_o_que_fica_de_fora(state, profile, &links.todos).await? {
        return Ok(SemLinks::Refazer);
    }
    avisar_dos_dois_lados(state, profile, &links.avisar).await;
    Ok(SemLinks::Regras(com_exclusoes(&links.todos, filters)))
}

/// Conta na atividade, só quando muda, que links têm na nuvem algo com o mesmo
/// nome. Uma falha aqui não impede a rodada: o aviso fica para outra, mais tarde.
pub(super) async fn avisar_dos_dois_lados(state: &AppState, profile: &Profile, links: &[String]) {
    let links = &links[..links.len().min(LINKS_A_CONFERIR)];
    let memoria = super::memoria::ler(&state.dir, &profile.id);
    let agora = now_ms();
    let recente = agora.abs_diff(memoria.links_conferidos_em) < CONFERIR_DE_NOVO;
    if memoria.links_conferidos == links && (links.is_empty() || recente) {
        return;
    }
    let mut com_igual = Vec::new();
    let conferir = async {
        for link in links {
            let pedido = json!({ "fs": profile.remote(), "remote": link });
            let resposta = state
                .rclone
                .call("operations/stat", pedido, PRAZO_DA_CONFERENCIA)
                .await?;
            if !resposta["item"].is_null() {
                com_igual.push(link.clone());
            }
        }
        AppResult::Ok(())
    };
    if !matches!(
        tokio::time::timeout(PRAZO_DA_CONFERENCIA, conferir).await,
        Ok(Ok(()))
    ) {
        super::memoria::mudar(&state.dir, &profile.id, |memoria| {
            memoria.links_conferidos = links.to_vec();
            memoria.links_conferidos_em = agora.saturating_sub(CONFERIR_DE_NOVO - TENTAR_DE_NOVO);
        });
        return;
    }
    let aviso = if com_igual.is_empty() {
        String::new()
    } else {
        aviso_dos_dois_lados(&profile.local_path, &com_igual)
    };
    let mudou = super::memoria::mudar(&state.dir, &profile.id, |memoria| {
        memoria.links_conferidos = links.to_vec();
        memoria.links_conferidos_em = agora;
        std::mem::replace(&mut memoria.links, aviso.clone()) != aviso
    });
    if mudou && !aviso.is_empty() {
        state
            .push_activity(
                "info",
                crate::idioma::texto("Links fora da sincronização", "Links left out of the sync"),
                &aviso,
                Some(&profile.id),
            )
            .await;
    }
}

/// O aviso dos links que têm, na nuvem, algo com o mesmo nome.
pub(super) fn aviso_dos_dois_lados(pasta: &str, links: &[String]) -> String {
    let (quantos, nomes) = (links.len(), super::backup::alguns_nomes(links));
    crate::idioma::escolhe(
        format!("{quantos} link(s) em {pasta} têm o mesmo nome de algo que está na nuvem: {nomes}. Os dois lados ficaram como estão e não são sincronizados, porque o BrisaSync não grava através de links. Para sincronizar, troque o link por uma pasta comum."),
        format!("{quantos} link(s) in {pasta} have the same name as something in the cloud: {nomes}. Both sides were left as they are and are not synced, because BrisaSync does not write through links. To sync, replace the link with a regular folder."),
    )
}

/// O aviso dos links que ficaram fora de `pasta`. Vazio sem nenhum.
pub(super) fn aviso(pasta: &str, links: &[String]) -> String {
    if links.is_empty() {
        return String::new();
    }
    let (quantos, nomes) = (links.len(), super::backup::alguns_nomes(links));
    crate::idioma::escolhe(
        format!("{quantos} link(s) em {pasta} ficaram fora do backup, com o que há dentro deles: {nomes}. O backup não grava através de links. Para incluir um, troque-o por uma pasta comum."),
        format!("{quantos} link(s) in {pasta} were left out of the backup, along with what is inside them: {nomes}. The backup does not write through links. To include one, replace it with a regular folder."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O que a regra de `nome` casa, dentre `vistos`. As expressões daqui só usam
    /// alternativa, `?`, `{m,n}` e caracteres por código.
    fn casa(regra: &str, visto: &str) -> bool {
        fn seguir(padrao: &[char], texto: &[char], fim: &mut dyn FnMut(&[char]) -> bool) -> bool {
            if padrao.is_empty() {
                return fim(texto);
            }
            let fecha = |de: usize, para: char| padrao[de..].iter().position(|c| *c == para);
            // Um elemento e o que vem depois dele.
            let (opcoes, mut i) = if padrao[0] == '(' {
                let i = fecha(0, ')').unwrap();
                let dentro: String = padrao[3..i].iter().collect();
                let partes = dentro.split('|').map(|p| p.chars().collect());
                (partes.collect::<Vec<Vec<char>>>(), i + 1)
            } else if padrao[0] == '\\' {
                let i = fecha(0, '}').unwrap();
                let codigo: String = padrao[3..i].iter().collect();
                let c = char::from_u32(u32::from_str_radix(&codigo, 16).unwrap()).unwrap();
                (vec![vec!['=', c]], i + 1)
            } else {
                (vec![vec!['=', padrao[0]]], 1)
            };
            let (menos, mais) = match padrao.get(i) {
                Some('?') => {
                    i += 1;
                    (0, 1)
                }
                Some('{') => {
                    let vezes = (padrao[i + 1], padrao[i + 3]);
                    i += 5;
                    (vezes.0 as u8 - b'0', vezes.1 as u8 - b'0')
                }
                _ => (1, 1),
            };
            let resto = &padrao[i..];
            fn vezes(
                opcoes: &[Vec<char>],
                quantas: u8,
                texto: &[char],
                fim: &mut dyn FnMut(&[char]) -> bool,
            ) -> bool {
                if quantas == 0 {
                    return fim(texto);
                }
                opcoes.iter().any(|opcao| {
                    if opcao[0] == '=' {
                        return texto.first() == Some(&opcao[1])
                            && vezes(opcoes, quantas - 1, &texto[1..], fim);
                    }
                    seguir(opcao, texto, &mut |t| vezes(opcoes, quantas - 1, t, fim))
                })
            }
            (menos..=mais).any(|n| vezes(&opcoes, n, texto, &mut |t| seguir(resto, t, fim)))
        }
        let nome = regra
            .strip_prefix("- /{{")
            .unwrap()
            .strip_suffix("}}")
            .unwrap();
        let nome = nome.strip_prefix("(?i)").unwrap_or(nome);
        let nome = nome.strip_prefix("(?:").unwrap().strip_suffix(')').unwrap();
        let (padrao, texto): (Vec<char>, Vec<char>) =
            (nome.chars().collect(), visto.chars().collect());
        seguir(&padrao, &texto, &mut |t| t.is_empty())
    }

    #[test]
    fn regra_casa_so_as_formas_do_nome() {
        use Sistema::*;
        // (sistema, no disco, como o rclone pode mostrar, vizinhos)
        let casos: [(Sistema, &str, &[&str], &[&str]); 12] = [
            (
                Linux,
                "a：1",
                &["a：1"],
                &["a:1", "aé1", "a–1", "a\u{201b}：1", "a1"],
            ),
            (
                Linux,
                "a\nb",
                &["a\nb", "a␊b"],
                &["a\u{201b}␊b", "a␋b", "a b", "ab"],
            ),
            (Linux, "a␊b", &["a\u{201b}␊b"], &["a␊b", "a\nb", "aéb"]),
            (Linux, "\u{7f}", &["␡"], &["\u{201b}␡"]),
            (
                Linux,
                "\u{201b}u",
                &["\u{201b}\u{201b}u", "\u{201b}u"],
                &["u", "’u"],
            ),
            (Linux, "é", &["é"], &["ê", "e\u{301}", "É"]),
            (Linux, "␀", &["␀"], &["\u{0}"]),
            (
                Windows,
                "a：1",
                &["a:1", "a：1", "a\u{201b}：1"],
                &["aé1", "a–1", "a1"],
            ),
            (Windows, "fim␠", &["fim ", "fim␠"], &["fim", "fim_"]),
            (Windows, "a．", &["a.", "a．"], &["a", "ab"]),
            (Windows, "（1）", &["（1）"], &["(1)"]),
            (Windows, "a␊", &["a␊", "a\n", "a\u{201b}␊"], &["a", "a␋"]),
        ];
        for (sistema, nome, formas, vizinhos) in casos {
            let [regra, dentro] = regras_de(&[nome], sistema);
            assert_eq!(dentro, format!("{regra}/**"));
            for forma in formas {
                assert!(casa(&regra, forma), "{regra} não casa {forma:?}");
            }
            for vizinho in vizinhos {
                assert!(!casa(&regra, vizinho), "{regra} casa {vizinho:?}");
            }
            // Sem a regra, a mesma resposta.
            for forma in formas {
                assert!(mesmo_nome_em(nome, forma, sistema), "{nome:?} {forma:?}");
            }
            for vizinho in vizinhos {
                assert!(
                    !mesmo_nome_em(nome, vizinho, sistema),
                    "{nome:?} {vizinho:?}"
                );
            }
        }
    }

    #[test]
    fn nome_do_link_vira_regra_sem_caractere_solto() {
        let [arquivo, pasta] = regras_de(&["a b/{x}*"], Sistema::Linux);
        assert_eq!(arquivo, "- /{{(?:a\\x{20}b/\\x{7b}x\\x{7d}\\x{2a})}}");
        assert_eq!(pasta, format!("{arquivo}/**"));
        let do_motor = com_exclusoes_do_motor(&["a：".into()], &["- x".into()]);
        assert_eq!(
            do_motor,
            ["- /{{a\\x{ff1a}}}", "- /{{a\\x{ff1a}}}/**", "- x"]
        );
    }

    #[test]
    fn sob_o_link_e_so_ele_e_o_que_esta_debaixo() {
        let links = SobLinks::novo(&["a/fotos é".into(), "x␊".into(), "arq.txt".into()]);
        for nome in ["a/fotos é", "a/fotos é/b/c.jpg", "x\u{201b}␊/a", "arq.txt"] {
            assert!(links.tem(nome), "{nome}");
        }
        for nome in ["a", "a/fotos", "a/fotos éé/b", "fotos é/b", "arq.txt.bak"] {
            assert!(!links.tem(nome), "{nome}");
        }
    }

    #[test]
    fn muitos_links_vao_em_poucas_regras() {
        let links: Vec<String> = (0..POR_REGRA + 1).map(|i| format!("l{i}")).collect();
        let regras = com_exclusoes(&links, &["- x".into()]);
        assert_eq!(regras.len(), 5);
        assert!(regras[0].contains("l0|") && regras[2].contains(&format!("l{POR_REGRA})")));
    }

    #[cfg(unix)]
    #[test]
    fn so_dispensa_a_regra_se_a_da_pessoa_exclui_o_link_e_o_que_ha_nele() {
        let raiz = std::env::temp_dir().join(format!("brisasync-dispensa-{}", std::process::id()));
        std::fs::create_dir_all(raiz.join("pasta")).unwrap();
        std::fs::write(raiz.join("arquivo"), b"x").unwrap();
        for (link, alvo) in [("d.tmp", "pasta"), ("f.tmp", "arquivo"), ("livre", "sumiu")] {
            std::os::unix::fs::symlink(raiz.join(alvo), raiz.join(link)).unwrap();
        }
        let varrer = |regras: &[&str]| {
            let regras: Vec<String> = regras.iter().map(|r| r.to_string()).collect();
            varrer(
                &raiz,
                &Filtro::novo(&regras),
                Duvida::Erro,
                &AtomicU64::new(0),
            )
            .unwrap()
        };
        let casos: [(&[&str], &[&str], &[&str]); 4] = [
            (
                &[],
                &["d.tmp", "f.tmp", "livre"],
                &["d.tmp", "f.tmp", "livre"],
            ),
            (
                &["- *.tmp"],
                &["d.tmp", "f.tmp", "livre"],
                &["d.tmp", "livre"],
            ),
            (
                &["- /d.tmp/**"],
                &["d.tmp", "f.tmp", "livre"],
                &["f.tmp", "livre"],
            ),
            (&["- *.tmp", "- *.tmp/**"], &["livre"], &["livre"]),
        ];
        for (regras, todos, avisar) in casos {
            let links = varrer(regras);
            assert_eq!(links.todos, todos, "{regras:?}");
            assert_eq!(links.avisar, avisar, "{regras:?}");
        }
        let _ = std::fs::remove_dir_all(&raiz);
    }

    /// Uma pasta só, com muitos arquivos num disco lento, não pode parecer parada.
    #[test]
    fn varredura_anda_a_cada_arquivo() {
        let raiz = std::env::temp_dir().join(format!("brisasync-anda-{}", std::process::id()));
        std::fs::create_dir_all(&raiz).unwrap();
        for i in 0..300 {
            std::fs::write(raiz.join(i.to_string()), b"").unwrap();
        }
        let andou = AtomicU64::new(0);
        varrer(&raiz, &Filtro::novo(&[]), Duvida::Pular, &andou).unwrap();
        let _ = std::fs::remove_dir_all(&raiz);
        assert!(andou.load(Ordering::Relaxed) >= 300, "{andou:?}");
    }

    #[cfg(unix)]
    #[test]
    fn pasta_que_nao_se_deixa_ler_e_erro() {
        use std::os::unix::fs::PermissionsExt;
        let raiz = std::env::temp_dir().join(format!("brisasync-links-{}", std::process::id()));
        let fechada = raiz.join("fechada");
        std::fs::create_dir_all(&fechada).unwrap();
        std::fs::set_permissions(&fechada, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Como root a leitura passa mesmo assim: o teste não se aplica.
        let aplica = std::fs::read_dir(&fechada).is_err();
        let andou = AtomicU64::new(0);
        let tudo = varrer(&raiz, &Filtro::novo(&[]), Duvida::Erro, &andou);
        let pulada = varrer(&raiz, &Filtro::novo(&[]), Duvida::Pular, &andou);
        let sem_ela = varrer(
            &raiz,
            &Filtro::novo(&["- /fechada/**".into()]),
            Duvida::Erro,
            &andou,
        );
        std::fs::set_permissions(&fechada, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&raiz);
        assert!(!aplica || tudo.is_err());
        assert!(pulada.is_ok());
        assert!(sem_ela.unwrap().todos.is_empty());
    }
}

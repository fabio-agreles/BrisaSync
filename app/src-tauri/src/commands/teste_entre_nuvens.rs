//! Cópia entre nuvens com o rclone de verdade, para uma pasta e para um servidor
//! WebDAV, que grava direto no nome final.

use super::entre_nuvens::{copiar, depois, Fase, Local, Pedido, ResultadoDaCopia, COPIA_EM_CURSO};
use super::teste_bisync::{achar_rclone, conta_de_teste, escrever, pasta_temporaria, perfil_real};
use crate::{models::Modo, rclone::Rclone, state::AppState};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};
use tokio::sync::oneshot;

type Arvore = BTreeMap<String, Vec<u8>>;

fn arvore(dir: &Path) -> Arvore {
    ler_arvore(dir, false)
}

/// Com `em_uso`, o arquivo que some entre a listagem e a leitura fica de fora: durante
/// o envio o motor cria e renomeia arquivos o tempo todo.
fn ler_arvore(dir: &Path, em_uso: bool) -> Arvore {
    let mut saida = Arvore::new();
    let mut fila = vec![dir.to_path_buf()];
    while let Some(pasta) = fila.pop() {
        for item in fs::read_dir(&pasta).into_iter().flatten().flatten() {
            if item.file_type().unwrap().is_dir() {
                fila.push(item.path());
            } else {
                let nome = item.path().strip_prefix(dir).unwrap().to_path_buf();
                let lido = match fs::read(item.path()) {
                    Err(erro) if em_uso && erro.kind() == std::io::ErrorKind::NotFound => continue,
                    lido => lido.unwrap(),
                };
                saida.insert(nome.to_string_lossy().into_owned(), lido);
            }
        }
    }
    saida
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Destino {
    Pasta,
    WebDav,
    /// Não diferencia maiúsculas, como o OneDrive e o Dropbox.
    SemCaixa,
}

struct Cena {
    raiz: PathBuf,
    a: PathBuf,
    b: PathBuf,
    state: Arc<AppState>,
    conta_a: String,
    conta_b: String,
    servidor: Option<std::process::Child>,
    url: Option<String>,
}

impl Drop for Cena {
    fn drop(&mut self) {
        if let Some(mut servidor) = self.servidor.take() {
            let _ = servidor.kill();
            let _ = servidor.wait();
        }
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

pub(super) fn conta_do_tipo(nome: &str, tipo: &str, url: &str) -> String {
    let conta = conta_de_teste(nome, Path::new("/nao-usada"));
    let prefixo = format!("RCLONE_CONFIG_{}", conta.to_uppercase());
    std::env::set_var(format!("{prefixo}_TYPE"), tipo);
    std::env::set_var(format!("{prefixo}_URL"), url);
    conta
}

/// `rclone serve webdav` de `dir`, só neste computador: o processo e a porta.
pub(super) async fn servir_webdav(dir: &Path, cache: &str) -> (std::process::Child, u16) {
    servir_webdav_com(dir, cache, &[]).await
}

pub(super) async fn servir_webdav_com(
    dir: &Path,
    cache: &str,
    opcoes: &[&str],
) -> (std::process::Child, u16) {
    let porta = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let processo = std::process::Command::new(Rclone::find_binary().unwrap())
        .args(["serve", "webdav"])
        .args(opcoes)
        .args(["--dir-cache-time", cache, "--addr"])
        .arg(format!("127.0.0.1:{porta}"))
        .arg(dir)
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", porta)).is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (processo, porta)
}

impl Cena {
    async fn nova(nome: &str, destino: Destino) -> Option<Self> {
        if !achar_rclone() {
            assert!(
                std::env::var_os("CI").is_none(),
                "rclone não encontrado no CI"
            );
            eprintln!("rclone não encontrado: teste pulado");
            return None;
        }
        let nome = format!("en{nome}{destino:?}").to_lowercase();
        let raiz = pasta_temporaria(&nome);
        let (a, b) = (raiz.join("a"), raiz.join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let conta_a = conta_de_teste(&format!("{nome}a"), &a);
        let (mut servidor, mut endereco) = (None, None);
        let conta_b = match destino {
            Destino::Pasta => conta_de_teste(&format!("{nome}b"), &b),
            Destino::SemCaixa => {
                let remoto = format!(":local,case_insensitive=true:{}", b.display());
                conta_de_teste(&format!("{nome}b"), Path::new(&remoto))
            }
            Destino::WebDav => {
                let (processo, porta) = servir_webdav(&b, "1s").await;
                servidor = Some(processo);
                let url = format!("http://127.0.0.1:{porta}");
                endereco = Some(url.clone());
                conta_do_tipo(&format!("{nome}b"), "webdav", &url)
            }
        };
        let state = Arc::new(AppState::load(raiz.join("dados")));
        Some(Self {
            raiz,
            a,
            b,
            state,
            conta_a,
            conta_b,
            servidor,
            url: endereco,
        })
    }

    fn pedido(&self, origem: &str, destino: &str) -> Pedido {
        let local = |conta: &str, caminho: &str| Local {
            conta: conta.into(),
            caminho: caminho.into(),
        };
        Pedido {
            origem: local(&self.conta_a, origem),
            destino: local(&self.conta_b, destino),
            provedor_origem: "drive".into(),
            provedor_destino: "nextcloud".into(),
        }
    }

    async fn copiar(&self, origem: &str, destino: &str) -> ResultadoDaCopia {
        self.pedir(self.pedido(origem, destino)).await
    }

    async fn pedir(&self, pedido: Pedido) -> ResultadoDaCopia {
        let (aviso, admitida) = oneshot::channel();
        let feito = copiar(&self.state, &pedido, aviso).await;
        admitida.await.unwrap().expect("recusada");
        feito.expect("sem resultado")
    }

    async fn recusa(&self, pedido: Pedido) -> crate::error::AppError {
        let (aviso, admitida) = oneshot::channel();
        assert!(copiar(&self.state, &pedido, aviso).await.is_none());
        admitida.await.unwrap().expect_err("devia recusar")
    }

    /// Começa e devolve já admitida.
    async fn comecar(&self, pedido: Pedido) -> tokio::task::JoinHandle<Option<ResultadoDaCopia>> {
        let (aviso, admitida) = oneshot::channel();
        let state = self.state.clone();
        let tarefa = tokio::spawn(async move { copiar(&state, &pedido, aviso).await });
        admitida.await.unwrap().expect("recusada");
        tarefa
    }

    /// Outra pessoa grava no destino durante a cópia. No WebDAV, pelo servidor, como
    /// numa nuvem: direto no disco, o cache dele diria por um tempo que não há nada.
    async fn pessoa_grava(&self, nome: &str, texto: &'static str) {
        let Some(url) = &self.url else {
            return escrever(&self.b, nome, texto);
        };
        let cliente = reqwest::Client::builder().no_proxy().build().unwrap();
        for (i, _) in nome.match_indices('/') {
            let criar = reqwest::Method::from_bytes(b"MKCOL").unwrap();
            let pasta = format!("{url}/{}", &nome[..i]);
            cliente.request(criar, pasta).send().await.unwrap();
        }
        let envio = cliente.put(format!("{url}/{nome}")).body(texto).send();
        assert!(envio.await.unwrap().status().is_success());
    }

    async fn limitar(&self, banda: &str) {
        let mut ajustes = self.state.settings.lock().await;
        ajustes.bandwidth_up = banda.into();
        ajustes.bandwidth_down = banda.into();
    }

    async fn esperar(&self, o_que: &str, pronto: impl Fn(&Self) -> bool) {
        for _ in 0..30_000 {
            if pronto(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!(
            "não chegou: {o_que} ({:?})",
            self.state.entre_nuvens.progresso()
        );
    }

    fn fase(&self) -> Option<(Fase, u64)> {
        let progresso = self.state.entre_nuvens.progresso()?;
        Some((progresso.fase, progresso.feitos))
    }

    /// O que está no destino, fora do que é do app.
    fn no_destino(&self) -> Arvore {
        let mut tudo = arvore(&self.b);
        tudo.retain(|nome, _| !nome.starts_with(".brisasync-lixeira/"));
        tudo
    }

    fn provisorios(&self) -> Arvore {
        arvore(&self.b.join(".brisasync-lixeira"))
    }

    /// `provisorios` com a cópia em curso.
    fn provisorios_agora(&self) -> Arvore {
        ler_arvore(&self.b.join(".brisasync-lixeira"), true)
    }

    fn bytes_copiados(&self) -> u64 {
        self.state.volume.historico().iter().map(|d| d.bytes).sum()
    }

    async fn matar_o_motor(&self) {
        let pid = self.state.rclone.pid().await.unwrap();
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
    }

    async fn tudo_solto(&self) {
        assert!(self.state.pastas_rodando().await.is_empty());
        assert!(self.state.lixeira_nuvem.reservadas().is_empty());
        let transferencias = &self.state.transferencias;
        assert_eq!(transferencias.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(self
            .state
            .lixeira_nuvem
            .bloquear_envios(&self.conta_b)
            .is_some());
    }
}

fn com_prefixo(prefixo: &str, arvore: &Arvore) -> Arvore {
    arvore
        .iter()
        .map(|(nome, dados)| (format!("{prefixo}/{nome}"), dados.clone()))
        .collect()
}

fn dados(semente: usize, tamanho: usize) -> Vec<u8> {
    let mut x = semente as u64 * 7919 + 1;
    (0..tamanho)
        .map(|_| {
            x = x
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (x >> 33) as u8
        })
        .collect()
}

fn gravar(dir: &Path, nome: &str, conteudo: &[u8]) {
    let caminho = dir.join(nome);
    fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    fs::write(caminho, conteudo).unwrap();
}

#[tokio::test]
async fn copia_pasta_e_arquivo_e_repetir_pula_o_que_existe() {
    for destino in [Destino::Pasta, Destino::WebDav] {
        let Some(c) = Cena::nova("basico", destino).await else {
            return;
        };
        escrever(&c.a, "Docs/novo.txt", "novo");
        escrever(&c.a, "Docs/sub/fundo/x.txt", "x");
        escrever(&c.a, "Docs/igual.txt", "igual");
        escrever(&c.a, "Docs/outro.txt", "da origem");
        escrever(&c.a, "Docs/.brisasync-backup", "sinal");
        escrever(&c.a, "solto.txt", "solto");
        escrever(&c.b, "Fica/Docs/igual.txt", "igual");
        escrever(&c.b, "Fica/Docs/outro.txt", "da pessoa, no destino");
        let origem = arvore(&c.a);

        let r = c.copiar("Docs", "Fica").await;
        assert_eq!((r.copiados, r.iguais, r.diferentes), (2, 1, 1), "{r:?}");
        assert_eq!((r.ocupados, r.falhas, &r.erro), (0, 0, &None));
        assert_eq!(r.nomes_diferentes, ["outro.txt"]);
        let conferencia = r.conferencia.unwrap();
        assert_eq!((conferencia.conferem, conferencia.divergem), (2, 0));
        assert_eq!(conferencia.so_tamanho, destino == Destino::WebDav);
        let esperado: Arvore = [
            ("Fica/Docs/novo.txt", "novo"),
            ("Fica/Docs/sub/fundo/x.txt", "x"),
            ("Fica/Docs/igual.txt", "igual"),
            ("Fica/Docs/outro.txt", "da pessoa, no destino"),
        ]
        .map(|(nome, texto)| (nome.to_string(), texto.as_bytes().to_vec()))
        .into();
        assert_eq!(c.no_destino(), esperado);
        assert_eq!(c.provisorios(), Arvore::new());
        assert_eq!(arvore(&c.a), origem, "a origem mudou");
        // Renomear no destino não é tráfego.
        assert_eq!(c.bytes_copiados(), 5);

        let r = c.copiar("Docs", "Fica").await;
        assert_eq!((r.copiados, r.iguais, r.diferentes), (0, 3, 1), "{r:?}");
        assert_eq!(c.no_destino(), esperado);
        assert_eq!(c.bytes_copiados(), 5);

        let r = c.copiar("solto.txt", "").await;
        assert_eq!((r.copiados, r.falhas), (1, 0), "{r:?}");
        assert_eq!(c.no_destino()["solto.txt"], b"solto");
        c.tudo_solto().await;
        c.state.rclone.stop().await;
    }
}

#[tokio::test]
async fn o_que_surge_no_destino_durante_a_copia_fica() {
    for destino in [Destino::Pasta, Destino::WebDav] {
        let Some(c) = Cena::nova("surge", destino).await else {
            return;
        };
        c.limitar("3M").await;
        for i in 0..8 {
            gravar(&c.a, &format!("p/f{i}.bin"), &dados(i, 700_000));
        }
        let copia = c.comecar(c.pedido("p", "")).await;
        c.esperar("envio", |c| {
            matches!(c.fase(), Some((Fase::Enviando, _))) && !c.provisorios_agora().is_empty()
        })
        .await;
        // Um que já subiu ou está subindo, um que ainda não, e uma pasta.
        c.pessoa_grava("p/f0.bin", "da pessoa").await;
        c.pessoa_grava("p/f7.bin", "da pessoa").await;
        c.pessoa_grava("p/f6.bin/dentro.txt", "da pessoa").await;
        let r = copia.await.unwrap().unwrap();
        assert_eq!((r.copiados, r.ocupados, r.falhas), (5, 2, 1), "{r:?}");
        assert_eq!(
            BTreeSet::from_iter(r.nomes_ocupados.iter().map(String::as_str)),
            ["f0.bin", "f7.bin"].into()
        );
        let mut esperado = com_prefixo("p", &arvore(&c.a.join("p")));
        esperado.insert("p/f0.bin".into(), b"da pessoa".to_vec());
        esperado.insert("p/f7.bin".into(), b"da pessoa".to_vec());
        esperado.remove("p/f6.bin");
        esperado.insert("p/f6.bin/dentro.txt".into(), b"da pessoa".to_vec());
        assert_eq!(c.no_destino(), esperado);
        c.state.rclone.stop().await;
    }
}

/// Interrompe de um jeito numa fase; o destino só pode ter arquivos inteiros, e
/// repetir completa sem mandar de novo o que já subiu.
async fn interromper(destino: Destino, na_fase: Fase, matar: bool) {
    let nome = format!("int{na_fase:?}{matar}");
    let Some(c) = Cena::nova(&nome, destino).await else {
        return;
    };
    let caso = format!("{destino:?} {nome}");
    let (quantos, tamanho) = if na_fase == Fase::Enviando {
        c.limitar("3M").await;
        (12, 700_000)
    } else {
        (120, 900)
    };
    for i in 0..quantos {
        gravar(&c.a, &format!("p/s{}/f{i}.bin", i % 5), &dados(i, tamanho));
    }
    let origem = arvore(&c.a);
    let total = (quantos * tamanho) as u64;
    let copia = c.comecar(c.pedido("p", "")).await;
    c.esperar("a fase", |c| {
        let Some((fase, feitos)) = c.fase() else {
            return false;
        };
        // Com limite de banda o motor grava o último pedaço antes de esperar a vez
        // dele: um `.partial` do tamanho certo ainda não subiu.
        let subiram = || {
            let provisorios = c.provisorios_agora();
            let inteiro = |(nome, dados): &(&String, &Vec<u8>)| {
                !nome.ends_with(".partial") && dados.len() == tamanho
            };
            provisorios.iter().filter(inteiro).count()
        };
        fase == na_fase && (feitos >= 3 || (fase == Fase::Enviando && subiram() >= 3))
    })
    .await;
    if matar {
        c.matar_o_motor().await;
    } else {
        c.state.entre_nuvens.cancelar();
    }
    let r = copia.await.unwrap().unwrap();
    assert_eq!(
        (r.cancelada, r.erro.is_some()),
        (!matar, matar),
        "{caso}: {r:?}"
    );
    let depois = c.no_destino();
    for (nome, conteudo) in &depois {
        assert_eq!(&origem[nome], conteudo, "{caso}: {nome} cortado");
    }
    if na_fase == Fase::Enviando {
        assert!(depois.is_empty(), "{caso}");
    } else {
        assert!(depois.len() >= 3 && depois.len() < quantos, "{caso}");
    }
    assert_eq!(arvore(&c.a), origem, "{caso}: a origem mudou");
    c.tudo_solto().await;

    c.limitar("").await;
    let antes = c.bytes_copiados();
    let r = c.copiar("p", "").await;
    assert_eq!(
        (r.falhas, r.ocupados, &r.erro),
        (0, 0, &None),
        "{caso}: {r:?}"
    );
    assert_eq!(c.no_destino(), origem, "{caso}");
    let de_novo = c.bytes_copiados() - antes;
    if na_fase == Fase::Enviando {
        // Pelo menos os três que tinham subido inteiros.
        assert!(de_novo <= total - 3 * tamanho as u64, "{caso}: {de_novo}");
    } else {
        assert_eq!(de_novo, 0, "{caso}");
    }
    c.state.rclone.stop().await;
}

#[tokio::test]
async fn cancelar_ou_matar_no_envio_nao_deixa_nada_no_destino() {
    for destino in [Destino::Pasta, Destino::WebDav] {
        interromper(destino, Fase::Enviando, false).await;
        interromper(destino, Fase::Enviando, true).await;
    }
}

#[tokio::test]
async fn cancelar_ou_matar_ao_mover_so_deixa_arquivos_inteiros() {
    for destino in [Destino::Pasta, Destino::WebDav] {
        interromper(destino, Fase::Movendo, false).await;
        interromper(destino, Fase::Movendo, true).await;
    }
}

/// Mesmo tamanho e outra data, numa nuvem que não guarda datas nem hash: só o
/// registro do app sabe que o provisório é da versão velha.
#[tokio::test]
async fn origem_alterada_entre_a_cancelada_e_a_repeticao_vai_nova() {
    for destino in [Destino::Pasta, Destino::WebDav] {
        let Some(c) = Cena::nova("mudou", destino).await else {
            return;
        };
        c.limitar("3M").await;
        for i in 0..12 {
            gravar(&c.a, &format!("p/f{i}.bin"), &dados(i, 700_000));
        }
        let copia = c.comecar(c.pedido("p", "")).await;
        c.esperar("três inteiros", |c| {
            let inteiros = c.provisorios_agora();
            inteiros.values().filter(|d| d.len() == 700_000).count() >= 3
        })
        .await;
        c.state.entre_nuvens.cancelar();
        copia.await.unwrap().unwrap();
        for i in 0..12 {
            gravar(&c.a, &format!("p/f{i}.bin"), &dados(100 + i, 700_000));
            fs::File::options()
                .write(true)
                .open(c.a.join(format!("p/f{i}.bin")))
                .unwrap()
                .set_modified(SystemTime::now() + Duration::from_secs(5))
                .unwrap();
        }
        c.limitar("").await;
        let r = c.copiar("p", "").await;
        assert_eq!((r.copiados, r.falhas), (12, 0), "{r:?}");
        assert_eq!(c.no_destino(), arvore(&c.a));
        c.state.rclone.stop().await;
    }
}

#[tokio::test]
async fn nomes_dificeis_ao_acaso_chegam_iguais() {
    const PEDACOS: [&str; 24] = [
        "é",
        "e\u{301}",
        "ç",
        "🌊",
        "👩‍💻",
        "*",
        "[",
        "]",
        "{",
        "}",
        "{{x}}",
        "\\",
        "?",
        "a",
        "A",
        "b",
        " ",
        "#",
        ";",
        "+",
        "- ",
        "%41",
        "$(x)",
        "'\"",
    ];
    for destino in [Destino::Pasta, Destino::WebDav] {
        let Some(c) = Cena::nova("nomes", destino).await else {
            return;
        };
        for (nome, texto) in [
            ("p/Caixa.txt", "alta"),
            ("p/caixa.txt", "baixa"),
            ("p/CAIXA/x", "alta"),
            ("p/caixa/x", "baixa"),
            ("p/fim ", "espaço"),
            ("p/fim", "sem espaço"),
            ("p/a*b.txt", "asterisco"),
            ("p/aXb.txt", "isca"),
            ("p/# nota", "x"),
            ("p/- /**", "regra"),
            ("p/vazio", ""),
        ] {
            escrever(&c.a, nome, texto);
        }
        // Este servidor toma as duas formas do acento por uma só: aqui vai uma, e o
        // encontro delas está em `acento_junto_e_separado_nao_se_misturam`.
        let junto = if destino == Destino::WebDav {
            "ã"
        } else {
            "é"
        };
        if destino == Destino::Pasta {
            escrever(&c.a, "p/é.txt", "junto!!!");
            escrever(&c.a, "p/e\u{301}.txt", "separado");
        }
        let semente = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos() as usize;
        eprintln!("semente dos nomes: {semente}");
        let sorteio = dados(semente, 4_000);
        let mut sorteio = sorteio.into_iter().map(usize::from).cycle();
        for i in 0..150 {
            let mut nome = String::from("p");
            for _ in 0..1 + sorteio.next().unwrap() % 2 {
                nome.push('/');
                for _ in 0..1 + sorteio.next().unwrap() % 6 {
                    let pedaco = PEDACOS[sorteio.next().unwrap() % PEDACOS.len()];
                    nome.push_str(if pedaco == "é" { junto } else { pedaco });
                }
            }
            let caminho = c.a.join(&nome);
            let livre = caminho.parent().unwrap().ancestors().all(|p| !p.is_file());
            if livre && !caminho.exists() {
                gravar(&c.a, &nome, &dados(i, sorteio.next().unwrap() * 9));
            }
        }
        let origem = arvore(&c.a);
        assert!(origem.len() > 100);
        let r = c.copiar("p", "").await;
        assert_eq!(c.no_destino(), origem, "{destino:?} {semente}: {r:?}");
        assert_eq!((r.copiados as usize, r.falhas), (origem.len(), 0), "{r:?}");
        assert_eq!(arvore(&c.a), origem);
        c.state.rclone.stop().await;
    }
}

/// Mesmo tamanho, sem hash em comum, num servidor que toma as duas formas por uma.
#[tokio::test]
async fn acento_junto_e_separado_nao_se_misturam() {
    let Some(c) = Cena::nova("acento", Destino::WebDav).await else {
        return;
    };
    escrever(&c.a, "p/é.txt", "junto!!!");
    escrever(&c.a, "p/e\u{301}.txt", "separado");
    let r = c.copiar("p", "").await;
    assert_eq!((r.copiados, r.ocupados, r.falhas), (1, 1, 0), "{r:?}");
    let (origem, destino) = (arvore(&c.a), c.no_destino());
    assert_eq!(destino.len(), 1);
    assert!(destino.iter().all(|(nome, dados)| origem[nome] == *dados));
    c.state.rclone.stop().await;
}

/// Onde `Caixa` e `caixa` são o mesmo nome, só um vai, inteiro; o outro é dito.
#[tokio::test]
async fn nomes_que_o_destino_acha_iguais_nao_se_misturam() {
    let Some(c) = Cena::nova("caixa", Destino::SemCaixa).await else {
        return;
    };
    escrever(&c.a, "p/Caixa.txt", "alta!");
    escrever(&c.a, "p/caixa.txt", "baixa");
    escrever(&c.a, "p/só.txt", "só");
    let mut pedido = c.pedido("p", "");
    pedido.provedor_destino = "onedrive".into();
    let r = c.pedir(pedido).await;
    assert_eq!((r.copiados, r.falhas), (2, 1), "{r:?}");
    let origem = arvore(&c.a);
    let destino = c.no_destino();
    assert_eq!(destino.len(), 2);
    assert!(destino.iter().all(|(nome, dados)| origem[nome] == *dados));
    c.state.rclone.stop().await;
}

/// Uma página de pastas sem `Content-Length`, como o Google faz com os documentos
/// dele: o tamanho só se sabe ao baixar.
fn servir_sem_tamanho() -> u16 {
    let porta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let numero = porta.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for conexao in porta.incoming().flatten() {
            std::thread::spawn(move || {
                let mut conexao = conexao;
                let mut lido = [0u8; 4096];
                let n = conexao.read(&mut lido).unwrap_or(0);
                let pedido = String::from_utf8_lossy(&lido[..n]).into_owned();
                let caminho = pedido.split(' ').nth(1).unwrap_or("/").to_string();
                if !caminho.ends_with('/') && !caminho.contains('.') {
                    let _ = write!(conexao, "HTTP/1.0 404 Not Found\r\n\r\n");
                    return;
                }
                let (tipo, corpo) = if caminho == "/" {
                    ("text/html", "<a href=\"p/\">p/</a><a href=\"x/\">x/</a>")
                } else if caminho.ends_with('/') {
                    (
                        "text/html",
                        "<a href=\"ata.docx\">ata.docx</a><a href=\"ja.docx\">ja.docx</a>",
                    )
                } else {
                    ("application/x", "conteudo do documento")
                };
                let corpo = if pedido.starts_with("HEAD") {
                    ""
                } else {
                    corpo
                };
                let _ = write!(
                    conexao,
                    "HTTP/1.0 200 OK\r\nContent-Type: {tipo}\r\nLast-Modified: Sat, 26 Dec 2026 10:00:00 GMT\r\n\r\n{corpo}"
                );
            });
        }
    });
    numero
}

#[tokio::test]
async fn tamanho_desconhecido_nao_e_dito_igual() {
    let Some(mut c) = Cena::nova("semtamanho", Destino::Pasta).await else {
        return;
    };
    let url = format!("http://127.0.0.1:{}", servir_sem_tamanho());
    c.conta_a = conta_do_tipo("ensemtamanhohttp", "http", &url);
    escrever(&c.b, "p/ja.docx", "outra coisa");
    let r = c.copiar("p", "").await;
    assert_eq!((r.copiados, r.sem_como_saber), (1, 1), "{r:?}");
    assert_eq!((r.iguais, r.diferentes, r.falhas), (0, 0, 0));
    let conferencia = r.conferencia.unwrap();
    assert_eq!((conferencia.conferem, conferencia.sem_como_saber), (0, 1));
    assert_eq!(c.no_destino()["p/ata.docx"], b"conteudo do documento");
    assert_eq!(c.no_destino()["p/ja.docx"], b"outra coisa");
    c.state.rclone.stop().await;
}

#[tokio::test]
async fn recusa_o_que_nao_pode_e_uma_copia_por_vez() {
    let Some(c) = Cena::nova("recusas", Destino::Pasta).await else {
        return;
    };
    escrever(&c.a, "x/y/a.txt", "a");
    escrever(&c.a, "a/a/f.txt", "a");
    let mesma = |origem: &str, destino: &str| {
        let mut pedido = c.pedido(origem, destino);
        pedido.destino.conta = c.conta_a.clone();
        pedido
    };
    for pedido in [
        mesma("x", ""),    // o próprio lugar
        mesma("x", "x"),   // dentro dela
        mesma("x", "x/y"), // mais fundo
        mesma("a/a", ""),  // o destino contém a origem
        mesma("x/y/a.txt", "x/y"),
        mesma("", "z"),
        c.pedido(".brisasync-lixeira/p", ""),
        c.pedido("x", ".brisasync-lixeira"),
        c.pedido("x", ".BrisaSync-Lixeira/p"),
        c.pedido("nao-existe", ""),
        c.pedido("x/../x", ""),
    ] {
        let rotulo = format!("{} em {}", pedido.origem.caminho, pedido.destino.caminho);
        let erro = c.recusa(pedido).await;
        assert!(!erro.message.is_empty(), "{rotulo}");
        assert!(c.state.entre_nuvens.progresso().is_none(), "{rotulo}");
    }
    escrever(&c.b, "x", "um arquivo no lugar da pasta");
    let erro = c.recusa(c.pedido("x", "")).await;
    assert_eq!(erro.code.as_deref(), Some("tipo_diferente"));

    c.limitar("1M").await;
    gravar(&c.a, "g/g.bin", &dados(1, 3_000_000));
    let copia = c.comecar(c.pedido("g", "")).await;
    let erro = c.recusa(c.pedido("x/y", "")).await;
    assert_eq!(erro.code.as_deref(), Some(COPIA_EM_CURSO));
    assert!(c.state.entre_nuvens.usa(&c.conta_a) && c.state.entre_nuvens.usa(&c.conta_b));
    c.state.entre_nuvens.cancelar();
    assert!(copia.await.unwrap().unwrap().cancelada);
    assert!(!c.state.entre_nuvens.usa(&c.conta_a));
    c.tudo_solto().await;
    c.state.rclone.stop().await;
}

/// A pasta que recebe espera, as outras não, e largar a cópia no meio solta tudo.
#[tokio::test]
async fn reserva_so_as_pastas_do_destino_e_sempre_solta() {
    for modo in [Modo::DoisSentidos, Modo::ParaNuvem, Modo::DaNuvem] {
        let nome = format!(
            "reserva{}",
            modo.e_backup() as u8 + (modo == Modo::DaNuvem) as u8
        );
        let Some(c) = Cena::nova(&nome, Destino::Pasta).await else {
            return;
        };
        let (coberta, outra) = (c.raiz.join("l1"), c.raiz.join("l2"));
        fs::create_dir_all(&coberta).unwrap();
        escrever(&outra, "x.txt", "x");
        escrever(&c.b, "g/ja.txt", "ja");
        let mut p1 = perfil_real("p1", &c.conta_b, &coberta);
        p1.remote_path = "g".into();
        p1.modo = modo;
        let mut p2 = perfil_real("p2", &c.conta_b, &outra);
        p2.remote_path = "outra".into();
        p2.modo = Modo::ParaNuvem;
        p2.last_sync = None;
        c.state.profiles.lock().await.extend([p1, p2]);

        c.limitar("1M").await;
        gravar(&c.a, "g/g.bin", &dados(1, 4_000_000));
        let copia = c.comecar(c.pedido("g", "")).await;
        assert_eq!(c.state.pastas_rodando().await, ["p1"]);
        // Reservada, mas não "sincronizando"; a tela sabe que ela espera a cópia.
        assert!(c.state.pastas_sincronizando().await.is_empty());
        assert_eq!(c.state.entre_nuvens.progresso().unwrap().pastas, ["p1"]);
        assert!(super::start_profile(&c.state, "p1", false).await.is_err());
        super::start_profile(&c.state, "p2", false).await.unwrap();
        c.esperar("a outra pasta", |c| c.b.join("outra/x.txt").exists())
            .await;
        assert!(!copia.is_finished());

        copia.abort();
        assert!(copia.await.is_err());
        // Não há monitor aqui para dar a rodada da outra pasta por terminada.
        for (id, rodada) in c.state.pending_jobs().await {
            assert_eq!(rodada.profile_id, "p2");
            c.state.concluir_se_pendente(id, rodada.geracao).await;
        }
        c.tudo_solto().await;
        let sobra = c.state.entre_nuvens.progresso().unwrap();
        assert_eq!(sobra.fase, Fase::Terminada);
        assert!(sobra.resultado.unwrap().erro.is_some());
        c.state.rclone.stop().await;
    }
}

#[tokio::test]
async fn sobra_e_do_app_e_sai_pela_limpeza_que_ja_existe() {
    let Some(c) = Cena::nova("sobra", Destino::Pasta).await else {
        return;
    };
    c.limitar("3M").await;
    for i in 0..8 {
        gravar(&c.a, &format!("p/f{i}.bin"), &dados(i, 700_000));
    }
    let copia = c.comecar(c.pedido("p", "")).await;
    c.esperar("dois inteiros", |c| {
        c.provisorios_agora()
            .values()
            .filter(|d| d.len() == 700_000)
            .count()
            >= 2
    })
    .await;
    let conta = c.conta_b.clone();
    // Durante a cópia, o Esvaziar deixa a pasta dela.
    let r = super::esvaziar_lixeira_da_nuvem(&c.state, &conta, "alias")
        .await
        .unwrap();
    assert!(r.adiado && !r.liberou, "{r:?}");
    c.state.entre_nuvens.cancelar();
    let r = copia.await.unwrap().unwrap();
    assert!(r.cancelada && r.sobrou);
    let sobra = c.provisorios();
    assert!(sobra.len() >= 2);

    // Conta no Medir, e não é item da Lixeira.
    let medida = super::tamanho_da_lixeira_da_nuvem(&c.state, &conta, "alias")
        .await
        .unwrap();
    assert_eq!(medida.count as usize, sobra.len());
    assert!(!c.state.dir.join("lixeira").exists());

    // Hoje fica; com mais de 30 dias, sai.
    super::podar_lixeiras_da_conta(&c.state, &conta, "alias").await;
    assert_eq!(c.provisorios(), sobra);
    let base = c.b.join(".brisasync-lixeira/entre-nuvens");
    let hoje = super::dia_da_lixeira(super::now_ms());
    fs::rename(base.join(&hoje), base.join("2020-01-01")).unwrap();
    super::podar_lixeiras_da_conta(&c.state, &conta, "alias").await;
    assert_eq!(c.provisorios(), Arvore::new());
    assert!(base.is_dir(), "a conexão aberta guarda o ID dela");

    // Outra sobra, e o Esvaziar com nada em curso.
    let copia = c.comecar(c.pedido("p", "")).await;
    c.esperar("um", |c| !c.provisorios_agora().is_empty()).await;
    c.state.entre_nuvens.cancelar();
    copia.await.unwrap();
    let r = super::esvaziar_lixeira_da_nuvem(&c.state, &conta, "alias")
        .await
        .unwrap();
    assert!(r.liberou && !r.adiado, "{r:?}");
    assert_eq!(c.provisorios(), Arvore::new());
    c.limitar("").await;
    let r = c.copiar("p", "").await;
    assert_eq!((r.copiados, r.falhas), (8, 0), "{r:?}");
    assert_eq!(c.no_destino(), arvore(&c.a));
    c.state.rclone.stop().await;
}

/// Pular ou falhar a conferência não desfaz nem desmente a cópia.
#[tokio::test]
async fn conferencia_pulada_nao_e_falha() {
    let Some(c) = Cena::nova("pular", Destino::Pasta).await else {
        return;
    };
    for i in 0..5 {
        gravar(&c.a, &format!("p/f{i}"), &dados(i, 100));
    }
    let state = c.state.clone();
    let pular = tokio::spawn(async move {
        loop {
            let fase = state.entre_nuvens.progresso().map(|p| p.fase);
            if fase == Some(Fase::Movendo) || fase == Some(Fase::Verificando) {
                state.entre_nuvens.pular_conferencia();
            }
            if fase == Some(Fase::Terminada) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    });
    let r = c.copiar("p", "").await;
    pular.await.unwrap();
    assert_eq!((r.copiados, r.falhas, &r.erro), (5, 0, &None), "{r:?}");
    assert!(r.conferencia.is_none() && r.conferencia_pulada);
    c.state.rclone.stop().await;
}

/// O rclone daqui move no servidor sem passar por este computador, e uma nuvem
/// que não saiba fazer isso é recusada antes de copiar.
#[tokio::test]
async fn sem_mover_no_servidor_a_copia_e_recusada() {
    let Some(c) = Cena::nova("semmover", Destino::Pasta).await else {
        return;
    };
    escrever(&c.a, "x/a.txt", "a");
    let mut pedido = c.pedido("x", "");
    pedido.destino.conta = conta_do_tipo(
        "ensemmoverhttp",
        "http",
        &format!("http://127.0.0.1:{}", servir_sem_tamanho()),
    );
    let erro = c.recusa(pedido).await;
    assert_eq!(erro.code.as_deref(), Some("sem_mover"));
    c.state.rclone.stop().await;
}

// ------------------------------------------------------- o que a pessoa lê ---

type Regra = Box<dyn Fn(&str, &str) -> Option<u16> + Send + Sync>;

/// Fica entre o motor e o servidor WebDAV e responde no lugar dele o que `regra`
/// mandar, dados o método e o caminho.
fn intermediar(servidor: &str, regra: Regra) -> String {
    let servidor = servidor.trim_start_matches("http://").to_string();
    let escuta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", escuta.local_addr().unwrap());
    let regra = Arc::new(regra);
    std::thread::spawn(move || {
        for cliente in escuta.incoming().flatten() {
            let (servidor, regra) = (servidor.clone(), regra.clone());
            std::thread::spawn(move || {
                let _ = repassar(cliente, &servidor, &**regra);
            });
        }
    });
    url
}

fn repassar(
    mut cliente: std::net::TcpStream,
    servidor: &str,
    regra: &(dyn Fn(&str, &str) -> Option<u16> + Send + Sync),
) -> std::io::Result<()> {
    let (mut lido, mut pedaco) = (Vec::new(), [0u8; 16 * 1024]);
    let fim = loop {
        if let Some(fim) = lido.windows(4).position(|j| j == b"\r\n\r\n") {
            break fim;
        }
        match cliente.read(&mut pedaco)? {
            0 => return Ok(()),
            n => lido.extend_from_slice(&pedaco[..n]),
        }
    };
    let cabecalho = String::from_utf8_lossy(&lido[..fim]).into_owned();
    let mut partes = cabecalho.split(' ');
    let (metodo, caminho) = (partes.next().unwrap_or(""), partes.next().unwrap_or(""));
    if let Some(codigo) = regra(metodo, caminho) {
        write!(
            cliente,
            "HTTP/1.1 {codigo} Nao\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )?;
        // O corpo que ainda vem é lido até o fim, para a resposta não se perder.
        cliente.shutdown(std::net::Shutdown::Write)?;
        while cliente.read(&mut pedaco)? > 0 {}
        return Ok(());
    }
    let mut destino = std::net::TcpStream::connect(servidor)?;
    // Uma conexão por pedido: a regra precisa ver todos.
    write!(destino, "{cabecalho}\r\nConnection: close\r\n\r\n")?;
    destino.write_all(&lido[fim + 4..])?;
    let (mut ida, mut chegada) = (cliente.try_clone()?, destino.try_clone()?);
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut ida, &mut chegada);
    });
    std::io::copy(&mut destino, &mut cliente)?;
    cliente.shutdown(std::net::Shutdown::Both)
}

impl Cena {
    async fn com_regra(nome: &str, regra: Regra) -> Option<Self> {
        let mut c = Self::nova(nome, Destino::WebDav).await?;
        let url = intermediar(c.url.as_ref().unwrap(), regra);
        c.conta_b = conta_do_tipo(&format!("en{nome}meio"), "webdav", &url);
        Some(c)
    }
}

/// Nada do que a pessoa lê pode ser texto do motor.
fn sem_texto_do_motor(textos: impl IntoIterator<Item = String>) {
    for texto in textos {
        let baixo = texto.to_lowercase();
        for cru in [
            "rclone",
            "http",
            "operations/",
            "sync/",
            "lstat",
            "/tmp",
            "error",
            "failed",
            "directory",
        ] {
            assert!(!baixo.contains(cru), "texto do motor na tela: {texto}");
        }
    }
}

fn textos(r: &ResultadoDaCopia) -> Vec<String> {
    let motivos = r.detalhes_das_falhas.iter().map(|f| f.motivo.clone());
    motivos.chain(r.erro.clone()).collect()
}

fn motivo<'a>(r: &'a ResultadoDaCopia, nome: &str) -> &'a str {
    let falha = r.detalhes_das_falhas.iter().find(|f| f.nome == nome);
    &falha
        .unwrap_or_else(|| panic!("{nome} sem motivo: {r:?}"))
        .motivo
}

#[tokio::test]
async fn cada_arquivo_recusado_diz_o_proprio_motivo() {
    let regra: Regra = Box::new(|metodo, caminho| match metodo {
        "PUT" if caminho.ends_with("/f2.bin") => Some(507),
        "PUT" if caminho.ends_with("/f5.bin") => Some(403),
        _ => None,
    });
    let Some(c) = Cena::com_regra("motivos", regra).await else {
        return;
    };
    for i in 0..7 {
        gravar(&c.a, &format!("p/f{i}.bin"), &dados(i, 3_000));
    }
    let r = c.copiar("p", "").await;
    assert_eq!((r.copiados, r.falhas), (5, 2), "{r:?}");
    assert!(motivo(&r, "f2.bin").contains("cheia"), "{r:?}");
    assert!(motivo(&r, "f5.bin").contains("permissão"), "{r:?}");
    sem_texto_do_motor(textos(&r));
    c.state.rclone.stop().await;
}

#[tokio::test]
async fn sem_permissao_para_mover_e_lugar_de_outro_tipo_sao_ditos() {
    let regra: Regra = Box::new(|metodo, caminho| {
        (metodo == "MOVE" && caminho.ends_with("/negado.txt")).then_some(403)
    });
    let Some(c) = Cena::com_regra("tipos", regra).await else {
        return;
    };
    escrever(&c.a, "p/negado.txt", "n");
    escrever(&c.a, "p/vira-pasta", "arquivo");
    escrever(&c.a, "p/vira-arquivo/x.txt", "x");
    c.pessoa_grava("p/vira-pasta/dentro.txt", "da pessoa").await;
    c.pessoa_grava("p/vira-arquivo", "da pessoa").await;
    let antes = c.no_destino();
    let r = c.copiar("p", "").await;
    assert_eq!((r.copiados, r.falhas), (0, 3), "{r:?}");
    assert!(motivo(&r, "negado.txt").contains("permissão"), "{r:?}");
    let motivo_da_pasta = motivo(&r, "vira-pasta");
    assert!(motivo_da_pasta.contains("já existe uma pasta"), "{r:?}");
    let motivo_do_arquivo = motivo(&r, "vira-arquivo/x.txt");
    assert!(motivo_do_arquivo.contains("já existe um arquivo"), "{r:?}");
    assert_eq!(c.no_destino(), antes);
    sem_texto_do_motor(textos(&r));
    c.state.rclone.stop().await;
}

/// Uma pasta do destino que não se deixa ler no fim não quer dizer que o arquivo
/// está errado.
#[tokio::test]
async fn o_que_a_conferencia_nao_le_nao_e_dito_diferente() {
    let regra: Regra =
        Box::new(|metodo, caminho| (metodo == "PROPFIND" && caminho == "/p/sub/").then_some(403));
    let Some(c) = Cena::com_regra("naole", regra).await else {
        return;
    };
    escrever(&c.a, "p/a.txt", "a");
    escrever(&c.a, "p/sub/x.txt", "x");
    escrever(&c.a, "p/sub/y.txt", "y");
    let r = c.copiar("p", "").await;
    assert_eq!((r.copiados, r.falhas), (3, 0), "{r:?}");
    let conferencia = r.conferencia.unwrap();
    assert_eq!(
        (
            conferencia.conferem,
            conferencia.divergem,
            conferencia.sem_como_saber
        ),
        (1, 0, 2),
        "{conferencia:?}"
    );
    c.state.rclone.stop().await;
}

#[tokio::test]
async fn motor_morto_diz_o_que_fazer_sem_texto_do_motor() {
    let Some(c) = Cena::nova("morto", Destino::Pasta).await else {
        return;
    };
    c.limitar("1M").await;
    gravar(&c.a, "p/g.bin", &dados(1, 4_000_000));
    let copia = c.comecar(c.pedido("p", "")).await;
    c.esperar("envio", |c| !c.provisorios_agora().is_empty())
        .await;
    c.matar_o_motor().await;
    let r = copia.await.unwrap().unwrap();
    assert!(r.erro.as_ref().unwrap().contains("repita"), "{r:?}");
    sem_texto_do_motor(textos(&r));
}

/// O pedido chegou com a conta já removida (ou sendo removida).
#[tokio::test]
async fn conta_que_nao_existe_mais_e_recusada() {
    let Some(c) = Cena::nova("semconta", Destino::Pasta).await else {
        return;
    };
    escrever(&c.a, "p/a.txt", "a");
    for lado in 0..2 {
        let mut pedido = c.pedido("p", "");
        let conta = "brisatestenuncaexistiu".to_string();
        if lado == 0 {
            pedido.origem.conta = conta;
        } else {
            pedido.destino.conta = conta;
        }
        let erro = c.recusa(pedido).await;
        assert_eq!(erro.message, "conta não encontrada");
    }
    c.tudo_solto().await;
    c.state.rclone.stop().await;
}

/// O motor parou de responder: não se sabe se o envio cancelado ainda grava no lote.
#[cfg(unix)]
#[tokio::test]
async fn parada_nao_confirmada_nao_reaproveita_o_lote() {
    let Some(c) = Cena::nova("congelado", Destino::Pasta).await else {
        return;
    };
    c.limitar("1M").await;
    gravar(&c.a, "p/g.bin", &dados(1, 5_000_000));
    let copia = c.comecar(c.pedido("p", "")).await;
    c.esperar("envio", |c| !c.provisorios_agora().is_empty())
        .await;
    // É por ele que a próxima cópia acharia o mesmo lote.
    let registros = || {
        let pasta = fs::read_dir(c.state.dir.join("copias-entre-nuvens")).unwrap();
        let nomes = pasta.map(|item| item.unwrap().file_name().into_string().unwrap());
        nomes.filter(|nome| nome.ends_with(".json")).count()
    };
    assert_eq!(registros(), 1);
    let pid = c.state.rclone.pid().await.unwrap().to_string();
    let sinal = |qual: &str| {
        let feito = std::process::Command::new("kill")
            .args([qual, &pid])
            .status();
        assert!(feito.unwrap().success());
    };
    sinal("-STOP");
    c.state.entre_nuvens.cancelar();
    let r = copia.await.unwrap().unwrap();
    sinal("-CONT");
    assert!(r.cancelada, "{r:?}");
    assert_eq!(registros(), 0, "a próxima cópia usaria o mesmo lote");
    c.limitar("").await;
    let r = c.copiar("p", "").await;
    assert_eq!((r.copiados, r.falhas), (1, 0), "{r:?}");
    assert_eq!(c.no_destino(), arvore(&c.a));
    c.state.rclone.stop().await;
}

/// Uma retentativa que caiu durante a reserva se perdeu: a rodada vem ao fim, também
/// de uma cópia que não pôs nada no destino.
#[tokio::test]
async fn pasta_que_esperou_ganha_uma_rodada_mesmo_sem_nada_copiado() {
    let Some(c) = Cena::nova("depois", Destino::Pasta).await else {
        return;
    };
    let local = c.raiz.join("l1");
    escrever(&local, "daqui.txt", "x");
    let mut p1 = perfil_real("p1", &c.conta_b, &local);
    p1.remote_path = "g".into();
    p1.modo = Modo::ParaNuvem;
    p1.last_sync = None;
    c.state.profiles.lock().await.push(p1);
    c.limitar("1M").await;
    gravar(&c.a, "g/g.bin", &dados(1, 3_000_000));
    let copia = c.comecar(c.pedido("g", "")).await;
    c.state.entre_nuvens.cancelar();
    let r = copia.await.unwrap().unwrap();
    assert!(r.cancelada && r.copiados == 0);
    depois(&c.state, &c.pedido("g", ""), &r).await;
    c.esperar("a rodada", |c| c.b.join("g/daqui.txt").exists())
        .await;
    c.state.rclone.stop().await;
}

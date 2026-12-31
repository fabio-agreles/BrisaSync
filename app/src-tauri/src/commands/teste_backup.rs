//! A rodada de backup em um sentido, com o rclone de verdade: nos dois modos,
//! nada some nem é trocado no destino sem estar na lixeira ou voltar dela, e
//! nada é escrito na origem.

use super::backup::ORIGEM_VAZIA;
use super::devolucao::{
    devolver_em_segundo_plano, devolver_ou_avisar, dia_pendente, gravar_marca, ler_marca, Marca,
};
use super::files::{
    esvaziar_lixeira_da_nuvem, esvaziar_lixeira_local, separar_lixeira_local, varrer_lixeira,
};
use super::perfis::{aplicar_edicao, remover_pasta, tirar_sinal_antigo};
use super::previa::prever;
use super::sincronia::*;
use super::teste_bisync::{
    achar_rclone, conta_de_teste, escrever, pasta_temporaria, perfil_real, walk, LimpezaDoCache,
};
use super::{start_profile, start_profile_auto, start_profile_confirmando_exclusoes};
use crate::models::Modo;
use crate::monitor;
use crate::state::AppState;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

const MODOS: [Modo; 2] = [Modo::ParaNuvem, Modo::DaNuvem];
const MB: usize = 1 << 20;
const SINAL: &str = ".brisasync-backup";

pub(super) struct Cena {
    raiz: PathBuf,
    base: PathBuf,
    nuvem: PathBuf,
    local: PathBuf,
    modo: Modo,
    pub(super) state: AppState,
    _limpeza: LimpezaDoCache,
}

/// Conteúdo de cada arquivo, pelo caminho relativo.
type Arvore = BTreeMap<String, Vec<u8>>;

/// Sem o arquivo-sinal do app.
fn arvore(dir: &Path) -> Arvore {
    walk(dir)
        .into_iter()
        .filter(|p| *p != dir.join(SINAL))
        .map(|p| {
            let rel = p.strip_prefix(dir).unwrap_or(&p).to_string_lossy();
            (rel.replace('\\', "/"), fs::read(dir.join(&p)).unwrap())
        })
        .collect()
}

/// Escreve com a data `idade` segundos atrás.
fn escrever_em(dir: &Path, nome: &str, conteudo: &[u8], idade: u64) {
    let caminho = dir.join(nome);
    fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    fs::write(&caminho, conteudo).unwrap();
    datar(&caminho, idade);
}

fn datar(caminho: &Path, idade: u64) {
    fs::File::options()
        .write(true)
        .open(caminho)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(idade))
        .unwrap();
}

impl Cena {
    pub(super) async fn nova(nome: &str, modo: &Modo) -> Option<Self> {
        if !achar_rclone() {
            assert!(
                std::env::var_os("CI").is_none(),
                "rclone não encontrado no CI"
            );
            eprintln!("rclone não encontrado: teste pulado");
            return None;
        }
        let sufixo = if *modo == Modo::ParaNuvem {
            "sobe"
        } else {
            "desce"
        };
        let nome = format!("bk{nome}{sufixo}");
        let raiz = pasta_temporaria(&nome);
        let (base, local) = (raiz.join("base"), raiz.join("local"));
        let nuvem = base.join("nuvem");
        fs::create_dir_all(&nuvem).unwrap();
        fs::create_dir_all(&local).unwrap();
        let conta = conta_de_teste(&nome, &base);
        let state = AppState::load(raiz.join("dados"));
        let limpeza = LimpezaDoCache::preparar(&state, &raiz).await;
        let mut perfil = perfil_real("p", &conta, &local);
        perfil.modo = modo.clone();
        perfil.last_sync = None;
        state.profiles.lock().await.push(perfil);
        Some(Self {
            raiz,
            base,
            nuvem,
            local,
            modo: modo.clone(),
            state,
            _limpeza: limpeza,
        })
    }

    pub(super) fn origem(&self) -> &Path {
        if self.modo == Modo::ParaNuvem {
            &self.local
        } else {
            &self.nuvem
        }
    }

    pub(super) fn destino(&self) -> &Path {
        if self.modo == Modo::ParaNuvem {
            &self.nuvem
        } else {
            &self.local
        }
    }

    fn lixeira(&self) -> PathBuf {
        if self.modo == Modo::ParaNuvem {
            self.base.join(".brisasync-lixeira/p")
        } else {
            self.state.dir.join("lixeira/p")
        }
    }

    /// Todos os conteúdos guardados na lixeira.
    fn na_lixeira(&self) -> Vec<Vec<u8>> {
        arvore(&self.lixeira()).into_values().collect()
    }

    /// O que ainda vai voltar da lixeira da rodada pendente.
    fn lixeira_da_marca(&self) -> Arvore {
        match ler_marca(&self.state.dir, "p").unwrap() {
            None => Arvore::new(),
            Some(marca) if self.modo == Modo::DaNuvem => arvore(Path::new(&marca.lixeira)),
            Some(marca) => arvore(&self.base.join(marca.lixeira.split_once(':').unwrap().1)),
        }
    }

    pub(super) fn tem_marca(&self) -> bool {
        ler_marca(&self.state.dir, "p").unwrap().is_some()
    }

    async fn erro(&self) -> (Option<String>, Option<String>) {
        let p = self.state.profiles.lock().await[0].clone();
        (p.last_error, p.last_error_code)
    }

    /// Do pedido à conclusão, como o monitor. `Err` = a rodada não começou.
    pub(super) async fn rodar(&self) -> Result<(), crate::error::AppError> {
        start_profile(&self.state, "p", false).await?;
        self.concluir().await;
        Ok(())
    }

    pub(super) async fn concluir(&self) {
        concluir(&self.state).await;
    }

    pub(super) async fn lento(&self, taxa: &str) {
        let mut ajustes = self.state.settings.lock().await;
        ajustes.bandwidth_up = taxa.into();
        ajustes.bandwidth_down = taxa.into();
    }

    /// Começa uma rodada lenta e espera ela já ter tirado e trocado arquivos.
    pub(super) async fn comecar_devagar(&self) {
        self.comecar_devagar_com(4).await;
    }

    async fn comecar_devagar_com(&self, trocas: usize) {
        self.lento("3M").await;
        start_profile(&self.state, "p", false)
            .await
            .expect("rodada");
        for _ in 0..200 {
            if walk(&self.lixeira()).len() >= trocas {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(self.tem_marca(), "a marca é gravada antes de disparar");
        self.lento("").await;
    }

    pub(super) async fn encerrar(self) {
        self.state.rclone.stop().await;
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

/// O que o monitor faz a cada tique, até não sobrar rodada.
async fn concluir(state: &AppState) {
    for _ in 0..1200 {
        let pendentes = state.pending_jobs().await;
        if pendentes.is_empty() {
            return;
        }
        for (id, record) in pendentes {
            if !monitor::aplicar_se_terminou(state, id, record.geracao).await {
                monitor::ler_tarefa(state, id, record.geracao).await;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("a rodada não terminou");
}

#[cfg(unix)]
async fn matar_o_motor(state: &AppState) {
    let pid = state.rclone.pid().await.expect("motor vivo");
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
    while state.rclone.is_running().await {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    for (id, record) in state.pending_jobs().await {
        if state.concluir_se_pendente(id, record.geracao).await {
            monitor::desfecho_de_orfao(state, &record).await;
        }
    }
}

fn mudancas(entrada: &crate::models::ActivityEntry) -> usize {
    entrada.files.len() + entrada.files_omitted.values().sum::<u32>() as usize
}

#[tokio::test]
async fn copia_guarda_o_que_troca_e_nunca_apaga() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("copia", modo).await else {
            return;
        };
        c.state.settings.lock().await.ignore_rules = vec!["*.tmp".into()];
        c.state.profiles.lock().await[0].excluded_folders = vec!["Fora".into()];
        let (o, d) = (c.origem(), c.destino());
        escrever_em(o, "sub/é - novo {1} 🌊.txt", b"novo", 50);
        escrever_em(o, "mudou.txt", b"v2", 50);
        escrever_em(d, "mudou.txt", b"v1", 90);
        escrever_em(o, "editado-la.txt", b"origem", 90);
        escrever_em(d, "editado-la.txt", b"mexido no destino", 10);
        escrever_em(d, "so-do-destino.txt", b"meu", 90);
        escrever_em(o, "so-a-data.txt", b"igual", 50);
        escrever_em(d, "so-a-data.txt", b"igual", 90);
        escrever_em(o, "ignorado.tmp", b"x", 50);
        escrever_em(o, "Fora/x.txt", b"x", 50);
        let origem = arvore(o);
        c.rodar().await.unwrap();

        assert_eq!(arvore(o), origem, "a origem mudou");
        let copiado = arvore(d);
        assert_eq!(copiado["sub/é - novo {1} 🌊.txt"], b"novo");
        assert_eq!(copiado["mudou.txt"], b"v2");
        assert_eq!(copiado["editado-la.txt"], b"origem");
        assert_eq!(copiado["so-do-destino.txt"], b"meu");
        assert_eq!(copiado.len(), 5, "{:?}", copiado.keys());
        let mut guardados = c.na_lixeira();
        guardados.sort();
        assert_eq!(guardados, [b"mexido no destino".to_vec(), b"v1".to_vec()]);
        assert!(!c.tem_marca(), "rodada limpa tira a marca");
        let perfil = c.state.profiles.lock().await[0].clone();
        assert!(perfil.last_sync.is_some() && perfil.last_error.is_none());
        assert!(!perfil.resync_needed && !perfil.deletes_blocked);
        let feito = c.state.activity.lock().await[0].clone();
        assert_eq!(mudancas(&feito), 3, "{feito:?}");
        let acao = if *modo == Modo::ParaNuvem {
            "sent"
        } else {
            "received"
        };
        assert!(feito.files.iter().all(|f| f.action == acao), "{feito:?}");

        // Sem mudança, a automática não copia nem aparece na atividade.
        let linhas = c.state.activity.lock().await.len();
        start_profile_auto(&c.state, "p").await.unwrap();
        c.concluir().await;
        assert_eq!(c.state.activity.lock().await.len(), linhas);
        assert_eq!(c.na_lixeira().len(), 2);

        // Apagado na origem continua no destino; trocado de novo no mesmo dia,
        // a lixeira guarda todas as versões.
        fs::remove_file(o.join("sub/é - novo {1} 🌊.txt")).unwrap();
        for (versao, idade) in [(b"v3", 40), (b"v4", 30)] {
            escrever_em(o, "mudou.txt", versao, idade);
            c.rodar().await.unwrap();
        }
        assert_eq!(arvore(d)["sub/é - novo {1} 🌊.txt"], b"novo");
        for versao in [b"v1", b"v2", b"v3"] {
            assert!(c.na_lixeira().contains(&versao.to_vec()));
        }
        assert!(!c.state.dir.join("listas").exists(), "sem listas de bisync");
        c.encerrar().await;
    }
}

#[tokio::test]
async fn origem_vazia_ou_ausente_e_erro_e_nada_muda() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("origem", modo).await else {
            return;
        };
        escrever_em(c.origem(), "a.txt", b"a", 50);
        c.rodar().await.unwrap();
        fs::remove_file(c.origem().join("a.txt")).unwrap();
        let erro = c.rodar().await.unwrap_err();
        assert_eq!(erro.code.as_deref(), Some(ORIGEM_VAZIA), "{erro}");
        assert_eq!(arvore(c.destino()).len(), 1);
        // Escolha da pessoa: roda, e ainda assim nada some.
        start_profile(&c.state, "p", true).await.unwrap();
        c.concluir().await;
        assert_eq!(arvore(c.destino()).len(), 1);
        assert_eq!(c.erro().await, (None, None));

        fs::remove_dir(c.origem()).unwrap();
        for resync in [false, true] {
            let r = start_profile(&c.state, "p", resync).await;
            c.concluir().await;
            assert!(r.is_err() || c.erro().await.0.is_some(), "{modo:?}");
            assert!(!c.origem().exists(), "{modo:?}: a origem foi criada");
            assert_eq!(arvore(c.destino()).len(), 1);
            assert!(c.state.vez_da_rodada.try_lock().is_ok());
        }
        assert!(c.state.pastas_em_andamento().await.is_empty());
        c.encerrar().await;
    }
}

/// Disco externo desmontado no destino: nem a pasta é criada, nem a que ficou
/// vazia no lugar dele enche o disco do sistema.
#[tokio::test]
async fn pasta_do_computador_ausente_nao_e_criada() {
    let Some(c) = Cena::nova("disco", &Modo::DaNuvem).await else {
        return;
    };
    escrever_em(c.origem(), "a.txt", b"a", 50);
    // Também na primeira rodada: a pasta é criada só no cadastro.
    fs::remove_dir(&c.local).unwrap();
    assert!(c.rodar().await.is_err());
    assert!(!c.local.exists());
    fs::create_dir(&c.local).unwrap();
    c.rodar().await.unwrap();

    fs::rename(&c.local, c.raiz.join("desmontado")).unwrap();
    assert!(c.rodar().await.is_err());
    assert!(!c.local.exists());
    fs::create_dir(&c.local).unwrap();
    assert!(c.rodar().await.is_err());
    assert!(walk(&c.local).is_empty());
    start_profile(&c.state, "p", true).await.unwrap();
    c.concluir().await;
    assert_eq!(arvore(&c.local).len(), 1);
    c.encerrar().await;
}

#[tokio::test]
async fn trezentos_novos_tem_o_total_certo() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("trezentos", modo).await else {
            return;
        };
        for i in 0..300 {
            escrever(c.origem(), &format!("d{}/f{i}.txt", i % 7), "x");
        }
        c.rodar().await.unwrap();
        let feito = c.state.activity.lock().await[0].clone();
        assert_eq!(mudancas(&feito), 300);
        assert!(!feito.files.is_empty() && feito.files.len() <= 80);
        c.encerrar().await;
    }
}

/// Muitos iguais empurram o nome para fora da memória do motor: a contagem fica.
#[tokio::test]
async fn sem_o_nome_a_atividade_mostra_a_contagem() {
    let Some(c) = Cena::nova("contagem", &Modo::ParaNuvem).await else {
        return;
    };
    for i in 0..1500 {
        escrever(&c.local, &format!("d{}/f{i}.txt", i % 9), "x");
    }
    c.rodar().await.unwrap();
    for i in 0..10 {
        escrever(&c.local, &format!("d{}/novo{i}.txt", i % 9), "n");
    }
    c.rodar().await.unwrap();
    let feito = c.state.activity.lock().await[0].clone();
    assert_eq!(mudancas(&feito), 10, "{feito:?}");
    assert!(feito.files.iter().all(|f| f.name.contains("novo")));
    c.encerrar().await;
}

#[tokio::test]
async fn backup_e_dois_sentidos_vao_em_fila() {
    let Some(c) = Cena::nova("fila", &Modo::ParaNuvem).await else {
        return;
    };
    let outra = c.raiz.join("outra");
    escrever(&outra, "o.txt", "outra");
    let mut perfil = c.state.profiles.lock().await[0].clone();
    perfil.id = "q".into();
    perfil.modo = Modo::DoisSentidos;
    perfil.resync_needed = true;
    perfil.remote_path = "outra-nuvem".into();
    perfil.local_path = outra.to_string_lossy().into();
    c.state.profiles.lock().await.push(perfil);
    for i in 0..30 {
        escrever(&c.local, &format!("f{i}.txt"), "x");
    }
    let vigia = async {
        for _ in 0..1200 {
            let ativas = c.state.pending_jobs().await;
            assert!(ativas.len() <= 1, "duas rodadas ao mesmo tempo");
            concluir(&c.state).await;
            let feitas = c.state.activity.lock().await.len();
            if feitas >= 2 && c.state.pastas_em_andamento().await.is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("a fila parou");
    };
    let (a, b, ()) = tokio::join!(
        start_profile_auto(&c.state, "p"),
        start_profile_auto(&c.state, "q"),
        vigia
    );
    a.unwrap();
    b.unwrap();
    let atividade = c.state.activity.lock().await.clone();
    let de = |id: &str| {
        atividade
            .iter()
            .filter(|e| e.profile.as_deref() == Some(id))
            .map(mudancas)
            .max()
    };
    assert_eq!((de("p"), de("q")), (Some(30), Some(1)));
    assert!(c.base.join("outra-nuvem/o.txt").is_file());
    c.encerrar().await;
}

/// Estado de dois sentidos numa pasta de backup (arquivo mexido, versão antiga
/// do cadastro) não a prende, e a confirmação de exclusões é uma rodada comum.
#[tokio::test]
async fn estados_do_bisync_nao_prendem_o_backup() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("estados", modo).await else {
            return;
        };
        escrever_em(c.origem(), "a.txt", b"a", 50);
        {
            let mut perfis = c.state.profiles.lock().await;
            perfis[0].resync_needed = true;
            perfis[0].deletes_blocked = true;
            perfis[0].last_error_code = Some("ressincronizar".into());
        }
        start_profile_confirmando_exclusoes(&c.state, "p")
            .await
            .unwrap();
        c.concluir().await;
        let p = c.state.profiles.lock().await[0].clone();
        assert!(!p.resync_needed && !p.deletes_blocked && p.last_sync.is_some());
        assert_eq!(p.itens_na_ultima_rodada, None);
        assert_eq!(arvore(c.destino()).len(), 1);
        c.encerrar().await;
    }
}

#[tokio::test]
async fn previa_conta_e_nao_muda_nada() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("previa", modo).await else {
            return;
        };
        for i in 0..150 {
            escrever_em(c.origem(), &format!("n{i}.txt"), b"abc", 50);
        }
        escrever_em(c.origem(), "mudou.txt", b"v2", 50);
        escrever_em(c.destino(), "mudou.txt", b"v1", 90);
        escrever_em(c.destino(), "so-la.txt", b"x", 90);
        let (o, d) = (arvore(c.origem()), arvore(c.destino()));
        let previa = prever(&c.state, "p").await.unwrap();
        let (cheio, vazio) = if *modo == Modo::ParaNuvem {
            (&previa.enviar, &previa.baixar)
        } else {
            (&previa.baixar, &previa.enviar)
        };
        // Com uma troca no meio, o motor não diz o tamanho certo.
        assert_eq!((cheio.quantos, cheio.bytes), (151, None));
        assert!(!cheio.nomes.is_empty() && cheio.nomes.len() <= 80);
        assert_eq!(vazio.quantos, 0);
        assert_eq!(
            previa.apagar_aqui.quantos + previa.apagar_na_nuvem.quantos,
            0
        );
        assert!(!previa.ressincroniza && previa.barrada.is_none() && !previa.parcial);
        assert_eq!((arvore(c.origem()), arvore(c.destino())), (o, d));
        assert!(c.na_lixeira().is_empty() && !c.tem_marca());
        assert!(c.state.activity.lock().await.is_empty());
        assert_eq!(c.state.profiles.lock().await[0].last_sync, None);
        // A simulação não vaza para a rodada.
        c.rodar().await.unwrap();
        assert_eq!(arvore(c.destino()).len(), 152);
        escrever_em(c.origem(), "mais.txt", b"abcde", 40);
        let previa = prever(&c.state, "p").await.unwrap();
        let cheio = if *modo == Modo::ParaNuvem {
            previa.enviar
        } else {
            previa.baixar
        };
        assert_eq!((cheio.quantos, cheio.bytes), (1, Some(5)));
        c.encerrar().await;
    }
}

/// A prévia não cria a pasta que falta do lado da nuvem e pode ser cancelada.
#[tokio::test]
async fn previa_sem_a_pasta_da_nuvem_nao_a_cria() {
    let Some(c) = Cena::nova("previafalta", &Modo::ParaNuvem).await else {
        return;
    };
    escrever_em(&c.local, "a.txt", b"abc", 50);
    fs::remove_dir(&c.nuvem).unwrap();
    assert_eq!(prever(&c.state, "p").await.unwrap().enviar.quantos, 1);
    assert!(!c.nuvem.exists());
    c.encerrar().await;
}

/// Doze arquivos de 1 MB, todos mudados na origem.
async fn doze_mudados(c: &Cena) -> Arvore {
    mudados(c, 12)
}

fn mudados(c: &Cena, quantos: usize) -> Arvore {
    for i in 0..quantos {
        escrever_em(c.origem(), &format!("g{i:02}.bin"), &vec![b'N'; MB], 50);
        escrever_em(c.destino(), &format!("g{i:02}.bin"), &vec![b'V'; MB], 90);
    }
    // O destino nunca fica vazio: vazio é disco desconectado.
    escrever_em(c.origem(), "fica.txt", b"fica", 90);
    escrever_em(c.destino(), "fica.txt", b"fica", 90);
    arvore(c.destino())
}

/// Nada do que estava no destino pode faltar.
fn conferir_volta(c: &Cena, antes: &Arvore) {
    let agora = arvore(c.destino());
    for nome in antes.keys() {
        let volta = agora.get(nome).unwrap_or_else(|| panic!("falta {nome}"));
        assert!(volta == &vec![b'N'; MB] || volta == &antes[nome], "{nome}");
    }
}

#[tokio::test]
async fn parada_no_meio_devolve_o_que_saiu() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("parada", modo).await else {
            return;
        };
        let antes = mudados(&c, 40);
        let origem = arvore(c.origem());
        c.comecar_devagar().await;
        assert_eq!(stop_profile_jobs(&c.state, "p").await, 0);
        assert!(c.tem_marca());
        let faltavam = antes
            .keys()
            .filter(|nome| !c.destino().join(nome).exists())
            .count();
        assert!(faltavam > 0, "a parada não pegou o meio da troca");
        // Só parte das antigas saiu (`MaxBacklog`).
        let sairam = c.na_lixeira().len();
        assert!(
            sairam < 40,
            "todas as versões antigas saíram antes das novas"
        );

        // Pausado: fica para depois.
        c.state.paused.store(true, Ordering::SeqCst);
        devolver_em_segundo_plano(&c.state).await;
        assert!(c.tem_marca());
        c.state.paused.store(false, Ordering::SeqCst);

        assert!(devolver_em_segundo_plano(&c.state).await);
        assert!(!c.tem_marca());
        conferir_volta(&c, &antes);
        assert_eq!(c.na_lixeira().len(), sairam, "é cópia: nada sai da lixeira");
        assert!(c.state.pastas_em_andamento().await.is_empty());
        c.rodar().await.unwrap();
        assert_eq!(arvore(c.destino()), origem);
        assert_eq!(arvore(c.origem()), origem);
        // O que a rodada parada copiou também foi contado.
        let feito = c.state.activity.lock().await[0].clone();
        assert!(mudancas(&feito) >= 40, "{feito:?}");
        c.encerrar().await;
    }
}

/// Com o motor morto, a devolução fica para a rodada seguinte; mesmo que a origem
/// não tenha mais os arquivos, eles voltam ao destino.
#[cfg(unix)]
#[tokio::test]
async fn motor_morto_e_origem_apagada_devolvem_na_rodada_seguinte() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("morto", modo).await else {
            return;
        };
        let antes = doze_mudados(&c).await;
        c.comecar_devagar().await;
        matar_o_motor(&c.state).await;
        assert!(c.tem_marca());
        assert_eq!(c.erro().await.1.as_deref(), Some("motor_parou"));
        for nome in antes.keys() {
            fs::remove_file(c.origem().join(nome)).unwrap();
        }
        escrever_em(c.origem(), "outro.txt", b"outro", 50);
        // App reaberto: só o disco lembra.
        let reaberto = AppState::load(c.state.dir.clone());
        *reaberto.profiles.lock().await = c.state.profiles.lock().await.clone();
        start_profile(&reaberto, "p", false).await.unwrap();
        concluir(&reaberto).await;
        assert!(!c.tem_marca());
        conferir_volta(&c, &antes);
        assert_eq!(arvore(c.destino())["outro.txt"], b"outro");
        reaberto.rclone.stop().await;
        c.encerrar().await;
    }
}

/// Pausar no meio da devolução a interrompe na hora; ela recomeça depois.
#[tokio::test]
async fn pausa_no_meio_da_devolucao_nao_perde_a_marca() {
    let Some(c) = Cena::nova("pausadev", &Modo::ParaNuvem).await else {
        return;
    };
    let antes = mudados(&c, 40);
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    // O motor segue no limite de velocidade da rodada.
    let pausar = async {
        tokio::time::sleep(Duration::from_millis(700)).await;
        c.state.paused.store(true, Ordering::SeqCst);
        std::time::Instant::now()
    };
    let (_, pausou_em) = tokio::join!(devolver_em_segundo_plano(&c.state), pausar);
    assert!(pausou_em.elapsed() < Duration::from_secs(5));
    assert!(c.tem_marca(), "a devolução terminou antes da pausa");
    assert!(c.state.vez_da_rodada.try_lock().is_ok());
    assert!(c.state.pastas_em_andamento().await.is_empty());
    assert_eq!(c.erro().await, (None, None), "pausa não é erro");
    c.state.paused.store(false, Ordering::SeqCst);
    assert!(devolver_em_segundo_plano(&c.state).await);
    conferir_volta(&c, &antes);
    c.encerrar().await;
}

#[tokio::test]
async fn origem_alterada_durante_a_copia_devolve_a_antiga() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("alterada", modo).await else {
            return;
        };
        escrever_em(c.origem(), "muda.bin", &vec![b'N'; 6 * MB], 50);
        escrever_em(c.destino(), "muda.bin", &vec![b'V'; 6 * MB], 90);
        escrever_em(c.origem(), "fica.txt", b"fica", 90);
        escrever_em(c.destino(), "fica.txt", b"fica", 90);
        c.lento("3M").await;
        start_profile(&c.state, "p", false).await.unwrap();
        tokio::time::sleep(Duration::from_millis(800)).await;
        use std::io::Write;
        let mut arquivo = fs::File::options()
            .append(true)
            .open(c.origem().join("muda.bin"))
            .unwrap();
        arquivo.write_all(b"mais").unwrap();
        drop(arquivo);
        c.lento("").await;
        c.concluir().await;
        assert!(c.erro().await.0.is_some(), "a rodada não terminou limpa");
        assert!(c.tem_marca() && !c.destino().join("muda.bin").exists());
        assert!(devolver_em_segundo_plano(&c.state).await);
        assert_eq!(arvore(c.destino())["muda.bin"], vec![b'V'; 6 * MB]);
        c.rodar().await.unwrap();
        assert_eq!(arvore(c.destino()), arvore(c.origem()));
        assert_eq!(c.erro().await, (None, None));
        c.encerrar().await;
    }
}

#[tokio::test]
async fn devolucao_nao_passa_por_cima_do_que_ja_esta_la() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("nolugar", modo).await else {
            return;
        };
        let antes = doze_mudados(&c).await;
        c.comecar_devagar().await;
        stop_profile_jobs(&c.state, "p").await;
        let falta = antes
            .keys()
            .find(|nome| !c.destino().join(nome).exists())
            .unwrap()
            .clone();
        escrever_em(c.destino(), &falta, b"feito agora", 200);
        assert!(devolver_em_segundo_plano(&c.state).await);
        let agora = arvore(c.destino());
        assert_eq!(agora[&falta], b"feito agora");
        assert_eq!(agora.len(), 13);
        c.encerrar().await;
    }
}

#[tokio::test]
async fn devolucao_que_falha_mantem_a_marca_e_barra_a_rodada() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("falha", modo).await else {
            return;
        };
        let antes = doze_mudados(&c).await;
        c.comecar_devagar().await;
        stop_profile_jobs(&c.state, "p").await;
        let guardado = c.raiz.join("fora");
        fs::rename(c.destino(), &guardado).unwrap();
        // Na nuvem, um arquivo no lugar da pasta; no computador, o disco saiu.
        if *modo == Modo::ParaNuvem {
            fs::write(c.destino(), b"arquivo").unwrap();
        }
        let na_lixeira = c.na_lixeira().len();
        devolver_em_segundo_plano(&c.state).await;
        assert!(c.tem_marca());
        assert!(c.erro().await.0.is_some(), "a pasta mostra o erro");
        let erro = c.rodar().await.unwrap_err();
        assert!(c.tem_marca(), "{erro}");
        assert!(c.state.pending_jobs().await.is_empty(), "a rodada começou");
        assert_eq!(c.na_lixeira().len(), na_lixeira);
        assert!(c.state.vez_da_rodada.try_lock().is_ok());

        if *modo == Modo::ParaNuvem {
            fs::remove_file(c.destino()).unwrap();
        }
        fs::rename(&guardado, c.destino()).unwrap();
        c.rodar().await.unwrap();
        assert!(!c.tem_marca());
        conferir_volta(&c, &antes);
        assert_eq!(c.erro().await, (None, None));
        c.encerrar().await;
    }
}

/// Marca que não se deixa ler: não dá para saber o que falta, então não roda.
#[tokio::test]
async fn marca_ilegivel_barra_a_rodada_com_erro() {
    let Some(c) = Cena::nova("ilegivel", &Modo::ParaNuvem).await else {
        return;
    };
    escrever_em(&c.local, "a.txt", b"a", 50);
    escrever(&c.state.dir, "devolucoes/p.json", "lixo");
    assert!(c.rodar().await.is_err());
    assert!(walk(&c.nuvem).is_empty());
    c.encerrar().await;
}

/// Removida com marca pendente: devolve antes; se não der, avisa.
#[tokio::test]
async fn remover_a_pasta_devolve_ou_avisa() {
    for modo in &MODOS {
        for da_certo in [true, false] {
            let Some(c) = Cena::nova("remover", modo).await else {
                return;
            };
            let antes = doze_mudados(&c).await;
            c.comecar_devagar().await;
            stop_profile_jobs(&c.state, "p").await;
            if !da_certo {
                fs::rename(c.destino(), c.raiz.join("fora")).unwrap();
                if *modo == Modo::ParaNuvem {
                    fs::write(c.destino(), b"arquivo").unwrap();
                }
            }
            c.state.activity.lock().await.clear();
            devolver_ou_avisar(&c.state, "p").await;
            assert!(!c.tem_marca(), "a pasta vai sumir: nada a lembrar");
            if da_certo {
                conferir_volta(&c, &antes);
            } else {
                let aviso = c.state.activity.lock().await[0].clone();
                assert_eq!(aviso.kind, "error");
                assert!(aviso.detail.contains("lixeira"), "{aviso:?}");
            }
            c.encerrar().await;
        }
    }
}

/// O aviso promete 30 dias na lixeira: contam de quando o app desistiu de devolver, e
/// não de quando a cópia parou.
#[tokio::test]
async fn ao_desistir_da_devolucao_os_30_dias_contam_dali() {
    const DIA: u64 = 86_400_000;
    let Some(c) = Cena::nova("trintadias", &Modo::DaNuvem).await else {
        return;
    };
    doze_mudados(&c).await;
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    let agora = super::now_ms();
    // A cópia parou há 40 dias.
    varrer_lixeira(&c.state.dir, agora - 40 * DIA);
    let guardados = c.na_lixeira().len();
    assert!(guardados > 0);
    fs::rename(c.destino(), c.raiz.join("fora")).unwrap();
    devolver_ou_avisar(&c.state, "p").await;
    assert!(!c.tem_marca());
    for dias in [0, 29] {
        varrer_lixeira(&c.state.dir, agora + dias * DIA);
        assert_eq!(c.na_lixeira().len(), guardados, "{dias} dias");
    }
    varrer_lixeira(&c.state.dir, agora + 31 * DIA);
    assert!(c.na_lixeira().is_empty());
    c.encerrar().await;

    // Na nuvem, é a pasta do dia que não vence.
    let Some(c) = Cena::nova("trintanuvem", &Modo::ParaNuvem).await else {
        return;
    };
    doze_mudados(&c).await;
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    let marca = ler_marca(&c.state.dir, "p").unwrap().unwrap();
    let (conta, caminho) = marca.lixeira.split_once(':').unwrap();
    let (base, dia) = caminho
        .rsplit_once('/')
        .unwrap()
        .0
        .rsplit_once('/')
        .unwrap();
    fs::rename(c.destino(), c.raiz.join("fora")).unwrap();
    fs::write(c.destino(), b"arquivo").unwrap();
    devolver_ou_avisar(&c.state, "p").await;
    assert!(!c.tem_marca());
    let guarda = |dias: u64| dia_pendente(&c.state.dir, conta, base, dia, agora + dias * DIA);
    assert!(guarda(0) && guarda(29));
    assert!(!guarda(31));
    c.encerrar().await;
}

/// Rodada que o motor não confirmou e o app não registrou, ainda copiando: a
/// seguinte a para antes de devolver.
#[tokio::test]
async fn rodada_sem_registro_e_parada_antes_da_devolucao() {
    let Some(c) = Cena::nova("incerta", &Modo::ParaNuvem).await else {
        return;
    };
    let antes = mudados(&c, 40);
    c.comecar_devagar().await;
    c.state.jobs.lock().await.clear();
    let copias = || async {
        let lista = c
            .state
            .rclone
            .call("job/list", serde_json::json!({}), Duration::from_secs(5));
        lista.await.unwrap()["runningIds"].as_array().unwrap().len()
    };
    // A própria consulta conta como uma.
    assert_eq!(copias().await, 2);
    assert!(devolver_em_segundo_plano(&c.state).await);
    assert_eq!(copias().await, 1);
    assert!(!c.tem_marca());
    conferir_volta(&c, &antes);
    c.encerrar().await;
}

/// Mudou o destino com a devolução pendente: o antigo é que recebe de volta e,
/// se ele não existe mais, a pasta não fica presa nele.
#[tokio::test]
async fn destino_trocado_recebe_de_volta_ou_avisa() {
    for existe in [true, false] {
        let Some(c) = Cena::nova("trocado", &Modo::DaNuvem).await else {
            return;
        };
        let antes = doze_mudados(&c).await;
        c.comecar_devagar().await;
        stop_profile_jobs(&c.state, "p").await;
        let novo = c.raiz.join("novo-local");
        fs::create_dir(&novo).unwrap();
        c.state.profiles.lock().await[0].local_path = novo.to_string_lossy().into();
        c.state.profiles.lock().await[0].last_sync = None;
        if !existe {
            fs::remove_dir_all(&c.local).unwrap();
        }
        c.rodar().await.unwrap();
        assert!(!c.tem_marca());
        assert_eq!(arvore(&novo).len(), 13);
        if existe {
            conferir_volta(&c, &antes);
        } else {
            assert!(!c.local.exists());
            let atividade = c.state.activity.lock().await.clone();
            assert!(atividade.iter().any(|e| e.detail.contains("lixeira")));
        }
        c.encerrar().await;
    }
}

/// Sem lixeira não há troca: a rodada falha e o destino fica como estava.
#[tokio::test]
async fn sem_lixeira_nada_e_trocado() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("semlixo", modo).await else {
            return;
        };
        escrever_em(c.origem(), "a.txt", b"nova", 50);
        escrever_em(c.destino(), "a.txt", b"velha", 90);
        fs::create_dir_all(&c.state.dir).unwrap();
        let no_lugar = c.lixeira().parent().unwrap().to_path_buf();
        fs::write(&no_lugar, b"arquivo no lugar da lixeira").unwrap();
        let r = c.rodar().await;
        assert!(r.is_err() || c.erro().await.0.is_some(), "{modo:?}");
        assert_eq!(arvore(c.destino())["a.txt"], b"velha");
        c.encerrar().await;
    }
}

/// Drive: `Docs` e `docs` são duas pastas. OneDrive: a mesma, e a rodada recusa.
#[tokio::test]
async fn sobreposicao_que_depende_do_provedor_e_conferida_na_rodada() {
    let Some(c) = Cena::nova("provedor", &Modo::ParaNuvem).await else {
        return;
    };
    escrever_em(&c.local, "a.txt", b"a", 50);
    let conta = {
        let mut perfis = c.state.profiles.lock().await;
        let mut outra = perfis[0].clone();
        outra.id = "outra".into();
        outra.modo = Modo::DoisSentidos;
        outra.remote_path = "NUVEM".into();
        outra.local_path = c.raiz.join("outra-local").to_string_lossy().into();
        perfis.push(outra);
        perfis[0].account.clone()
    };
    let provedor = |nome: &'static str| {
        let (state, conta) = (&c.state, conta.clone());
        async move { state.provedores.lock().await.insert(conta, nome.into()) }
    };
    provedor("onedrive").await;
    assert!(c.rodar().await.is_err());
    assert!(walk(&c.nuvem).is_empty());
    provedor("drive").await;
    c.rodar().await.unwrap();
    assert_eq!(walk(&c.nuvem).len(), 1);
    c.encerrar().await;
}

/// Lista, limpeza de 30 dias e "Esvaziar", nas duas lixeiras.
#[tokio::test]
async fn lixeira_da_rodada_aparece_sem_ela_e_a_pendente_nao_sai() {
    const TRINTA_E_UM_DIAS: u64 = 31 * 86_400_000;
    let depois = || super::now_ms() + TRINTA_E_UM_DIAS;
    // No computador.
    let Some(c) = Cena::nova("lista", &Modo::DaNuvem).await else {
        return;
    };
    escrever_em(&c.nuvem, "sub/a.txt", b"v2", 50);
    escrever_em(&c.local, "sub/a.txt", b"v1", 90);
    c.rodar().await.unwrap();
    escrever_em(&c.nuvem, "sub/a.txt", b"v3", 40);
    c.rodar().await.unwrap();
    // Pasta de dois sentidos: como sempre.
    escrever(&c.state.dir, "lixeira/dois/sub/b.txt", "b");
    let itens = varrer_lixeira(&c.state.dir, super::now_ms());
    let mut vistos: Vec<_> = itens
        .iter()
        .map(|i| (i.relative_path.as_str(), i.name.as_str()))
        .collect();
    vistos.sort();
    assert_eq!(
        vistos,
        [
            ("dois/sub/b.txt", "b.txt"),
            ("p/sub/a.txt", "a.txt"),
            ("p/sub/a.txt", "a.txt")
        ]
    );
    let v1 = itens.iter().find(|i| {
        i.profile_id.as_deref() == Some("p")
            && fs::read(c.state.dir.join("lixeira").join(&i.id)).unwrap() == b"v1"
    });
    let destino = c.raiz.join("restaurados");
    fs::create_dir(&destino).unwrap();
    let voltou = super::files::restaurar_item(
        &c.state,
        v1.unwrap().id.clone(),
        destino.to_string_lossy().into(),
    )
    .await
    .unwrap();
    assert_eq!(fs::read(&voltou).unwrap(), b"v1");
    assert!(voltou.ends_with("a.txt"));

    for i in 0..12 {
        escrever_em(&c.nuvem, &format!("g{i:02}.bin"), &vec![b'N'; MB], 50);
        escrever_em(&c.local, &format!("g{i:02}.bin"), &vec![b'V'; MB], 90);
    }
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    let pendentes = c.na_lixeira().len();
    let erro = esvaziar_lixeira_local(&c.state).await;
    assert!(erro.is_err(), "ficou o que ainda vai voltar");
    assert_eq!(c.na_lixeira().len(), pendentes);
    assert!(!c.state.dir.join("lixeira/dois").exists());
    varrer_lixeira(&c.state.dir, super::now_ms());
    varrer_lixeira(&c.state.dir, depois());
    // Saiu só o que não é da rodada pendente (o v2 da rodada limpa).
    assert_eq!(c.na_lixeira().len(), pendentes - 1);
    assert!(devolver_em_segundo_plano(&c.state).await);
    varrer_lixeira(&c.state.dir, depois());
    assert!(c.na_lixeira().is_empty());
    c.encerrar().await;

    // Na nuvem.
    let Some(c) = Cena::nova("listan", &Modo::ParaNuvem).await else {
        return;
    };
    doze_mudados(&c).await;
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    let conta = c.state.profiles.lock().await[0].account.clone();
    let hoje = dia_da_lixeira(super::now_ms());
    let velho = c.lixeira().join("2020-01-01");
    fs::rename(c.lixeira().join(&hoje), &velho).unwrap();
    escrever(&c.lixeira(), "2020-01-02/x.txt", "sem marca");
    let marca = c.state.dir.join("devolucoes/p.json");
    let texto = fs::read_to_string(&marca).unwrap();
    fs::write(&marca, texto.replace(&hoje, "2020-01-01")).unwrap();
    podar_lixeiras_da_conta(&c.state, &conta, "alias").await;
    assert!(velho.is_dir(), "a poda apagou o que ainda vai voltar");
    assert!(!c.lixeira().join("2020-01-02").exists());
    let r = esvaziar_lixeira_da_nuvem(&c.state, &conta, "alias")
        .await
        .unwrap();
    assert!(r.adiado && velho.is_dir());
    assert!(devolver_em_segundo_plano(&c.state).await);
    podar_lixeiras_da_conta(&c.state, &conta, "alias").await;
    assert!(!velho.exists());
    c.encerrar().await;
}

/// `..path1` numa pasta de backup é um arquivo da pessoa, não um conflito, e
/// restaurar dentro dela não mexe em lista nenhuma.
#[tokio::test]
async fn conflitos_e_restauracao_ignoram_o_bisync_no_backup() {
    let Some(c) = Cena::nova("conflito", &Modo::DaNuvem).await else {
        return;
    };
    for nome in ["nota.txt..path1", "nota.txt..path2"] {
        escrever_em(&c.nuvem, nome, b"x", 50);
    }
    escrever_em(&c.nuvem, "a.txt", b"v2", 50);
    escrever_em(&c.local, "a.txt", b"v1", 90);
    c.rodar().await.unwrap();
    assert!(super::files::scan_conflicts_inner(&c.state)
        .await
        .is_empty());
    c.state.profiles.lock().await[0].modo = Modo::DoisSentidos;
    assert_eq!(super::files::scan_conflicts_inner(&c.state).await.len(), 1);
    c.state.profiles.lock().await[0].modo = Modo::DaNuvem;

    let item = varrer_lixeira(&c.state.dir, super::now_ms())[0].id.clone();
    let dentro = c.local.to_string_lossy().to_string();
    super::files::restaurar_item(&c.state, item, dentro)
        .await
        .unwrap();
    assert!(!c.state.profiles.lock().await[0].resync_needed);
    assert!(!c.state.dir.join("listas").exists());
    c.encerrar().await;
}

#[cfg(unix)]
/// O que há no destino, menos o pedaço que um motor morto deixa e que a cópia
/// seguinte do mesmo arquivo reaproveita.
fn inteiros(c: &Cena) -> Vec<Vec<u8>> {
    arvore(c.destino())
        .into_iter()
        .filter(|(nome, _)| !nome.ends_with(".partial"))
        .map(|(_, conteudo)| conteudo)
        .collect()
}

/// Uma rodada começa e termina enquanto a lixeira antiga ainda é apagada: o que
/// ela guardou fica, em todos os modos.
#[tokio::test]
async fn esvaziar_nao_alcanca_o_que_uma_rodada_guardou_depois() {
    let Some(c) = Cena::nova("corrida", &Modo::DaNuvem).await else {
        return;
    };
    escrever(&c.state.dir, "lixeira/p/velha.txt", "velha");
    escrever(&c.state.dir, "lixeira/dois/velha.txt", "velha");
    escrever(&c.state.dir, "lixeira/conflitos/1/velha.txt", "velha");
    escrever_em(&c.nuvem, "a.txt", b"v2", 50);
    escrever_em(&c.local, "a.txt", b"v1", 90);
    // O começo do Esvaziar; a exclusão de uma lixeira grande leva segundos.
    let guarda = c.state.lixeira_trava.lock().await;
    let pulou = separar_lixeira_local(&c.state, &guarda).await.unwrap();
    assert!(!pulou);
    drop(guarda);
    c.rodar().await.unwrap();
    escrever(&c.state.dir, "lixeira/dois/nova.txt", "guardada depois");
    // Nem a lista mostra o que está de saída.
    let nomes = |c: &Cena| -> Vec<String> {
        let mut nomes: Vec<_> = varrer_lixeira(&c.state.dir, super::now_ms())
            .into_iter()
            .map(|item| item.relative_path)
            .collect();
        nomes.sort();
        nomes
    };
    assert_eq!(nomes(&c), ["dois/nova.txt", "p/a.txt"]);
    // O app caiu antes de apagar: a limpeza da próxima abertura termina.
    super::files::purgar_lixeira_vencida(&c.state.dir, super::now_ms(), &[]);
    assert_eq!(c.na_lixeira(), [b"v1".to_vec()]);
    let raiz = c.state.dir.join("lixeira");
    let sobrou = walk(&raiz).len();
    assert_eq!(sobrou, 2, "ficou lixo escondido: {:?}", walk(&raiz));
    esvaziar_lixeira_local(&c.state).await.unwrap();
    assert!(walk(&raiz).is_empty());
    c.encerrar().await;
}

/// Sem espaço nem para uma pasta nova, esvaziar é justamente o que a pessoa
/// precisa: apaga direto, e o que está em uso continua.
#[tokio::test]
async fn esvaziar_sem_poder_separar_apaga_direto() {
    let Some(c) = Cena::nova("cheio", &Modo::DaNuvem).await else {
        return;
    };
    let raiz = c.state.dir.join("lixeira");
    escrever(&raiz, "dois/a/velha.txt", "velha");
    escrever(&raiz, "solta.txt", "velha");
    escrever(&raiz, "p/2020-01-01/r/fica.txt", "ainda volta");
    // Um arquivo no lugar da pasta: criá-la falha como num disco cheio.
    escrever(&raiz, ".brisasync-esvaziando", "x");
    let marca = Marca {
        modo: Modo::DaNuvem,
        nuvem: "x:nuvem".into(),
        computador: c.local.to_string_lossy().into(),
        lixeira: raiz.join("p/2020-01-01/r").to_string_lossy().into(),
        grupo: String::new(),
        guardou: true,
    };
    gravar_marca(&c.state.dir, "p", &marca).unwrap();
    let erro = esvaziar_lixeira_local(&c.state).await.unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("pasta_sincronizando"), "{erro}");
    assert_eq!(walk(&raiz).len(), 1, "{:?}", walk(&raiz));
    assert!(raiz.join("p/2020-01-01/r/fica.txt").exists());
    c.encerrar().await;
}

/// Duas vezes Esvaziar: a segunda não fica esperando a primeira, é recusada.
#[tokio::test]
async fn esvaziar_de_novo_durante_o_primeiro_e_recusado() {
    let Some(c) = Cena::nova("duasvezes", &Modo::DaNuvem).await else {
        return;
    };
    escrever(&c.state.dir, "lixeira/dois/velha.txt", "velha");
    // Segura o primeiro no meio.
    let guarda = c.state.lixeira_trava.lock().await;
    let mut primeiro = Box::pin(esvaziar_lixeira_local(&c.state));
    let espera = tokio::time::timeout(Duration::from_millis(100), &mut primeiro).await;
    assert!(espera.is_err());
    let curto = Duration::from_secs(2);
    let segundo = tokio::time::timeout(curto, esvaziar_lixeira_local(&c.state)).await;
    let erro = segundo.expect("ficou esperando").unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("lixeira_esvaziando"));
    drop(guarda);
    primeiro.as_mut().await.unwrap();
    drop(primeiro);
    assert!(walk(&c.state.dir.join("lixeira")).is_empty());
    esvaziar_lixeira_local(&c.state).await.unwrap();
    c.encerrar().await;
}

/// O app morreu e o motor dele seguiu copiando: reaberto, ele não pode passar por
/// cima do que a pessoa editou depois.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn motor_orfao_sai_antes_da_devolucao() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("orfao", modo).await else {
            return;
        };
        escrever_em(c.origem(), "g.bin", &vec![b'N'; 9 * MB], 50);
        escrever_em(c.destino(), "g.bin", &vec![b'V'; 9 * MB], 90);
        escrever_em(c.destino(), "fica.txt", b"x", 90);
        c.comecar_devagar_com(1).await;
        let antigo = c.state.rclone.pid().await.unwrap();
        // O app some sem encerrar nada: outro abre com o motor antigo vivo.
        let reaberto = AppState::load(c.state.dir.clone());
        *reaberto.profiles.lock().await = c.state.profiles.lock().await.clone();
        assert!(devolver_em_segundo_plano(&reaberto).await);
        let programa = fs::read_link(format!("/proc/{antigo}/exe"));
        assert_eq!(arvore(c.destino())["g.bin"], vec![b'V'; 9 * MB]);
        escrever_em(c.destino(), "g.bin", b"editado agora", 0);
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert_eq!(arvore(c.destino())["g.bin"], b"editado agora");
        assert!(programa.is_err(), "o motor antigo seguia vivo");
        reaberto.rclone.stop().await;
        c.encerrar().await;
    }
}

#[cfg(unix)]
use std::os::unix::fs::symlink;

/// O motor não vê um link do destino ao listar e grava através dele, sem lixeira.
/// Todo link fica fora da rodada, com o que há debaixo dele.
#[cfg(unix)]
#[tokio::test]
async fn link_no_destino_fica_fora_da_rodada() {
    let Some(c) = Cena::nova("link", &Modo::DaNuvem).await else {
        return;
    };
    let fora = c.raiz.join("fora");
    escrever_em(&fora, "f.txt", b"unico da pessoa", 300);
    escrever_em(&fora, "alvo.txt", b"unico tambem", 300);
    // Um leva à própria origem.
    escrever_em(&c.nuvem, "b/f.txt", b"b da origem", 300);
    let pastas = [
        "sub",
        "x/y/fundo",
        "a{b}*[c]? é 🌊",
        "fim ",
        "}} {{",
        "\u{ff1a}",
    ];
    for nome in pastas {
        let link = c.local.join(nome);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&fora, &link).unwrap();
        escrever_em(&c.nuvem, &format!("{nome}/f.txt"), b"novo", 50);
    }
    symlink(c.nuvem.join("b"), c.local.join("volta")).unwrap();
    escrever_em(&c.nuvem, "volta/f.txt", b"novo", 50);
    symlink(fora.join("alvo.txt"), c.local.join("arq.txt")).unwrap();
    escrever_em(&c.nuvem, "arq.txt", b"novo", 50);
    symlink(c.raiz.join("sumiu"), c.local.join("quebrado")).unwrap();
    escrever_em(&c.nuvem, "quebrado", b"novo", 50);
    // Parecidos com os links, mas comuns.
    for nome in [
        "subir/f.txt",
        "x/sub/f.txt",
        "arq.txt.bak",
        "axbyyc é/f.txt",
    ] {
        escrever_em(&c.nuvem, nome, b"comum", 50);
    }
    let (origem, de_fora) = (arvore(&c.nuvem), arvore(&fora));
    let previa = prever(&c.state, "p").await.unwrap();
    assert_eq!(previa.baixar.quantos, 5, "{:?}", previa.baixar.nomes);
    for rodada in 0..2 {
        c.rodar().await.unwrap();
        assert_eq!(c.erro().await, (None, None));
        assert_eq!(arvore(&fora), de_fora, "gravou através do link");
        assert_eq!(arvore(&c.nuvem), origem, "gravou na origem");
        for nome in pastas.iter().chain(&["volta", "arq.txt", "quebrado"]) {
            let tipo = fs::symlink_metadata(c.local.join(nome)).unwrap();
            assert!(tipo.is_symlink(), "{nome} deixou de ser link");
        }
        for nome in [
            "subir/f.txt",
            "x/sub/f.txt",
            "arq.txt.bak",
            "axbyyc é/f.txt",
        ] {
            assert_eq!(fs::read(c.local.join(nome)).unwrap(), b"comum");
        }
        // Avisa uma vez só.
        let atividade = c.state.activity.lock().await.clone();
        let avisos: Vec<_> = atividade
            .iter()
            .filter(|e| e.detail.contains("9 link"))
            .collect();
        assert_eq!(avisos.len(), 1, "rodada {rodada}: {atividade:?}");
        assert_eq!(avisos[0].profile.as_deref(), Some("p"));
    }
    c.encerrar().await;
}

/// O que a pessoa excluiu da pasta não é varrido, nem conta como link de fora.
#[cfg(unix)]
#[tokio::test]
async fn link_excluido_pela_pessoa_nao_vira_aviso() {
    let Some(c) = Cena::nova("linkexc", &Modo::DaNuvem).await else {
        return;
    };
    c.state.profiles.lock().await[0].excluded_folders = vec!["Fora".into()];
    fs::create_dir(c.local.join("Fora")).unwrap();
    symlink(&c.raiz, c.local.join("Fora/link")).unwrap();
    escrever_em(&c.nuvem, "a.txt", b"a", 50);
    c.rodar().await.unwrap();
    let atividade = c.state.activity.lock().await.clone();
    assert!(atividade.iter().all(|e| !e.detail.contains("link(s)")));
    c.encerrar().await;
}

/// Entre a parada e a devolução a pasta virou um link: nada passa por ele.
#[cfg(unix)]
#[tokio::test]
async fn devolucao_nao_grava_atraves_de_link() {
    let Some(c) = Cena::nova("linkdev", &Modo::DaNuvem).await else {
        return;
    };
    for i in 0..12 {
        escrever_em(&c.nuvem, &format!("s/g{i:02}"), &vec![b'N'; MB], 50);
        escrever_em(&c.local, &format!("s/g{i:02}"), &vec![b'V'; MB], 90);
    }
    escrever_em(&c.local, "fica.txt", b"fica", 90);
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    let fora = c.raiz.join("fora");
    fs::rename(c.local.join("s"), c.raiz.join("s-antiga")).unwrap();
    fs::create_dir(&fora).unwrap();
    symlink(&fora, c.local.join("s")).unwrap();
    assert!(devolver_em_segundo_plano(&c.state).await);
    assert!(walk(&fora).is_empty(), "gravou através do link");
    assert!(!c.tem_marca());
    let aviso = c.state.activity.lock().await[0].clone();
    assert!(aviso.detail.contains("s/g"), "{aviso:?}");
    assert!(aviso.detail.contains("lixeira"), "{aviso:?}");
    c.encerrar().await;
}

/// Disco desmontado com devolução pendente: o ponto de montagem vazio não recebe
/// nada, e a marca espera o disco. "Mesmo assim" libera.
#[tokio::test]
async fn devolucao_nao_vai_para_o_ponto_de_montagem_vazio() {
    let Some(c) = Cena::nova("ponto", &Modo::DaNuvem).await else {
        return;
    };
    let antes = doze_mudados(&c).await;
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    let disco = c.raiz.join("disco");
    fs::rename(&c.local, &disco).unwrap();
    escrever(&c.local, "sobra.txt", "do ponto de montagem");
    devolver_em_segundo_plano(&c.state).await;
    assert_eq!(c.erro().await.1.as_deref(), Some("destino_trocado"));
    let erro = c.rodar().await.unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("destino_trocado"), "{erro}");
    assert!(c.tem_marca() && walk(&c.local).len() == 1);
    // O disco voltou.
    fs::remove_dir_all(&c.local).unwrap();
    fs::rename(&disco, &c.local).unwrap();
    c.rodar().await.unwrap();
    assert!(!c.tem_marca());
    conferir_volta(&c, &antes);
    c.encerrar().await;

    let Some(c) = Cena::nova("mesmo", &Modo::DaNuvem).await else {
        return;
    };
    doze_mudados(&c).await;
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    fs::rename(&c.local, c.raiz.join("disco")).unwrap();
    fs::create_dir(&c.local).unwrap();
    start_profile(&c.state, "p", true).await.unwrap();
    c.concluir().await;
    assert!(!c.tem_marca());
    assert_eq!(fs::read(c.local.join(SINAL)).unwrap(), b"p");
    assert_eq!(arvore(&c.local), arvore(&c.nuvem));
    c.encerrar().await;
}

/// No lugar de um arquivo que falta há uma pasta, e o contrário: o resto volta, a
/// pessoa sabe quais ficaram na lixeira e o backup segue.
#[tokio::test]
async fn lugar_ocupado_por_outro_tipo_nao_trava_o_backup() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("ocupado", modo).await else {
            return;
        };
        for i in 0..12 {
            let nome = format!("d{}/g{i:02}", i % 4);
            escrever_em(c.origem(), &nome, &vec![b'N'; MB], 50);
            escrever_em(c.destino(), &nome, &vec![b'V'; MB], 90);
        }
        escrever_em(c.destino(), "fica.txt", b"fica", 90);
        let antes = arvore(c.destino());
        c.comecar_devagar_com(12).await;
        stop_profile_jobs(&c.state, "p").await;
        let faltam: Vec<_> = antes
            .keys()
            .filter(|nome| !c.destino().join(nome).exists())
            .cloned()
            .collect();
        // Um arquivo que virou pasta, e uma pasta que virou arquivo.
        let virou_pasta = faltam[0].clone();
        escrever_em(c.destino(), &format!("{virou_pasta}/dentro"), b"dela", 5);
        let virou_arquivo = faltam
            .iter()
            .map(|nome| nome.split_once('/').unwrap().0)
            .find(|pasta| !virou_pasta.starts_with(pasta))
            .unwrap();
        fs::remove_dir_all(c.destino().join(virou_arquivo)).unwrap();
        escrever_em(c.destino(), virou_arquivo, b"dela tambem", 5);
        assert!(devolver_em_segundo_plano(&c.state).await);
        assert!(!c.tem_marca(), "{:?}", c.erro().await);
        let agora = arvore(c.destino());
        for nome in &faltam {
            let ocupado = *nome == virou_pasta || nome.starts_with(virou_arquivo);
            assert_eq!(agora.contains_key(nome), !ocupado, "{nome}");
        }
        assert_eq!(agora[&format!("{virou_pasta}/dentro")], b"dela");
        assert_eq!(agora[virou_arquivo], b"dela tambem");
        assert!(c.na_lixeira().contains(&antes[&virou_pasta]));
        let atividade = c.state.activity.lock().await.clone();
        let aviso = atividade
            .iter()
            .find(|e| e.title == "Versões guardadas na lixeira")
            .unwrap_or_else(|| panic!("{atividade:?}"));
        // Os primeiros nomes, e quantos mais.
        assert!(faltam
            .iter()
            .any(|nome| aviso.detail.contains(nome.as_str())));
        // As rodadas seguintes começam.
        c.rodar().await.unwrap();
        c.encerrar().await;
    }
}

/// A lixeira da rodada foi esvaziada por fora antes da devolução: não há o que
/// devolver, e a pessoa é avisada.
#[tokio::test]
async fn lixeira_esvaziada_por_fora_vira_aviso() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("porfora", modo).await else {
            return;
        };
        doze_mudados(&c).await;
        c.comecar_devagar().await;
        stop_profile_jobs(&c.state, "p").await;
        fs::remove_dir_all(c.lixeira()).unwrap();
        c.state.activity.lock().await.clear();
        assert!(devolver_em_segundo_plano(&c.state).await);
        assert!(!c.tem_marca());
        let atividade = c.state.activity.lock().await.clone();
        assert!(
            atividade
                .iter()
                .any(|e| e.kind == "error" && e.detail.contains("esvaziada")),
            "{atividade:?}"
        );
        c.encerrar().await;
    }
}

/// A limpeza de 30 dias apagaria um backup guardado dentro da lixeira do app.
#[tokio::test]
async fn pasta_dentro_da_lixeira_da_nuvem_e_recusada() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("dentro", modo).await else {
            return;
        };
        escrever_em(c.origem(), "a.txt", b"a", 50);
        for remoto in [".brisasync-lixeira", ".BrisaSync-Lixeira/outra"] {
            c.state.profiles.lock().await[0].remote_path = remoto.into();
            escrever_em(&c.base.join(remoto), "2020-01-01/a.txt", b"a", 50);
            assert!(c.rodar().await.is_err(), "{remoto}");
        }
        c.encerrar().await;
    }
}

/// Um motor de antes que talvez esteja vivo segura só o backup; os dois sentidos
/// seguem como sempre. Quando ele some, o backup volta sozinho.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn duvida_do_motor_anterior_segura_so_o_backup() {
    let Some(c) = Cena::nova("duvida", &Modo::ParaNuvem).await else {
        return;
    };
    c.state.rclone.stop().await;
    let programa = c.raiz.join("rclone");
    // O shell esperando a entrada, e não o `sleep`: no Ubuntu 26.04 o `sleep` é um
    // programa único que escolhe o que fazer pelo nome, e copiado como `rclone` sai na hora.
    fs::copy("/bin/sh", &programa).unwrap();
    let mut antigo = std::process::Command::new(&programa)
        .args(["-c", "read _"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Anotado sem o início: o nome bate e nada mais prova que é ele.
    let anotado =
        |pid: u32| serde_json::json!({ "pid": pid, "inicio": "", "programa": "/x/rclone" });
    let registro = serde_json::json!({
        "motor": { "motor": anotado(antigo.id()), "app": anotado(0) }
    });
    fs::write(c.state.dir.join("motor.json"), registro.to_string()).unwrap();
    escrever(&c.local, "a.txt", "a");
    let outra = c.raiz.join("outra");
    escrever(&outra, "o.txt", "o");
    let mut perfil = c.state.profiles.lock().await[0].clone();
    perfil.id = "q".into();
    perfil.modo = Modo::DoisSentidos;
    perfil.resync_needed = true;
    perfil.remote_path = "outra-nuvem".into();
    perfil.local_path = outra.to_string_lossy().into();
    c.state.profiles.lock().await.push(perfil);

    start_profile_auto(&c.state, "q").await.unwrap();
    concluir(&c.state).await;
    assert!(c.base.join("outra-nuvem/o.txt").exists());
    let erro = c.rodar().await.unwrap_err();
    assert_eq!(erro.code.as_deref(), Some("motor_anterior"));
    assert!(walk(&c.nuvem).is_empty());
    // Nem a devolução em segundo plano, que não gasta com isso a sua tentativa.
    let conta = c.state.profiles.lock().await[0].account.clone();
    let marca = Marca {
        modo: Modo::ParaNuvem,
        nuvem: format!("{conta}:nuvem"),
        computador: c.local.to_string_lossy().into(),
        lixeira: format!("{conta}:.brisasync-lixeira/p/2026-12-24/duvida"),
        grupo: String::new(),
        guardou: false,
    };
    gravar_marca(&c.state.dir, "p", &marca).unwrap();
    // Nem repete o aviso ou a releitura da tela a cada tique, também para a marca de
    // uma pasta que não está mais cadastrada.
    let solta = Marca {
        lixeira: format!("{conta}:.brisasync-lixeira/solta/2026-12-24/duvida"),
        ..marca.clone()
    };
    gravar_marca(&c.state.dir, "solta", &solta).unwrap();
    assert!(devolver_em_segundo_plano(&c.state).await);
    let linhas = c.state.activity.lock().await.len();
    for _ in 0..3 {
        let mudou = devolver_em_segundo_plano(&c.state).await;
        assert!(!mudou && c.tem_marca());
    }
    assert_eq!(c.state.activity.lock().await.len(), linhas);
    assert!(antigo.try_wait().unwrap().is_none(), "matou na dúvida");
    antigo.kill().unwrap();
    antigo.wait().unwrap();
    devolver_em_segundo_plano(&c.state).await;
    assert!(!c.tem_marca(), "não tentou de novo");
    c.rodar().await.unwrap();
    assert!(c.nuvem.join("a.txt").exists());
    c.encerrar().await;
}

/// A regra da pessoa que casa o nome do link não tira o que há debaixo dele.
#[cfg(unix)]
#[tokio::test]
async fn link_com_nome_excluido_pela_pessoa_fica_fora_inteiro() {
    let casos = [
        ("*.tmp", "cache.tmp"),
        ("Backup", "Backup"),
        ("Back*", "Backup"),
        ("/Backup", "Backup"),
        ("node_modules", "node_modules"),
        // Só a pasta: na nuvem pode haver um arquivo com esse nome.
        ("/Backup/**", "Backup"),
    ];
    for (regra, nome) in casos {
        let Some(c) = Cena::nova("regralink", &Modo::DaNuvem).await else {
            return;
        };
        c.state.settings.lock().await.ignore_rules = vec![regra.into()];
        let fora = c.raiz.join("fora");
        escrever_em(&fora, "f.txt", b"unico da pessoa", 500);
        symlink(&fora, c.local.join(nome)).unwrap();
        escrever_em(&c.nuvem, &format!("{nome}/f.txt"), b"novo", 50);
        escrever_em(&c.nuvem, "comum.txt", b"comum", 50);
        c.rodar().await.unwrap();
        assert_eq!(c.erro().await, (None, None), "{regra}");
        assert_eq!(arvore(&fora)["f.txt"], b"unico da pessoa", "{regra}");
        // Um arquivo da nuvem no lugar do link para outro.
        let alvo = c.raiz.join("alvo.txt");
        fs::write(&alvo, b"unico tambem").unwrap();
        fs::remove_file(c.local.join(nome)).unwrap();
        symlink(&alvo, c.local.join(nome)).unwrap();
        fs::remove_dir_all(c.nuvem.join(nome)).unwrap();
        escrever_em(&c.nuvem, nome, b"novo", 50);
        c.rodar().await.unwrap();
        assert_eq!(fs::read(&alvo).unwrap(), b"unico tambem", "{regra}");
        assert!(c.local.join("comum.txt").exists());
        c.encerrar().await;
    }
}

/// Nomes que o rclone mostra de outro jeito ou que têm sentido numa regra.
#[cfg(unix)]
const NOMES_DIFICEIS: [&str; 31] = [
    "a*b",
    "[abc]",
    "{x,y}",
    "}}",
    "{{z}}",
    "barra\\inv",
    "fim ",
    " ini",
    "ponto.",
    "é",
    "e\u{301}2",
    "🌊",
    "linha\nnova",
    "tab\t",
    "#c",
    "; d",
    "- e",
    "+ f",
    "100%",
    "$x^",
    "(p)|q",
    "Aula：1",
    "（1）",
    "\u{201b}u",
    "\u{201b}\u{201b}v",
    "␀nul",
    "␊",
    "\u{7f}d",
    "x\u{201b}：y",
    "?",
    "x/y/fundo*",
];

/// Cada link fica fora, seja qual for o nome, e nada além dele.
#[cfg(unix)]
#[tokio::test]
async fn link_de_nome_dificil_fica_fora_sem_levar_vizinhos() {
    let Some(c) = Cena::nova("nomeslink", &Modo::DaNuvem).await else {
        return;
    };
    let fora = c.raiz.join("fora");
    for (i, nome) in NOMES_DIFICEIS.iter().enumerate() {
        escrever_em(&fora, &format!("d{i}/f.txt"), b"unico", 500);
        escrever_em(&fora, &format!("g{i}"), b"unico", 500);
        for (link, alvo, novo) in [
            (nome.to_string(), format!("d{i}"), format!("{nome}/f.txt")),
            (
                format!("{nome}.arq"),
                format!("g{i}"),
                format!("{nome}.arq"),
            ),
        ] {
            let link = c.local.join(link);
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            symlink(fora.join(alvo), link).unwrap();
            escrever_em(&c.nuvem, &novo, b"novo", 50);
        }
    }
    let vizinhos = [
        "aXb/f.txt",
        "a",
        "b",
        "xx",
        "y",
        "z",
        "fim/f.txt",
        "ini",
        "ponto/f.txt",
        "ê",
        "ã",
        "日本",
        "é2",
        "🌋",
        "q",
        "larga",
        "1",
        "u",
        "v",
        "x/y/fundoZ",
        "comum/é/f.txt",
        "çé",
        "ü.arq",
        "Aulaé1",
        "Aula–1",
        "Aula“1",
        "Aula:1",
        "Aula1",
        "Aula:1x",
        "(1)",
        "報1告",
        "␋",
        "␉nul",
        "nul",
        "linha nova",
        "linha␉nova",
        "d",
        "éd",
        "x：y",
        "xéy",
    ];
    for nome in vizinhos {
        escrever_em(&c.nuvem, nome, b"vizinho", 50);
    }
    let antes = arvore(&fora);
    for _ in 0..2 {
        c.rodar().await.unwrap();
        assert_eq!(c.erro().await, (None, None));
        assert_eq!(arvore(&fora), antes, "gravou através do link");
        for nome in vizinhos {
            let copiado = fs::read(c.local.join(nome));
            assert_eq!(copiado.ok().as_deref(), Some(&b"vizinho"[..]), "{nome:?}");
        }
    }
    c.encerrar().await;
}

/// Sem uma regra exata não há como deixar o link de fora: nada começa.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn link_com_nome_que_nao_e_texto_barra_a_rodada() {
    use std::os::unix::ffi::OsStrExt;
    let invalido = std::ffi::OsStr::from_bytes(b"inv\xff\xfe");
    for dentro in [false, true] {
        let Some(c) = Cena::nova("invlink", &Modo::DaNuvem).await else {
            return;
        };
        let fora = c.raiz.join("fora");
        fs::create_dir(&fora).unwrap();
        let mut link = c.local.join(invalido);
        if dentro {
            fs::create_dir(&link).unwrap();
            link.push("texto");
        }
        symlink(&fora, &link).unwrap();
        escrever_em(&c.nuvem, "a.txt", b"a", 50);
        let erro = c.rodar().await.unwrap_err();
        assert!(erro.message.contains("inv\u{fffd}"), "{erro}");
        assert!(!c.local.join("a.txt").exists() && !c.tem_marca());
        fs::rename(&link, c.local.join("agora")).unwrap();
        c.rodar().await.unwrap();
        assert!(c.local.join("a.txt").exists());
        c.encerrar().await;
    }
}

/// Um item preso não segura os de nome parecido, e a marca só sai quando cada um
/// voltou ou foi avisado.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn devolucao_so_termina_com_cada_item_no_lugar_ou_avisado() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("cadaitem", modo).await else {
            return;
        };
        let perfil = c.state.profiles.lock().await[0].clone();
        let rodada = "2026-12-24/.brisasync-rodada-1-1";
        let guardados = c.lixeira().join(rodada);
        let lixeira = if *modo == Modo::ParaNuvem {
            format!("{}:.brisasync-lixeira/p/{rodada}", perfil.account)
        } else {
            guardados.to_string_lossy().into()
        };
        let voltam = [
            "Aula–1",
            "Aulaé1",
            "Aula:1",
            "comum",
            "s/Aula：1",
            "s/␊",
            "MAIÚSCULA",
        ];
        for nome in voltam.iter().chain(&["Aula：1"]) {
            escrever_em(&guardados, nome, format!("antiga {nome}").as_bytes(), 90);
        }
        escrever_em(c.destino(), "Aula：1/dentro", b"da pessoa", 5);
        if *modo == Modo::DaNuvem {
            escrever(&c.local, SINAL, "p");
        }
        let marca = Marca {
            modo: modo.clone(),
            nuvem: perfil.remote(),
            computador: perfil.local_path.clone(),
            lixeira,
            grupo: String::new(),
            guardou: true,
        };
        gravar_marca(&c.state.dir, "p", &marca).unwrap();
        // O motor passa por cima de um link da lixeira sem erro nenhum.
        if *modo == Modo::DaNuvem {
            symlink(c.raiz.join("nada"), guardados.join("nao-volta")).unwrap();
            devolver_em_segundo_plano(&c.state).await;
            assert!(c.tem_marca(), "tirou a marca sem devolver tudo");
            let erro = c.erro().await.0.unwrap();
            assert!(erro.contains("nao-volta"), "{erro}");
            assert!(c.rodar().await.is_err());
            fs::remove_file(guardados.join("nao-volta")).unwrap();
        }
        devolver_ou_avisar(&c.state, "p").await;
        assert!(!c.tem_marca(), "{:?}", c.erro().await);
        let agora = arvore(c.destino());
        for nome in voltam {
            let esperado = format!("antiga {nome}").into_bytes();
            assert_eq!(agora.get(nome), Some(&esperado), "{modo:?} {nome:?}");
        }
        assert_eq!(agora["Aula：1/dentro"], b"da pessoa");
        let atividade = c.state.activity.lock().await.clone();
        let avisou = atividade.iter().any(|a| a.detail.contains("“Aula：1”"));
        assert!(avisou, "{atividade:?}");
        c.encerrar().await;
    }
}

/// Dois nomes que só mudam em como o acento está guardado: para o motor são o mesmo,
/// e ele copia um só, calado. A pasta diz qual ficou de fora, até a pessoa renomear.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn nomes_gemeos_sao_avisados() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("gemeos", modo).await else {
            return;
        };
        escrever_em(c.origem(), "resto.txt", b"resto", 90);
        escrever_em(c.origem(), "Caf\u{e9}.txt", b"um", 90);
        escrever_em(c.origem(), "Cafe\u{301}.txt", b"dois", 90);
        escrever_em(c.origem(), "Pra\u{e7}a/a.jpg", b"tres", 90);
        escrever_em(c.origem(), "Prac\u{327}a/b.jpg", b"quatro", 90);
        for rodada in 0..2 {
            c.rodar().await.unwrap();
            let (texto, codigo) = c.erro().await;
            assert_eq!(codigo.as_deref(), Some("arquivo_falhou"), "{rodada}");
            let texto = texto.unwrap();
            assert!(texto.contains("Caf") && texto.contains("Pra"), "{texto}");
        }
        assert_eq!(fs::read(c.destino().join("resto.txt")).unwrap(), b"resto");
        // Ficou certo: o aviso sai sozinho, e nada se perdeu.
        fs::rename(
            c.origem().join("Cafe\u{301}.txt"),
            c.origem().join("Cafe 2.txt"),
        )
        .unwrap();
        fs::rename(c.origem().join("Prac\u{327}a"), c.origem().join("Praca 2")).unwrap();
        c.rodar().await.unwrap();
        assert_eq!(c.erro().await, (None, None));
        let destino = inteiros(&c);
        for texto in ["resto", "um", "dois", "tres", "quatro"] {
            assert!(destino.contains(&texto.as_bytes().to_vec()), "{texto}");
        }
        c.encerrar().await;
    }
}

/// O log do motor é um só: nomes repetidos de outra cópia não podem ocupar o lugar dos
/// desta no aviso.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn repetidos_de_outra_copia_nao_escondem_os_desta() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("repetidos", modo).await else {
            return;
        };
        escrever_em(c.origem(), "Caf\u{e9}.txt", b"um", 90);
        escrever_em(c.origem(), "Cafe\u{301}.txt", b"dois", 90);
        // Vistos antes dos desta, com ela já em curso.
        for i in 0..8 {
            let quando = super::now_ms() + 60_000;
            let nome = format!("alheio{i}.txt");
            c.state.rclone.anotar_repetido(quando, &nome);
        }
        c.rodar().await.unwrap();
        let (texto, _) = c.erro().await;
        let texto = texto.unwrap_or_else(|| panic!("{modo:?}: sem aviso"));
        assert!(
            texto.contains("Caf") && !texto.contains("alheio"),
            "{texto}"
        );
        c.encerrar().await;
    }
}

/// O destino tem o acento separado da letra (veio de um Mac) e a origem, junto, ou o
/// contrário: para o motor é o mesmo arquivo. A conferência da devolução não pode
/// prender o backup por isso.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn acento_escrito_de_outro_jeito_nao_prende_a_marca() {
    let (junto, separado) = ("Relat\u{f3}rio.docx", "Relato\u{301}rio.docx");
    for modo in &MODOS {
        for (na_origem, no_destino) in [(junto, separado), (separado, junto)] {
            for parada in [false, true] {
                let caso = format!("{modo:?} {na_origem:?} parada={parada}");
                let Some(c) = Cena::nova("acento", modo).await else {
                    return;
                };
                escrever_em(c.origem(), "semente", b"s", 90);
                c.rodar().await.unwrap();
                escrever_em(c.origem(), na_origem, b"versao nova", 50);
                escrever_em(c.destino(), no_destino, b"versao velha", 90);
                if parada {
                    for i in 0..12 {
                        let nome = format!("zz{i}");
                        escrever_em(c.origem(), &nome, &vec![b'N'; MB], 50);
                        escrever_em(c.destino(), &nome, &vec![b'V'; MB], 90);
                    }
                    c.lento("4M").await;
                    start_profile(&c.state, "p", false).await.unwrap();
                    for _ in 0..400 {
                        if c.destino().join(na_origem).exists() {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                    stop_profile_jobs(&c.state, "p").await;
                    c.lento("").await;
                } else {
                    // Outro arquivo falha na mesma rodada.
                    escrever_em(c.origem(), "x", b"arquivo", 50);
                    escrever_em(c.destino(), "x/a", b"pasta", 90);
                    c.rodar().await.unwrap();
                }
                assert!(c.tem_marca(), "{caso}: o cenário não deixou marca");
                devolver_em_segundo_plano(&c.state).await;
                assert!(!c.tem_marca(), "{caso}: {:?}", c.erro().await);
                let _ = fs::remove_dir_all(c.destino().join("x"));
                for i in 0..3 {
                    let nome = format!("depois{i}");
                    escrever_em(c.origem(), &nome, b"d", 5);
                    c.rodar().await.unwrap_or_else(|e| panic!("{caso}: {e}"));
                    assert!(c.destino().join(nome).exists(), "{caso}");
                }
                let destino = inteiros(&c);
                assert!(destino.contains(&b"versao nova".to_vec()), "{caso}");
                c.encerrar().await;
            }
        }
    }
}

/// A busca pela rodada que o app não registrou consulta só o que está rodando: cada
/// consulta é uma tarefa nova no motor. Ao começar uma rodada, a que já terminou
/// também tem de ser achada.
#[tokio::test]
async fn busca_da_rodada_antiga_nao_consulta_as_terminadas() {
    let Some(c) = Cena::nova("busca", &Modo::ParaNuvem).await else {
        return;
    };
    c.state.rclone.ensure().await.unwrap();
    let geracao = c.state.rclone.geracao();
    let chamar = |metodo: &'static str, params: serde_json::Value| {
        let state = &c.state;
        async move {
            let prazo = Duration::from_secs(10);
            state.rclone.call(metodo, params, prazo).await.unwrap()
        }
    };
    let tarefas = || async {
        let lista = chamar("job/list", serde_json::json!({})).await;
        lista["jobids"].as_array().unwrap().len()
    };
    let copiar = |grupo: &'static str| {
        let params = serde_json::json!({
            "srcFs": c.local.to_string_lossy(), "dstFs": c.nuvem.to_string_lossy(),
            "_async": true, "_group": grupo,
        });
        chamar("sync/copy", params)
    };
    escrever_em(&c.local, "a.txt", b"a", 5);
    let id = copiar("terminada").await["jobid"].as_u64().unwrap();
    while !c.nuvem.join("a.txt").exists() || tarefas().await == 0 {}
    tokio::time::sleep(Duration::from_millis(300)).await;
    for _ in 0..100 {
        chamar("core/stats", serde_json::json!({})).await;
    }
    let antes = tarefas().await;
    let rodando = procurar_rodada_viva(&c.state, "terminada", geracao).await;
    assert_eq!(rodando.unwrap(), None);
    let novas = tarefas().await - antes;
    assert!(novas < 10, "consultou {novas} tarefas terminadas");
    let achada = procurar_rodada_do_grupo(&c.state, "terminada", geracao).await;
    assert_eq!(achada.unwrap(), Some(id), "perdeu a que já terminou");

    c.lento("1M").await;
    escrever_em(&c.local, "g.bin", &vec![b'x'; 9 * MB], 5);
    let id = copiar("viva").await["jobid"].as_u64().unwrap();
    let viva = procurar_rodada_viva(&c.state, "viva", geracao).await;
    assert_eq!(viva.unwrap(), Some(id));
    c.lento("").await;
    c.encerrar().await;
}

/// O arquivo em espera não leva junto os de nome parecido.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn espera_nao_alcanca_nome_parecido() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("esperaviz", modo).await else {
            return;
        };
        // Uma pasta no lugar do arquivo: falha sempre.
        escrever_em(c.origem(), "Aula：1", b"a", 50);
        escrever_em(c.destino(), "Aula：1/v", b"v", 90);
        automatica(&c.state).await;
        assert_eq!(minutos_de_espera(&c, "Aula：1"), Some(30));
        let vizinhos = ["Aula–1", "Aula1", "Aula:1", "Aulaé1"];
        for nome in vizinhos {
            escrever_em(c.origem(), nome, b"vizinho", 50);
        }
        automatica(&c.state).await;
        for nome in vizinhos {
            assert!(c.destino().join(nome).exists(), "{modo:?} {nome:?}");
        }
        assert_eq!(minutos_de_espera(&c, "Aula：1"), Some(30));
        c.encerrar().await;
    }
}

/// Sem uma regra que case só o arquivo, espera a pasta, e o aviso diz qual é.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn arquivo_de_nome_invalido_que_falha_poe_a_pasta_em_espera() {
    use std::os::unix::ffi::OsStrExt;
    let invalido = std::ffi::OsStr::from_bytes(b"ruim\xff.txt");
    let Some(c) = Cena::nova("ruim", &Modo::ParaNuvem).await else {
        return;
    };
    escrever_em(&c.local, "a.txt", b"v2", 50);
    escrever_em(&c.nuvem, "a.txt", b"v1", 90);
    fs::write(c.local.join(invalido), b"x").unwrap();
    fs::create_dir(c.nuvem.join(invalido)).unwrap();
    fs::write(c.nuvem.join(invalido).join("v"), b"v").unwrap();
    automatica(&c.state).await;
    let (texto, codigo) = c.erro().await;
    assert_eq!(codigo.as_deref(), Some("arquivo_falhou"));
    assert!(texto.unwrap().contains("“ruim\u{fffd}.txt”"));
    let memoria = super::memoria::ler(&c.state.dir, "p");
    assert!(memoria.falhas.is_empty() && memoria.pasta.is_some());
    c.encerrar().await;
}

/// O rclone conta o erro de uma pasta que não abre, mas termina com sucesso: a
/// pasta não está em dia, e o resto do backup segue.
#[cfg(unix)]
#[tokio::test]
async fn pasta_da_origem_que_nao_abre_nao_fica_em_dia() {
    use std::os::unix::fs::PermissionsExt;
    let modo = |caminho: PathBuf, bits: u32| {
        fs::set_permissions(caminho, fs::Permissions::from_mode(bits)).unwrap()
    };
    for (arquivo, automaticas) in [(false, true), (false, false), (true, true), (true, false)] {
        let Some(c) = Cena::nova("parcial", &Modo::ParaNuvem).await else {
            return;
        };
        for nome in ["s.txt", "pasta/x", "q/outra/y", "ok.txt"] {
            escrever_em(&c.local, nome, b"novo conteudo", 50);
            escrever_em(&c.nuvem, nome, b"velho", 90);
        }
        modo(c.local.join("pasta"), 0);
        modo(c.local.join("q/outra"), 0);
        // Como root tudo abre: o teste não se aplica.
        if fs::read_dir(c.local.join("pasta")).is_ok() {
            c.encerrar().await;
            return;
        }
        if arquivo {
            modo(c.local.join("s.txt"), 0);
        }
        for i in 0..5 {
            escrever_em(&c.local, &format!("n{i}"), b"n", 50);
            vencer_esperas(&c);
            if automaticas {
                automatica(&c.state).await;
            } else {
                c.rodar().await.unwrap();
            }
            assert!(c.nuvem.join(format!("n{i}")).exists(), "parou o resto");
            let (texto, codigo) = c.erro().await;
            let texto = texto.expect("ficou em dia");
            assert_eq!(texto.contains("“s.txt”"), arquivo, "{i}: {texto}");
            if i > 0 {
                assert_eq!(codigo.as_deref(), Some("origem_parcial"), "{texto}");
                assert!(arquivo || texto.starts_with("Parte da origem"), "{texto}");
                let uma = texto.contains("“pasta”") || texto.contains("“q/outra”");
                assert!(uma, "{texto}");
            }
            if i > 1 {
                assert!(texto.contains("“pasta”, “q/outra”"), "{texto}");
            }
        }
        let atividade = c.state.activity.lock().await.clone();
        let em_dia = atividade.iter().any(|a| a.detail.contains("em dia"));
        assert!(!em_dia, "{atividade:?}");
        let avisos = atividade
            .iter()
            .filter(|a| a.detail.contains("“pasta”") || a.detail.contains("“q/outra”"));
        // Uma com a primeira pasta vista, outra com as duas.
        assert!(avisos.count() <= 2, "{atividade:?}");
        assert_eq!(fs::read(c.nuvem.join("pasta/x")).unwrap(), b"velho");

        for nome in ["pasta", "q/outra"] {
            modo(c.local.join(nome), 0o755);
        }
        modo(c.local.join("s.txt"), 0o644);
        vencer_esperas(&c);
        automatica(&c.state).await;
        assert_eq!(c.erro().await, (None, None));
        assert!(!c.tem_marca());
        assert_eq!(arvore(&c.nuvem), arvore(&c.local));
        c.encerrar().await;
    }
}

/// Quem diz que a pasta do computador é a do backup é o arquivo-sinal: outra no
/// lugar não recebe nada, vazia ou não, e apagar o conteúdo dela é da pessoa.
#[tokio::test]
async fn so_grava_na_pasta_que_tem_o_sinal() {
    let Some(c) = Cena::nova("sinal", &Modo::DaNuvem).await else {
        return;
    };
    let sinal = c.local.join(SINAL);
    escrever_em(&c.nuvem, "a.txt", b"a", 50);
    // A nuvem tem um arquivo com o nome dele, e uma pasta mais fundo também pode.
    escrever_em(&c.nuvem, SINAL, b"da pessoa", 50);
    escrever_em(&c.nuvem, "s/.brisasync-backup", b"comum", 50);
    let previa = prever(&c.state, "p").await.unwrap();
    assert_eq!(previa.baixar.quantos, 2, "{:?}", previa.baixar.nomes);
    assert!(!sinal.exists(), "a prévia não grava nada");
    let origem = arvore(&c.nuvem);
    c.rodar().await.unwrap();
    assert_eq!(fs::read(&sinal).unwrap(), b"p");
    assert_eq!(arvore(&c.local).len(), 2);

    // Apagar tudo menos ele não é disco desconectado: baixa de novo.
    fs::remove_file(c.local.join("a.txt")).unwrap();
    fs::remove_dir_all(c.local.join("s")).unwrap();
    c.rodar().await.unwrap();
    assert_eq!(arvore(&c.local).len(), 2);
    assert_eq!(c.erro().await, (None, None));

    // Outra pasta no lugar.
    let disco = c.raiz.join("disco");
    fs::rename(&c.local, &disco).unwrap();
    let trocas: [&dyn Fn(); 4] = [
        &|| fs::create_dir(&c.local).unwrap(),
        &|| escrever(&c.local, "sobra.txt", "x"),
        &|| escrever(&c.local, SINAL, "outra-pasta"),
        &|| {
            fs::create_dir(&c.local).unwrap();
            fs::write(c.local.join(SINAL), "").unwrap()
        },
    ];
    for (i, trocar) in trocas.iter().enumerate() {
        let _ = fs::remove_dir_all(&c.local);
        trocar();
        let antes = walk(&c.local);
        for _ in 0..2 {
            automatica(&c.state).await;
            assert_eq!(c.erro().await.1.as_deref(), Some("destino_trocado"), "{i}");
        }
        let erro = prever(&c.state, "p").await.err().unwrap();
        assert_eq!(erro.code.as_deref(), Some("destino_trocado"));
        assert_eq!(walk(&c.local), antes, "gravou na pasta {i}");
    }
    let atividade = c.state.activity.lock().await.clone();
    let avisos = atividade.iter().filter(|a| a.kind == "error").count();
    assert_eq!(avisos, 1, "{atividade:?}");

    // Uma pasta com o nome dele: diz o que tirar, com e sem "mesmo assim".
    fs::remove_dir_all(&c.local).unwrap();
    escrever(&c.local, ".brisasync-backup/da-pessoa.txt", "x");
    for insistir in [false, true] {
        let erro = start_profile(&c.state, "p", insistir).await.unwrap_err();
        assert_eq!(erro.code.as_deref(), Some("sinal_ocupado"), "{erro}");
        assert!(erro.message.contains(SINAL) && !erro.message.contains("os error"));
    }
    assert_eq!(walk(&c.local).len(), 1);

    // "Mesmo assim" adota a pasta, e as seguintes seguem sozinhas.
    fs::remove_dir_all(&c.local).unwrap();
    escrever(&c.local, "sobra.txt", "x");
    start_profile(&c.state, "p", true).await.unwrap();
    c.concluir().await;
    assert_eq!(fs::read(&sinal).unwrap(), b"p");
    assert_eq!(arvore(&c.local).len(), 3);
    automatica(&c.state).await;
    assert_eq!(c.erro().await, (None, None));
    assert_eq!(arvore(&c.nuvem), origem);

    remover_pasta(&c.state, "p").await.unwrap();
    assert!(!sinal.exists() && c.local.join("a.txt").exists());
    c.encerrar().await;
}

/// Trocada a pasta do computador, o sinal sai da antiga, mas só depois da
/// devolução que ainda vai gravar nela.
#[tokio::test]
async fn sinal_sai_do_lugar_antigo_depois_da_devolucao() {
    for pendente in [false, true] {
        let Some(c) = Cena::nova("mudalugar", &Modo::DaNuvem).await else {
            return;
        };
        let antes = doze_mudados(&c).await;
        if pendente {
            c.comecar_devagar().await;
            stop_profile_jobs(&c.state, "p").await;
        } else {
            c.rodar().await.unwrap();
        }
        let sinal = c.local.join(SINAL);
        let nova = c.raiz.join("nova");
        fs::create_dir(&nova).unwrap();
        let atual = {
            let mut perfis = c.state.profiles.lock().await;
            let mut editada = perfis[0].clone();
            editada.local_path = nova.to_string_lossy().into();
            let remoto = editada.remote_path.clone();
            assert!(aplicar_edicao(&mut perfis[0], editada, &remoto));
            perfis[0].clone()
        };
        super::memoria::esquecer(&c.state.dir, "p");
        tirar_sinal_antigo(&c.state, &atual, &c.local.to_string_lossy()).await;
        assert_eq!(sinal.exists(), pendente);
        c.rodar().await.unwrap();
        assert_eq!(c.erro().await, (None, None));
        assert!(!sinal.exists() && !c.tem_marca());
        conferir_volta(&c, &antes);
        assert_eq!(arvore(&nova), arvore(&c.nuvem));
        assert_eq!(fs::read(nova.join(SINAL)).unwrap(), b"p");
        c.encerrar().await;
    }
}

/// O sinal que sobrou numa pasta que agora é origem também não vai para a nuvem.
#[tokio::test]
async fn sinal_nao_sobe() {
    let Some(c) = Cena::nova("sobesinal", &Modo::ParaNuvem).await else {
        return;
    };
    escrever_em(&c.local, SINAL, b"antiga", 50);
    escrever_em(&c.local, "a.txt", b"a", 50);
    assert_eq!(prever(&c.state, "p").await.unwrap().enviar.quantos, 1);
    c.rodar().await.unwrap();
    assert_eq!(walk(&c.nuvem), [c.nuvem.join("a.txt")]);
    assert_eq!(fs::read(c.local.join(SINAL)).unwrap(), b"antiga");
    c.encerrar().await;
}

/// Uma rodada automática, com o que o agendador faz quando ela não começa.
async fn automatica(state: &AppState) {
    if let Err(erro) = start_profile_auto(state, "p").await {
        if falha_de_retomada(&erro, false) {
            registrar_falha_de_inicio(state, "p", "Automática", "Automatic", &erro, &erro.message)
                .await;
        }
    }
    concluir(state).await;
}

/// Esvaziar a origem depois de guardar tudo é um uso normal: aceito uma vez, o
/// vazio não volta a dar erro, até a pasta ter arquivos de novo.
#[tokio::test]
async fn vazio_aceito_vale_para_as_rodadas_seguintes() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("vazio", modo).await else {
            return;
        };
        let a = c.origem().join("a.txt");
        escrever_em(c.origem(), "a.txt", b"a", 50);
        c.rodar().await.unwrap();
        fs::remove_file(&a).unwrap();
        // O código chega ao cartão também na automática, e o aviso não se repete.
        let linhas = c.state.activity.lock().await.len();
        for _ in 0..3 {
            automatica(&c.state).await;
            assert_eq!(c.erro().await.1.as_deref(), Some(ORIGEM_VAZIA));
        }
        assert_eq!(c.state.activity.lock().await.len(), linhas + 1);
        let texto = c.erro().await.0.unwrap();
        assert!(!texto.contains("Ressincronizar"), "{texto}");

        start_profile(&c.state, "p", true).await.unwrap();
        c.concluir().await;
        for _ in 0..2 {
            automatica(&c.state).await;
            assert_eq!(c.erro().await, (None, None));
        }
        // Lembrado depois de reabrir.
        assert!(AppState::load(c.state.dir.clone()).profiles.lock().await[0].vazio_aceito);
        assert_eq!(arvore(c.destino()).len(), 1);
        // Voltou a ter arquivos: o próximo vazio é novidade.
        escrever_em(c.origem(), "a.txt", b"b", 40);
        automatica(&c.state).await;
        assert!(!c.state.profiles.lock().await[0].vazio_aceito);
        fs::remove_file(&a).unwrap();
        automatica(&c.state).await;
        assert_eq!(c.erro().await.1.as_deref(), Some(ORIGEM_VAZIA));
        c.encerrar().await;
    }
}

/// Parar uma rodada que não tinha nada a copiar não vira linha na atividade.
#[tokio::test]
async fn parada_sem_nada_copiado_nao_aparece() {
    let Some(c) = Cena::nova("paradavazia", &Modo::ParaNuvem).await else {
        return;
    };
    for i in 0..3000 {
        escrever(&c.local, &format!("d{}/f{i}", i % 20), "x");
    }
    c.rodar().await.unwrap();
    let linhas = c.state.activity.lock().await.len();
    start_profile_auto(&c.state, "p").await.unwrap();
    for (id, record) in c.state.pending_jobs().await {
        c.state.pedir_parada(id, record.geracao).await;
        parar_tarefa_em(&c.state, (id, record.geracao), PRAZO_DA_PARADA).await;
    }
    automatica(&c.state).await;
    assert_eq!(c.state.activity.lock().await.len(), linhas);
    c.encerrar().await;
}

/// "Parar" alcança a devolução em segundo plano, que fica para a próxima rodada.
#[tokio::test]
async fn parar_alcanca_a_devolucao() {
    let Some(c) = Cena::nova("parardev", &Modo::ParaNuvem).await else {
        return;
    };
    mudados(&c, 40);
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    let parar = async {
        tokio::time::sleep(Duration::from_millis(700)).await;
        stop_running_jobs(&c.state).await
    };
    let (_, falhas) = tokio::join!(devolver_em_segundo_plano(&c.state), parar);
    assert_eq!(falhas, 0);
    assert!(c.tem_marca(), "a devolução terminou antes da parada");
    assert_eq!(c.erro().await, (None, None), "parar não é erro");
    assert!(c.state.vez_da_rodada.try_lock().is_ok());
    // Não recomeça sozinha logo em seguida.
    assert!(!super::ha_devolucao_a_tentar(&c.state));
    let lixeira = ler_marca(&c.state.dir, "p").unwrap().unwrap().lixeira;
    assert!(super::devolucao::lembra_da(&lixeira));
    c.rodar().await.unwrap();
    assert!(!c.tem_marca());
    assert!(!super::devolucao::lembra_da(&lixeira));
    c.encerrar().await;
}

/// Uma devolução largada com o motor mudo não corta o envio que está em curso: fica
/// à vista como tarefa a parar, e a fila espera por ela.
#[cfg(unix)]
#[tokio::test]
async fn devolucao_que_nao_para_nao_corta_um_envio() {
    let Some(c) = Cena::nova("mudadev", &Modo::ParaNuvem).await else {
        return;
    };
    let antes = mudados(&c, 40);
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    let pid = c.state.rclone.pid().await.unwrap().to_string();
    let sinal = |nome: &str| {
        let feito = std::process::Command::new("kill")
            .args([nome, &pid])
            .status();
        assert!(feito.unwrap().success());
    };
    c.state.transferencias.fetch_add(1, Ordering::SeqCst);
    tokio::join!(devolver_em_segundo_plano(&c.state), async {
        tokio::time::sleep(Duration::from_millis(700)).await;
        sinal("-STOP");
        c.state.paused.store(true, Ordering::SeqCst);
    });
    assert!(c.state.rclone.is_running().await, "cortou o envio");
    assert!(c.tem_marca());
    assert!(c.state.vez_da_rodada.try_lock().is_ok());
    assert_eq!(c.state.paradas_pendentes().await.len(), 1);
    sinal("-CONT");
    c.state.transferencias.fetch_sub(1, Ordering::SeqCst);
    let tarefas = c.state.tarefas_ativas().await;
    assert_eq!(parar_tarefas(&c.state, tarefas).await, 0);
    c.state.paused.store(false, Ordering::SeqCst);
    assert!(devolver_em_segundo_plano(&c.state).await);
    conferir_volta(&c, &antes);
    c.encerrar().await;
}

/// A conferência na nuvem custa uma listagem por pasta: pausar a larga, em vez de
/// segurar a fila até o fim dela.
#[cfg(unix)]
#[tokio::test]
async fn pausa_larga_a_conferencia_da_devolucao() {
    const PASTAS: usize = 1500;
    let Some(c) = Cena::nova("confdev", &Modo::ParaNuvem).await else {
        return;
    };
    for conteudo in [&b"a"[..], b"bb"] {
        for i in 0..PASTAS {
            let idade = 100 - conteudo.len() as u64 * 20;
            escrever_em(c.origem(), &format!("d{i}/a.txt"), conteudo, idade);
        }
        c.rodar().await.unwrap();
    }
    // Tudo já está no lugar: só falta conferir.
    let guardado = walk(&c.lixeira()).remove(0);
    let da_rodada = guardado.parent().unwrap().parent().unwrap();
    let da_rodada = da_rodada.strip_prefix(&c.base).unwrap().to_string_lossy();
    let perfil = c.state.profiles.lock().await[0].clone();
    let marca = Marca {
        modo: Modo::ParaNuvem,
        nuvem: perfil.remote(),
        computador: perfil.local_path.clone(),
        lixeira: format!("{}:{da_rodada}", perfil.account),
        grupo: "x".into(),
        guardou: true,
    };
    gravar_marca(&c.state.dir, "p", &marca).unwrap();
    let pid = c.state.rclone.pid().await.unwrap().to_string();
    let pausar = async {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        // Congelado, uma listagem levaria o prazo inteiro dela.
        let _ = std::process::Command::new("kill")
            .args(["-STOP", &pid])
            .status();
        c.state.paused.store(true, Ordering::SeqCst);
        std::time::Instant::now()
    };
    let (_, pausou_em) = tokio::join!(devolver_em_segundo_plano(&c.state), pausar);
    let levou = pausou_em.elapsed();
    let _ = std::process::Command::new("kill")
        .args(["-CONT", &pid])
        .status();
    assert!(
        levou < Duration::from_secs(20),
        "segurou a fila por {levou:?}"
    );
    assert!(c.state.vez_da_rodada.try_lock().is_ok());
    c.encerrar().await;
}

/// A pasta some, e com ela a marca de uma rodada que começou no meio da remoção.
/// Durante a atualização, a remoção espera: devolver religaria o motor.
#[tokio::test]
async fn remover_nao_deixa_marca_orfa_nem_religa_o_motor() {
    let Some(c) = Cena::nova("removida", &Modo::ParaNuvem).await else {
        return;
    };
    let antes = doze_mudados(&c).await;
    c.comecar_devagar().await;
    stop_profile_jobs(&c.state, "p").await;
    c.state.rclone.stop().await;
    c.state.em_manutencao.store(true, Ordering::SeqCst);
    assert!(remover_pasta(&c.state, "p").await.is_err());
    assert!(!c.state.rclone.is_running().await, "religou o motor");
    assert!(c.tem_marca() && c.state.profiles.lock().await.len() == 1);
    c.state.em_manutencao.store(false, Ordering::SeqCst);
    remover_pasta(&c.state, "p").await.unwrap();
    assert!(!c.tem_marca() && c.state.profiles.lock().await.is_empty());
    conferir_volta(&c, &antes);
    c.encerrar().await;
}

/// Um arquivo da origem que não para de mudar, enquanto isto existir: a cópia
/// dele sempre falha, para qualquer usuário do sistema.
struct Inquieto {
    pare: std::sync::Arc<std::sync::atomic::AtomicBool>,
    escritor: Option<std::thread::JoinHandle<()>>,
}

impl Inquieto {
    fn novo(caminho: PathBuf) -> Self {
        use std::io::Write;
        fs::write(&caminho, vec![b'N'; 3 * MB]).unwrap();
        let pare = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let parar = pare.clone();
        let escritor = std::thread::spawn(move || {
            let mut arquivo = fs::File::options().append(true).open(caminho).unwrap();
            while !parar.load(Ordering::SeqCst) {
                arquivo.write_all(b"z").unwrap();
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        Self {
            pare,
            escritor: Some(escritor),
        }
    }
}

impl Drop for Inquieto {
    fn drop(&mut self) {
        self.pare.store(true, Ordering::SeqCst);
        let _ = self.escritor.take().unwrap().join();
    }
}

/// Faz as esperas da pasta vencerem agora.
fn vencer_esperas(c: &Cena) {
    super::memoria::mudar(&c.state.dir, "p", |memoria| {
        for falha in memoria.falhas.values_mut().chain(&mut memoria.pasta) {
            falha.ate = 0;
        }
    });
}

fn minutos_de_espera(c: &Cena, nome: &str) -> Option<u64> {
    let memoria = super::memoria::ler(&c.state.dir, "p");
    memoria.falhas.get(nome).map(|falha| falha.minutos)
}

/// Sem a espera, cada rodada mandaria a versão boa para a lixeira, falharia e a
/// devolveria: uma cópia a mais por rodada, durante 30 dias.
#[tokio::test]
async fn arquivo_que_falha_nao_enche_a_lixeira() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("inquieto", modo).await else {
            return;
        };
        escrever_em(c.destino(), "d/viva.pst", b"a versao boa", 900);
        escrever_em(c.destino(), "fica.txt", b"fica", 900);
        fs::create_dir_all(c.origem().join("d")).unwrap();
        let inquieto = Inquieto::novo(c.origem().join("d/viva.pst"));
        for rodada in 0..10 {
            escrever_em(c.origem(), &format!("outro{rodada}.txt"), b"novo", 50);
            automatica(&c.state).await;
            devolver_em_segundo_plano(&c.state).await;
            // O resto segue sendo copiado, e a pasta segue avisando.
            assert!(c.destino().join(format!("outro{rodada}.txt")).exists());
            let (texto, codigo) = c.erro().await;
            assert_eq!(codigo.as_deref(), Some("arquivo_falhou"), "{texto:?}");
            let texto = texto.unwrap();
            assert!(texto.contains("d/viva.pst"), "{texto}");
            assert!(texto.contains("mudou durante a cópia"), "{texto}");
            assert_eq!(arvore(c.destino())["d/viva.pst"], b"a versao boa");
            assert!(!c.tem_marca());
        }
        assert!(c.na_lixeira().len() <= 1, "{} cópias", c.na_lixeira().len());
        let atividade = c.state.activity.lock().await.clone();
        let falhas = atividade.iter().filter(|e| e.kind == "error").count();
        assert_eq!(falhas, 1, "{atividade:?}");
        let devolvidas = |linhas: &[crate::models::ActivityEntry]| {
            let iguais = linhas.iter().filter(|e| e.title == "Versões devolvidas");
            iguais.count()
        };
        assert_eq!(devolvidas(&atividade), 1);
        assert_eq!(minutos_de_espera(&c, "d/viva.pst"), Some(30));

        // Vencida, tenta de novo; falhando, espera o dobro, sem repetir avisos.
        vencer_esperas(&c);
        automatica(&c.state).await;
        devolver_em_segundo_plano(&c.state).await;
        assert_eq!(minutos_de_espera(&c, "d/viva.pst"), Some(60));
        let atividade = c.state.activity.lock().await.clone();
        assert_eq!(atividade.iter().filter(|e| e.kind == "error").count(), 1);
        assert_eq!(devolvidas(&atividade), 1);

        // O pedido da pessoa não espera.
        drop(inquieto);
        c.rodar().await.unwrap();
        assert_eq!(
            arvore(c.destino()),
            arvore(c.origem())
                .into_iter()
                .chain([("fica.txt".to_string(), b"fica".to_vec())])
                .collect()
        );
        assert_eq!(c.erro().await, (None, None));
        assert_eq!(minutos_de_espera(&c, "d/viva.pst"), None);
        c.encerrar().await;
    }
}

/// Com a origem no computador, vencida a espera, o arquivo só volta à rodada se
/// abrir; e se a pessoa o apagou, o aviso sai.
#[cfg(unix)]
#[tokio::test]
async fn arquivo_que_nao_abre_nao_volta_a_rodada() {
    use std::os::unix::fs::PermissionsExt;
    let Some(c) = Cena::nova("fechado", &Modo::ParaNuvem).await else {
        return;
    };
    let fechado = c.local.join("s.txt");
    escrever_em(&c.local, "s.txt", b"novo secreto", 50);
    escrever_em(&c.nuvem, "s.txt", b"velho", 90);
    fs::set_permissions(&fechado, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&fechado).is_ok() {
        eprintln!("usuário root lê tudo: teste pulado");
        return c.encerrar().await;
    }
    for _ in 0..4 {
        automatica(&c.state).await;
        devolver_em_segundo_plano(&c.state).await;
        vencer_esperas(&c);
    }
    let texto = c.erro().await.0.unwrap();
    assert!(
        texto.contains("s.txt") && texto.contains("permissão"),
        "{texto}"
    );
    assert_eq!(c.na_lixeira().len(), 1);
    assert_eq!(arvore(&c.nuvem)["s.txt"], b"velho");
    fs::remove_file(&fechado).unwrap();
    escrever_em(&c.local, "b.txt", b"b", 50);
    vencer_esperas(&c);
    automatica(&c.state).await;
    assert_eq!(c.erro().await, (None, None));
    c.encerrar().await;
}

/// Só a origem trocou um arquivo por uma pasta, e uma pasta por um arquivo: o
/// aviso diz qual e o que fazer, e o resto é copiado.
#[tokio::test]
async fn arquivo_que_virou_pasta_na_origem_e_explicado() {
    for modo in &MODOS {
        let Some(c) = Cena::nova("virou", modo).await else {
            return;
        };
        escrever_em(c.origem(), "x", b"era arquivo", 90);
        escrever_em(c.origem(), "y/a", b"era pasta", 90);
        c.rodar().await.unwrap();
        fs::remove_file(c.origem().join("x")).unwrap();
        fs::remove_dir_all(c.origem().join("y")).unwrap();
        escrever_em(c.origem(), "x/a", b"pasta", 50);
        escrever_em(c.origem(), "y", b"arquivo", 50);
        for i in 0..3 {
            escrever_em(c.origem(), "k", format!("k{i}").as_bytes(), 40 - i);
            automatica(&c.state).await;
            assert_eq!(arvore(c.destino())["k"], format!("k{i}").as_bytes());
        }
        let (texto, codigo) = c.erro().await;
        let texto = texto.unwrap();
        assert_eq!(codigo.as_deref(), Some("arquivo_falhou"));
        assert!(texto.contains("“x/a”"), "{texto}");
        assert!(
            texto.contains("e mais 1") && texto.contains("Renomeie"),
            "{texto}"
        );
        let atividade = c.state.activity.lock().await.clone();
        assert_eq!(atividade.iter().filter(|e| e.kind == "error").count(), 1);
        assert_eq!(arvore(c.destino())["x"], b"era arquivo");
        c.encerrar().await;
    }
}

/// Destino cheio: nenhum arquivo é o culpado, então a pasta toda espera, com a
/// versão antiga no lugar e um aviso em português.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn destino_cheio_faz_a_pasta_esperar() {
    let Some(c) = Cena::nova("cheio", &Modo::DaNuvem).await else {
        return;
    };
    let montar = std::process::Command::new("mount")
        .args(["-t", "tmpfs", "-o", "size=6m", "tmpfs"])
        .arg(&c.local)
        .status();
    if !montar.is_ok_and(|fim| fim.success()) {
        eprintln!("sem permissão para montar um disco pequeno: teste pulado");
        return c.encerrar().await;
    }
    for i in 0..4 {
        escrever_em(&c.nuvem, &format!("f{i}"), &vec![b'N'; 3 * MB], 50);
        escrever_em(&c.local, &format!("f{i}"), &vec![b'V'; MB], 90);
    }
    let antes = arvore(&c.local);
    let mut copias = Vec::new();
    for _ in 0..4 {
        automatica(&c.state).await;
        devolver_em_segundo_plano(&c.state).await;
        copias.push(c.na_lixeira().len());
    }
    let (texto, codigo) = c.erro().await;
    let agora = arvore(&c.local);
    let _ = std::process::Command::new("umount")
        .arg("-l")
        .arg(&c.local)
        .status();
    assert!(
        copias[0] <= 4 && copias.iter().all(|n| *n == copias[0]),
        "{copias:?}"
    );
    // Conforme o que coube, falta espaço para a nova ou até para devolver.
    let texto = texto.unwrap();
    match codigo.as_deref() {
        Some("espaco") => assert!(texto.contains("“f"), "{texto}"),
        codigo => assert_eq!(codigo, Some("devolucao_pendente"), "{texto}"),
    }
    assert!(texto.contains("não há espaço livre"), "{texto}");
    let lixeira = c.na_lixeira();
    for (nome, velho) in &antes {
        assert!(
            agora.contains_key(nome) || lixeira.contains(velho),
            "{nome}"
        );
    }
    c.encerrar().await;
}

/// Gerador simples e repetível.
#[cfg(unix)]
pub(super) struct Sorte(pub(super) u64);

#[cfg(unix)]
impl Sorte {
    pub(super) fn ate(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

#[cfg(unix)]
const LINKS_DE_PASTA: [&str; 4] = ["d1/ln", "cache.tmp", "d1/Pasta：1", "d1/nova\nlinha"];
#[cfg(unix)]
const LINKS_DE_ARQUIVO: [&str; 3] = ["d1/arq", "d1/Aula：2", "solto.tmp"];

/// Ações ao acaso dos dois lados, com rodadas paradas e motor morto: todo
/// conteúdo que já esteve no destino está nele ou na lixeira, a não ser o que a
/// própria pessoa trocou lá; e a origem só muda pela mão dela.
#[cfg(unix)]
#[tokio::test]
async fn ao_acaso_nada_se_perde_e_a_origem_nunca_muda() {
    for (modo, semente) in MODOS
        .iter()
        .zip([0x9E37_79B9_7F4A_7C15, 0xD1B5_4A32_D192_ED03])
    {
        let Some(c) = Cena::nova("acaso", modo).await else {
            return;
        };
        let semente = std::env::var("BRISASYNC_SEMENTE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(semente);
        let mut sorte = Sorte(semente);
        let mut interrompidas = 0;
        let mut serie = 0u32;
        let mut ja_no_destino: std::collections::HashSet<Vec<u8>> = Default::default();
        let mut novo = |sorte: &mut Sorte| {
            serie += 1;
            let mut v = format!("conteúdo {serie} ").into_bytes();
            v.resize(v.len() + sorte.ate(500_000), b'.');
            v
        };
        // Metade dos nomes é das que o motor mostra de outro jeito ou vizinha deles.
        // O acento vem junto da letra na origem e separado no destino, ou o contrário.
        let com_acento = |no_destino: bool| match no_destino == semente.is_multiple_of(2) {
            true => "Relat\u{f3}rio",
            false => "Relato\u{301}rio",
        };
        let nome_do_arquivo = |n: usize, no_destino: bool| {
            if n == 6 {
                return com_acento(no_destino).to_string();
            }
            let dificeis = [
                "Aula–2",
                "Aula:2",
                "Aulaé2",
                "linha\nnova",
                "linha␊nova",
                "（é）",
            ];
            dificeis.get(n).map_or(format!("f{n}"), |n| n.to_string())
        };
        c.state.settings.lock().await.ignore_rules = vec!["*.tmp".into()];
        // No destino do computador há links para pastas e para um arquivo.
        let fora = c.raiz.join("fora");
        escrever_em(&fora, "f0", b"so da pessoa", 900);
        let com_links = *modo == Modo::DaNuvem;
        if com_links {
            fs::create_dir_all(c.local.join("d1")).unwrap();
            for pasta in LINKS_DE_PASTA {
                symlink(&fora, c.local.join(pasta)).unwrap();
            }
            for arquivo in LINKS_DE_ARQUIVO {
                symlink(fora.join("f0"), c.local.join(arquivo)).unwrap();
            }
        }
        let atras_de_link = |nome: &str| {
            LINKS_DE_ARQUIVO.contains(&nome)
                || LINKS_DE_PASTA.iter().any(|pasta| {
                    let resto = nome.strip_prefix(pasta);
                    resto.is_some_and(|resto| resto.starts_with('/'))
                })
        };
        let mut esvaziou = 0;
        for passo in 0..45 {
            // A pessoa mexe nos dois lados; no destino, o que ela tira é com ela.
            for _ in 0..4 {
                let lado = if sorte.ate(3) == 0 {
                    c.destino()
                } else {
                    c.origem()
                };
                let no_destino = lado == c.destino();
                let (pasta, arquivo) = (sorte.ate(3), nome_do_arquivo(sorte.ate(12), no_destino));
                let nome = format!("d{pasta}/{arquivo}");
                let caminho = lado.join(&nome);
                let antigo = fs::read(&caminho).ok();
                match sorte.ate(6) {
                    0 => {
                        let _ = fs::remove_file(&caminho);
                    }
                    1 if antigo.is_some() => {
                        let outro = lado.join(format!("d0/r{}", sorte.ate(12)));
                        if !outro.exists() {
                            fs::create_dir_all(outro.parent().unwrap()).unwrap();
                            fs::rename(&caminho, outro).unwrap();
                            continue;
                        }
                    }
                    _ => {
                        let idade = sorte.ate(100_000) as u64;
                        escrever_em(lado, &nome, &novo(&mut sorte), idade);
                    }
                }
                if let (true, Some(antigo)) = (no_destino, antigo) {
                    if fs::read(&caminho).ok().as_ref() != Some(&antigo) {
                        ja_no_destino.remove(&antigo);
                    }
                }
            }
            let dentro = LINKS_DE_PASTA.iter().flat_map(|pasta| {
                let nome = |arquivo| format!("{pasta}/{arquivo}");
                [nome("f0"), nome("f9")]
            });
            let atras: Vec<String> = dentro
                .chain(LINKS_DE_ARQUIVO.iter().map(|nome| nome.to_string()))
                .collect();
            for nome in atras {
                // Uma regra da pessoa tira `solto.tmp` nos dois modos.
                if sorte.ate(12) == 0 && nome != "solto.tmp" {
                    escrever_em(c.origem(), &nome, &novo(&mut sorte), 60);
                }
            }
            ja_no_destino.extend(inteiros(&c));
            // Esvaziar é escolha dela, mas o que ainda vai voltar fica.
            if sorte.ate(6) == 0 {
                esvaziou += 1;
                let devidos = c.lixeira_da_marca();
                let conta = c.state.profiles.lock().await[0].account.clone();
                let _ = esvaziar_lixeira_local(&c.state).await;
                esvaziar_lixeira_da_nuvem(&c.state, &conta, "alias")
                    .await
                    .unwrap();
                assert_eq!(c.lixeira_da_marca(), devidos, "passo {passo}");
                let ficou = c.na_lixeira();
                let destino = inteiros(&c);
                ja_no_destino.retain(|v| destino.contains(v) || ficou.contains(v));
            }
            let origem = arvore(c.origem());
            let datas = |dir: &Path| -> Vec<_> {
                walk(dir)
                    .iter()
                    .map(|p| fs::metadata(dir.join(p)).unwrap().modified().unwrap())
                    .collect()
            };
            let datas_da_origem = datas(c.origem());

            // Um arquivo da origem que não se deixa ler (menos para o root).
            let fechado = origem.keys().nth(sorte.ate(origem.len().max(1)));
            let fechado = fechado.filter(|_| sorte.ate(3) == 0);
            let fechado = fechado.map(|nome| c.origem().join(nome));
            let permissao = |modo: u32| {
                use std::os::unix::fs::PermissionsExt;
                if let Some(fechado) = &fechado {
                    fs::set_permissions(fechado, fs::Permissions::from_mode(modo)).unwrap();
                }
            };
            permissao(0o000);
            let sorteio = sorte.ate(5);
            c.lento(if sorteio < 3 { "4M" } else { "" }).await;
            let comecou = start_profile(&c.state, "p", true).await;
            if comecou.is_ok() && sorteio < 3 {
                tokio::time::sleep(Duration::from_millis(sorte.ate(500) as u64)).await;
                if sorteio == 0 {
                    matar_o_motor(&c.state).await;
                } else {
                    stop_profile_jobs(&c.state, "p").await;
                }
            }
            c.concluir().await;
            interrompidas += u32::from(c.tem_marca());
            if c.tem_marca() && sorte.ate(2) == 0 && c.state.rclone.is_running().await {
                devolver_em_segundo_plano(&c.state).await;
            }
            permissao(0o644);

            assert_eq!(arvore(&fora).len(), 1, "passo {passo}: gravou pelo link");
            assert_eq!(fs::read(fora.join("f0")).unwrap(), b"so da pessoa");
            assert_eq!(arvore(c.origem()), origem, "passo {passo}: a origem mudou");
            assert_eq!(datas(c.origem()), datas_da_origem, "passo {passo}");
            let destino: Vec<_> = arvore(c.destino()).into_values().collect();
            let lixeira = c.na_lixeira();
            for conteudo in &ja_no_destino {
                assert!(
                    destino.contains(conteudo) || lixeira.contains(conteudo),
                    "passo {passo}, {modo:?}: sumiu {:?}",
                    String::from_utf8_lossy(&conteudo[..20.min(conteudo.len())])
                );
            }
            ja_no_destino.extend(inteiros(&c));
        }
        assert!(interrompidas >= 5, "o acaso quase não interrompeu nada");
        assert!(esvaziou >= 2, "o acaso quase não esvaziou nada");
        // Uma rodada limpa no fim: tudo o que está na origem está no destino.
        c.lento("").await;
        start_profile(&c.state, "p", true).await.unwrap();
        c.concluir().await;
        assert!(!c.tem_marca());
        let juntar = |nome: &str| nome.replace("o\u{301}", "\u{f3}");
        let destino: Vec<_> = arvore(c.destino())
            .into_iter()
            .map(|(nome, conteudo)| (juntar(&nome), conteudo))
            .collect();
        for (nome, conteudo) in arvore(c.origem()) {
            if com_links && atras_de_link(&nome) {
                continue;
            }
            assert!(destino.contains(&(juntar(&nome), conteudo)), "{nome}");
        }
        c.encerrar().await;
    }
}

/// Adicionar uma pasta, importar ou remover uma conta segura a trava das pastas por
/// mais tempo que o passo da fila: um backup que se prepara nessa hora só espera.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preparo_do_backup_anda_com_a_trava_das_pastas_disputada() {
    let Some(cena) = Cena::nova("trava", &Modo::ParaNuvem).await else {
        return;
    };
    escrever_em(cena.origem(), "a.txt", b"a", 100);
    let cena = std::sync::Arc::new(cena);
    let dona = cena.clone();
    let outra = tokio::spawn(async move {
        loop {
            let presa = dona.state.profiles.lock().await;
            tokio::time::sleep(PASSO_DA_FILA * 3 / 2).await;
            drop(presa);
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    });
    let minha = cena.clone();
    let rodada = tokio::spawn(async move { start_profile(&minha.state, "p", false).await });
    let fim = tokio::time::timeout(Duration::from_secs(40), rodada).await;
    outra.abort();
    let _ = outra.await;
    fim.expect("congelou").unwrap().unwrap();
    cena.concluir().await;
    assert_eq!(arvore(cena.destino()).len(), 1);
    let Ok(cena) = std::sync::Arc::try_unwrap(cena) else {
        panic!("a cena ainda está em uso");
    };
    cena.encerrar().await;
}

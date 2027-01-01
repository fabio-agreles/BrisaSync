import { useCallback, useEffect, useRef, useState } from "react";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { api, errorCode, errorMessage } from "../lib/bridge";
import { formatBytes } from "../lib/format";
import { useT } from "../lib/i18n";
import type { Account, EsvaziamentoDaNuvem, FolderSize } from "../lib/types";

/** Tamanho da `.brisasync-lixeira` de uma conta, como a tela o conhece. */
type Medida =
  | { estado: "medindo" }
  | { estado: "pronto"; tamanho: FolderSize }
  | { estado: "erro"; mensagem: string };

type Traduzir = (texto: string, valores?: Record<string, string | number>) => string;

/** A lixeira tem algo para esvaziar? Itens sem tamanho (docs do Google) também contam. */
export function temConteudo(tamanho: FolderSize): boolean {
  return tamanho.count > 0 || tamanho.bytes > 0 || tamanho.sizeless > 0;
}

/** "2,4 MB em 3 arquivos" (ou "em 1 arquivo"). */
function quantoOcupa(t: Traduzir, tamanho: FolderSize): string {
  return tamanho.count === 1
    ? t("{tamanho} em 1 arquivo", { tamanho: formatBytes(tamanho.bytes) })
    : t("{tamanho} em {n} arquivos", { tamanho: formatBytes(tamanho.bytes), n: tamanho.count });
}

/**
 * O que acontece com os arquivos ao esvaziar, por provedor: Drive e OneDrive
 * apagam de vez (o backend pula a lixeira do provedor e só cai nela quando a
 * conta não pode apagar de vez); no Dropbox e no Nextcloud vão para a área de
 * excluídos do serviço, que não conta na cota.
 */
export function avisoDoProvedor(provider: string): string {
  switch (provider) {
    case "drive":
      return "A exclusão é definitiva: os arquivos não passam pela lixeira do Google Drive e não dá para recuperá-los. Se a conta não puder apagar de vez (num drive compartilhado, por exemplo), eles vão para a lixeira do Google Drive.";
    case "onedrive":
      return "A exclusão é definitiva: os arquivos não passam pela lixeira do OneDrive e não dá para recuperá-los. Se a conta não puder apagar de vez, eles vão para a lixeira do OneDrive.";
    case "dropbox":
      return "Os arquivos vão para os arquivos excluídos do Dropbox, que não contam no seu espaço.";
    default:
      return "Os arquivos vão para os arquivos excluídos do servidor, que não contam na sua cota, mas ocupam o disco do servidor até ele os apagar.";
  }
}

/** Aviso de quando parte foi para a lixeira do provedor (sem permissão de apagar de vez). */
export function avisoDaLixeiraDoProvedor(provider: string): string {
  return provider === "onedrive"
    ? "Foi para a lixeira do OneDrive: o espaço só volta quando ela for esvaziada lá."
    : "Foi para a lixeira do Google Drive: o espaço só volta quando ela for esvaziada lá.";
}

/**
 * Esvaziares em curso nesta sessão da interface. Ficam fora do componente: a
 * tela pode sair e voltar no meio (o backend segue esvaziando), e o aviso do
 * fim chega do mesmo jeito.
 */
const esvaziaresEmCurso = new Set<string>();
const ouvintes = new Set<() => void>();
function avisarOuvintes() {
  for (const ouvinte of ouvintes) ouvinte();
}

/**
 * Seção "Lixeira na nuvem" da tela Lixeira: quanto a `.brisasync-lixeira`
 * ocupa em cada conta e um botão para esvaziá-la. A lixeira local fica na
 * seção de cima; esvaziar uma não mexe na outra.
 */
export function LixeiraDaNuvem({
  accounts,
  notify,
  onEsvaziada,
}: {
  accounts: Account[];
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
  /** Depois de um esvaziar que apagou algo: o App relê a cota (forçando). */
  onEsvaziada?: (conta: string) => void;
}) {
  const t = useT();
  const [medidas, setMedidas] = useState<Record<string, Medida>>({});
  // Contas esvaziando: as desta sessão e as que o backend diz estar em curso.
  const [esvaziando, setEsvaziando] = useState<Set<string>>(() => new Set(esvaziaresEmCurso));
  const esvaziandoAntes = useRef<Set<string>>(new Set(esvaziaresEmCurso));
  const [confirmar, setConfirmar] = useState<Account | null>(null);
  // Um só anúncio para leitores de tela, quando a medição termina.
  const [anuncio, setAnuncio] = useState("");
  const montado = useRef(true);
  useEffect(() => {
    montado.current = true;
    return () => {
      montado.current = false;
      // Saiu da tela: a medida em curso não serve mais a ninguém.
      void api.cancelCloudTrashUsage().catch(() => undefined);
    };
  }, []);

  const medir = useCallback(async (conta: string) => {
    setMedidas((atual) => ({ ...atual, [conta]: { estado: "medindo" } }));
    try {
      const tamanho = await api.cloudTrashUsage(conta);
      if (montado.current) setMedidas((atual) => ({ ...atual, [conta]: { estado: "pronto", tamanho } }));
    } catch (causa) {
      // Cancelada por ter saído da tela: nada a mostrar.
      if (errorCode(causa) === "tamanho_cancelado") return;
      if (montado.current) {
        setMedidas((atual) => ({ ...atual, [conta]: { estado: "erro", mensagem: errorMessage(causa) } }));
      }
    }
  }, []);

  // Acompanha os esvaziares em curso (desta sessão, ou que o backend informa
  // se a interface foi recarregada no meio) e mede de novo quando terminam.
  useEffect(() => {
    let ativo = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const sincronizar = async () => {
      if (timer) clearTimeout(timer);
      let doBackend: string[] = [];
      try {
        doBackend = await api.cloudTrashEmptying();
      } catch {
        doBackend = [];
      }
      if (!ativo) return;
      const agora = new Set([...esvaziaresEmCurso, ...doBackend]);
      for (const conta of esvaziandoAntes.current) if (!agora.has(conta)) void medir(conta);
      esvaziandoAntes.current = agora;
      setEsvaziando(agora);
      // Os desta sessão avisam sozinhos; os que só o backend conhece, por consulta.
      if (doBackend.some((conta) => !esvaziaresEmCurso.has(conta))) {
        timer = setTimeout(() => void sincronizar(), 2000);
      }
    };
    ouvintes.add(sincronizar);
    void sincronizar();
    return () => {
      ativo = false;
      ouvintes.delete(sincronizar);
      if (timer) clearTimeout(timer);
    };
  }, [medir]);

  // Uma conta por vez: cada medida percorre a lixeira na nuvem. O backend
  // guarda a medida por alguns minutos, então reabrir a tela não mede de novo.
  const nomes = accounts.map((conta) => conta.name).join("\n");
  useEffect(() => {
    let cancelado = false;
    void (async () => {
      const lista = nomes ? nomes.split("\n") : [];
      for (const nome of lista) {
        if (cancelado) return;
        await medir(nome);
      }
      if (!cancelado && lista.length > 0) setAnuncio(t("Lixeira na nuvem medida."));
    })();
    return () => {
      cancelado = true;
    };
  }, [nomes, medir, t]);

  const esvaziar = useCallback(
    (conta: Account) => {
      if (esvaziaresEmCurso.has(conta.name)) return;
      esvaziaresEmCurso.add(conta.name);
      avisarOuvintes();
      // Sem depender do componente: notify e onEsvaziada vêm do App, que segue montado.
      void (async () => {
        let liberou = false;
        try {
          const resultado: EsvaziamentoDaNuvem = await api.emptyCloudTrash(conta.name);
          liberou = resultado.liberou;
          // Cada aviso que vale aparece: falha parcial, lixeira do provedor e adiado.
          if (resultado.erro) notify(resultado.erro, "error");
          if (resultado.naLixeiraDoProvedor) notify(t(avisoDaLixeiraDoProvedor(conta.provider)), "info");
          if (resultado.adiado) {
            notify(t("Uma parte fica para depois: há pastas sincronizando ou envios em andamento."), "info");
          }
          if (!resultado.erro && !resultado.naLixeiraDoProvedor && !resultado.adiado) {
            notify(t("Lixeira na nuvem de {conta} esvaziada.", { conta: conta.name }), "ok");
          }
        } catch (causa) {
          notify(errorMessage(causa), "error");
        } finally {
          esvaziaresEmCurso.delete(conta.name);
          avisarOuvintes();
          // Só relê a cota quando algo foi apagado.
          if (liberou) onEsvaziada?.(conta.name);
        }
      })();
    },
    [notify, onEsvaziada, t],
  );

  const tamanhoDe = (conta: Account): FolderSize | null => {
    const medida = medidas[conta.name];
    return medida?.estado === "pronto" ? medida.tamanho : null;
  };

  const descricao = (conta: Account): string => {
    const medida = medidas[conta.name];
    if (!medida || medida.estado === "medindo") return t("Calculando…");
    if (medida.estado === "erro") return t("Não foi possível medir: {erro}", { erro: medida.mensagem });
    if (!temConteudo(medida.tamanho)) return t("Vazia");
    return quantoOcupa(t, medida.tamanho);
  };

  if (accounts.length === 0) return null;

  const emConfirmacao = confirmar ? tamanhoDe(confirmar) : null;

  return (
    <section className="card" style={{ padding: 18, marginTop: 14 }} aria-labelledby="lixeira-nuvem-titulo">
      <h3 id="lixeira-nuvem-titulo" style={{ margin: 0, fontSize: "var(--fs-lg)" }}>
        {t("Lixeira na nuvem")}
      </h3>
      <p style={{ margin: "4px 0 6px", fontSize: "var(--fs-md)", color: "var(--muted)" }}>
        {t(
          "Na nuvem, o que a sincronização ou o backup apaga ou substitui fica guardado por 30 dias e ocupa espaço da conta, na pasta .brisasync-lixeira.",
        )}
      </p>
      <p style={{ margin: "0 0 10px", fontSize: "var(--fs-md)", color: "var(--muted)" }}>
        {t(
          "Para voltar à versão anterior de um arquivo das suas pastas, abra Arquivos e clique no relógio ao lado dele. O que foi apagado na nuvem não aparece lá: recupere pelo site do provedor, nessa pasta.",
        )}
      </p>
      <span className="sr-only" role="status" aria-live="polite">
        {anuncio}
      </span>
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        {accounts.map((conta) => {
          const medida = medidas[conta.name];
          const tamanho = tamanhoDe(conta);
          const ocupado = esvaziando.has(conta.name);
          return (
            <div
              key={conta.name}
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                padding: "8px 10px",
                borderRadius: "var(--radius-brand)",
                background: "var(--surface-2, rgba(0,0,0,0.03))",
              }}
            >
              <div style={{ minWidth: 0 }}>
                <div style={{ fontSize: "var(--fs-md)", fontWeight: 500, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {conta.name}
                </div>
                <div style={{ fontSize: "var(--fs-sm)", color: "var(--muted)" }}>
                  {[conta.label, ocupado ? t("Esvaziando…") : descricao(conta)].join(" · ")}
                </div>
              </div>
              {medida?.estado === "erro" && !ocupado ? (
                <button
                  className="btn sm ghost"
                  onClick={() => void medir(conta.name)}
                  aria-label={t("Medir de novo a lixeira na nuvem de {conta}", { conta: conta.name })}
                >
                  <Icon name="refresh" size={13} />
                  {t("Tentar de novo")}
                </button>
              ) : (
                <button
                  className="btn sm ghost"
                  disabled={ocupado || !tamanho || !temConteudo(tamanho)}
                  onClick={() => setConfirmar(conta)}
                  aria-label={t("Esvaziar a lixeira na nuvem de {conta}", { conta: conta.name })}
                >
                  <Icon name="trash" size={14} />
                  {t("Esvaziar")}
                </button>
              )}
            </div>
          );
        })}
      </div>

      {confirmar ? (
        <Modal
          title={t("Esvaziar a lixeira na nuvem de {conta}?", { conta: confirmar.name })}
          onClose={() => setConfirmar(null)}
          footer={
            <>
              <button className="btn ghost" onClick={() => setConfirmar(null)}>
                {t("Cancelar")}
              </button>
              <button
                className="btn danger"
                onClick={() => {
                  const conta = confirmar;
                  setConfirmar(null);
                  esvaziar(conta);
                }}
              >
                {t("Esvaziar")}
              </button>
            </>
          }
        >
          {emConfirmacao ? (
            <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
              {t("Saem da lixeira na nuvem desta conta, com as versões anteriores guardadas nela: {quanto}.", { quanto: quantoOcupa(t, emConfirmacao) })}
            </p>
          ) : null}
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>{t(avisoDoProvedor(confirmar.provider))}</p>
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t("A lixeira de pastas que estiverem sincronizando agora fica para depois.")}
          </p>
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t("Em alguns provedores, a cota leva alguns minutos para mostrar o espaço liberado.")}
          </p>
        </Modal>
      ) : null}
    </section>
  );
}

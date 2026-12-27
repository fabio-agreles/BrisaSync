import { Fragment, useCallback, useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { VersoesModal } from "../components/VersoesModal";
import { api, errorCode, errorMessage, isDesktop } from "../lib/bridge";
import { formatBytes, fullDateTime, relativeTime } from "../lib/format";
import { useT } from "../lib/i18n";
import type { Account, Profile, TrashItem } from "../lib/types";
import { modoDaPasta } from "../lib/modoDaPasta";
import { agruparPorCaminho, arquivosNaLixeira } from "../lib/versoes";
import { LixeiraDaNuvem } from "./LixeiraDaNuvem";

/// Passados 7 dias o tempo relativo já é uma data: não repete.
function dataDe({ deletedAt }: TrashItem): string {
  return Date.now() - deletedAt < 7 * 86_400_000
    ? `${relativeTime(deletedAt)} (${fullDateTime(deletedAt)})`
    : fullDateTime(deletedAt);
}

export function Trash({
  notify,
  onCountChange,
  recarregar,
  profiles = [],
  accounts = [],
  onCloudTrashEmptied,
}: {
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
  // Mantém o contador da barra lateral em dia: abrir, restaurar e esvaziar mexem na mesma lista.
  onCountChange: (total: number) => void;
  // Muda quando o App relê a lixeira (releitura pesada): a lista aberta acompanha a contagem.
  recarregar?: number;
  // Para dizer de qual pasta cada arquivo veio.
  profiles?: Profile[];
  // Contas da seção "Lixeira na nuvem".
  accounts?: Account[];
  // Depois de esvaziar a lixeira na nuvem: o App relê a cota, forçando.
  onCloudTrashEmptied?: (conta: string) => void;
}) {
  const t = useT();
  const [trash, setTrash] = useState<TrashItem[]>([]);
  // Carregando, vazia e falha são três coisas diferentes: só "vazia" diz que
  // não há arquivos. Numa falha a última lista conhecida continua na tela.
  const [carregando, setCarregando] = useState(true);
  const [erro, setErro] = useState<string | null>(null);
  const [confirmarEsvaziar, setConfirmarEsvaziar] = useState(false);
  // Itens com seletor de pasta ou restauração em curso: um segundo clique não abre outro diálogo.
  const [restaurando, setRestaurando] = useState<Set<string>>(() => new Set());

  const grupos = useMemo(() => agruparPorCaminho(trash), [trash]);
  // Arquivos (pelo caminho) com as outras versões à mostra.
  const [abertos, setAbertos] = useState<Set<string>>(() => new Set());
  const [versoesDe, setVersoesDe] = useState<{ pasta: Profile; caminho: string } | null>(null);

  const loadTrash = useCallback(async () => {
    try {
      const lista = await api.listTrash();
      setTrash(lista);
      setErro(null);
      onCountChange(arquivosNaLixeira(lista));
    } catch (cause) {
      setErro(errorMessage(cause));
    } finally {
      setCarregando(false);
    }
  }, [onCountChange]);

  useEffect(() => {
    void loadTrash();
  }, [loadTrash, recarregar]);

  const origemDe = useCallback(
    (item: TrashItem): string | null => {
      const perfil = profiles.find((p) => p.id === item.profileId);
      if (perfil) return `${perfil.account}:${perfil.remotePath || "/"}`;
      return null;
    },
    [profiles],
  );

  /// A pasta e o caminho dentro dela, se ela ainda está no app.
  const noApp = (item: TrashItem) => {
    const pasta = profiles.find((p) => p.id === item.profileId);
    return pasta && modoDaPasta(pasta)
      ? { pasta, caminho: item.relativePath.slice(pasta.id.length + 1) }
      : null;
  };

  const alternar = (caminho: string) =>
    setAbertos((atual) => {
      const novo = new Set(atual);
      if (!novo.delete(caminho)) novo.add(caminho);
      return novo;
    });

  const restoreItem = useCallback(
    async (item: TrashItem) => {
      setRestaurando((atual) => new Set(atual).add(item.id));
      try {
        let dest = "/tmp/demonstracao";
        if (isDesktop) {
          const picked = await open({
            directory: true,
            title: t("Escolha a pasta para restaurar"),
          });
          if (typeof picked !== "string") return;
          dest = picked;
        }
        const restored = await api.restoreTrashItem(item.id, dest);
        notify(t("Restaurado para {caminho}", { caminho: restored }), "ok");
        await loadTrash();
      } catch (cause) {
        notify(errorMessage(cause), "error");
      } finally {
        setRestaurando((atual) => {
          const novo = new Set(atual);
          novo.delete(item.id);
          return novo;
        });
      }
    },
    [loadTrash, notify, t],
  );

  const clearTrash = useCallback(async () => {
    try {
      await api.emptyTrash();
      setTrash([]);
      onCountChange(0);
      notify(t("Lixeira esvaziada."), "ok");
    } catch (cause) {
      if (errorCode(cause) === "pasta_sincronizando") {
        // Não é falha: o backend deixou de fora o que pertence a pastas em rodada.
        notify(
          t("Algumas pastas estão sincronizando; a lixeira delas fica para depois."),
          "info",
        );
      } else {
        notify(errorMessage(cause), "error");
      }
      await loadTrash();
    }
  }, [loadTrash, notify, onCountChange, t]);

  return (
    <div>
      <section className="card" style={{ padding: 18 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, marginBottom: 10 }}>
          <div>
            <h3 style={{ margin: 0, fontSize: "var(--fs-lg)" }}>{t("Lixeira e versões anteriores")}</h3>
            <p style={{ margin: "4px 0 0", fontSize: "var(--fs-md)", color: "var(--muted)" }}>
              {t("Arquivos sobrescritos ou apagados neste computador ficam guardados por até 30 dias.")}
            </p>
          </div>
          {trash.length > 0 ? (
            <button className="btn sm ghost" onClick={() => setConfirmarEsvaziar(true)}>
              <Icon name="trash" size={14} />
              {t("Esvaziar lixeira")}
            </button>
          ) : null}
        </div>
        {erro ? (
          <div className="banner danger" role="alert" style={{ marginBottom: 10 }}>
            <Icon name="alert" size={16} />
            <span style={{ flex: 1 }}>
              {t("Não foi possível ler a lixeira.")} {erro}
            </span>
            <button className="btn sm ghost" onClick={() => void loadTrash()}>
              <Icon name="refresh" size={13} />
              {t("Tentar de novo")}
            </button>
          </div>
        ) : null}
        {trash.length === 0 ? (
          carregando ? (
            <p style={{ margin: 0, fontSize: "var(--fs-md)", color: "var(--muted)" }}>
              {t("Verificando…")}
            </p>
          ) : erro ? null : (
            <p style={{ margin: 0, fontSize: "var(--fs-md)", color: "var(--muted)" }}>
              {t("Nenhum arquivo na lixeira.")}
            </p>
          )
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {grupos.map(([item, ...outras]) => {
              const aberto = abertos.has(item.relativePath);
              const doApp = noApp(item);
              return (
                <Fragment key={item.relativePath}>
                  <div className="lixeira-item">
                    <div style={{ minWidth: 0 }}>
                      <div className="lixeira-nome">{item.name}</div>
                      <div className="lixeira-dados" title={item.relativePath}>
                        {[formatBytes(item.size), origemDe(item), dataDe(item)]
                          .filter(Boolean)
                          .join(" · ")}
                      </div>
                      {/* Com a pasta no app, quem mostra as outras é a janela de versões. */}
                      {outras.length > 0 && !doApp ? (
                        <button
                          className="link-btn lixeira-mais"
                          aria-expanded={aberto}
                          aria-label={t("{n} versões guardadas de {arquivo}", {
                            n: outras.length + 1,
                            arquivo: item.name,
                          })}
                          onClick={() => alternar(item.relativePath)}
                        >
                          <Icon name={aberto ? "chevron-down" : "chevron-right"} size={13} />
                          {t("{n} versões guardadas", { n: outras.length + 1 })}
                        </button>
                      ) : null}
                    </div>
                    <div className="lixeira-acoes">
                      {doApp ? (
                        <button
                          className="btn sm ghost"
                          onClick={() => setVersoesDe(doApp)}
                          aria-label={t("Versões anteriores de {nome}", { nome: item.name })}
                        >
                          <Icon name="clock" size={13} />
                          {t("Versões anteriores")}
                          {outras.length > 0 ? ` (${outras.length + 1})` : null}
                        </button>
                      ) : null}
                      <button
                        className="btn sm ghost"
                        onClick={() => void restoreItem(item)}
                        disabled={restaurando.has(item.id)}
                        aria-label={t("Restaurar {arquivo}", { arquivo: item.name })}
                      >
                        <Icon name="download" size={13} />
                        {t("Restaurar")}
                      </button>
                    </div>
                  </div>
                  {aberto && !doApp
                    ? outras.map((outra) => (
                        <div key={outra.id} className="lixeira-item lixeira-outra">
                          <div className="lixeira-dados">
                            {[formatBytes(outra.size), dataDe(outra)].join(" · ")}
                          </div>
                          <button
                            className="btn sm ghost"
                            onClick={() => void restoreItem(outra)}
                            disabled={restaurando.has(outra.id)}
                            aria-label={t("Restaurar {arquivo}, guardada em {quando}", {
                              arquivo: outra.name,
                              quando: fullDateTime(outra.deletedAt),
                            })}
                          >
                            <Icon name="download" size={13} />
                            {t("Restaurar")}
                          </button>
                        </div>
                      ))
                    : null}
                </Fragment>
              );
            })}
          </div>
        )}
      </section>

      <LixeiraDaNuvem accounts={accounts} notify={notify} onEsvaziada={onCloudTrashEmptied} />

      {versoesDe ? (
        <VersoesModal
          pasta={versoesDe.pasta}
          caminho={versoesDe.caminho}
          notify={notify}
          onClose={() => setVersoesDe(null)}
        />
      ) : null}

      {confirmarEsvaziar ? (
        <Modal
          title={t("Esvaziar a lixeira?")}
          onClose={() => setConfirmarEsvaziar(false)}
          footer={
            <>
              <button className="btn ghost" onClick={() => setConfirmarEsvaziar(false)}>
                {t("Cancelar")}
              </button>
              <button
                className="btn danger"
                onClick={() => {
                  setConfirmarEsvaziar(false);
                  void clearTrash();
                }}
              >
                {t("Esvaziar")}
              </button>
            </>
          }
        >
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t(
              "Os arquivos da lixeira e as versões anteriores guardadas neste computador são apagados de vez, e não dá para restaurá-los depois.",
            )}
          </p>
        </Modal>
      ) : null}
    </div>
  );
}

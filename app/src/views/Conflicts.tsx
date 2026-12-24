import { useCallback, useEffect, useRef, useState } from "react";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { api, errorMessage } from "../lib/bridge";
import { formatBytes, relativeTime } from "../lib/format";
import { useT } from "../lib/i18n";
import type { Conflict } from "../lib/types";

type Resolution = "remote" | "local" | "both";

// Rótulos em português (chaves do dicionário); traduzidos na hora de desenhar.
const RESOLUTIONS: Record<
  Resolution,
  { label: string; title: string; description: string }
> = {
  remote: {
    label: "Manter da nuvem",
    title: "Manter a versão da nuvem?",
    description:
      "A cópia deste computador vai para “Lixeira e versões anteriores”, na tela Lixeira, e dá para restaurá-la. A versão da nuvem volta ao nome original.",
  },
  local: {
    label: "Manter deste computador",
    title: "Manter a versão deste computador?",
    description:
      "A cópia da nuvem vai para a lixeira do provedor (a do próprio serviço, fora do BrisaSync). A cópia local dessa versão fica em “Lixeira e versões anteriores”, na tela Lixeira, e dá para restaurá-la. A versão local volta ao nome original.",
  },
  both: {
    label: "Manter as duas",
    title: "Manter as duas versões?",
    description:
      "As duas cópias continuam na pasta, renomeadas com “(nuvem)” e “(local)”. A próxima sincronização envia o resultado para a nuvem.",
  },
};

export function Conflicts({
  notify,
  onCount,
  onTrashChanged,
  recarregar,
}: {
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
  // Mantém o contador da barra lateral em dia: abrir a aba, verificar de novo e
  // resolver mexem na mesma lista.
  onCount?: (total: number) => void;
  // Resolver manda uma cópia para a lixeira: o contador da barra lateral precisa subir.
  onTrashChanged?: () => void;
  // Muda quando uma rodada termina com a tela aberta: relê a lista.
  recarregar?: number;
}) {
  const t = useT();
  const [conflicts, setConflicts] = useState<Conflict[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState<{ conflict: Conflict; action: Resolution } | null>(null);
  const [busy, setBusy] = useState(false);
  // Só a leitura mais recente vale: uma resposta antiga que chega depois não
  // desfaz a lista (nem o contador da barra lateral).
  const leitura = useRef(0);
  const load = useCallback(async () => {
    const minha = ++leitura.current;
    setLoading(true);
    setError(null);
    try {
      const lista = await api.scanConflicts();
      if (minha !== leitura.current) return;
      setConflicts(lista);
      onCount?.(lista.length);
    } catch (cause) {
      if (minha !== leitura.current) return;
      setError(errorMessage(cause));
    } finally {
      if (minha === leitura.current) setLoading(false);
    }
  }, [onCount]);

  useEffect(() => {
    void load();
  }, [load, recarregar]);

  const resolve = async () => {
    if (!pending) return;
    setBusy(true);
    try {
      const remaining = await api.resolveConflict(pending.action, pending.conflict);
      setConflicts(remaining);
      onCount?.(remaining.length);
      notify(t("Conflito resolvido: {arquivo}", { arquivo: pending.conflict.baseName }), "ok");
      setPending(null);
      // A cópia descartada acabou de cair na lixeira.
      onTrashChanged?.();
    } catch (cause) {
      notify(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div>
      <div className="toolbar">
        <div>
          <strong style={{ fontSize: "var(--fs-base)" }}>{t("Conflitos de sincronização")}</strong>
          <div className="muted" style={{ fontSize: "var(--fs-sm)" }}>
            {t("O mesmo arquivo mudou nos dois lados. As duas versões foram guardadas: escolha qual fica.")}
          </div>
        </div>
        <span style={{ flex: 1 }} />
        <button className="btn ghost" onClick={() => void load()}>
          <Icon name="refresh" size={16} className={loading ? "spin" : undefined} />
          {t("Verificar de novo")}
        </button>
      </div>

      {error ? (
        <div className="banner danger" role="alert" style={{ marginBottom: 14 }}>
          <Icon name="alert" size={16} />
          {error}
        </div>
      ) : null}

      {conflicts.length === 0 && error && !loading ? (
        <section className="card">
          <div className="empty">
            <div className="empty-art">
              <Icon name="alert" size={28} />
            </div>
            <h3>{t("Não foi possível verificar os conflitos")}</h3>
            <p>{t("Nada foi alterado. Tente de novo em instantes.")}</p>
            <button className="btn ghost sm" onClick={() => void load()}>
              <Icon name="refresh" size={14} />
              {t("Tentar de novo")}
            </button>
          </div>
        </section>
      ) : conflicts.length === 0 ? (
        <section className="card">
          <div className="empty">
            <div className="empty-art">
              <Icon name="shield" size={28} />
            </div>
            <h3>{loading ? t("Verificando…") : t("Nenhum conflito")}</h3>
            <p>
              {t(
                "Quando o mesmo arquivo muda dos dois lados, o BrisaSync avisa aqui em vez de escolher sozinho. Pastas de backup não têm conflitos.",
              )}
            </p>
            {!loading ? (
              <button className="btn ghost sm" onClick={() => void load()}>
                <Icon name="refresh" size={14} />
                {t("Verificar novamente")}
              </button>
            ) : null}
          </div>
        </section>
      ) : (
        conflicts.map((conflict) => (
          <article className="conflict-card" key={conflict.id}>
            <div className="conflict-side">
              <div className="conflict-tag">
                <Icon name="cloud" size={13} />
                {t("Na nuvem")}
              </div>
              <div className="conflict-name">{conflict.baseName}</div>
              <div className="conflict-meta">
                {conflict.path1
                  ? `${formatBytes(conflict.path1Size ?? 0)}${
                      conflict.path1Modified ? ` · ${relativeTime(conflict.path1Modified)}` : ""
                    }`
                  : t("versão não encontrada")}
              </div>
              <details className="conflict-detalhes">
                <summary>{t("Detalhes técnicos")}</summary>
                <div className="conflict-path mono" title={conflict.path1 ?? undefined}>
                  {conflict.path1 ?? "—"}
                </div>
              </details>
            </div>
            <div className="conflict-side">
              <div className="conflict-tag">
                <Icon name="folder-open" size={13} />
                {t("Neste computador")}
              </div>
              <div className="conflict-name">{conflict.baseName}</div>
              <div className="conflict-meta">
                {conflict.path2
                  ? `${formatBytes(conflict.path2Size ?? 0)}${
                      conflict.path2Modified ? ` · ${relativeTime(conflict.path2Modified)}` : ""
                    }`
                  : t("versão não encontrada")}
              </div>
              <details className="conflict-detalhes">
                <summary>{t("Detalhes técnicos")}</summary>
                <div className="conflict-path mono" title={conflict.path2 ?? undefined}>
                  {conflict.path2 ?? "—"}
                </div>
              </details>
            </div>
            <div className="conflict-foot">
              <span className="badge warn">
                <Icon name="alert" size={12} />
                {conflict.folder}
              </span>
              <span style={{ flex: 1 }} />
              <button
                className="btn sm ghost"
                onClick={() => {
                  void api
                    .revealPath(conflict.localFolder)
                    .catch((cause) => notify(errorMessage(cause), "error"));
                }}
              >
                <Icon name="folder-open" size={14} />
                {t("Abrir pasta")}
              </button>
              <button
                className="btn sm ghost"
                disabled={!conflict.path1}
                onClick={() => setPending({ conflict, action: "remote" })}
              >
                <Icon name="cloud" size={14} />
                {t("Manter da nuvem")}
              </button>
              <button
                className="btn sm ghost"
                disabled={!conflict.path2}
                onClick={() => setPending({ conflict, action: "local" })}
              >
                <Icon name="folder" size={14} />
                {t("Manter deste computador")}
              </button>
              <button
                className="btn sm ghost"
                disabled={!conflict.path1 || !conflict.path2}
                onClick={() => setPending({ conflict, action: "both" })}
              >
                {t("Manter as duas")}
              </button>
            </div>
          </article>
        ))
      )}

      {pending ? (
        <Modal
          title={t(RESOLUTIONS[pending.action].title)}
          onClose={busy ? () => undefined : () => setPending(null)}
          footer={
            <>
              <button
                className="btn ghost"
                onClick={() => setPending(null)}
                disabled={busy}
              >
                {t("Cancelar")}
              </button>
              <button className="btn primary" onClick={() => void resolve()} disabled={busy}>
                {busy ? <Icon name="refresh" size={15} className="spin" /> : null}
                {t("Resolver")}
              </button>
            </>
          }
        >
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t(RESOLUTIONS[pending.action].description)}
          </p>
          {pending.action !== "both" ? (
            <div className="banner info">
              <Icon name="shield" size={16} />
              {pending.action === "remote"
                ? t("A cópia descartada fica em “Lixeira e versões anteriores”, na tela Lixeira.")
                : t("A cópia descartada fica na lixeira do provedor, não na tela Lixeira.")}
            </div>
          ) : null}
          <p className="mono" style={{ fontSize: "var(--fs-sm)", color: "var(--muted)" }}>
            {pending.conflict.baseName}
          </p>
        </Modal>
      ) : null}
    </div>
  );
}

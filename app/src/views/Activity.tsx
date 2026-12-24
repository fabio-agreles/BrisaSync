import { useEffect, useMemo, useState } from "react";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { clock, dayLabel, relativeTime } from "../lib/format";
import { grupos, resumoTexto } from "../lib/files";
import { locale, useIdioma, useT } from "../lib/i18n";
import type { Account, ActivityEntry, FileChange, Profile } from "../lib/types";

const FILTERS = [
  { id: "all", label: "Tudo" },
  { id: "upload", label: "Envios" },
  { id: "download", label: "Downloads" },
  { id: "conflict", label: "Conflitos" },
  { id: "error", label: "Erros" },
]; // rótulos em português; traduzidos na hora de desenhar

/// Quantos nomes cabem antes do “+N”.
const VISIVEIS = 8;

/** A sincronização enviou (ou baixou) algum arquivo? Conta também os que não
 *  têm nome guardado (`filesOmitted`). */
function temAcao(entry: ActivityEntry, action: FileChange["action"]) {
  return (
    (entry.files ?? []).some((file) => file.action === action) ||
    (entry.filesOmitted?.[action] ?? 0) > 0
  );
}

/** Envios e Downloads incluem as sincronizações que enviaram ou baixaram
 *  arquivos, e não só os envios da aba Arquivos. */
export function casaComFiltro(entry: ActivityEntry, filtro: string) {
  if (filtro === "all") return true;
  if (filtro === "upload") return entry.kind === "upload" || (entry.kind === "sync" && temAcao(entry, "sent"));
  if (filtro === "download") {
    return entry.kind === "download" || (entry.kind === "sync" && temAcao(entry, "received"));
  }
  return entry.kind === filtro;
}

/** Conta de um registro: a da pasta dele ou, em "Conta conectada", a do texto
 *  (`Google Drive · Nome`). `null` = registro geral, sem conta. */
export function contaDoRegistro(
  entry: ActivityEntry,
  profiles: Profile[],
  accounts: Account[],
): string | null {
  if (entry.profile) {
    return profiles.find((profile) => profile.id === entry.profile)?.account ?? null;
  }
  if (entry.kind === "account") {
    const nome = entry.detail.split(" · ").pop()?.trim() ?? "";
    return accounts.some((account) => account.name === nome) ? nome : null;
  }
  return null;
}

function iconFor(kind: string) {
  switch (kind) {
    case "upload":
      return "upload" as const;
    case "download":
      return "download" as const;
    case "conflict":
      return "conflict" as const;
    case "error":
      return "alert" as const;
    case "account":
      return "link" as const;
    case "sync":
      return "refresh" as const;
    default:
      return "info" as const;
  }
}

export function Activity({
  entries,
  onClear,
  accounts = [],
  profiles = [],
}: {
  entries: ActivityEntry[];
  /// Apaga o histórico de vez (memória + arquivo em disco).
  onClear: () => Promise<void>;
  /// Contas e pastas, para o filtro por conta e o nome da conta em cada registro.
  accounts?: Account[];
  profiles?: Profile[];
}) {
  const t = useT();
  const [filter, setFilter] = useState("all");
  const [query, setQuery] = useState("");
  /** Conta escolhida no seletor: "all" ou o nome da conta. */
  const [conta, setConta] = useState("all");
  const [expanded, setExpanded] = useState<string | null>(null);
  const [visiveisPorGrupo, setVisiveisPorGrupo] = useState<Record<string, number>>({});
  const [limpando, setLimpando] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setExpanded(null);
    setVisiveisPorGrupo({});
  }, [filter, query, conta]);

  // Conta removida enquanto estava escolhida: volta para todas.
  const contaValida = conta === "all" || accounts.some((account) => account.name === conta) ? conta : "all";
  const varias = accounts.length > 1;
  const daConta = useMemo(
    () =>
      contaValida === "all"
        ? entries
        : entries.filter((entry) => contaDoRegistro(entry, profiles, accounts) === contaValida),
    [entries, contaValida, profiles, accounts],
  );

  const filtered = useMemo(() => {
    const byKind = daConta.filter((entry) => casaComFiltro(entry, filter));
    const q = query.trim().toLowerCase();
    if (!q) return byKind;
    // Procura no texto gravado e no texto que aparece na tela: um registro
    // gravado em português aparece traduzido quando o app está em inglês.
    const casa = (texto: string | undefined) =>
      !!texto && (texto.toLowerCase().includes(q) || t(texto).toLowerCase().includes(q));
    return byKind.filter((entry) => {
      if (casa(entry.title)) return true;
      if (casa(entry.detail)) return true;
      if (entry.files?.some((f) => f.name.toLowerCase().includes(q))) return true;
      return false;
    });
  }, [daConta, filter, query, t]);

  // "Hoje", "Ontem" e as datas dependem do idioma: sem ele aqui, trocar o idioma
  // deixava os rótulos do dia no idioma antigo.
  const lang = useIdioma();
  const groups = useMemo(() => {
    const buckets: { label: string; items: ActivityEntry[] }[] = [];
    for (const entry of filtered) {
      const label = dayLabel(entry.at);
      let bucket = buckets.find((item) => item.label === label);
      if (!bucket) {
        bucket = { label, items: [] };
        buckets.push(bucket);
      }
      bucket.items.push(entry);
    }
    return buckets;
  }, [filtered, lang]);

  return (
    <div>
      <div className="chips">
        {FILTERS.map((item) => (
          <button
            key={item.id}
            className={`chip ${filter === item.id ? "active" : ""}`}
            aria-pressed={filter === item.id}
            onClick={() => setFilter(item.id)}
          >
            {t(item.label)}
            {item.id !== "all" ? (
              <span style={{ marginLeft: 6, opacity: 0.7 }}>
                {daConta.filter((entry) => casaComFiltro(entry, item.id)).length}
              </span>
            ) : null}
          </button>
        ))}
        {entries.length > 0 && varias ? (
          <select
            className="select atividade-conta"
            value={contaValida}
            onChange={(e) => setConta(e.target.value)}
            aria-label={t("Conta")}
          >
            <option value="all">{t("Todas as contas")}</option>
            {accounts.map((account) => (
              <option key={account.name} value={account.name}>
                {account.name}
              </option>
            ))}
          </select>
        ) : null}
        {entries.length > 0 ? (
          <input
            type="search"
            className="input"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("Buscar na atividade...")}
            aria-label={t("Buscar na atividade...")}
            style={{
              maxWidth: 240,
              marginLeft: varias ? undefined : "auto",
              padding: "6px 10px",
              fontSize: "var(--fs-md)",
            }}
          />
        ) : null}
        {entries.length > 0 ? (
          <button className="chip clear" onClick={() => setLimpando(true)} title={t("Apagar todo o histórico")}>
            <Icon name="trash" size={13} />
            {t("Limpar")}
          </button>
        ) : null}
      </div>

      {filtered.length === 0 ? (
        <section className="card">
          <div className="empty">
            <div className="empty-art">
              <Icon name="activity" size={28} />
            </div>
            <h3>{t("Nada registrado")}</h3>
            <p>{t("As sincronizações, os backups, os conflitos e os erros aparecem aqui em ordem.")}</p>
          </div>
        </section>
      ) : (
        groups.map((group) => (
          <div key={group.label}>
            <div className="day-label">{group.label}</div>
            <section className="card" style={{ overflow: "hidden" }}>
              {group.items.map((entry) => {
                const files = entry.files ?? [];
                const aberto = expanded === entry.id;
                const contaDele = varias && contaValida === "all" ? contaDoRegistro(entry, profiles, accounts) : null;
                return (
                  <div key={entry.id} className={`feed-item ${aberto ? "open" : ""}`}>
                    {/* Só o cabeçalho é o botão: a lista aberta fica fora dele, para o
                        "mostrar mais" não ficar dentro de outro controle e para dar
                        para selecionar e copiar os nomes sem fechar a linha. */}
                    <button
                      type="button"
                      className="feed-head"
                      aria-expanded={aberto}
                      aria-controls={aberto ? `atividade-${entry.id}` : undefined}
                      onClick={() => setExpanded(aberto ? null : entry.id)}
                    >
                      <span className={`feed-icon ${entry.kind}`}>
                        <Icon name={iconFor(entry.kind)} size={16} />
                      </span>
                      <span style={{ minWidth: 0 }}>
                        <span className="feed-title" style={{ display: "block" }}>
                          {t(entry.title)}
                          {contaDele ? <span className="feed-conta">{contaDele}</span> : null}
                        </span>
                        <span className="feed-detail" style={{ display: "block" }}>
                          {t(entry.detail)}
                        </span>
                        {files.length > 0 ? (
                          <span className="file-summary">
                            <span className="file-count">{resumoTexto(files, entry.filesOmitted)}</span>
                            <span className="file-hint">{aberto ? t("ocultar") : t("ver arquivos")}</span>
                          </span>
                        ) : null}
                      </span>
                      <span className="feed-time" title={new Date(entry.at).toLocaleString(locale())}>
                        {clock(entry.at)}
                      </span>
                    </button>
                    {aberto ? (
                      <div className="feed-expanded" id={`atividade-${entry.id}`}>
                        <strong>{relativeTime(entry.at)}</strong> ·{" "}
                        {new Date(entry.at).toLocaleString(locale())}
                        <br />
                        {t(entry.detail)}
                        {entry.profile ? (
                          <>
                            <br />
                            {t("Pasta:")} <span className="mono">{entry.profile}</span>
                          </>
                        ) : null}
                        {files.length > 0 ? (
                          <span className="file-groups">
                            {grupos(files, entry.filesOmitted).map((grupo) => {
                              const chave = `${entry.id}:${grupo.action}`;
                              const visiveis = visiveisPorGrupo[chave] ?? VISIVEIS;
                              const restantes = grupo.itens.length - visiveis;
                              return (
                                <span className="file-group" key={grupo.action}>
                                  <span className="file-group-title">
                                    <span className={`file-dot ${grupo.action}`} />
                                    {t(grupo.total === 1 ? grupo.um : grupo.varios)}
                                    <em>{grupo.total}</em>
                                  </span>
                                  <span className="file-names">
                                    {grupo.itens.slice(0, visiveis).map((file) => (
                                      <span className="file-name mono" key={file.name} title={file.name}>
                                        {file.name}
                                      </span>
                                    ))}
                                    {restantes > 0 ? (
                                      <button
                                        type="button"
                                        className="file-more"
                                        onClick={(event) => {
                                          event.stopPropagation();
                                          setVisiveisPorGrupo((atuais) => ({
                                            ...atuais,
                                            [chave]: visiveis + VISIVEIS,
                                          }));
                                        }}
                                      >
                                        +{restantes} {t("mostrar mais")}
                                      </button>
                                    ) : grupo.semNome > 0 ? (
                                      <span className="file-more-note">
                                        {t("e mais {n} não listados", { n: grupo.semNome })}
                                      </span>
                                    ) : null}
                                  </span>
                                </span>
                              );
                            })}
                          </span>
                        ) : null}
                      </div>
                    ) : null}
                  </div>
                );
              })}
            </section>
          </div>
        ))
      )}

      {limpando ? (
        <Modal
          title={t("Limpar a atividade?")}
          onClose={() => setLimpando(false)}
          footer={
            <>
              <button className="btn ghost" onClick={() => setLimpando(false)} disabled={busy}>
                {t("Cancelar")}
              </button>
              <button
                className="btn danger"
                disabled={busy}
                onClick={async () => {
                  setBusy(true);
                  try {
                    await onClear();
                    setExpanded(null);
                    setLimpando(false);
                  } finally {
                    setBusy(false);
                  }
                }}
              >
                {busy ? t("Limpando…") : t("Limpar tudo")}
              </button>
            </>
          }
        >
          <p style={{ fontSize: "var(--fs-md)", color: "var(--text-soft)" }}>
            {t(
              "O histórico de envios, downloads, conflitos e erros é apagado deste computador. Os arquivos não são tocados — nem aqui, nem na nuvem.",
            )}
          </p>
          <p style={{ fontSize: "var(--fs-md)", color: "var(--muted)" }}>
            {entries.length === 1
              ? t("São 1 registro. As próximas sincronizações voltam a aparecer normalmente.")
              : t(
                  "São {n} registros. As próximas sincronizações voltam a aparecer normalmente.",
                  { n: entries.length },
                )}
          </p>
        </Modal>
      ) : null}
    </div>
  );
}

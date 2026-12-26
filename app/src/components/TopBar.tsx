import { Icon } from "./Icons";
import type { Profile, Snapshot } from "../lib/types";
import { estadoGeral, textoDePastasComErro } from "../lib/estadoDaPasta";
import { tituloDaEspera } from "../lib/condicoes";
import { useT } from "../lib/i18n";

type Tr = (texto: string, valores?: Record<string, string | number>) => string;

function statusOf(snapshot: Snapshot, profiles: Profile[], tr: Tr) {
  switch (estadoGeral(snapshot, profiles)) {
    case "pausado":
      return { tone: "warn", label: tr("Pausado") };
    case "sincronizando": {
      // Em preparo ainda não há tarefa contada: "0 tarefas" seria um número falso.
      const count = snapshot.jobs;
      return {
        tone: "busy",
        label:
          !snapshot.running || count === 0
            ? tr("Sincronizando agora")
            : count === 1
              ? tr("Sincronizando 1 tarefa")
              : tr("Sincronizando {n} tarefas", { n: count }),
      };
    }
    case "erro":
      // "Tudo em dia" com uma pasta falhando enganava: o selo concorda com a lista.
      return { tone: "error", label: textoDePastasComErro(profiles, tr) };
    case "semPastas":
      return { tone: "idle", label: tr("Nenhuma pasta") };
    case "semAtivas":
      return { tone: "idle", label: tr("Nenhuma pasta ativa") };
    case "esperando":
      return { tone: "idle", label: tituloDaEspera(snapshot.esperando, tr) };
    case "aguardando":
      return { tone: "idle", label: tr("Aguardando a 1ª sincronização") };
    default:
      return { tone: "ok", label: tr("Tudo em dia") };
  }
}

export function TopBar({
  title,
  subtitle,
  snapshot,
  profiles,
  theme,
  onToggleTheme,
  onOpenPalette,
  onStatusClick,
}: {
  title: string;
  subtitle: string;
  snapshot: Snapshot;
  profiles: Profile[];
  theme: "light" | "dark";
  onToggleTheme: () => void;
  onOpenPalette: () => void;
  onStatusClick: () => void;
}) {
  const t = useT();
  const status = statusOf(snapshot, profiles, t);

  return (
    <header className="topbar">
      <div className="topbar-titles">
        <h1>{title}</h1>
        <p>{subtitle}</p>
      </div>

      <div className="topbar-actions">
        <button className="pill" onClick={onStatusClick} title={t("Abrir visão geral")}>
          <span className={`dot ${status.tone}`} />
          {status.label}
        </button>

        <button className="search-btn" onClick={onOpenPalette} aria-label={t("Abrir busca de ações")}>
          <Icon name="search" size={15} />
          <span>{t("Buscar")}</span>
          <span className="kbd">Ctrl K</span>
        </button>

        <button
          className="icon-btn"
          onClick={onToggleTheme}
          aria-label={theme === "light" ? t("Ativar tema escuro") : t("Ativar tema claro")}
          title={theme === "light" ? t("Tema escuro") : t("Tema claro")}
        >
          <Icon name={theme === "light" ? "moon" : "sun"} size={18} />
        </button>

      </div>
    </header>
  );
}

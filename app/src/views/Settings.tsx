import { useEffect, useState } from "react";
import { useT } from "../lib/i18n";
import { AbaContas } from "./settings/AbaContas";
import { AbaGeral } from "./settings/AbaGeral";
import { AbaSincronizacao } from "./settings/AbaSincronizacao";
import { AbaSobre } from "./settings/AbaSobre";
import type {
  Account,
  EngineStatus,
  MudancaNosAjustes,
  Settings as SettingsModel,
  UpdateInfo,
} from "../lib/types";

export type SettingsTab = "geral" | "sync" | "contas" | "sobre";

const SETTINGS_TABS: { id: SettingsTab; label: string }[] = [
  { id: "geral", label: "Geral" },
  { id: "sync", label: "Sincronização" },
  { id: "contas", label: "Contas e Avançado" },
  { id: "sobre", label: "Sobre" },
];

export function Settings({
  settings,
  theme,
  engine,
  accounts,
  autostart,
  autostartBusy,
  requestedTab,
  atualizacao,
  onAtualizacao,
  onUpdate,
  onTheme,
  onAutostart,
  onAddAccount,
  onImportado,
  notify,
}: {
  settings: SettingsModel;
  theme: "light" | "dark" | "system";
  engine: EngineStatus | null;
  accounts: Account[];
  autostart: boolean;
  autostartBusy: boolean;
  requestedTab?: { tab: SettingsTab; nonce: number } | null;
  atualizacao: UpdateInfo | null;
  onAtualizacao: (info: UpdateInfo | null) => void;
  onUpdate: (mudanca: MudancaNosAjustes) => Promise<boolean>;
  onTheme: (theme: "light" | "dark" | "system") => void;
  onAutostart: (enabled: boolean) => void;
  onAddAccount: () => void;
  /** Uma importação mudou pastas ou ajustes. */
  onImportado?: () => void;
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
}) {
  const t = useT();
  const [activeTab, setActiveTab] = useState<SettingsTab>(requestedTab?.tab ?? "geral");
  useEffect(() => {
    if (requestedTab) setActiveTab(requestedTab.tab);
  }, [requestedTab]);

  return (
    <div>
      <div className="settings-tabs" role="tablist" aria-label={t("Ajustes")}>
        {SETTINGS_TABS.map((tab, indice) => (
          <button
            key={tab.id}
            id={`aba-${tab.id}`}
            type="button"
            role="tab"
            aria-selected={activeTab === tab.id}
            aria-controls="painel-ajustes"
            tabIndex={activeTab === tab.id ? 0 : -1}
            className={`tab ${activeTab === tab.id ? "active" : ""}`}
            onClick={() => setActiveTab(tab.id)}
            onKeyDown={(event) => {
              // Padrão de abas do WAI-ARIA: setas e Home/End trocam de aba.
              const total = SETTINGS_TABS.length;
              const destino =
                event.key === "ArrowRight"
                  ? (indice + 1) % total
                  : event.key === "ArrowLeft"
                    ? (indice - 1 + total) % total
                    : event.key === "Home"
                      ? 0
                      : event.key === "End"
                        ? total - 1
                        : null;
              if (destino === null) return;
              event.preventDefault();
              const proxima = SETTINGS_TABS[destino].id;
              setActiveTab(proxima);
              document.getElementById(`aba-${proxima}`)?.focus();
            }}
          >
            {t(tab.label)}
          </button>
        ))}
      </div>

      <div
        className="settings-grid"
        id="painel-ajustes"
        role="tabpanel"
        aria-labelledby={`aba-${activeTab}`}
      >
        {activeTab === "geral" ? (
          <AbaGeral
            settings={settings}
            theme={theme}
            autostart={autostart}
            autostartBusy={autostartBusy}
            onUpdate={onUpdate}
            onTheme={onTheme}
            onAutostart={onAutostart}
            onImportado={onImportado}
            notify={notify}
          />
        ) : null}
        {activeTab === "sync" ? (
          <AbaSincronizacao settings={settings} onUpdate={onUpdate} notify={notify} />
        ) : null}
        {activeTab === "contas" ? (
          <AbaContas
            settings={settings}
            engine={engine}
            accounts={accounts}
            onUpdate={onUpdate}
            onAddAccount={onAddAccount}
            notify={notify}
          />
        ) : null}
        {activeTab === "sobre" ? (
          <AbaSobre
            settings={settings}
            atualizacao={atualizacao}
            onAtualizacao={onAtualizacao}
            onUpdate={onUpdate}
            notify={notify}
          />
        ) : null}
      </div>
    </div>
  );
}

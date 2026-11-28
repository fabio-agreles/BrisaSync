import { useEffect, useState } from "react";
import { useT } from "../lib/i18n";
import { AbaContas } from "./settings/AbaContas";
import { AbaGeral } from "./settings/AbaGeral";
import { AbaSincronizacao } from "./settings/AbaSincronizacao";
import { AbaSobre } from "./settings/AbaSobre";
import type { Account, EngineStatus, Settings as SettingsModel } from "../lib/types";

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
  onUpdate,
  onTheme,
  onAutostart,
  onAddAccount,
  notify,
}: {
  settings: SettingsModel;
  theme: "light" | "dark" | "system";
  engine: EngineStatus | null;
  accounts: Account[];
  autostart: boolean;
  autostartBusy: boolean;
  requestedTab?: { tab: SettingsTab; nonce: number } | null;
  onUpdate: (patch: Partial<SettingsModel>) => void;
  onTheme: (theme: "light" | "dark" | "system") => void;
  onAutostart: (enabled: boolean) => void;
  onAddAccount: () => void;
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
        {SETTINGS_TABS.map((tab) => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={activeTab === tab.id}
            className={`chip ${activeTab === tab.id ? "active" : ""}`}
            onClick={() => setActiveTab(tab.id)}
          >
            {t(tab.label)}
          </button>
        ))}
      </div>

      <div className="settings-grid">
        {activeTab === "geral" ? (
          <AbaGeral
            settings={settings}
            theme={theme}
            autostart={autostart}
            autostartBusy={autostartBusy}
            onUpdate={onUpdate}
            onTheme={onTheme}
            onAutostart={onAutostart}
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
        {activeTab === "sobre" ? <AbaSobre notify={notify} /> : null}
      </div>
    </div>
  );
}

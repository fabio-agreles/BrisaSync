import { Icon } from "../../components/Icons";
import { api, errorMessage } from "../../lib/bridge";
import { IDIOMAS, useT } from "../../lib/i18n";
import type { Settings as SettingsModel } from "../../lib/types";
import { Portabilidade } from "./Portabilidade";

/** Aba de Ajustes: Aparência, idioma, notificações, inicialização com o sistema. */
export function AbaGeral({
  settings,
  theme,
  autostart,
  autostartBusy,
  onUpdate,
  onTheme,
  onAutostart,
  onImportado,
  notify,
}: {
  settings: SettingsModel;
  theme: "light" | "dark" | "system";
  autostart: boolean;
  autostartBusy: boolean;
  onUpdate: (patch: Partial<SettingsModel>) => void;
  onTheme: (theme: "light" | "dark" | "system") => void;
  onAutostart: (enabled: boolean) => void;
  onImportado?: () => void;
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
}) {
  const t = useT();

  return (
    <>
      {/* Aparência e Notificações */}
      <section className="card">
        <div className="card-head">
          <h2>{t("Aparência e Notificações")}</h2>
        </div>
        <div className="card-body" style={{ paddingTop: 8 }}>
          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Idioma")}</div>
              <div className="row-desc">{t("Vale na hora, sem reiniciar o app.")}</div>
            </div>
            <div className="row-control">
              {IDIOMAS.map((item) => (
                <button
                  key={item.id}
                  className={`chip ${
                    (settings.language === "en" ? "en" : "pt") === item.id ? "active" : ""
                  }`}
                  onClick={() => onUpdate({ language: item.id })}
                  title={t(item.nome)}
                  aria-pressed={(settings.language === "en" ? "en" : "pt") === item.id}
                >
                  {t(item.nomeNativo)}
                </button>
              ))}
            </div>
          </div>

          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Tema")}</div>
              <div className="row-desc">{t("Segue sua preferência neste computador.")}</div>
            </div>
            <div className="row-control">
              <button
                className={`chip ${theme === "light" ? "active" : ""}`}
                aria-pressed={theme === "light"}
                onClick={() => onTheme("light")}
              >
                {t("Claro")}
              </button>
              <button
                className={`chip ${theme === "dark" ? "active" : ""}`}
                aria-pressed={theme === "dark"}
                onClick={() => onTheme("dark")}
              >
                {t("Escuro")}
              </button>
              <button
                className={`chip ${theme === "system" ? "active" : ""}`}
                aria-pressed={theme === "system"}
                onClick={() => onTheme("system")}
              >
                {t("Sistema")}
              </button>
            </div>
          </div>

          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Notificações")}</div>
              <div className="row-desc">{t("Avisar sobre conflitos, falhas e nuvem quase cheia.")}</div>
            </div>
            <div className="row-control">
              <button
                className={`switch ${settings.notifications ? "on" : ""}`}
                role="switch"
                aria-checked={settings.notifications}
                aria-label={t("Notificações")}
                onClick={() => onUpdate({ notifications: !settings.notifications })}
              />
            </div>
          </div>
        </div>
      </section>
      {/* Aplicativo e Sistema */}
      <section className="card">
        <div className="card-head">
          <h2>{t("Aplicativo e Sistema")}</h2>
        </div>
        <div className="card-body" style={{ paddingTop: 8 }}>
          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Abrir com o sistema")}</div>
              <div className="row-desc">
                {autostartBusy
                  ? t("Aguardando o sistema confirmar…")
                  : t("Inicia minimizado na bandeja.")}
              </div>
            </div>
            <div className="row-control">
              <button
                className={`switch ${autostart ? "on" : ""}`}
                role="switch"
                aria-checked={autostart}
                aria-label={t("Iniciar com o sistema")}
                aria-busy={autostartBusy}
                disabled={autostartBusy}
                onClick={() => onAutostart(!autostart)}
              />
            </div>
          </div>

          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Fechar a janela encerra o app")}</div>
              <div className="row-desc">
                {settings.closeQuits
                  ? t("Sair da janela interrompe a sincronização. O aviso da bandeja deixa de aparecer.")
                  : t(
                      "Desligado, a janela some e o BrisaSync continua sincronizando na bandeja.",
                    )}
              </div>
            </div>
            <div className="row-control">
              <button
                className={`switch ${settings.closeQuits ? "on" : ""}`}
                role="switch"
                aria-checked={settings.closeQuits}
                aria-label={t("Fechar a janela encerra o app")}
                onClick={() => onUpdate({ closeQuits: !settings.closeQuits })}
              />
            </div>
          </div>

          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Configuração")}</div>
              <div className="row-desc">{t("Perfis e histórico do BrisaSync.")}</div>
            </div>
            <div className="row-control">
              <button
                className="btn sm ghost"
                onClick={() => {
                  void api
                    .openConfigFolder()
                    .then((path) => notify(t("Abrindo {caminho}", { caminho: path }), "info"))
                    .catch((cause) => notify(errorMessage(cause), "error"));
                }}
              >
                <Icon name="folder-open" size={14} />
                {t("Abrir")}
              </button>
            </div>
          </div>

          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Sair do BrisaSync")}</div>
              <div className="row-desc">
                {t("Interrompe a sincronização até abrir de novo.")}
              </div>
            </div>
            <div className="row-control">
              <button
                className="btn sm danger"
                onClick={() => {
                  void api.requestQuit();
                }}
              >
                {t("Sair")}
              </button>
            </div>
          </div>
        </div>
      </section>
      <Portabilidade notify={notify} onImportado={onImportado} />
    </>
  );
}

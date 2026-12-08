import { useEffect, useState } from "react";
import { Icon } from "./Icons";
import { Modal } from "./Modal";
import { api, errorMessage } from "../lib/bridge";
import { useT } from "../lib/i18n";

export function AddAccountModal({
  onClose,
  onConnect,
  onOpenSettings,
}: {
  onClose: () => void;
  onConnect: (
    provider: string,
    name: string,
    extra?: { url?: string; user?: string; pass?: string },
  ) => Promise<void>;
  onOpenSettings: (
    secao: "settings-google-oauth" | "settings-dropbox-oauth",
  ) => void;
}) {
  const t = useT();
  const [provider, setProvider] = useState("drive");
  const [name, setName] = useState("");
  const [ncUrl, setNcUrl] = useState("");
  const [ncUser, setNcUser] = useState("");
  const [ncPass, setNcPass] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [decorrido, setDecorrido] = useState(0);

  // Mesmo prazo do backend (`login_comum::PRAZO_DO_NAVEGADOR`): dez minutos.
  const prazo = 600;

  // Contador da espera: sem ele a janela parecia travada quando o navegador
  // ficava parado. O `tick` também deixa claro que o app continua vivo.
  useEffect(() => {
    if (!busy) {
      setDecorrido(0);
      return;
    }
    const inicio = Date.now();
    const timer = setInterval(() => setDecorrido(Math.floor((Date.now() - inicio) / 1000)), 1000);
    return () => clearInterval(timer);
  }, [busy]);

  const cancelar = () => {
    // Desiste de verdade: o laço local da autorização para na hora.
    void api.cancelAuthorization().catch(() => undefined);
    setBusy(false);
    onClose();
  };

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      await onConnect(
        provider,
        name,
        provider === "nextcloud" ? { url: ncUrl, user: ncUser, pass: ncPass } : undefined,
      );
      onClose();
    } catch (cause) {
      setError(errorMessage(cause));
      setBusy(false);
    }
  };

  return (
    <Modal
      title={t("Conectar conta")}
      onClose={busy ? () => undefined : onClose}
      footer={
        <>
          <button className="btn ghost" onClick={busy ? cancelar : onClose}>
            {t("Cancelar")}
          </button>
          <button className="btn primary" onClick={() => void submit()} disabled={busy}>
            {busy ? <Icon name="refresh" size={15} className="spin" /> : <Icon name="link" size={15} />}
            {busy ? t("Aguardando autorização…") : t("Conectar")}
          </button>
        </>
      }
    >
      <div className="provider-picker">
        <button
          className={`provider-option ${provider === "drive" ? "selected" : ""}`}
          aria-pressed={provider === "drive"}
          onClick={() => setProvider("drive")}
          disabled={busy}
        >
          <span className="provider drive" style={{ width: 30, height: 30 }}>
            <Icon name="drive" size={16} />
          </span>
          Google Drive
        </button>
        <button
          className={`provider-option ${provider === "onedrive" ? "selected" : ""}`}
          aria-pressed={provider === "onedrive"}
          onClick={() => setProvider("onedrive")}
          disabled={busy}
        >
          <span className="provider onedrive" style={{ width: 30, height: 30 }}>
            <Icon name="onedrive" size={16} />
          </span>
          OneDrive
        </button>
        <button
          className={`provider-option ${provider === "dropbox" ? "selected" : ""}`}
          aria-pressed={provider === "dropbox"}
          onClick={() => setProvider("dropbox")}
          disabled={busy}
        >
          <span className="provider dropbox" style={{ width: 30, height: 30 }}>
            <Icon name="dropbox" size={16} />
          </span>
          Dropbox
        </button>
        <button
          className={`provider-option ${provider === "nextcloud" ? "selected" : ""}`}
          aria-pressed={provider === "nextcloud"}
          onClick={() => setProvider("nextcloud")}
          disabled={busy}
        >
          <span className="provider nextcloud" style={{ width: 30, height: 30 }}>
            <Icon name="nextcloud" size={16} />
          </span>
          Nextcloud
        </button>
      </div>

      <div className="field">
        <label htmlFor="account-name">{t("Nome da conta (opcional)")}</label>
        <input
          id="account-name"
          className="input"
          value={name}
          onChange={(event) => setName(event.target.value)}
          placeholder={
            provider === "drive"
              ? "Google Drive"
              : provider === "onedrive"
                ? "OneDrive"
                : provider === "dropbox"
                  ? "Dropbox"
                  : "Nextcloud"
          }
          disabled={busy}
        />
        <span className="hint">
          {t("É o nome que aparece no BrisaSync. Pode ser qualquer apelido.")}
        </span>
      </div>

      {provider === "nextcloud" ? (
        <>
          <div className="field">
            <label htmlFor="nc-url">{t("Endereço do servidor")}</label>
            <input
              id="nc-url"
              className="input"
              value={ncUrl}
              onChange={(event) => setNcUrl(event.target.value)}
              placeholder="https://cloud.exemplo.com"
              disabled={busy}
            />
          </div>
          <div className="field">
            <label htmlFor="nc-user">{t("Usuário")}</label>
            <input
              id="nc-user"
              className="input"
              value={ncUser}
              onChange={(event) => setNcUser(event.target.value)}
              disabled={busy}
            />
          </div>
          <div className="field">
            <label htmlFor="nc-pass">{t("Senha de aplicativo")}</label>
            <input
              id="nc-pass"
              type="password"
              className="input"
              value={ncPass}
              onChange={(event) => setNcPass(event.target.value)}
              disabled={busy}
            />
            <span className="hint">
              {t("Gere uma senha de aplicativo em Segurança nas configurações da sua conta Nextcloud.")}
            </span>
          </div>
        </>
      ) : (
        <div className="banner info">
          <Icon name="shield" size={16} />
          {t("A autorização acontece no navegador. O BrisaSync nunca vê sua senha.")}
        </div>
      )}

      {/* O projeto OAuth do app não é verificado pelo Google (teto de 100
          contas) nem aprovado em produção pelo Dropbox (teto de 500). O caminho
          para quem esbarrar no teto é usar um app próprio em Ajustes →
          Avançado — melhor dizer isso antes, e não depois do erro. */}
      {(provider === "drive" || provider === "dropbox") && !busy ? (
        <div className="banner" style={{ alignItems: "flex-start" }}>
          <Icon name="alert" size={16} />
          <span>
            {provider === "drive"
              ? t(
                  "O Google ainda não verificou este app: na tela do Google, clique em “Continuar”. Se aparecer “acesso bloqueado” por limite de usuários, use um projeto OAuth seu em Ajustes → Avançado.",
                )
              : t(
                  "O app do BrisaSync no Dropbox ainda não tem aprovação de produção: ele aceita no máximo 500 contas, e o Dropbox pode congelar novas conexões antes disso. Se a conexão for recusada, use um app seu do Dropbox em Ajustes → Avançado.",
                )}{" "}
            <button
              type="button"
              className="link-btn"
              onClick={() =>
                onOpenSettings(
                  provider === "drive"
                    ? "settings-google-oauth"
                    : "settings-dropbox-oauth",
                )
              }
            >
              {t("Como contornar")}
            </button>
          </span>
        </div>
      ) : null}

      {error ? (
        <div className="banner danger">
          <Icon name="alert" size={16} />
          {error}
        </div>
      ) : null}

      {busy ? (
        <div className="banner info" style={{ alignItems: "flex-start" }}>
          <Icon name="refresh" size={16} className="spin" />
          <span>
            {t("Aguardando a autorização no navegador — {tempo} de {prazo}.", {
              tempo: `${String(Math.floor(decorrido / 60)).padStart(2, "0")}:${String(
                decorrido % 60,
              ).padStart(2, "0")}`,
              prazo: `${String(Math.floor(prazo / 60)).padStart(2, "0")}:${String(
                prazo % 60,
              ).padStart(2, "0")}`,
            })}
            <br />
            <span className="muted" style={{ fontSize: "var(--fs-sm)" }}>
              {t(
                "Esta caixa fecha sozinha ao concluir. Se o navegador não abriu, clique em Cancelar e tente de novo.",
              )}
            </span>
          </span>
        </div>
      ) : null}
    </Modal>
  );
}

import { useEffect, useState } from "react";
import { Icon } from "../../components/Icons";
import { api, errorMessage } from "../../lib/bridge";
import { useT } from "../../lib/i18n";
import type { Account, OAuthInfo, Settings as SettingsModel } from "../../lib/types";

/** Endereço do guia ilustrado do app próprio no Dropbox. */
export const GUIA_DROPBOX = "https://brisasync.com.br/guia-oauth-dropbox.html";

/** App key e app secret só valem inteiros e sem espaço no meio (colagem com o rótulo junto). */
function semEspaco(valor: string) {
  return !/\s/.test(valor);
}

/**
 * Cartão de Ajustes → Contas e Avançado: app próprio do Dropbox.
 *
 * Mesma precedência do Google Drive: app do usuário > app do BrisaSync embutido
 * no build > app do rclone. O Dropbox aplica o limite de requisições por app,
 * então um app só da pessoa deixa a cota só dela.
 */
export function AvancadoDropbox({
  settings,
  accounts,
  oauth,
  onUpdate,
  notify,
}: {
  settings: SettingsModel;
  accounts: Account[];
  oauth: OAuthInfo | null;
  onUpdate: (patch: Partial<SettingsModel>) => Promise<boolean>;
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
}) {
  const t = useT();
  const [appKey, setAppKey] = useState(settings.dropboxClientId);
  const [appSecret, setAppSecret] = useState(settings.dropboxClientSecret);
  const [mostrarSegredo, setMostrarSegredo] = useState(false);

  useEffect(() => {
    setAppKey(settings.dropboxClientId);
    setAppSecret(settings.dropboxClientSecret);
  }, [settings.dropboxClientId, settings.dropboxClientSecret]);

  const appProprio = Boolean(settings.dropboxClientId.trim());
  const fonte: "usuario" | "brisasync" | "rclone" =
    oauth?.dropboxFonte ?? (appProprio ? "usuario" : "rclone");
  const rotulo = {
    usuario: "seu app",
    brisasync: "app do BrisaSync",
    rclone: "app compartilhado",
  }[fonte]; // chave em português; traduzida em `t(rotulo)`
  const dropboxConectado = accounts.some((account) => account.provider === "dropbox");

  const gravar = async (chave: string, segredo: string, mantem: boolean) => {
    const salvou = await onUpdate({
      dropboxClientId: chave,
      dropboxClientSecret: segredo,
      dropboxSecretSalvo: Boolean(segredo) || mantem,
    });
    if (salvou !== true) return false;
    // O segredo digitado não fica no estado: o campo volta a mostrar "(salvo)".
    setAppSecret("");
    notify(
      chave
        ? t("App do Dropbox salvo. Contas do Dropbox já conectadas precisam ser conectadas de novo.")
        : t("App do Dropbox apagado. Novas contas voltam a usar o app padrão."),
      "ok",
    );
    return true;
  };

  const salvar = () => {
    const chave = appKey.trim();
    const segredo = appSecret.trim();
    // Campo vazio com segredo gravado = manter o gravado (ele nunca volta do Rust).
    const mantem = Boolean(settings.dropboxSecretSalvo) && !segredo && Boolean(chave);
    if (!chave && !segredo) {
      // Apagar é um gesto próprio: campo em branco + Salvar não tira nada do lugar.
      if (settings.dropboxClientId || settings.dropboxSecretSalvo) {
        notify(t("Para apagar as credenciais, use \"Apagar credenciais\"."), "error");
      }
      return;
    }
    if (!chave !== !(segredo || mantem)) {
      notify(t("Preencha o app key e o app secret juntos — ou deixe os dois em branco."), "error");
      return;
    }
    if (!semEspaco(chave) || !semEspaco(segredo)) {
      notify(
        t("O app key e o app secret não têm espaços — confira se colou só os valores."),
        "error",
      );
      return;
    }
    void gravar(chave, segredo, mantem);
  };

  const apagar = () => {
    void gravar("", "", false).then((apagou) => {
      if (apagou) setAppKey("");
    });
  };

  return (
    <section id="settings-dropbox-oauth" className="card" style={{ gridColumn: "1 / -1" }}>
      <div className="card-head">
        <h2>{t("Avançado · Dropbox")}</h2>
        <span className="spacer" />
        <span className={`badge ${fonte === "rclone" ? "muted" : "ok"}`}>{t(rotulo)}</span>
      </div>
      <div className="card-body" style={{ paddingTop: 10 }}>
        <div className="advanced">
          <div>
            <p className="muted" style={{ fontSize: "var(--fs-md)" }}>
              {t(
                "O Dropbox aplica o limite de requisições por app. Com um app seu no Dropbox App Console, a cota é só sua — e dá para restringir o acesso a uma única pasta (App folder).",
              )}
            </p>
            <div className="row" style={{ padding: "10px 0", borderBottom: "none" }}>
              <div className="row-text">
                <div className="row-title">{t("App em uso")}</div>
                <div className="row-desc mono" style={{ fontSize: "var(--fs-sm)", wordBreak: "break-all" }}>
                  {oauth?.dropboxClientId ?? t("sem app key (app compartilhado)")}
                </div>
              </div>
            </div>
            <p className="muted" style={{ fontSize: "var(--fs-md)" }}>
              {fonte === "brisasync"
                ? t(
                    "Este build já usa o app do próprio BrisaSync no Dropbox. Preencha os campos abaixo só se quiser usar um app seu.",
                  )
                : fonte === "usuario"
                  ? t("Novas contas do Dropbox neste computador usam o app que você colou abaixo.")
                  : t(
                      "Sem app próprio, o login do Dropbox usa um app compartilhado. Crie o seu para a cota ser só sua.",
                    )}
            </p>
            <p className="muted" style={{ fontSize: "var(--fs-md)", marginTop: 8 }}>
              {t(
                "1. Em dropbox.com/developers/apps, crie um app com Scoped access. 2. Em Permissions, marque account_info.read, files.metadata.read e .write, files.content.read e .write. 3. Em Redirect URIs, adicione http://localhost:53682/. 4. Cole aqui o App key e o App secret.",
              )}
            </p>

            {dropboxConectado ? (
              <div className="banner warn" style={{ marginTop: 12 }}>
                <Icon name="info" size={16} />
                {t(
                  "Contas do Dropbox já conectadas continuam no app com que foram autorizadas: remova as pastas que usam a conta, remova a conta e conecte de novo para usar o app novo.",
                )}
              </div>
            ) : null}

            <p className="muted" style={{ fontSize: "var(--fs-sm)", marginTop: 10 }}>
              {t("Fica salvo em")} <span className="mono">settings.json</span>
              {t(
                ", neste computador. O app secret de um app instalado não é um cofre: o retorno do login é protegido por PKCE.",
              )}
            </p>
          </div>

          <div>
            <div className="field">
              <label htmlFor="dropbox-client-id">App key</label>
              <input
                id="dropbox-client-id"
                className="input mono"
                value={appKey}
                spellCheck={false}
                autoComplete="off"
                placeholder="abc123def456ghi"
                onChange={(event) => setAppKey(event.target.value)}
              />
            </div>

            <div className="field" style={{ marginTop: 10 }}>
              <label htmlFor="dropbox-client-secret">App secret</label>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  id="dropbox-client-secret"
                  className="input mono"
                  type={mostrarSegredo ? "text" : "password"}
                  value={appSecret}
                  spellCheck={false}
                  autoComplete="off"
                  placeholder={
                    settings.dropboxSecretSalvo && !appSecret
                      ? t("•••••••• (salvo)")
                      : "••••••••••••••••"
                  }
                  onChange={(event) => setAppSecret(event.target.value)}
                />
                <button
                  className="btn sm ghost"
                  type="button"
                  aria-label={mostrarSegredo ? t("Ocultar segredo") : t("Mostrar segredo")}
                  onClick={() => setMostrarSegredo(!mostrarSegredo)}
                >
                  {mostrarSegredo ? t("Ocultar") : t("Mostrar")}
                </button>
              </div>
            </div>

            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, paddingTop: 12 }}>
              {settings.dropboxClientId || settings.dropboxSecretSalvo ? (
                <button className="btn sm ghost" onClick={apagar}>
                  {t("Apagar credenciais")}
                </button>
              ) : null}
              <button className="btn sm ghost" onClick={salvar}>
                {t("Salvar app do Dropbox")}
              </button>
            </div>
          </div>
        </div>

        <div
          style={{
            marginTop: 16,
            paddingTop: 14,
            borderTop: "1px solid var(--border)",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 12,
            flexWrap: "wrap",
          }}
        >
          <span className="muted" style={{ fontSize: "var(--fs-md)" }}>
            {t("Precisa de ajuda para criar o app?")}
          </span>
          <button
            type="button"
            className="btn sm primary"
            onClick={() => {
              void api.openUrl(GUIA_DROPBOX).catch((cause) => notify(errorMessage(cause), "error"));
            }}
          >
            <Icon name="link" size={14} />
            {t("Ver guia ilustrado")} ↗
          </button>
        </div>
      </div>
    </section>
  );
}

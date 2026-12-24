import { useEffect, useState } from "react";
import { Icon } from "../../components/Icons";
import { api, errorMessage, isDesktop } from "../../lib/bridge";
import { useT } from "../../lib/i18n";
import type { Account, EngineStatus, OAuthInfo, Settings as SettingsModel } from "../../lib/types";
import { AvancadoDropbox } from "./AvancadoDropbox";

/** Aba de Ajustes: Contas conectadas, motor de sincronização e credenciais OAuth (Google Drive e Dropbox). */
export function AbaContas({
  settings,
  engine,
  accounts,
  onUpdate,
  onAddAccount,
  notify,
}: {
  settings: SettingsModel;
  engine: EngineStatus | null;
  accounts: Account[];
  onUpdate: (patch: Partial<SettingsModel>) => Promise<boolean>;
  onAddAccount: () => void;
  notify: (message: string, kind?: "info" | "ok" | "error") => void;
}) {
  const t = useT();
  const [clientId, setClientId] = useState(settings.driveClientId);
  const [clientSecret, setClientSecret] = useState(settings.driveClientSecret);

  useEffect(() => {
    setClientId(settings.driveClientId);
    setClientSecret(settings.driveClientSecret);
  }, [settings.driveClientId, settings.driveClientSecret]);
  const [mostrarSegredo, setMostrarSegredo] = useState(false);

  const credenciaisProprias = Boolean(settings.driveClientId.trim());
  // Qual projeto OAuth o Google Drive está usando de fato: o do usuário, o
  // embutido no build (BrisaSync) ou o compartilhado do rclone.
  const [oauth, setOauth] = useState<OAuthInfo | null>(null);
  useEffect(() => {
    let vivo = true;
    void api
      .oauthInfo()
      .then((info) => {
        if (vivo) setOauth(info);
      })
      .catch(() => {
        if (vivo) setOauth(null);
      });
    return () => {
      vivo = false;
    };
  }, [
    settings.driveClientId,
    settings.driveClientSecret,
    settings.dropboxClientId,
    settings.dropboxClientSecret,
  ]);

  const fonteOauth: "usuario" | "brisasync" | "rclone" =
    oauth?.fonte ?? (credenciaisProprias ? "usuario" : "rclone");
  const rotuloOauth = {
    usuario: "seu projeto",
    brisasync: "projeto do BrisaSync",
    rclone: "projeto do rclone",
  }[fonteOauth]; // chave em português; traduzida em `t(rotuloOauth)`
  const driveConectado = accounts.some((account) => account.provider === "drive");

  const segredoSalvo = settings.driveSecretSalvo && !clientSecret;

  // Só dá o aviso depois que o backend confirmou. Como o segredo nunca volta do
  // Rust, "campo vazio + flag ligada" significa "manter o gravado".
  const gravar = async (id: string, segredo: string, mantem: boolean) => {
    const salvou = await onUpdate({
      driveClientId: id,
      driveClientSecret: segredo,
      driveSecretSalvo: Boolean(segredo) || mantem,
    });
    if (salvou !== true) return false;
    // O segredo digitado não fica no estado: o campo volta a mostrar "(salvo)".
    setClientSecret("");
    if (id) {
      notify(
        t("Credenciais salvas. As contas conectadas agora precisam ser autorizadas de novo."),
        "ok",
      );
      return true;
    }
    // Apagou: a mensagem diz o projeto que de fato vale agora, lido do backend.
    let fonte: "usuario" | "brisasync" | "rclone" | null = null;
    try {
      fonte = (await api.oauthInfo()).fonte;
    } catch {
      fonte = null;
    }
    notify(
      fonte === "brisasync"
        ? t("Credenciais apagadas. O Google Drive volta a usar o projeto do BrisaSync.")
        : fonte === "rclone"
          ? t("Credenciais apagadas. O Google Drive volta a usar o projeto do rclone.")
          : t("Credenciais apagadas."),
      "ok",
    );
    return true;
  };

  const salvarCredenciais = () => {
    const id = clientId.trim();
    const segredo = clientSecret.trim();
    const mantem = Boolean(settings.driveSecretSalvo) && !segredo && Boolean(id);
    if (!id && !segredo) {
      // Apagar é um gesto próprio: campo em branco + Salvar não tira nada do lugar.
      if (settings.driveClientId || settings.driveSecretSalvo) {
        notify(t("Para apagar as credenciais, use \"Apagar credenciais\"."), "error");
      }
      return;
    }
    // Segredo vazio só é aceito quando já há um gravado para manter.
    if (!id !== !(segredo || mantem)) {
      notify(
        t("Preencha o client_id e o client_secret juntos — ou deixe os dois em branco."),
        "error",
      );
      return;
    }
    if (id && !id.endsWith(".apps.googleusercontent.com")) {
      notify(t("O client_id do Google termina em .apps.googleusercontent.com."), "error");
      return;
    }
    void gravar(id, segredo, mantem);
  };

  const apagarCredenciais = () => {
    void gravar("", "", false).then((apagou) => {
      if (apagou) setClientId("");
    });
  };

  return (
    <>
            <section className="card">
        <div className="card-head">
          <h2>{t("Contas")}</h2>
          <span className="spacer" />
          <button className="link" onClick={onAddAccount}>
            {t("Adicionar")}
          </button>
        </div>
        <div className="card-body" style={{ paddingTop: 8 }}>
          {accounts.length === 0 ? (
            <p className="muted" style={{ fontSize: "var(--fs-md)" }}>
              {t("Nenhuma conta conectada.")}
            </p>
          ) : (
            accounts.map((account) => (
              <div className="row" key={account.name}>
                <div className={`provider ${account.provider}`} style={{ width: 32, height: 32 }}>
                  <Icon
                    name={
                      account.provider === "drive" ||
                      account.provider === "onedrive" ||
                      account.provider === "dropbox" ||
                      account.provider === "nextcloud"
                        ? account.provider
                        : "cloud"
                    }
                    size={16}
                  />
                </div>
                <div className="row-text">
                  <div className="row-title">{account.name}</div>
                  <div className="row-desc">{account.label}</div>
                </div>
                <div className="row-control">
                  {account.provider === "drive" ? (
                    account.clientOrigem === "usuario" ? (
                      <span className="badge ok" title={t("Autorizada com o seu projeto OAuth")}>
                        {t("cota própria")}
                      </span>
                    ) : account.clientOrigem === "brisasync" ? (
                      <span className="badge ok" title={t("Autorizada com o projeto OAuth do BrisaSync")}>
                        {t("cota do BrisaSync")}
                      </span>
                    ) : (
                      <span
                        className="badge muted"
                        title={t(
                          "Autorizada no projeto OAuth compartilhado do rclone, de uma versão antiga: conecte a conta de novo com um projeto seu para ter uma cota própria.",
                        )}
                      >
                        {t("projeto antigo · reconectar")}
                      </span>
                    )
                  ) : account.provider === "dropbox" && account.clientOrigem === "usuario" ? (
                    <span className="badge ok" title={t("Autorizada com o seu app do Dropbox")}>
                      {t("app próprio")}
                    </span>
                  ) : (
                    <span className="badge ok">{t("conectada")}</span>
                  )}
                </div>
              </div>
            ))
          )}
        </div>
      </section>

      <section className="card">
        <div className="card-head">
          <h2>{t("Motor de sincronização")}</h2>
        </div>
        <div className="card-body" style={{ paddingTop: 8 }}>
          <div className="row">
            <div className="row-text">
              <div className="row-title">rclone</div>
              <div className="row-desc mono">{engine?.binary ?? t("não encontrado")}</div>
            </div>
            <div className="row-control">
              <span className={`badge ${engine?.available ? "ok" : "danger"}`}>
                {engine?.version ?? t("indisponível")}
              </span>
            </div>
          </div>
          <div className="row">
            <div className="row-text">
              <div className="row-title">{t("Modo bisync")}</div>
              <div className="row-desc">
                {t("Duas vias, com ressincronização automática ao mudar caminhos. As pastas de backup só copiam.")}
              </div>
            </div>
            <div className="row-control">
              <span className="badge muted">{t("ativo")}</span>
            </div>
          </div>
          {!isDesktop ? (
            <div className="banner info" style={{ marginTop: 8 }}>
              <Icon name="info" size={16} />
              {t("Você está no modo demonstração (navegador).")}
            </div>
          ) : null}
          {engine && !engine.available ? (
            <div className="banner danger" style={{ marginTop: 8 }}>
              <Icon name="alert" size={16} />
              {t("Instale o rclone ou defina BRISASYNC_RCLONE.")}
            </div>
          ) : null}
        </div>
      </section>
      {/* Avançado · Google Drive */}
      <section id="settings-google-oauth" className="card" style={{ gridColumn: "1 / -1" }}>
        <div className="card-head">
          <h2>{t("Avançado · Google Drive")}</h2>
          <span className="spacer" />
          <span className={`badge ${fonteOauth === "rclone" ? "muted" : "ok"}`}>
            {t(rotuloOauth)}
          </span>
        </div>
        <div className="card-body" style={{ paddingTop: 10 }}>
          <div className="advanced">
            <div>
              <div className="banner info" style={{ marginBottom: 10 }}>
                <Icon name="info" size={16} />
                {t(
                  "As novas contas do Google Drive usam o projeto escolhido no assistente de conexão, e cada conta já conectada continua com o projeto com que foi autorizada. Estes campos não mudam as contas existentes.",
                )}
              </div>
              <p className="muted" style={{ fontSize: "var(--fs-md)" }}>
                {t(
                  "O Google cobra a cota de requisições por minuto no projeto OAuth usado na autorização. O projeto compartilhado do rclone é usado por todos os usuários dele e vive estourado — daí a sincronização arrastar mesmo com banda sobrando.",
                )}
              </p>
              <div className="row" style={{ padding: "10px 0", borderBottom: "none" }}>
                <div className="row-text">
                  <div className="row-title">{t("Projeto em uso")}</div>
                  <div className="row-desc mono" style={{ fontSize: "var(--fs-sm)", wordBreak: "break-all" }}>
                    {oauth?.clientId ?? t("sem client_id (projeto compartilhado do rclone)")}
                  </div>
                </div>
              </div>
              <p className="muted" style={{ fontSize: "var(--fs-md)" }}>
                {fonteOauth === "brisasync"
                  ? t(
                      "Este build já usa o projeto OAuth do próprio BrisaSync: a cota é do aplicativo e não a do rclone. Preencha os campos abaixo só se quiser usar um projeto seu.",
                    )
                  : fonteOauth === "usuario"
                    ? t("As contas Google deste computador usam o projeto que você colou abaixo.")
                    : t(
                        "Sem projeto próprio, a cota é a do projeto compartilhado do rclone. Crie o seu para a fila ser só sua.",
                      )}
              </p>
              <p className="muted" style={{ fontSize: "var(--fs-md)", marginTop: 8 }}>
                {t(
                  "1. Crie um projeto no Google Cloud, ative a Drive API e configure a tela de consentimento. 2. Em Credenciais, crie um ID do cliente OAuth do tipo app para computador. 3. Cole aqui os dois valores.",
                )}
              </p>

              {driveConectado ? (
                <div className="banner warn" style={{ marginTop: 12 }}>
                  <Icon name="info" size={16} />
                  {credenciaisProprias
                    ? t(
                        "As contas Google já conectadas continuam no projeto do rclone: remova as pastas que usam a conta, remova a conta em Visão geral → Contas e conecte de novo. O navegador pede a autorização uma vez.",
                      )
                    : t(
                        "Contas conectadas antes desta mudança só passam a usar as credenciais novas depois de removidas e conectadas de novo.",
                      )}
                </div>
              ) : null}

              <p className="muted" style={{ fontSize: "var(--fs-sm)", marginTop: 10 }}>
                {t("Fica salvo em")}{" "}
                <span className="mono">settings.json</span>
                {t(
                  ", neste computador, do mesmo jeito que o rclone guarda os tokens. Projeto no modo Testing do Google expira a autorização em 7 dias; publicar o app evita reautorizar toda semana.",
                )}
              </p>
            </div>

            <div>
              <div className="field">
                <label htmlFor="drive-client-id">client_id</label>
                <input
                  id="drive-client-id"
                  className="input mono"
                  value={clientId}
                  spellCheck={false}
                  autoComplete="off"
                  placeholder="123456789-abc.apps.googleusercontent.com"
                  onChange={(event) => setClientId(event.target.value)}
                />
              </div>

              <div className="field" style={{ marginTop: 10 }}>
                <label htmlFor="drive-client-secret">client_secret</label>
                <div style={{ display: "flex", gap: 8 }}>
                  <input
                    id="drive-client-secret"
                    className="input mono"
                    type={mostrarSegredo ? "text" : "password"}
                    value={clientSecret}
                    spellCheck={false}
                    autoComplete="off"
                    placeholder={segredoSalvo ? t("•••••••• (salvo)") : "GOCSPX-…"}
                    onChange={(event) => setClientSecret(event.target.value)}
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

              <div
                style={{ display: "flex", justifyContent: "flex-end", gap: 8, paddingTop: 12 }}
              >
                {settings.driveClientId || settings.driveSecretSalvo ? (
                  <button className="btn sm ghost" onClick={apagarCredenciais}>
                    {t("Apagar credenciais")}
                  </button>
                ) : null}
                <button className="btn sm ghost" onClick={salvarCredenciais}>
                  {t("Salvar credenciais")}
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
              {t("Precisa de ajuda para criar as chaves?")}
            </span>
            <button
              type="button"
              className="btn sm primary"
              onClick={() => {
                void api
                  .openUrl("https://brisasync.com.br/guia-oauth.html")
                  .catch((cause) => notify(errorMessage(cause), "error"));
              }}
            >
              <Icon name="link" size={14} />
              {t("Ver guia ilustrado")} ↗
            </button>
          </div>
        </div>
      </section>

      <AvancadoDropbox
        settings={settings}
        accounts={accounts}
        oauth={oauth}
        onUpdate={onUpdate}
        notify={notify}
      />
    </>
  );
}

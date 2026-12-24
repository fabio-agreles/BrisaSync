import { useT } from "../lib/i18n";
import { Icon } from "./Icons";
import { Modal } from "./Modal";

export function OnboardingModal({
  hasAccount,
  onConnectAccount,
  onAddFolder,
  onDismiss,
}: {
  hasAccount: boolean;
  onConnectAccount: () => void;
  onAddFolder: () => void;
  onDismiss: () => void;
}) {
  const t = useT();

  return (
    <Modal
      title={hasAccount ? t("Quase pronto para sincronizar") : t("Bem-vindo ao BrisaSync")}
      onClose={onDismiss}
      footer={
        <>
          <button type="button" className="btn ghost" onClick={onDismiss}>
            {t("Configurar depois")}
          </button>
          {hasAccount ? (
            <button type="button" className="btn primary" onClick={onAddFolder}>
              <Icon name="folder" size={15} />
              {t("Escolher primeira pasta")}
            </button>
          ) : (
            <button type="button" className="btn primary" onClick={onConnectAccount}>
              <Icon name="link" size={15} />
              {t("Conectar primeira conta")}
            </button>
          )}
        </>
      }
    >
      <div className="onb">
        <p className="onb-intro">
          {hasAccount
            ? t("Sua conta já está conectada. Agora escolha uma pasta deste computador para manter em sincronização bidirecional com a nuvem.")
            : t("Mantenha suas pastas em sincronização bidirecional com Google Drive, OneDrive, Dropbox ou Nextcloud em dois passos simples.")}
        </p>

        <div className="onb-steps">
          <div className={`onb-step ${hasAccount ? "done" : "active"}`}>
            <span className="onb-num">{hasAccount ? "✓" : "1"}</span>
            <div>
              <div className="onb-title">{t("Conectar uma conta na nuvem")}</div>
              <div className="onb-desc">
                {t("Google Drive, OneDrive, Dropbox ou Nextcloud via login direto.")}
              </div>
            </div>
          </div>

          <div className={`onb-step ${hasAccount ? "active" : "pending"}`}>
            <span className="onb-num">2</span>
            <div>
              <div className="onb-title">{t("Escolher a primeira pasta")}</div>
              <div className="onb-desc">
                {t("Escolha a pasta da nuvem, a do computador e se elas ficam iguais ou se uma é o backup da outra.")}
              </div>
            </div>
          </div>
        </div>
      </div>
    </Modal>
  );
}

import { useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Icon } from "./Icons";
import { Modal } from "./Modal";
import { EscolhaDoModo } from "./ModoDaPasta";
import { PastaNaNuvem } from "./PastaNaNuvem";
import { type ToastKind } from "./Toasts";
import { errorMessage, isDesktop } from "../lib/bridge";
import { useT } from "../lib/i18n";
import type { Account, Modo, NewProfile } from "../lib/types";

export function AddFolderModal({
  accounts,
  defaultAccount,
  onClose,
  onCreate,
  notify,
}: {
  accounts: Account[];
  defaultAccount?: string;
  onClose: () => void;
  /** `verAntes`: adiciona desativada e abre a prévia, em vez de sincronizar. */
  onCreate: (
    input: Omit<NewProfile, "enabled">,
    verAntes: boolean,
  ) => Promise<void>;
  notify: (message: string, kind?: ToastKind) => void;
}) {
  const inicial = accounts.some((item) => item.name === defaultAccount)
    ? (defaultAccount as string)
    : accounts[0]?.name ?? "";
  const t = useT();
  const [account, setAccount] = useState(inicial);
  const [remotePath, setRemotePath] = useState("");
  const [localPath, setLocalPath] = useState("");
  const [modo, setModo] = useState<Modo>("doisSentidos");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const campoLocal = useRef<HTMLInputElement>(null);

  const pickFolder = async () => {
    if (!isDesktop) {
      notify(t("No navegador, digite o caminho manualmente."), "info");
      return;
    }
    try {
      const picked = await openDialog({
        directory: true,
        multiple: false,
        title: t("Escolha a pasta local"),
      });
      if (typeof picked === "string") setLocalPath(picked);
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  };

  const submit = async (verAntes: boolean) => {
    if (!account) {
      setError(t("Conecte uma conta primeiro."));
      return;
    }
    if (!localPath.trim()) {
      setError(t("Escolha a pasta local."));
      campoLocal.current?.focus();
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await onCreate(
        {
          account,
          remotePath: remotePath.trim().replace(/^\/+|\/+$/g, ""),
          localPath: localPath.trim(),
          modo,
        },
        verAntes,
      );
      onClose();
    } catch (cause) {
      setError(errorMessage(cause));
      setBusy(false);
    }
  };

  return (
    <Modal
      title={t("Adicionar pasta")}
      erro={error}
      onClose={busy ? () => undefined : onClose}
      footer={
        <>
          <button className="btn ghost" onClick={onClose} disabled={busy}>
            {t("Cancelar")}
          </button>
          <button className="btn" onClick={() => void submit(true)} disabled={busy}>
            {t("Adicionar e ver antes")}
          </button>
          <button className="btn primary" onClick={() => void submit(false)} disabled={busy}>
            {busy ? <Icon name="refresh" size={15} className="spin" /> : <Icon name="plus" size={15} />}
            {t("Adicionar")}
          </button>
        </>
      }
    >
      <EscolhaDoModo modo={modo} onChange={setModo} disabled={busy} />

      <div className="field">
        <label htmlFor="folder-account">{t("Conta")}</label>
        <select
          id="folder-account"
          className="select"
          value={account}
          onChange={(event) => {
            setAccount(event.target.value);
            // O caminho digitado era da conta anterior: não vale na nova.
            setRemotePath("");
          }}
          disabled={busy}
        >
          {accounts.map((item) => (
            <option key={item.name} value={item.name}>
              {item.name} · {item.label}
            </option>
          ))}
        </select>
      </div>

      <PastaNaNuvem
        id="folder-remote"
        rotulo={t("Pasta na nuvem")}
        conta={account}
        valor={remotePath}
        onChange={setRemotePath}
        disabled={busy}
      />

      <div className="field">
        <label htmlFor="folder-local">{t("Pasta local")}</label>
        <div style={{ display: "flex", gap: 8 }}>
          <input
            id="folder-local"
            ref={campoLocal}
            className="input"
            value={localPath}
            onChange={(event) => setLocalPath(event.target.value)}
            placeholder={t("/home/você/BrisaSync/Projetos")}
            disabled={busy}
          />
          <button className="btn ghost" onClick={() => void pickFolder()} disabled={busy}>
            <Icon name="folder-open" size={15} />
            {t("Escolher")}
          </button>
        </div>
        {/* No backup do computador, uma pasta que não existe é um caminho errado. */}
        {modo === "paraNuvem" ? null : (
          <span className="hint">{t("A pasta é criada se não existir.")}</span>
        )}
      </div>

      <p className="muted" style={{ fontSize: "var(--fs-sm)" }}>
        {t("“Adicionar e ver antes” mostra o que seria copiado, sem mexer em nenhum arquivo.")}
      </p>
    </Modal>
  );
}

import { useEffect, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Icon } from "./Icons";
import { Modal } from "./Modal";
import { EscolhaDoModo } from "./ModoDaPasta";
import { type ToastKind } from "./Toasts";
import { api, errorMessage, isDesktop } from "../lib/bridge";
import { causaDoErro } from "../lib/erros";
import { locale, useT } from "../lib/i18n";
import { parentPath } from "../lib/format";
import type { Account, Modo, NewProfile, RemoteEntry } from "../lib/types";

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

  // Navegador de pastas da nuvem: mostra as subpastas da conta para escolher
  // em vez de exigir o caminho digitado de memória.
  const [browse, setBrowse] = useState("");
  const [folders, setFolders] = useState<RemoteEntry[]>([]);
  const [loadingFolders, setLoadingFolders] = useState(false);
  const [foldersError, setFoldersError] = useState<string | null>(null);

  useEffect(() => {
    if (!account) return;
    let cancelado = false;
    setLoadingFolders(true);
    setFoldersError(null);
    api
      .listRemote(account, browse)
      .then((listing) => {
        if (cancelado) return;
        setFolders(
          listing
            .filter((entry) => entry.isDir)
            .sort((left, right) => left.name.localeCompare(right.name, locale())),
        );
      })
      .catch((cause) => {
        if (cancelado) return;
        setFolders([]);
        // Causa conhecida (autorização expirada, rede…) em palavras; o texto
        // cru do rclone só quando não há tradução.
        const texto = errorMessage(cause);
        const causa = causaDoErro(texto);
        setFoldersError(causa ? `${t(causa.titulo)}. ${t(causa.acao)}` : texto);
      })
      .finally(() => {
        if (!cancelado) setLoadingFolders(false);
      });
    return () => {
      cancelado = true;
    };
  }, [account, browse]);

  const trilha = browse.split("/").filter(Boolean);
  const atual = trilha[trilha.length - 1] ?? "";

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
            setBrowse("");
            setFolders([]);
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

      <div className="field">
        <label htmlFor="folder-remote">{t("Pasta na nuvem")}</label>
        <input
          id="folder-remote"
          className="input"
          value={remotePath}
          onChange={(event) => setRemotePath(event.target.value)}
          placeholder={t("Projetos (vazio = raiz da conta)")}
          disabled={busy}
        />
        <span className="hint">
          {t("Escolha na lista ou digite o caminho (vazio = raiz da conta).")}
        </span>

        <div className="remote-pick">
          <div className="remote-pick-head">
            <button
              className="icon-btn"
              onClick={() => setBrowse(parentPath(browse))}
              disabled={!browse || busy}
              aria-label={t("Subir um nível")}
              title={t("Subir um nível")}
            >
              <Icon name="chevron-left" size={15} />
            </button>
            <span className="remote-trail">
              <button onClick={() => setBrowse("")} className={browse ? "" : "current"}>
                {t("Início")}
              </button>
              {trilha.map((segmento, indice) => {
                const alvo = trilha.slice(0, indice + 1).join("/");
                const ultimo = indice === trilha.length - 1;
                return (
                  <span className="remote-seg" key={alvo}>
                    <Icon name="chevron-right" size={12} />
                    <button
                      onClick={() => setBrowse(alvo)}
                      className={ultimo ? "current" : ""}
                    >
                      {segmento}
                    </button>
                  </span>
                );
              })}
            </span>
            <span style={{ flex: 1 }} />
            <button
              className="link"
              onClick={() => setRemotePath(browse)}
              disabled={busy}
              title={browse ? t("Usar {caminho}", { caminho: browse }) : t("Usar a raiz da conta")}
            >
              {browse ? t("Usar “{pasta}”", { pasta: atual }) : t("Usar a raiz")}
            </button>
          </div>
          <div className="remote-list">
            {loadingFolders ? (
              <div className="remote-empty">{t("Lendo a nuvem…")}</div>
            ) : foldersError ? (
              <div className="remote-empty">{foldersError}</div>
            ) : folders.length === 0 ? (
              <div className="remote-empty">{t("Nenhuma subpasta aqui.")}</div>
            ) : (
              folders.map((pasta) => (
                <div
                  className={`remote-item ${remotePath === pasta.path ? "selected" : ""}`}
                  key={pasta.path}
                >
                  <button
                    className="remote-name"
                    onClick={() => setRemotePath(pasta.path)}
                    title={t("Usar {caminho}", { caminho: pasta.path })}
                  >
                    <Icon name="folder" size={15} />
                    {pasta.name}
                  </button>
                  <button
                    className="icon-btn"
                    onClick={() => setBrowse(pasta.path)}
                    aria-label={t("Entrar em {pasta}", { pasta: pasta.name })}
                    title={t("Entrar")}
                  >
                    <Icon name="chevron-right" size={15} />
                  </button>
                </div>
              ))
            )}
          </div>
        </div>
      </div>

      <div className="field">
        <label htmlFor="folder-local">{t("Pasta local")}</label>
        <div style={{ display: "flex", gap: 8 }}>
          <input
            id="folder-local"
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
        <span className="hint">{t("A pasta é criada se não existir.")}</span>
      </div>

      <p className="muted" style={{ fontSize: "var(--fs-sm)" }}>
        {t("“Adicionar e ver antes” mostra o que seria copiado, sem mexer em nenhum arquivo.")}
      </p>

      {error ? (
        <div className="banner danger">
          <Icon name="alert" size={16} />
          {error}
        </div>
      ) : null}
    </Modal>
  );
}

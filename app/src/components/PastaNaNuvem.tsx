import { useEffect, useState } from "react";
import { Icon } from "./Icons";
import { api, errorMessage } from "../lib/bridge";
import { causaDoErro } from "../lib/erros";
import { parentPath } from "../lib/format";
import { locale, useT } from "../lib/i18n";
import type { RemoteEntry } from "../lib/types";

/** Escolher uma pasta da nuvem: digitando o caminho ou navegando pelas subpastas. */
export function PastaNaNuvem({
  id,
  rotulo,
  conta,
  valor,
  onChange,
  disabled,
  destino = false,
}: {
  id: string;
  rotulo: string;
  conta: string;
  valor: string;
  onChange: (caminho: string) => void;
  disabled?: boolean;
  /** Escolhe onde pôr algo, e não o que sincronizar: vazio é o início da conta. */
  destino?: boolean;
}) {
  const t = useT();
  // A pasta aberta vale para a conta em que foi aberta: noutra, volta ao início.
  const [aberta, setAberta] = useState({ conta, caminho: "" });
  const browse = aberta.conta === conta ? aberta.caminho : "";
  const setBrowse = (caminho: string) => setAberta({ conta, caminho });
  const [folders, setFolders] = useState<RemoteEntry[]>([]);
  const [loadingFolders, setLoadingFolders] = useState(false);
  const [foldersError, setFoldersError] = useState<string | null>(null);

  useEffect(() => setFolders([]), [conta]);

  useEffect(() => {
    if (!conta) return;
    let cancelado = false;
    setLoadingFolders(true);
    setFoldersError(null);
    api
      .listRemote(conta, browse)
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
  }, [conta, browse]);

  const trilha = browse.split("/").filter(Boolean);
  const atual = trilha[trilha.length - 1] ?? "";
  const raiz = destino ? t("Usar o início da conta") : t("Usar a conta inteira");

  return (
    <div className="field">
      <label htmlFor={id}>{rotulo}</label>
      <input
        id={id}
        className="input"
        value={valor}
        onChange={(event) => onChange(event.target.value)}
        placeholder={
          destino
            ? t("Projetos (vazio = o início da conta)")
            : t("Projetos (vazio = a conta inteira)")
        }
        disabled={disabled}
      />
      <span className="hint">
        {destino
          ? t("Escolha na lista ou digite o caminho (vazio = o início da conta).")
          : t("Escolha na lista ou digite o caminho (vazio = a conta inteira).")}
      </span>

      <div className="remote-pick">
        <div className="remote-pick-head">
          <button
            className="icon-btn"
            onClick={() => setBrowse(parentPath(browse))}
            disabled={!browse || disabled}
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
            onClick={() => onChange(browse)}
            disabled={disabled}
            title={browse ? t("Usar {caminho}", { caminho: browse }) : raiz}
          >
            {browse ? t("Usar “{pasta}”", { pasta: atual }) : raiz}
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
                className={`remote-item ${valor === pasta.path ? "selected" : ""}`}
                key={pasta.path}
              >
                <button
                  className="remote-name"
                  onClick={() => onChange(pasta.path)}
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
  );
}

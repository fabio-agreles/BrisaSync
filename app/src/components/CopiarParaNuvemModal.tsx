import { useState } from "react";
import { Icon } from "./Icons";
import { Modal } from "./Modal";
import { PastaNaNuvem } from "./PastaNaNuvem";
import { api, errorMessage } from "../lib/bridge";
import { textoDaCopia } from "../lib/erros";
import { useT } from "../lib/i18n";
import type { Account, RemoteEntry } from "../lib/types";

/** Escolher para onde copiar um item da nuvem. A cópia segue fora daqui, em
 *  `CopiaEntreNuvens`. */
export function CopiarParaNuvemModal({
  contas,
  conta,
  item,
  onClose,
  onComecou,
}: {
  /** As contas que podem receber. */
  contas: Account[];
  /** A conta do item. */
  conta: string;
  item: RemoteEntry;
  onClose: () => void;
  onComecou: () => void;
}) {
  const t = useT();
  const [destino, setDestino] = useState(contas[0]?.name ?? "");
  const [caminho, setCaminho] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const copiar = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.copyBetweenClouds(
        { conta, caminho: item.path },
        { conta: destino, caminho: caminho.trim().replace(/^\/+|\/+$/g, "") },
      );
      onComecou();
      onClose();
    } catch (cause) {
      setError(textoDaCopia(errorMessage(cause)));
      setBusy(false);
    }
  };

  return (
    <Modal
      title={t("Copiar “{nome}” para outra nuvem", { nome: item.name })}
      onClose={busy ? () => undefined : onClose}
      footer={
        <>
          <button className="btn ghost" onClick={onClose} disabled={busy}>
            {t("Cancelar")}
          </button>
          <button className="btn primary" onClick={() => void copiar()} disabled={busy || !destino}>
            <Icon name={busy ? "refresh" : "copy"} size={15} className={busy ? "spin" : undefined} />
            {t("Copiar")}
          </button>
        </>
      }
    >
      <div className="field">
        <label htmlFor="copia-conta">{t("Conta de destino")}</label>
        <select
          id="copia-conta"
          className="select"
          value={destino}
          onChange={(event) => {
            setDestino(event.target.value);
            setCaminho("");
          }}
          disabled={busy}
        >
          {contas.map((outra) => (
            <option key={outra.name} value={outra.name}>
              {outra.name} · {outra.label}
            </option>
          ))}
        </select>
      </div>

      <PastaNaNuvem
        id="copia-pasta"
        rotulo={t("Pasta de destino")}
        conta={destino}
        valor={caminho}
        onChange={setCaminho}
        disabled={busy}
      />

      <div className="banner info modo-avisos">
        <Icon name="info" size={16} />
        <div>
          <p>
            {t("Nada é apagado nem substituído: o que já existe no destino fica como está.")}
          </p>
          <p>
            {t(
              "Os dados passam por este computador e usam a sua internet para baixar e enviar. Deixe o app aberto até terminar.",
            )}
          </p>
          <p>
            {t(
              "Muitos arquivos pequenos demoram: vão ao lugar um a um. As pastas sincronizadas no destino esperam até a cópia terminar.",
            )}
          </p>
          <p>
            {t(
              "Documentos, planilhas e apresentações do Google viram arquivos do Office. Pastas vazias não são copiadas.",
            )}
          </p>
        </div>
      </div>

      {error ? (
        <div className="banner danger" role="alert">
          <Icon name="alert" size={16} />
          {error}
        </div>
      ) : null}
    </Modal>
  );
}

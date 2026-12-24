import { useRef, type KeyboardEvent } from "react";
import { useT } from "../lib/i18n";
import { eBackup, MODOS, modoDaPasta } from "../lib/modoDaPasta";
import type { Modo, Profile } from "../lib/types";
import { Icon } from "./Icons";

/// O modo de uma pasta que já existe, com ícone e texto. Não muda depois da criação.
export function ModoDaPasta({ profile }: { profile: Pick<Profile, "modo"> }) {
  const t = useT();
  const modo = modoDaPasta(profile);
  return (
    <span className="pasta-modo" title={modo ? t(modo.descricao) : undefined}>
      <Icon name={modo?.icone ?? "info"} size={12} />
      <span>{t(modo?.curto ?? "Modo desconhecido")}</span>
    </span>
  );
}

/// As três opções da pasta nova. Setas, Home e End andam entre elas; Tab entra
/// só na marcada.
export function EscolhaDoModo({
  modo,
  onChange,
  disabled,
}: {
  modo: Modo;
  onChange: (modo: Modo) => void;
  disabled?: boolean;
}) {
  const t = useT();
  const lista = useRef<HTMLDivElement>(null);

  const andar = (event: KeyboardEvent, atual: number) => {
    const ultimo = MODOS.length - 1;
    const destino = {
      ArrowDown: atual === ultimo ? 0 : atual + 1,
      ArrowRight: atual === ultimo ? 0 : atual + 1,
      ArrowUp: atual === 0 ? ultimo : atual - 1,
      ArrowLeft: atual === 0 ? ultimo : atual - 1,
      Home: 0,
      End: ultimo,
    }[event.key];
    if (destino === undefined) return;
    event.preventDefault();
    onChange(MODOS[destino].id);
    lista.current?.querySelectorAll<HTMLElement>('[role="radio"]')[destino]?.focus();
  };

  return (
    <div className="field">
      <span className="field-titulo" id="modo-titulo">
        {t("O que fazer com esta pasta")}
      </span>
      <div
        ref={lista}
        className="drive-modo-lista"
        role="radiogroup"
        aria-labelledby="modo-titulo"
        aria-describedby="modo-nota"
      >
        {MODOS.map((item, indice) => (
          <button
            key={item.id}
            type="button"
            role="radio"
            aria-checked={modo === item.id}
            tabIndex={modo === item.id ? 0 : -1}
            // A primeira pergunta da janela: sem isso o foco iria para o campo seguinte.
            autoFocus={modo === item.id}
            className={`drive-modo-item compacto ${modo === item.id ? "selected" : ""}`}
            onClick={() => onChange(item.id)}
            onKeyDown={(event) => andar(event, indice)}
            disabled={disabled}
          >
            <span className="drive-modo-marca" aria-hidden="true" />
            <span className="drive-modo-texto">
              <span className="drive-modo-titulo">
                <Icon name={item.icone} size={14} />
                {t(item.titulo)}
              </span>
              <span className="drive-modo-desc">{t(item.descricao)}</span>
            </span>
          </button>
        ))}
      </div>
      <span className="hint" id="modo-nota">
        {t("Esta escolha não muda depois. Para trocar, remova a pasta e adicione de novo.")}
      </span>
      {eBackup({ modo }) ? (
        <div className="banner info modo-avisos" role="status">
          <Icon name="info" size={16} />
          <div>
            <p>
              {t(
                "Se você editar a cópia, a versão original volta na próxima vez. A sua fica na lixeira por 30 dias.",
              )}
            </p>
            <p>
              {t(
                "Cada versão substituída ocupa espaço na lixeira por 30 dias. Arquivos grandes que mudam sempre (caixa de e-mail, banco de dados) podem ocupar bastante.",
              )}
            </p>
          </div>
        </div>
      ) : null}
    </div>
  );
}

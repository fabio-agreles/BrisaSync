import { useEffect, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useT } from "../lib/i18n";
import { Icon } from "./Icons";

export function Modal({
  title,
  onClose,
  children,
  erro = null,
  footer,
  wide = false,
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  /** O que impediu a ação: fica acima dos botões, fora da parte que rola. */
  erro?: string | null;
  footer?: ReactNode;
  wide?: boolean;
}) {
  const t = useT();
  const caixa = useRef<HTMLDivElement>(null);
  // Lido já na montagem: um campo com `autoFocus` pega o foco antes dos efeitos.
  const anterior = useRef(document.activeElement);
  const focoInicial = useRef<Element | null>(null);
  const fechar = useRef(onClose);
  fechar.current = onClose;

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        fechar.current();
        return;
      }
      // Tab fica dentro do diálogo: sem isso o foco passeava pelos botões
      // escondidos atrás do véu.
      if (event.key === "Tab" && caixa.current) {
        const focaveis = focaveisEm(caixa.current);
        if (focaveis.length === 0) {
          event.preventDefault();
          caixa.current.focus();
          return;
        }
        const primeiro = focaveis[0];
        const ultimo = focaveis[focaveis.length - 1];
        const ativo = document.activeElement;
        if (event.shiftKey && (ativo === primeiro || !caixa.current.contains(ativo))) {
          event.preventDefault();
          ultimo.focus();
        } else if (!event.shiftKey && (ativo === ultimo || !caixa.current.contains(ativo))) {
          event.preventDefault();
          primeiro.focus();
        }
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);

  // Ao abrir, o foco entra no diálogo (o primeiro campo, ou o próprio
  // diálogo); ao fechar, volta para o botão que o abriu.
  useEffect(() => {
    const alvo = caixa.current;
    if (alvo?.contains(document.activeElement)) {
      focoInicial.current = document.activeElement;
    } else if (alvo) {
      // No modo estrito o efeito roda duas vezes: a segunda repete o foco da primeira.
      const campo =
        focoInicial.current ??
        alvo.querySelector(
          "input:not([disabled]), select:not([disabled]), textarea:not([disabled])",
        );
      ((campo ?? alvo) as HTMLElement).focus();
    }
    const voltarPara = anterior.current;
    return () => {
      if (voltarPara instanceof HTMLElement && document.contains(voltarPara)) voltarPara.focus();
    };
  }, []);

  // Portal: o overlay é `position: fixed`, mas os modais nascem dentro do
  // conteúdo (que tem animação de entrada com `transform`). Sem o portal, o
  // véu escuro ficava preso ao bloco da tela em vez da janela toda.
  return createPortal(
    <div
      className="overlay"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        ref={caixa}
        className="modal"
        role="dialog"
        tabIndex={-1}
        aria-modal="true"
        aria-label={title}
        style={wide ? { width: "min(680px, 100%)" } : undefined}
      >
        <div className="modal-head">
          <h2>{title}</h2>
          <button className="icon-btn" onClick={onClose} aria-label={t("Fechar")}>
            <Icon name="x" size={17} />
          </button>
        </div>
        <div className="modal-body">{children}</div>
        {erro ? (
          <div className="banner danger modal-erro" role="alert">
            <Icon name="alert" size={16} />
            <span>{erro}</span>
          </div>
        ) : null}
        {footer ? <div className="modal-foot">{footer}</div> : null}
      </div>
    </div>,
    document.body,
  );
}

function focaveisEm(raiz: HTMLElement): HTMLElement[] {
  return Array.from(
    raiz.querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
    ),
  ).filter((el) => !el.hasAttribute("hidden") && el.getAttribute("aria-hidden") !== "true");
}

import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon, type IconName } from "./Icons";

export type ItemDoMenu =
  | { tipo?: "acao"; rotulo: string; icone?: IconName; aoEscolher: () => void; perigo?: boolean }
  | { tipo: "opcao"; rotulo: string; marcado: boolean; aoEscolher: () => void }
  | { tipo: "titulo"; rotulo: string }
  | { tipo: "separador" };

const ITENS = '[role="menuitem"], [role="menuitemradio"]';

/// Botão "⋯" com menu de ações. Teclado: Enter/Espaço/↓ abrem; ↑ ↓ Home End
/// navegam; Esc fecha e devolve o foco ao botão; Tab fecha. O menu vai para o
/// <body> (portal) para não ser cortado pelos cartões com `overflow: hidden`.
export function MenuAcoes({
  rotulo,
  itens,
  classe = "tiny-btn",
  conteudo,
}: {
  rotulo: string;
  itens: ItemDoMenu[];
  /** Classe do botão; o padrão é o "⋯" compacto. */
  classe?: string;
  /** Conteúdo do botão no lugar do "⋯" (ex.: texto + seta). */
  conteudo?: ReactNode;
}) {
  const [aberto, setAberto] = useState(false);
  const [posicao, setPosicao] = useState({ top: 0, right: 0 });
  const gatilho = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);

  const abrir = () => {
    const caixa = gatilho.current?.getBoundingClientRect();
    if (caixa) {
      setPosicao({ top: caixa.bottom + 6, right: window.innerWidth - caixa.right });
    }
    setAberto(true);
  };

  const fechar = (devolverFoco = true) => {
    setAberto(false);
    if (devolverFoco) gatilho.current?.focus();
  };

  // Nas últimas linhas da tela, o menu sobe o bastante para caber inteiro: rolar o
  // fecharia, e os itens de baixo ficariam fora de alcance.
  useLayoutEffect(() => {
    if (!aberto || !menu.current) return;
    const teto = Math.max(8, window.innerHeight - menu.current.offsetHeight - 8);
    setPosicao((atual) => (atual.top > teto ? { ...atual, top: teto } : atual));
  }, [aberto]);

  // Ao abrir, o foco vai para o primeiro item.
  useEffect(() => {
    if (aberto) menu.current?.querySelector<HTMLElement>(ITENS)?.focus();
  }, [aberto]);

  // Clique fora, rolagem e redimensionamento fecham o menu.
  useEffect(() => {
    if (!aberto) return;
    const fora = (evento: MouseEvent) => {
      const alvo = evento.target as Node;
      if (!menu.current?.contains(alvo) && !gatilho.current?.contains(alvo)) setAberto(false);
    };
    const sair = () => setAberto(false);
    // Esc também vale quando o foco saiu do menu (clique em área neutra).
    const esc = (evento: globalThis.KeyboardEvent) => {
      if (evento.key === "Escape") {
        setAberto(false);
        gatilho.current?.focus();
      }
    };
    document.addEventListener("keydown", esc);
    document.addEventListener("mousedown", fora);
    window.addEventListener("resize", sair);
    window.addEventListener("scroll", sair, true);
    return () => {
      document.removeEventListener("keydown", esc);
      document.removeEventListener("mousedown", fora);
      window.removeEventListener("resize", sair);
      window.removeEventListener("scroll", sair, true);
    };
  }, [aberto]);

  const teclado = (evento: KeyboardEvent<HTMLDivElement>) => {
    const lista = Array.from(menu.current?.querySelectorAll<HTMLElement>(ITENS) ?? []);
    const atual = lista.indexOf(document.activeElement as HTMLElement);
    const ir = (indice: number) => {
      evento.preventDefault();
      lista[(indice + lista.length) % lista.length]?.focus();
    };
    switch (evento.key) {
      case "ArrowDown":
        return ir(atual + 1);
      case "ArrowUp":
        return ir(atual - 1);
      case "Home":
        return ir(0);
      case "End":
        return ir(lista.length - 1);
      case "Escape":
        evento.preventDefault();
        evento.stopPropagation();
        return fechar();
      case "Tab":
        return fechar(false);
    }
  };

  const escolher = (aoEscolher: () => void) => {
    fechar();
    aoEscolher();
  };

  return (
    <>
      <button
        ref={gatilho}
        type="button"
        className={classe}
        aria-haspopup="menu"
        aria-expanded={aberto}
        aria-label={rotulo}
        title={rotulo}
        onClick={() => (aberto ? fechar() : abrir())}
        onKeyDown={(evento) => {
          if (evento.key === "ArrowDown" && !aberto) {
            evento.preventDefault();
            abrir();
          }
        }}
      >
        {conteudo ?? <Icon name="more" size={16} />}
      </button>
      {aberto
        ? createPortal(
            <div
              ref={menu}
              className="menu"
              role="menu"
              aria-label={rotulo}
              style={{ top: posicao.top, right: posicao.right }}
              onKeyDown={teclado}
            >
              {itens.map((item, indice) => {
                if (item.tipo === "separador") {
                  return <div key={indice} className="menu-sep" role="separator" />;
                }
                if (item.tipo === "titulo") {
                  return (
                    <div key={indice} className="menu-title" role="presentation">
                      {item.rotulo}
                    </div>
                  );
                }
                if (item.tipo === "opcao") {
                  return (
                    <button
                      key={indice}
                      type="button"
                      role="menuitemradio"
                      aria-checked={item.marcado}
                      tabIndex={-1}
                      className="menu-item"
                      onClick={() => escolher(item.aoEscolher)}
                    >
                      <span className="menu-check">
                        {item.marcado ? <Icon name="check" size={14} /> : null}
                      </span>
                      {item.rotulo}
                    </button>
                  );
                }
                return (
                  <button
                    key={indice}
                    type="button"
                    role="menuitem"
                    tabIndex={-1}
                    className={`menu-item ${item.perigo ? "danger" : ""}`}
                    onClick={() => escolher(item.aoEscolher)}
                  >
                    {item.icone ? <Icon name={item.icone} size={15} /> : null}
                    {item.rotulo}
                  </button>
                );
              })}
            </div>,
            document.body,
          )
        : null}
    </>
  );
}

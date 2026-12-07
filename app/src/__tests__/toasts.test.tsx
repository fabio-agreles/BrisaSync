import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toasts, type ToastItem } from "../components/Toasts";

const erro: ToastItem = { id: 1, kind: "error", message: "Falha ao enviar" };
const ok: ToastItem = { id: 2, kind: "ok", message: "Pasta salva" };

describe("Toasts: erros são anunciados como alerta", () => {
  it("erro fica numa região role=alert; ok e info numa região role=status", () => {
    render(<Toasts items={[erro, ok]} onDismiss={() => {}} />);
    const alerta = screen.getByRole("alert");
    expect(alerta).toHaveTextContent("Falha ao enviar");
    expect(alerta).not.toHaveTextContent("Pasta salva");
    const status = screen.getByRole("status");
    expect(status).toHaveTextContent("Pasta salva");
    expect(status).not.toHaveTextContent("Falha ao enviar");
  });

  it("as regiões existem mesmo sem toasts (leitores de tela anunciam o que entra depois)", () => {
    render(<Toasts items={[]} onDismiss={() => {}} />);
    expect(screen.getByRole("alert")).toBeEmptyDOMElement();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("dispensar chama onDismiss com o id", () => {
    const onDismiss = vi.fn();
    render(<Toasts items={[erro]} onDismiss={onDismiss} />);
    fireEvent.click(screen.getByRole("button", { name: "Dispensar aviso" }));
    expect(onDismiss).toHaveBeenCalledWith(1);
  });
});

describe("notify: erro persiste, ok some sozinho", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("lógica de tempo do App", async () => {
    const { criarGerenciadorDeAvisos } = await import("../lib/avisos");
    let itens: ToastItem[] = [];
    const g = criarGerenciadorDeAvisos((fn) => {
      itens = fn(itens);
    });
    g.notify("Pasta salva", "ok");
    g.notify("Falha ao enviar", "error");
    g.notify("Falha ao enviar", "error"); // repetido: não empilha
    expect(itens.map((i) => i.message)).toEqual(["Pasta salva", "Falha ao enviar"]);
    vi.advanceTimersByTime(60_000);
    expect(itens.map((i) => i.message)).toEqual(["Falha ao enviar"]);
    g.dismiss(itens[0].id);
    expect(itens).toEqual([]);
  });
});

import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import type { AccountUsage } from "../lib/types";
import { CotaDaConta } from "../views/Dashboard";

const item = (nivel: AccountUsage["nivel"], used: number): AccountUsage => ({
  account: "Drive",
  label: "Google Drive",
  provider: "drive",
  total: 100,
  used,
  free: 0,
  error: null,
  stale: false,
  nivel,
});

describe("Visão geral: nuvem quase cheia", () => {
  it.each([
    ["alta", 92, "Nuvem quase cheia"],
    ["critica", 99, "Nuvem praticamente cheia"],
  ] as const)("nível %s muda a barra e mostra o texto", (nivel, used, texto) => {
    const { container } = render(<CotaDaConta item={item(nivel, used)} onRefresh={vi.fn()} />);
    expect(screen.getByText(texto)).toBeInTheDocument();
    expect(container.querySelector(".progress")).toHaveClass(nivel);
  });

  it.each([
    [917, "91% usado"],
    [896, "89% usado"],
  ])("arredonda para baixo, como a notificação (%i de 1000)", (used, texto) => {
    const lido = { ...item("normal", used), total: 1000 };
    render(<CotaDaConta item={lido} onRefresh={vi.fn()} />);
    expect(screen.getByText(texto)).toBeInTheDocument();
  });

  it("com folga não mostra aviso", () => {
    const { container } = render(<CotaDaConta item={item("normal", 50)} onRefresh={vi.fn()} />);
    expect(screen.queryByText(/cheia/)).not.toBeInTheDocument();
    expect(container.querySelector(".progress")?.className).toBe("progress");
  });

  it("dá para reler o espaço na hora, sem dois pedidos juntos", () => {
    const onRefresh = vi.fn();
    const { rerender } = render(<CotaDaConta item={item("normal", 50)} onRefresh={onRefresh} />);
    const botao = screen.getByRole("button", { name: "Atualizar o espaço usado" });
    fireEvent.click(botao);
    expect(onRefresh).toHaveBeenCalledTimes(1);
    rerender(<CotaDaConta item={item("normal", 50)} onRefresh={onRefresh} lendo />);
    fireEvent.click(botao);
    expect(onRefresh).toHaveBeenCalledTimes(1);
    expect(botao).toHaveAttribute("aria-disabled", "true");
  });
});

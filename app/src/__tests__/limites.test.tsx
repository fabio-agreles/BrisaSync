import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { demoBackend } from "../lib/demo";

beforeEach(() => {
  // O jsdom não tem `matchMedia`, que o App usa para o tema do sistema.
  window.matchMedia = vi.fn().mockReturnValue({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    addListener: vi.fn(),
    removeListener: vi.fn(),
  });
});

afterEach(() => vi.restoreAllMocks());

async function abrirAbaSincronizacao() {
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: /Ajustes/ }));
  fireEvent.click(await screen.findByRole("tab", { name: "Sincronização" }));
}

describe("limites de banda", () => {
  it("só confirma os limites depois de salvar", async () => {
    const salvar = vi
      .spyOn(demoBackend, "saveSettings")
      .mockRejectedValue(new Error("limite de banda inválido: use números como 5M ou 800k"));
    await abrirAbaSincronizacao();

    fireEvent.change(screen.getByRole("textbox", { name: "Limite de envio" }), {
      target: { value: "abc" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Salvar limites" }));

    expect(await screen.findByText(/limite de banda inválido/)).toBeInTheDocument();
    expect(screen.queryByText("Limites salvos.")).not.toBeInTheDocument();
    expect(salvar).toHaveBeenCalledTimes(1);
  });

  it("confirma quando o backend aceita", async () => {
    const salvar = vi.spyOn(demoBackend, "saveSettings");
    await abrirAbaSincronizacao();

    fireEvent.change(screen.getByRole("textbox", { name: "Limite de envio" }), {
      target: { value: "1M" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Salvar limites" }));

    expect(await screen.findByText("Limites salvos.")).toBeInTheDocument();
    await waitFor(() => expect(salvar).toHaveBeenCalledTimes(1));
    expect(salvar).toHaveBeenCalledWith(expect.objectContaining({ bandwidthUp: "1M" }));
  });

  it("dois ajustes seguidos são salvos em ordem e sem perder o primeiro", async () => {
    const salvar = vi.spyOn(demoBackend, "saveSettings");
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /Ajustes/ }));
    fireEvent.click(await screen.findByRole("tab", { name: "Sincronização" }));

    fireEvent.change(screen.getByRole("textbox", { name: "Limite de envio" }), {
      target: { value: "1M" },
    });
    fireEvent.change(screen.getByRole("textbox", { name: "Limite de download" }), {
      target: { value: "2M" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Salvar limites" }));
    // Segundo toque antes de o primeiro terminar.
    fireEvent.click(screen.getByRole("button", { name: "Mais recente" }));

    await waitFor(() => expect(salvar).toHaveBeenCalledTimes(2));
    const [primeira, segunda] = salvar.mock.calls.map((c) => c[0]);
    expect(primeira.bandwidthUp).toBe("1M");
    expect(segunda.bandwidthUp).toBe("1M");
    expect(segunda.conflictPolicy).toBe("newer");
  });
});

import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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

/** Abre a aba com as regras dadas, sem depender do que outro teste salvou. */
async function abrirCom(ignoreRules: string[]) {
  const base = await demoBackend.getSettings();
  vi.spyOn(demoBackend, "getSettings").mockResolvedValue({ ...base, ignoreRules });
  const salvar = vi.spyOn(demoBackend, "saveSettings");
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: /Ajustes/ }));
  fireEvent.click(await screen.findByRole("tab", { name: "Sincronização" }));
  // Os ajustes chegam depois da tela: espera as regras aparecerem.
  for (const regra of ignoreRules) {
    await screen.findByRole("button", { name: `Remover regra ${regra}` });
  }
  return salvar;
}

const chave = (modelo: string) => screen.getByRole("switch", { name: `Modelo ${modelo}` });

describe("modelos prontos nos Ajustes", () => {
  it("pede confirmação antes de ligar e completa o que falta", async () => {
    const salvar = await abrirCom(["*.iso", "*.tmp"]);
    expect(chave("Temporários")).toHaveAttribute("aria-checked", "false");
    expect(chave("Temporários")).toHaveAccessibleDescription(/Algumas destas regras já estão na lista/);

    fireEvent.click(chave("Temporários"));
    const dialogo = screen.getByRole("dialog", { name: "Ligar o modelo Temporários?" });
    expect(dialogo).toHaveTextContent("O que já está na nuvem continua lá");
    expect(dialogo).toHaveTextContent("cada pasta confere tudo de novo");
    expect(salvar).not.toHaveBeenCalled();

    fireEvent.click(within(dialogo).getByRole("button", { name: "Ligar modelo" }));
    await waitFor(() => expect(chave("Temporários")).toHaveAttribute("aria-checked", "true"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(salvar).toHaveBeenCalledTimes(1);
    expect(salvar.mock.calls[0][0].ignoreRules).toEqual([
      "*.iso", "*.tmp", "*.temp", "*.part", "*.crdownload", "Thumbs.db", "desktop.ini", ".DS_Store",
    ]);
  });

  it("desligar avisa que os arquivos voltam e só tira as regras do modelo", async () => {
    const salvar = await abrirCom(["*.iso", "~$*", ".~lock.*#"]);
    expect(chave("Office")).toHaveAttribute("aria-checked", "true");

    fireEvent.click(chave("Office"));
    const dialogo = screen.getByRole("dialog", { name: "Desligar o modelo Office?" });
    expect(dialogo).toHaveTextContent("voltam a ser sincronizados");
    fireEvent.click(within(dialogo).getByRole("button", { name: "Desligar modelo" }));

    await waitFor(() => expect(chave("Office")).toHaveAttribute("aria-checked", "false"));
    expect(salvar.mock.calls[0][0].ignoreRules).toEqual(["*.iso"]);
  });

  it("cancelar não muda nada", async () => {
    const salvar = await abrirCom([]);
    fireEvent.click(chave("Programação"));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancelar" }));

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(chave("Programação")).toHaveAttribute("aria-checked", "false");
    expect(salvar).not.toHaveBeenCalled();
  });
});

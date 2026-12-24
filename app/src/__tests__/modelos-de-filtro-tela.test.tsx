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
  demoBackend.settings = { ...base, ignoreRules };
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

  it("mudanças seguidas com a gravação lenta partem da lista já gravada", async () => {
    await abrirCom(["*.iso", "*.bak"]);
    const pedidos: string[][] = [];
    vi.spyOn(demoBackend, "saveSettings").mockImplementation(async (ajustes) => {
      pedidos.push([...ajustes.ignoreRules]);
      await new Promise((resolve) => setTimeout(resolve, 100));
      return ajustes;
    });

    // Tudo antes de a primeira gravação responder.
    for (const modelo of ["Temporários", "Office"]) {
      fireEvent.click(chave(modelo));
      fireEvent.click(
        within(screen.getByRole("dialog")).getByRole("button", { name: "Ligar modelo" }),
      );
    }
    fireEvent.click(screen.getByRole("button", { name: "Remover regra *.bak" }));
    const nova = screen.getByRole("textbox", { name: "Nova regra de ignorar" });
    for (const regra of ["*.log", "~$*"]) {
      fireEvent.change(nova, { target: { value: regra } });
      fireEvent.keyDown(nova, { key: "Enter" });
    }

    await waitFor(() => expect(pedidos).toHaveLength(5), { timeout: 3000 });
    // Sem `*.bak`, sem repetir o `~$*` que o modelo já pôs.
    expect(pedidos[4]).toEqual([
      "*.iso", "*.tmp", "*.temp", "*.part", "*.crdownload", "Thumbs.db", "desktop.ini", ".DS_Store",
      "~$*", ".~lock.*#", "*.log",
    ]);
    await screen.findByRole("button", { name: "Remover regra *.log" });
  });
});

describe("regra antiga que para a sincronização", () => {
  it("avisa junto da lista e some quando ela é apagada", async () => {
    await abrirCom(["*.iso", "a***b"]);
    const aviso = (await screen.findByText(/pode impedir a sincronização/)).closest(".banner");
    expect(aviso).toHaveTextContent("pode impedir a sincronização de todas as pastas");
    expect(aviso).toHaveTextContent("a***b");
    expect(aviso).not.toHaveTextContent("*.iso");
    const apagar = screen.getByRole("button", { name: "Remover regra a***b" });
    expect(apagar).toHaveAccessibleDescription(/pode impedir/);
    fireEvent.click(apagar);
    await waitFor(() => expect(screen.queryByText(/pode impedir a sincronização/)).not.toBeInTheDocument());
  });

  it("sem regra ruim, nenhum aviso", async () => {
    await abrirCom(["*.iso"]);
    expect(screen.queryByText(/pode impedir a sincronização/)).not.toBeInTheDocument();
  });
});

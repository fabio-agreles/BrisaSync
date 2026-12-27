import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { api } from "../lib/bridge";
import { demoBackend } from "../lib/demo";
import { definirIdioma, DICIONARIO_EN } from "../lib/i18n";
import type { ResumoDaImportacao } from "../lib/types";
import { NOME_DO_AJUSTE, Portabilidade } from "../views/settings/Portabilidade";

const PASTA = {
  conta: "Drive 1",
  provedor: "Google Drive",
  nuvem: "Fotos",
  local: "/home/ana/Fotos",
  modo: "paraNuvem" as const,
  excluidas: ["Contratos", "Velhas"],
  intervaloMin: 30,
  motivo: null,
};

const RESUMO: ResumoDaImportacao = {
  ajustes: [
    { campo: "theme", de: "light", para: "dark" },
    { campo: "bandwidthUp", de: "", para: "5M" },
    { campo: "autoSync", de: true, para: false },
    { campo: "maxExclusoes", de: 500, para: 0 },
    { campo: "janelaInicio", de: null, para: 1320 },
    { campo: "janelaFim", de: 365, para: null },
    { campo: "pausarNaBateria", de: null, para: 30 },
    { campo: "pausarEmRedeLimitada", de: false, para: true },
    { campo: "proxy", de: "", para: "http://proxy:3128" },
  ],
  ajustesRecusados: ["conflictPolicy"],
  regras: ["*.iso"],
  regrasRecusadas: ["[a"],
  pastas: [PASTA, { ...PASTA, nuvem: "Docs", motivo: "a conta “Drive 1” não está conectada" }],
  haPastas: true,
  conferencia: "abc",
};

const notify = vi.fn();
const onImportado = vi.fn();

async function abrir(resumo: Partial<ResumoDaImportacao> = {}) {
  vi.spyOn(api, "inspectConfig").mockResolvedValue({ ...RESUMO, ...resumo });
  render(<Portabilidade notify={notify} onImportado={onImportado} />);
  fireEvent.click(screen.getByRole("button", { name: "Importar" }));
  return screen.findByRole("dialog", { name: "Importar configurações" });
}

const caixa = (dialogo: HTMLElement, nome: RegExp) =>
  within(dialogo).getByRole("checkbox", { name: nome });
const confirmar = (dialogo: HTMLElement) =>
  within(dialogo).getByRole("button", { name: "Importar" });

beforeEach(() => {
  notify.mockReset();
  onImportado.mockReset();
});

afterEach(() => {
  cleanup();
  definirIdioma("pt");
  vi.restoreAllMocks();
});

describe("exportar configurações", () => {
  it("sugere um nome com a data e diz o que não vai", async () => {
    const exportar = vi.spyOn(api, "exportConfig").mockResolvedValue();
    render(<Portabilidade notify={notify} />);
    expect(screen.getByText(/Senhas e acessos das contas não vão no arquivo/)).toBeInTheDocument();
    expect(screen.getByText(/Conecte as contas antes de importar/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Exportar" }));
    await waitFor(() => expect(notify).toHaveBeenCalledWith(expect.any(String), "ok"));
    expect(exportar.mock.calls[0][0]).toMatch(/BrisaSync-configuracoes-\d{4}-\d{2}-\d{2}\.json$/);
  });

  it("mostra o erro e libera o botão", async () => {
    vi.spyOn(api, "exportConfig").mockRejectedValue({ message: "sem espaço" });
    render(<Portabilidade notify={notify} />);
    fireEvent.click(screen.getByRole("button", { name: "Exportar" }));
    await waitFor(() => expect(notify).toHaveBeenCalledWith("sem espaço", "error"));
    expect(screen.getByRole("button", { name: "Exportar" })).toBeEnabled();
  });
});

describe("importar configurações", () => {
  it("mostra o resumo e só importa depois de confirmar", async () => {
    const importar = vi
      .spyOn(api, "importConfig")
      .mockResolvedValue({ ajustes: 0, regras: 0, pastas: 1, falha: null });
    const dialogo = await abrir();
    expect(importar).not.toHaveBeenCalled();
    expect(dialogo).toHaveTextContent("As pastas entram desativadas");
    expect(dialogo).toHaveTextContent("Drive 1:Fotos");
    expect(dialogo).toHaveTextContent("/home/ana/Fotos");
    expect(dialogo).toHaveTextContent("Backup na nuvem");
    expect(dialogo).toHaveTextContent("2 subpastas de fora: Contratos, Velhas");
    expect(dialogo).toHaveTextContent("Intervalo próprio: 30 min");
    expect(dialogo).toHaveTextContent("a conta “Drive 1” não está conectada");
    expect(dialogo).toHaveTextContent("Tema: Claro → Escuro");
    expect(dialogo).toHaveTextContent("Limite de envio: sem limite → 5M");
    expect(dialogo).toHaveTextContent("Sincronizar sozinho: ligado → desligado");
    expect(dialogo).toHaveTextContent("Limite de exclusões de uma vez: 500 arquivos → Só se passar da metade");
    expect(dialogo).toHaveTextContent(
      "Início do horário para sincronizar sozinho: desligado → 22:00",
    );
    expect(dialogo).toHaveTextContent("Fim do horário para sincronizar sozinho: 06:05 → desligado");
    expect(dialogo).toHaveTextContent(
      "Esperar a tomada com pouca bateria: desligado → abaixo de 30%",
    );
    expect(dialogo).toHaveTextContent("Esperar em rede limitada: desligado → ligado");
    expect(dialogo).toHaveTextContent("Proxy: do sistema → http://proxy:3128");
    expect(dialogo).toHaveTextContent("Em caso de conflito");
    expect(dialogo).toHaveTextContent("*.iso");
    expect(dialogo).toHaveTextContent("[a");
    expect(dialogo).toHaveTextContent("confere tudo de novo");

    // Já há pastas aqui: ajustes e regras só se a pessoa marcar.
    expect(caixa(dialogo, /pasta/)).toBeChecked();
    expect(caixa(dialogo, /ajuste/)).not.toBeChecked();
    expect(caixa(dialogo, /regra/)).not.toBeChecked();
    fireEvent.click(confirmar(dialogo));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(importar).toHaveBeenCalledTimes(1);
    expect(importar.mock.calls[0][1]).toEqual({
      pastas: true,
      ajustes: false,
      regras: false,
      conferencia: "abc",
    });
    expect(onImportado).toHaveBeenCalledTimes(1);
    expect(notify).toHaveBeenCalledWith(expect.stringContaining("1 pasta"), "ok");
  });

  it("num computador sem pastas, tudo vem marcado; sem nada marcado não importa", async () => {
    const dialogo = await abrir({ haPastas: false });
    for (const nome of [/pasta/, /ajuste/, /regra/]) {
      expect(caixa(dialogo, nome)).toBeChecked();
      fireEvent.click(caixa(dialogo, nome));
    }
    expect(confirmar(dialogo)).toBeDisabled();
  });

  it("sem nada para importar, só fecha", async () => {
    const dialogo = await abrir({
      ajustes: [],
      regras: [],
      pastas: [RESUMO.pastas[1]],
    });
    expect(within(dialogo).queryByRole("checkbox")).not.toBeInTheDocument();
    expect(within(dialogo).queryByRole("button", { name: "Importar" })).not.toBeInTheDocument();
    expect(dialogo).toHaveTextContent("Nada a importar");
    expect(dialogo).toHaveTextContent("a conta “Drive 1” não está conectada");
  });

  it("cancelar não importa", async () => {
    const importar = vi.spyOn(api, "importConfig");
    const dialogo = await abrir();
    fireEvent.click(within(dialogo).getByRole("button", { name: "Cancelar" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(importar).not.toHaveBeenCalled();
  });

  it("arquivo recusado vira aviso, sem abrir a janela", async () => {
    vi.spyOn(api, "inspectConfig").mockRejectedValue({ message: "arquivo quebrado" });
    render(<Portabilidade notify={notify} />);
    fireEvent.click(screen.getByRole("button", { name: "Importar" }));
    await waitFor(() => expect(notify).toHaveBeenCalledWith("arquivo quebrado", "error"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("algo mudou desde o resumo: fecha e pede para conferir de novo", async () => {
    vi.spyOn(api, "importConfig").mockRejectedValue({ code: "conferir_de_novo", message: "mudou" });
    const dialogo = await abrir();
    fireEvent.click(confirmar(dialogo));
    await waitFor(() => expect(notify).toHaveBeenCalledWith("mudou", "error"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(onImportado).not.toHaveBeenCalled();
  });

  it("outro erro fica na janela, para tentar de novo", async () => {
    vi.spyOn(api, "importConfig").mockRejectedValue({ message: "disco cheio" });
    const dialogo = await abrir();
    fireEvent.click(confirmar(dialogo));
    expect(await within(dialogo).findByRole("alert")).toHaveTextContent("disco cheio");
    expect(confirmar(dialogo)).toBeEnabled();
  });

  it("importação pela metade diz o que entrou e o que faltou", async () => {
    vi.spyOn(api, "importConfig").mockResolvedValue({
      ajustes: 0,
      regras: 0,
      pastas: 2,
      falha: "disco cheio",
    });
    const dialogo = await abrir();
    fireEvent.click(confirmar(dialogo));
    await waitFor(() => expect(notify).toHaveBeenCalled());
    expect(notify.mock.calls[0][0]).toContain("2 pastas");
    expect(notify.mock.calls[0][0]).toContain("disco cheio");
    expect(notify.mock.calls[0][1]).toBe("error");
    expect(onImportado).toHaveBeenCalled();
  });

  it("texto do arquivo aparece como texto e modo desconhecido não quebra a tela", async () => {
    const html = "<img src=x onerror=alert(1)>";
    const dialogo = await abrir({
      regras: [html],
      pastas: [{ ...PASTA, nuvem: html, modo: null as never, motivo: "modo desconhecido" }],
    });
    expect(dialogo.querySelector("img")).toBeNull();
    expect(dialogo).toHaveTextContent(html);
  });

  it("as listas do resumo recebem foco, para rolar pelo teclado", async () => {
    const dialogo = await abrir();
    const listas = within(dialogo).getAllByRole("list");
    expect(listas).toHaveLength(5);
    for (const lista of listas) {
      expect(lista).toHaveAttribute("tabindex", "0");
      expect(lista).toHaveAccessibleName();
    }
  });

  it("todo ajuste que viaja tem nome, também em inglês", () => {
    const nomes = Object.values(NOME_DO_AJUSTE);
    expect(nomes).toHaveLength(17);
    for (const nome of nomes) expect(DICIONARIO_EN).toHaveProperty([nome]);
  });
});

describe("no app", () => {
  it("depois de importar, a tela mostra os ajustes e o tema novos", async () => {
    window.matchMedia = vi.fn().mockReturnValue({
      matches: false,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    });
    const base = await demoBackend.getSettings();
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /Ajustes/ }));
    // Os ajustes gravados chegam depois da tela.
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Claro" })).toHaveAttribute("aria-pressed", "true"),
    );
    vi.spyOn(api, "inspectConfig").mockResolvedValue({ ...RESUMO, haPastas: false });
    vi.spyOn(api, "importConfig").mockImplementation(async () => {
      vi.spyOn(demoBackend, "getSettings").mockResolvedValue({
        ...base,
        theme: "dark",
        closeQuits: true,
      });
      return { ajustes: 2, regras: 0, pastas: 0, falha: null };
    });
    fireEvent.click(await screen.findByRole("button", { name: "Importar" }));
    fireEvent.click(confirmar(await screen.findByRole("dialog", { name: "Importar configurações" })));
    await waitFor(() =>
      expect(screen.getByRole("switch", { name: "Fechar a janela encerra o app" })).toBeChecked(),
    );
    // O tema é aplicado num efeito, logo depois de a tela mudar.
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("dark"));
    expect(screen.getByRole("button", { name: "Escuro" })).toHaveAttribute("aria-pressed", "true");
  });
});

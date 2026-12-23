import "@testing-library/jest-dom/vitest";
import { StrictMode } from "react";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { PreviaModal } from "../components/PreviaModal";
import { api } from "../lib/bridge";
import { demoBackend } from "../lib/demo";
import type { GrupoDaPrevia, Previa, Profile } from "../lib/types";
import { Folders } from "../views/Folders";

const pasta: Profile = {
  id: "p1",
  account: "pessoal",
  remotePath: "Documentos",
  localPath: "/home/alguem/Documentos",
  enabled: true,
  resyncNeeded: false,
  lastSync: 1,
  lastError: null,
  lastBytes: 0,
};

const grupo = (quantos = 0, nomes: string[] = [], bytes: number | null = null): GrupoDaPrevia => ({
  quantos,
  nomes,
  bytes,
});

const vazia: Previa = {
  enviar: grupo(),
  baixar: grupo(),
  apagarAqui: grupo(),
  apagarNaNuvem: grupo(),
  conflitos: grupo(),
  barrada: null,
  ressincroniza: false,
  parcial: false,
  feitaEm: new Date(2026, 11, 23, 14, 5).getTime(),
};

function abrir(extra: Partial<Parameters<typeof PreviaModal>[0]> = {}) {
  const acoes = {
    onClose: vi.fn(),
    onSync: vi.fn(async () => {}),
    onDelete: vi.fn(async () => {}),
  };
  const tela = render(
    <StrictMode>
      <PreviaModal profile={pasta} profiles={[pasta]} {...acoes} {...extra} />
    </StrictMode>,
  );
  return { ...acoes, ...tela };
}

const botao = (nome: string) => screen.getByRole("button", { name: nome });

afterEach(() => vi.restoreAllMocks());

describe("PreviaModal", () => {
  it("lista cada tipo de mudança, com nomes inteiros, total e hora", async () => {
    const prever = vi.spyOn(api, "previewSync").mockResolvedValue({
      ...vazia,
      enviar: grupo(200, ["Relatório - final {1}: 🌊.docx", "b.txt"], 3 * 1024 ** 2),
      apagarAqui: grupo(1, ["velho.txt"]),
      conflitos: grupo(1, ["nota.txt"]),
    });
    const { onSync, onClose } = abrir();
    expect(await screen.findByText(/200 arquivos vão para a nuvem/)).toBeInTheDocument();
    // O modo estrito monta duas vezes; a prévia é uma só.
    expect(prever).toHaveBeenCalledTimes(1);
    expect(screen.getByText("Relatório - final {1}: 🌊.docx")).toBeInTheDocument();
    expect(screen.getByText("e mais 198")).toBeInTheDocument();
    expect(screen.getByText(/1 arquivo será apagado deste computador/)).toBeInTheDocument();
    expect(screen.getByText(/1 arquivo mudou nos dois lados/)).toBeInTheDocument();
    expect(screen.getByText(/Prévia feita às 14:05/)).toBeInTheDocument();
    expect(screen.queryByText(/vem para este computador/)).not.toBeInTheDocument();

    fireEvent.click(botao("Sincronizar agora"));
    await waitFor(() => expect(onSync).toHaveBeenCalledTimes(1));
    expect(onClose).toHaveBeenCalled();
  });

  it("sem mudanças, diz que está tudo igual", async () => {
    vi.spyOn(api, "previewSync").mockResolvedValue(vazia);
    abrir();
    expect(await screen.findByText(/Nada a mudar/)).toBeInTheDocument();
  });

  it("explica a junção dos dois lados e as travas de segurança", async () => {
    const prever = vi
      .spyOn(api, "previewSync")
      .mockResolvedValueOnce({ ...vazia, ressincroniza: true });
    const primeira = abrir();
    expect(await screen.findByText(/nada será apagado/)).toBeInTheDocument();
    primeira.unmount();

    prever.mockResolvedValueOnce({
      ...vazia,
      apagarNaNuvem: grupo(2, ["a.txt", "b.txt"]),
      barrada: "todos_mudaram",
      parcial: true,
    });
    const segunda = abrir();
    expect(await screen.findByText(/Todos os arquivos de um dos lados/)).toBeInTheDocument();
    expect(screen.getByText(/A lista não está completa/)).toBeInTheDocument();
    expect(screen.getByText(/2 arquivos serão apagados da nuvem/)).toBeInTheDocument();
    expect(screen.queryByText(/Nada a mudar/)).not.toBeInTheDocument();
    segunda.unmount();

    // Sem nenhuma exclusão, diz isso em vez de só avisar que falta algo.
    prever.mockResolvedValueOnce({ ...vazia, barrada: "todos_mudaram", parcial: true });
    const terceira = abrir();
    expect(await screen.findByText(/Nenhuma exclusão foi encontrada/)).toBeInTheDocument();
    expect(screen.queryByText(/só as exclusões aparecem aqui/)).not.toBeInTheDocument();
    terceira.unmount();

    // Já barrada: a escolha é no aviso da pasta, não aqui.
    prever.mockResolvedValueOnce({
      ...vazia,
      apagarNaNuvem: grupo(700, ["a.txt"]),
      barrada: "exclusoes",
    });
    abrir({ profile: { ...pasta, deletesBlocked: true, lastErrorCode: "exclusoes" } });
    expect(await screen.findByText(/São muitas exclusões/)).toBeInTheDocument();
    expect(screen.getByText(/toque no aviso da pasta/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Sincronizar agora" })).not.toBeInTheDocument();
  });

  it("na fila, diz quem está na frente; sair cancela uma vez", async () => {
    const prever = vi.spyOn(api, "previewSync").mockReturnValue(new Promise(() => {}));
    const cancelar = vi.spyOn(api, "cancelPreview").mockResolvedValue();
    const outra = { ...pasta, id: "p2", remotePath: "Fotos" };
    const { unmount } = abrir({ profiles: [pasta, outra], runningProfiles: ["p2"] });
    expect(await screen.findByText(/Na fila.*terminar: Fotos/)).toBeInTheDocument();
    await waitFor(() => expect(prever).toHaveBeenCalled());
    expect(botao("Cancelar")).toBeEnabled();
    expect(cancelar).not.toHaveBeenCalled();
    unmount();
    // Com o número do pedido: o cancelamento pode chegar antes dele no motor.
    const pedido = prever.mock.calls[0][1];
    expect(pedido).toEqual(expect.any(Number));
    expect(cancelar).toHaveBeenCalledExactlyOnceWith("p1", pedido);
  });

  it("reaberta logo depois de fechar, tenta de novo antes de dizer que está em uso", async () => {
    const emUso = { code: "pasta_sincronizando", message: "Essa pasta já está em uso agora." };
    const prever = vi
      .spyOn(api, "previewSync")
      .mockRejectedValueOnce(emUso)
      .mockResolvedValueOnce(vazia);
    const primeira = abrir();
    expect(await screen.findByText(/Nada a mudar/, {}, { timeout: 3000 })).toBeInTheDocument();
    expect(prever).toHaveBeenCalledTimes(2);
    primeira.unmount();

    // Em uso de verdade: depois de alguns segundos, diz.
    vi.useFakeTimers();
    try {
      prever.mockRejectedValue(emUso);
      abrir();
      await act(() => vi.advanceTimersByTimeAsync(2000));
      expect(screen.queryByText(/em uso agora/)).not.toBeInTheDocument();
      await act(() => vi.advanceTimersByTimeAsync(5000));
      expect(screen.getByText(/em uso agora/)).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("mostra o erro em palavras e tenta de novo", async () => {
    vi.spyOn(api, "previewSync")
      .mockRejectedValueOnce({ code: "autorizacao", message: "invalid_grant" })
      .mockResolvedValueOnce(vazia);
    abrir();
    expect(await screen.findByText(/Autorização expirada/)).toBeInTheDocument();
    fireEvent.click(botao("Tentar de novo"));
    expect(await screen.findByText(/Nada a mudar/)).toBeInTheDocument();
  });

  it("pasta nova: sincronizar no meio espera a prévia soltar a pasta", async () => {
    const prever = vi.spyOn(api, "previewSync").mockReturnValue(new Promise(() => {}));
    let soltar = () => {};
    vi.spyOn(api, "cancelPreview").mockReturnValue(
      new Promise<void>((resolve) => {
        soltar = resolve;
      }),
    );
    const { onSync } = abrir({ nova: true, profile: { ...pasta, enabled: false } });
    await waitFor(() => expect(prever).toHaveBeenCalled());
    fireEvent.click(botao("Sincronizar agora"));
    await Promise.resolve();
    expect(onSync).not.toHaveBeenCalled();
    soltar();
    await waitFor(() => expect(onSync).toHaveBeenCalledTimes(1));
  });
});

it("Pastas oferece a prévia no menu da pasta", () => {
  const onPreview = vi.fn();
  render(
    <Folders
      profiles={[{ ...pasta, enabled: false }]}
      accounts={[]}
      onAddFolder={() => {}}
      onUpdate={async () => true}
      onDelete={() => {}}
      onSync={() => {}}
      onPreview={onPreview}
      notify={() => {}}
    />,
  );
  fireEvent.click(botao("Mais ações de Documentos"));
  fireEvent.click(screen.getByRole("menuitem", { name: "Ver o que vai mudar" }));
  expect(onPreview).toHaveBeenCalledWith("p1");
});

describe("Adicionar e ver antes", () => {
  beforeEach(() => {
    window.matchMedia = vi.fn().mockReturnValue({
      matches: false,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    });
  });

  async function adicionar() {
    const criar = vi.spyOn(demoBackend, "createProfile");
    const sincronizar = vi.spyOn(demoBackend, "startSync");
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /^Pastas/ }));
    const abrirJanela = await screen.findAllByRole("button", { name: "Adicionar pasta" });
    await waitFor(() => expect(abrirJanela[0]).toBeEnabled());
    fireEvent.click(abrirJanela[0]);
    fireEvent.change(await screen.findByLabelText("Pasta local"), {
      target: { value: "/tmp/nova" },
    });
    fireEvent.click(botao("Adicionar e ver antes"));
    const janela = await screen.findByRole("dialog", { name: /O que vai mudar em/ });
    expect(criar.mock.calls[0][0].enabled).toBe(false);
    expect(await within(janela).findByText(/nada será apagado/, {}, { timeout: 3000 })).toBeVisible();
    expect(sincronizar).not.toHaveBeenCalled();
    const id = (await criar.mock.results[0].value).id as string;
    const atual = async () => (await demoBackend.listProfiles()).find((item) => item.id === id);
    return { janela, sincronizar, id, atual };
  }

  it("cria desativada e só sincroniza depois do sim", async () => {
    const { janela, sincronizar, id, atual } = await adicionar();
    fireEvent.click(within(janela).getByRole("button", { name: "Sincronizar agora" }));
    await waitFor(() => expect(sincronizar).toHaveBeenCalledWith(id, true, false));
    expect((await atual())?.enabled).toBe(true);
  });

  it("deixar desativada não sincroniza", async () => {
    const { janela, sincronizar, atual } = await adicionar();
    fireEvent.click(within(janela).getByRole("button", { name: "Deixar desativada" }));
    await waitFor(() => expect(janela).not.toBeInTheDocument());
    expect((await atual())?.enabled).toBe(false);
    expect(sincronizar).not.toHaveBeenCalled();
  });

  it("sair sem escolher avisa que a pasta ficou desativada", async () => {
    const aviso = "Pasta adicionada, mas desativada. Ative em Pastas quando quiser.";
    const { janela, atual } = await adicionar();
    expect(screen.queryByText(aviso)).not.toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(janela).not.toBeInTheDocument());
    expect(await screen.findByText(aviso)).toBeInTheDocument();
    expect((await atual())?.enabled).toBe(false);
  });

  it("remover tira a pasta", async () => {
    const { janela, atual } = await adicionar();
    fireEvent.click(within(janela).getByRole("button", { name: "Remover pasta" }));
    await waitFor(async () => expect(await atual()).toBeUndefined());
  });
});

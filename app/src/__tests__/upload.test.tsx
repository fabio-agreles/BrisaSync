import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const { ask, open, drag } = vi.hoisted(() => ({
  ask: vi.fn(),
  open: vi.fn(),
  drag: { handler: null as null | ((e: { payload: unknown }) => void) },
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({ ask, open }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (h: (e: { payload: unknown }) => void) => {
      drag.handler = h;
      return Promise.resolve(() => {});
    },
  }),
}));
// O envio só pergunta no desktop; o resto da ponte continua o real.
vi.mock("../lib/bridge", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/bridge")>()),
  isDesktop: true,
}));

import { api } from "../lib/bridge";
import { Files } from "../views/Files";

function montar(notify: (m: string, k?: string) => void = () => {}, lista: unknown[] = []) {
  vi.spyOn(api, "listRemote").mockResolvedValue(lista as never);
  vi.spyOn(api, "folderSize").mockRejectedValue(new Error("x"));
  render(
    <Files
      accounts={[
        { name: "pessoal", provider: "onedrive", label: "Pessoal", clientOrigem: "brisasync" },
      ]}
      account="pessoal"
      path="Docs"
      onAccount={() => {}}
      onPath={() => {}}
      onAddAccount={() => {}}
      notify={notify as never}
    />,
  );
}

describe("Files: envio de pasta", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    ask.mockReset();
    open.mockReset();
  });

  it("pergunta antes de substituir uma pasta existente", async () => {
    open.mockResolvedValue(["/home/u/Fotos"]);
    ask.mockResolvedValue(true);
    const enviar = vi
      .spyOn(api, "uploadFile")
      .mockRejectedValueOnce({ code: "pasta_existe", message: "já existe" })
      .mockResolvedValueOnce("Docs/Fotos");
    montar();
    const botao = await screen.findByRole("button", { name: /^Enviar$/ });
    fireEvent.click(botao);
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(2));
    expect(ask).toHaveBeenCalledTimes(1);
    expect(enviar).toHaveBeenNthCalledWith(1, "pessoal", "Docs", "/home/u/Fotos");
    expect(enviar).toHaveBeenNthCalledWith(2, "pessoal", "Docs", "/home/u/Fotos", true);
  });

  it("não reenvia a pasta quando o usuário recusa", async () => {
    open.mockResolvedValue(["/home/u/Fotos"]);
    ask.mockResolvedValue(false);
    const enviar = vi
      .spyOn(api, "uploadFile")
      .mockRejectedValueOnce({ code: "pasta_existe", message: "já existe" });
    montar();
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() => expect(ask).toHaveBeenCalledTimes(1));
    expect(enviar).toHaveBeenCalledTimes(1);
  });
});

describe("Files: toasts de envio honestos", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    ask.mockReset();
    open.mockReset();
    drag.handler = null;
  });

  it("recusar a sobrescrita de 1 de 2 arquivos conta só o enviado", async () => {
    open.mockResolvedValue(["/h/a.txt", "/h/b.txt"]);
    ask.mockResolvedValue(false);
    vi.spyOn(api, "uploadFile")
      .mockResolvedValueOnce("Docs/a.txt")
      .mockRejectedValueOnce({ code: "arquivo_existe", message: "já existe" });
    const notify = vi.fn();
    montar(notify);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith("1 de 2 arquivos enviados para pessoal:Docs.", "ok"),
    );
  });

  it("recusar o único arquivo não mostra toast verde", async () => {
    open.mockResolvedValue(["/h/a.txt"]);
    ask.mockResolvedValue(false);
    vi.spyOn(api, "uploadFile").mockRejectedValue({ code: "arquivo_existe", message: "x" });
    const notify = vi.fn();
    montar(notify);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() => expect(notify).toHaveBeenCalled());
    expect(notify.mock.calls.every((c) => c[1] !== "ok")).toBe(true);
  });

  it("tipo_diferente avisa, pula o arquivo e segue com o próximo", async () => {
    open.mockResolvedValue(["/h/a", "/h/b.txt"]);
    const enviar = vi
      .spyOn(api, "uploadFile")
      .mockRejectedValueOnce({ code: "tipo_diferente", message: "x" })
      .mockResolvedValueOnce("Docs/b.txt");
    const notify = vi.fn();
    montar(notify);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith("1 de 2 arquivos enviados para pessoal:Docs.", "ok"),
    );
    expect(enviar).toHaveBeenCalledTimes(2);
    expect(notify).toHaveBeenCalledWith(
      'Já existe na nuvem uma pasta (ou arquivo) com o nome "a". Renomeie antes de enviar.',
      "error",
    );
  });

  it("pasta_sincronizando mostra a mensagem amigável", async () => {
    open.mockResolvedValue(["/h/a.txt"]);
    vi.spyOn(api, "uploadFile").mockRejectedValue({ code: "pasta_sincronizando", message: "x" });
    const notify = vi.fn();
    montar(notify);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        "Essa pasta está sincronizando agora. Tente de novo quando a rodada terminar.",
        "error",
      ),
    );
  });

  it("erro no meio do lote mantém o erro e avisa quantos foram enviados", async () => {
    open.mockResolvedValue(["/h/a.txt", "/h/b.txt"]);
    vi.spyOn(api, "uploadFile")
      .mockResolvedValueOnce("Docs/a.txt")
      .mockRejectedValueOnce({ code: "pasta_sincronizando", message: "x" });
    const notify = vi.fn();
    montar(notify);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith("1 de 2 arquivos enviados para pessoal:Docs.", "ok"),
    );
    expect(notify).toHaveBeenCalledWith(
      "Essa pasta está sincronizando agora. Tente de novo quando a rodada terminar.",
      "error",
    );
  });

  it("drop durante um envio em andamento é ignorado; baixar fica bloqueado", async () => {
    open.mockResolvedValue(["/h/a.txt"]);
    let liberar: (v: string) => void = () => {};
    const enviar = vi
      .spyOn(api, "uploadFile")
      .mockImplementation(() => new Promise((r) => (liberar = r)));
    const baixar = vi.spyOn(api, "downloadFile").mockResolvedValue("/x");
    montar(() => {}, [{ name: "f.txt", path: "Docs/f.txt", isDir: false, size: 1 }]);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(drag.handler).not.toBeNull());
    drag.handler!({ payload: { type: "drop", paths: ["/h/outro.txt"] } });
    await new Promise((r) => setTimeout(r, 20));
    expect(enviar).toHaveBeenCalledTimes(1);
    fireEvent.click(await screen.findByRole("button", { name: "Baixar arquivo" }));
    await new Promise((r) => setTimeout(r, 20));
    expect(open).toHaveBeenCalledTimes(1);
    expect(baixar).not.toHaveBeenCalled();
    liberar("Docs/a.txt");
  });
});

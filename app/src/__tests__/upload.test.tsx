import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const { ask, open } = vi.hoisted(() => ({ ask: vi.fn(), open: vi.fn() }));

vi.mock("@tauri-apps/plugin-dialog", () => ({ ask, open }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));
// O envio só pergunta no desktop; o resto da ponte continua o real.
vi.mock("../lib/bridge", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/bridge")>()),
  isDesktop: true,
}));

import { api } from "../lib/bridge";
import { Files } from "../views/Files";

function montar() {
  vi.spyOn(api, "listRemote").mockResolvedValue([]);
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
      notify={() => {}}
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

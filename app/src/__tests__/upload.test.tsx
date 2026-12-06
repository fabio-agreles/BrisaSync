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
    // O aviso diz onde a cópia fica de fato: na lixeira da nuvem, por 30 dias.
    expect(ask.mock.calls[0][0]).toContain('30 dias em ".brisasync-lixeira/envios/"');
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

  it("arquivo_apareceu mostra a mensagem do backend e recarrega a listagem", async () => {
    open.mockResolvedValue(["/h/a.txt"]);
    vi.spyOn(api, "uploadFile").mockRejectedValue({
      code: "arquivo_apareceu",
      message: "outro programa criou a.txt",
    });
    const notify = vi.fn();
    montar(notify);
    const listar = vi.mocked(api.listRemote);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() => expect(notify).toHaveBeenCalledWith("outro programa criou a.txt", "error"));
    await waitFor(() => expect(listar.mock.calls.length).toBeGreaterThan(1));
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

describe("Files: fim de envio e listagem aberta", () => {
  type Entrada = { name: string; path: string; isDir: boolean; size: number };
  const arquivo = (nome: string): Entrada => ({ name: nome, path: nome, isDir: false, size: 1 });
  const contas = [
    { name: "a", provider: "drive", label: "A", clientOrigem: "brisasync" },
    { name: "b", provider: "drive", label: "B", clientOrigem: "brisasync" },
  ];
  const props = {
    accounts: contas as never,
    onAccount: () => {},
    onPath: () => {},
    onAddAccount: () => {},
    notify: () => {},
  };

  /// Cada listagem fica pendente até o teste resolver, por "conta:pasta".
  function listagensManuais() {
    const pendentes: Record<string, ((lista: Entrada[]) => void)[]> = {};
    const listar = vi.spyOn(api, "listRemote").mockImplementation(
      (conta: string, pasta: string) =>
        new Promise((r) => (pendentes[`${conta}:${pasta}`] ??= []).push(r as never)),
    );
    vi.spyOn(api, "folderSize").mockRejectedValue(new Error("x"));
    const responder = (chave: string, lista: Entrada[]) => {
      const fila = pendentes[chave];
      if (!fila?.length) throw new Error(`sem listagem pendente para ${chave}`);
      fila.shift()!(lista);
    };
    const esperar = (chave: string, n = 1) =>
      waitFor(() => expect(pendentes[chave]?.length ?? 0).toBeGreaterThanOrEqual(n));
    return { listar, responder, esperar };
  }

  function envioManual() {
    const liberar: ((v: string) => void)[] = [];
    const enviar = vi
      .spyOn(api, "uploadFile")
      .mockImplementation(() => new Promise((r) => liberar.push(r as never)));
    return { enviar, liberar };
  }

  afterEach(() => {
    vi.restoreAllMocks();
    open.mockReset();
    drag.handler = null;
  });

  it("envio que termina em outra pasta não apaga a lista aberta", async () => {
    open.mockResolvedValue(["/h/x.txt"]);
    const { responder, esperar } = listagensManuais();
    const { enviar, liberar } = envioManual();
    const { rerender } = render(<Files {...props} account="a" path="A" />);
    await esperar("a:A");
    responder("a:A", [arquivo("a.txt")]);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(1));
    rerender(<Files {...props} account="a" path="B" />);
    await esperar("a:B");
    liberar[0]("A/x.txt");
    await waitFor(() => expect(screen.getByRole("button", { name: /^Enviar$/ })).toBeEnabled());
    responder("a:B", [arquivo("b.txt")]);
    expect(await screen.findByText("b.txt")).toBeInTheDocument();
  });

  it("envio que termina na mesma pasta recarrega a lista", async () => {
    open.mockResolvedValue(["/h/x.txt"]);
    const { listar, responder, esperar } = listagensManuais();
    const { liberar, enviar } = envioManual();
    render(<Files {...props} account="a" path="A" />);
    await esperar("a:A");
    responder("a:A", [arquivo("a.txt")]);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(1));
    liberar[0]("A/x.txt");
    await esperar("a:A");
    expect(listar.mock.calls.filter((c) => c[0] === "a" && c[1] === "A")).toHaveLength(2);
    responder("a:A", [arquivo("a.txt"), arquivo("x.txt")]);
    expect(await screen.findByText("x.txt")).toBeInTheDocument();
  });

  it("troca de conta durante o envio: a lista da conta nova aparece e o carregamento termina", async () => {
    open.mockResolvedValue(["/h/x.txt"]);
    const { listar, responder, esperar } = listagensManuais();
    const { enviar, liberar } = envioManual();
    const { rerender } = render(<Files {...props} account="a" path="A" />);
    await esperar("a:A");
    responder("a:A", []);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(1));
    rerender(<Files {...props} account="b" path="A" />);
    await esperar("b:A");
    liberar[0]("A/x.txt");
    await waitFor(() => expect(screen.getByRole("button", { name: /^Enviar$/ })).toBeEnabled());
    responder("b:A", [arquivo("da-b.txt")]);
    expect(await screen.findByText("da-b.txt")).toBeInTheDocument();
    // A conta A não foi listada de novo e o ícone de atualizar parou de girar.
    expect(listar.mock.calls.filter((c) => c[0] === "a")).toHaveLength(1);
    const atualizar = screen.getByRole("button", { name: "Atualizar listagem" });
    expect(atualizar.querySelector(".spin")).toBeNull();
  });

  it("dois envios: o segundo, em outra pasta, espera o primeiro; cada um recarrega só a sua pasta", async () => {
    const { listar, responder, esperar } = listagensManuais();
    const { enviar, liberar } = envioManual();
    open.mockResolvedValue(["/h/1.txt"]);
    const { rerender } = render(<Files {...props} account="a" path="A" />);
    await esperar("a:A");
    responder("a:A", []);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(1));
    // Vai para B e solta um arquivo enquanto o primeiro envio não terminou.
    rerender(<Files {...props} account="a" path="B" />);
    await esperar("a:B");
    responder("a:B", [arquivo("b.txt")]);
    await screen.findByText("b.txt");
    await waitFor(() => expect(drag.handler).not.toBeNull());
    drag.handler!({ payload: { type: "drop", paths: ["/h/2.txt"] } });
    // O primeiro termina: B continua na tela e A não é relistada.
    liberar[0]("A/1.txt");
    await waitFor(() => expect(screen.getByRole("button", { name: /^Enviar$/ })).toBeEnabled());
    expect(screen.getByText("b.txt")).toBeInTheDocument();
    expect(listar.mock.calls.filter((c) => c[1] === "A")).toHaveLength(1);
    expect(enviar).toHaveBeenCalledTimes(1); // o drop durante o envio foi ignorado
    // Um novo envio em B, agora livre, recarrega B.
    open.mockResolvedValue(["/h/2.txt"]);
    fireEvent.click(screen.getByRole("button", { name: /^Enviar$/ }));
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(2));
    expect(enviar).toHaveBeenLastCalledWith("a", "B", "/h/2.txt");
    liberar[1]("B/2.txt");
    await esperar("a:B");
    responder("a:B", [arquivo("b.txt"), arquivo("2.txt")]);
    expect(await screen.findByText("2.txt")).toBeInTheDocument();
  });

  it("respostas fora de ordem: a da pasta antiga chegando depois não substitui a atual", async () => {
    const { responder, esperar } = listagensManuais();
    const { rerender } = render(<Files {...props} account="a" path="A" />);
    await esperar("a:A");
    rerender(<Files {...props} account="a" path="B" />);
    await esperar("a:B");
    responder("a:B", [arquivo("b.txt")]);
    expect(await screen.findByText("b.txt")).toBeInTheDocument();
    responder("a:A", [arquivo("a.txt")]);
    // Volta e meia de microtarefas para a resposta velha ter chance de aplicar.
    await waitFor(() => expect(screen.getByText("b.txt")).toBeInTheDocument());
    expect(screen.queryByText("a.txt")).toBeNull();
    const atualizar = screen.getByRole("button", { name: "Atualizar listagem" });
    expect(atualizar.querySelector(".spin")).toBeNull();
  });

  it("desmontar com listagem e envio pendentes não atualiza estado depois", async () => {
    open.mockResolvedValue(["/h/x.txt"]);
    const erro = vi.spyOn(console, "error");
    const { listar, responder, esperar } = listagensManuais();
    const { enviar, liberar } = envioManual();
    const notify = vi.fn();
    const { unmount } = render(<Files {...props} notify={notify} account="a" path="A" />);
    await esperar("a:A");
    responder("a:A", []);
    fireEvent.click(await screen.findByRole("button", { name: /^Enviar$/ }));
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(1));
    unmount();
    liberar[0]("A/x.txt");
    await waitFor(() => expect(notify).toHaveBeenCalled());
    // Sem tela, não há o que recarregar.
    expect(listar).toHaveBeenCalledTimes(1);
    expect(erro).not.toHaveBeenCalled();
  });
});

import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { api } from "../lib/bridge";
import { Trash } from "../views/Trash";

describe("Trash: esvaziar a lixeira", () => {
  afterEach(() => vi.restoreAllMocks());

  it("erro ao esvaziar mantém a lista e recarrega", async () => {
    const mensagem = "não foi possível esvaziar a lixeira: permissão negada";
    const item = { id: "t1", name: "velho.txt", relativePath: "x", size: 1, deletedAt: Date.now() };
    const lista = vi.spyOn(api, "listTrash").mockResolvedValue([item] as never);
    vi.spyOn(api, "emptyTrash").mockRejectedValue(new Error(mensagem));
    const notify = vi.fn();
    render(<Trash notify={notify} onCountChange={vi.fn()} />);

    fireEvent.click(await screen.findByRole("button", { name: "Esvaziar lixeira" }));
    const antes = lista.mock.calls.length;
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar" }));

    await waitFor(() => expect(notify).toHaveBeenCalledWith(mensagem, "error"));
    await waitFor(() => expect(lista.mock.calls.length).toBeGreaterThan(antes));
    expect(screen.getByText("velho.txt")).toBeInTheDocument();
    expect(notify).not.toHaveBeenCalledWith("Lixeira esvaziada.", "ok");
  });
});

describe("Trash: botão Restaurar", () => {
  afterEach(() => vi.restoreAllMocks());

  it("cada botão diz qual arquivo restaura e fica desligado enquanto restaura", async () => {
    const a = { id: "t1", name: "a.txt", relativePath: "x", size: 1, deletedAt: Date.now() };
    const b = { id: "t2", name: "b.txt", relativePath: "y", size: 1, deletedAt: Date.now() };
    vi.spyOn(api, "listTrash").mockResolvedValue([a, b] as never);
    let liberar: (v: string) => void = () => undefined;
    const restaurar = vi
      .spyOn(api, "restoreTrashItem")
      .mockImplementation(() => new Promise<string>((r) => (liberar = r)));
    render(<Trash notify={vi.fn()} onCountChange={vi.fn()} />);
    const botaoA = await screen.findByRole("button", { name: "Restaurar a.txt" });
    expect(screen.getByRole("button", { name: "Restaurar b.txt" })).toBeEnabled();
    fireEvent.click(botaoA);
    await waitFor(() => expect(botaoA).toBeDisabled());
    fireEvent.click(botaoA);
    expect(restaurar).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("button", { name: "Restaurar b.txt" })).toBeEnabled();
    liberar("/tmp/demonstracao/a.txt");
    await waitFor(() => expect(botaoA).toBeEnabled());
  });
});

describe("Trash: lixeira na nuvem", () => {
  afterEach(() => vi.restoreAllMocks());

  const drive = { name: "pessoal", provider: "drive", label: "Google Drive", clientOrigem: "usuario" as const };
  const nextcloud = { name: "trabalho", provider: "nextcloud", label: "Nextcloud", clientOrigem: "rclone" as const };
  const pronto = { liberou: true, adiado: false, naLixeiraDoProvedor: false };

  it("mostra quanto ocupa e esvazia só depois de confirmar, avisando que é definitivo", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValue([]);
    vi.spyOn(api, "cloudTrashEmptying").mockResolvedValue([]);
    const uso = vi
      .spyOn(api, "cloudTrashUsage")
      .mockResolvedValueOnce({ count: 3, bytes: 3 * 1024 * 1024, sizeless: 0 })
      .mockResolvedValue({ count: 0, bytes: 0, sizeless: 0 });
    const esvaziar = vi.spyOn(api, "emptyCloudTrash").mockResolvedValue(pronto);
    const notify = vi.fn();
    const cota = vi.fn();
    render(<Trash notify={notify} onCountChange={vi.fn()} accounts={[drive]} onCloudTrashEmptied={cota} />);
    // O total sozinho não diz onde estão as versões guardadas na nuvem.
    expect(screen.getByText(/abra Arquivos e clique no relógio ao lado dele/)).toBeInTheDocument();

    expect(await screen.findByText(/3,0 MB em 3 arquivos/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar a lixeira na nuvem de pessoal" }));
    expect(esvaziar).not.toHaveBeenCalled();
    expect(screen.getByText(/não passam pela lixeira do Google Drive/)).toBeInTheDocument();
    expect(screen.getByText(/vão para a lixeira do Google Drive/)).toBeInTheDocument();
    expect(screen.getByText(/a cota leva alguns minutos/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar" }));

    await waitFor(() => expect(esvaziar).toHaveBeenCalledWith("pessoal"));
    await waitFor(() => expect(notify).toHaveBeenCalledWith("Lixeira na nuvem de pessoal esvaziada.", "ok"));
    // A cota é relida, e a lixeira medida de novo.
    expect(cota).toHaveBeenCalledWith("pessoal");
    await waitFor(() => expect(uso).toHaveBeenCalledTimes(2));
    expect(await screen.findByText(/Vazia/)).toBeInTheDocument();
  });

  it("sem permissão de apagar de vez, avisa que foi para a lixeira do provedor", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValue([]);
    vi.spyOn(api, "cloudTrashEmptying").mockResolvedValue([]);
    vi.spyOn(api, "cloudTrashUsage").mockResolvedValue({ count: 1, bytes: 10, sizeless: 0 });
    vi.spyOn(api, "emptyCloudTrash").mockResolvedValue({ liberou: true, adiado: true, naLixeiraDoProvedor: true });
    const notify = vi.fn();
    const cota = vi.fn();
    render(<Trash notify={notify} onCountChange={vi.fn()} accounts={[drive]} onCloudTrashEmptied={cota} />);

    fireEvent.click(await screen.findByRole("button", { name: "Esvaziar a lixeira na nuvem de pessoal" }));
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar" }));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        "Foi para a lixeira do Google Drive: o espaço só volta quando ela for esvaziada lá.",
        "info",
      ),
    );
    // Adiado e lixeira do provedor ao mesmo tempo: os dois avisos.
    expect(notify).toHaveBeenCalledWith(
      "Uma parte fica para depois: há pastas sincronizando ou envios em andamento.",
      "info",
    );
    expect(notify).not.toHaveBeenCalledWith("Lixeira na nuvem de pessoal esvaziada.", "ok");
    expect(cota).toHaveBeenCalledWith("pessoal");
  });

  it("falha parcial mostra o erro sem perder o adiado; sem nada apagado, não relê a cota", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValue([]);
    vi.spyOn(api, "cloudTrashEmptying").mockResolvedValue([]);
    vi.spyOn(api, "cloudTrashUsage").mockResolvedValue({ count: 1, bytes: 10, sizeless: 0 });
    vi.spyOn(api, "emptyCloudTrash").mockResolvedValue({
      liberou: false,
      adiado: true,
      naLixeiraDoProvedor: false,
      erro: "não foi possível esvaziar toda a lixeira na nuvem: sem rede",
    });
    const notify = vi.fn();
    const cota = vi.fn();
    render(<Trash notify={notify} onCountChange={vi.fn()} accounts={[drive]} onCloudTrashEmptied={cota} />);

    fireEvent.click(await screen.findByRole("button", { name: "Esvaziar a lixeira na nuvem de pessoal" }));
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar" }));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith("não foi possível esvaziar toda a lixeira na nuvem: sem rede", "error"),
    );
    expect(notify).toHaveBeenCalledWith(
      "Uma parte fica para depois: há pastas sincronizando ou envios em andamento.",
      "info",
    );
    expect(notify).not.toHaveBeenCalledWith("Lixeira na nuvem de pessoal esvaziada.", "ok");
    expect(cota).not.toHaveBeenCalled();
  });

  it("lixeira vazia não deixa esvaziar; pasta em rodada vira aviso, não erro", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValue([]);
    vi.spyOn(api, "cloudTrashEmptying").mockResolvedValue([]);
    vi.spyOn(api, "cloudTrashUsage").mockImplementation(async (conta) =>
      conta === "trabalho" ? { count: 1, bytes: 10, sizeless: 0 } : { count: 0, bytes: 0, sizeless: 0 },
    );
    vi.spyOn(api, "emptyCloudTrash").mockResolvedValue({ liberou: false, adiado: true, naLixeiraDoProvedor: false });
    const notify = vi.fn();
    render(<Trash notify={notify} onCountChange={vi.fn()} accounts={[drive, nextcloud]} />);

    expect(await screen.findByText(/10 B em 1 arquivo/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Esvaziar a lixeira na nuvem de pessoal" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar a lixeira na nuvem de trabalho" }));
    expect(screen.getByText(/não contam na sua cota, mas ocupam o disco do servidor/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar" }));

    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        "Uma parte fica para depois: há pastas sincronizando ou envios em andamento.",
        "info",
      ),
    );
  });

  it("falha ao medir oferece tentar de novo, com o nome da conta", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValue([]);
    vi.spyOn(api, "cloudTrashEmptying").mockResolvedValue([]);
    const uso = vi
      .spyOn(api, "cloudTrashUsage")
      .mockRejectedValueOnce(new Error("sem internet"))
      .mockResolvedValue({ count: 0, bytes: 0, sizeless: 0 });
    render(<Trash notify={vi.fn()} onCountChange={vi.fn()} accounts={[drive]} />);

    expect(await screen.findByText(/Não foi possível medir: sem internet/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Medir de novo a lixeira na nuvem de pessoal" }));
    await waitFor(() => expect(uso).toHaveBeenCalledTimes(2));
    expect(await screen.findByText(/Vazia/)).toBeInTheDocument();
  });

  it("sair da tela cancela a medida; voltar no meio do esvaziar mostra Esvaziando", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValue([]);
    vi.spyOn(api, "cloudTrashUsage").mockResolvedValue({ count: 1, bytes: 10, sizeless: 0 });
    const emCurso = vi.spyOn(api, "cloudTrashEmptying").mockResolvedValue([]);
    const cancelar = vi.spyOn(api, "cancelCloudTrashUsage").mockResolvedValue(undefined);
    let terminar: (v: { liberou: boolean; adiado: boolean; naLixeiraDoProvedor: boolean }) => void = () => undefined;
    vi.spyOn(api, "emptyCloudTrash").mockImplementation(() => new Promise((r) => (terminar = r)));
    const notify = vi.fn();
    const primeira = render(<Trash notify={notify} onCountChange={vi.fn()} accounts={[drive]} />);

    fireEvent.click(await screen.findByRole("button", { name: "Esvaziar a lixeira na nuvem de pessoal" }));
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar" }));
    expect(await screen.findByText(/Esvaziando…/)).toBeInTheDocument();
    primeira.unmount();
    expect(cancelar).toHaveBeenCalled();

    emCurso.mockResolvedValue(["pessoal"]);
    render(<Trash notify={notify} onCountChange={vi.fn()} accounts={[drive]} />);
    expect(await screen.findByText(/Esvaziando…/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Esvaziar a lixeira na nuvem de pessoal" })).toBeDisabled();

    emCurso.mockResolvedValue([]);
    terminar({ liberou: true, adiado: false, naLixeiraDoProvedor: false });
    await waitFor(() => expect(notify).toHaveBeenCalledWith("Lixeira na nuvem de pessoal esvaziada.", "ok"));
    await waitFor(() => expect(screen.queryByText(/Esvaziando…/)).not.toBeInTheDocument());
  });
});

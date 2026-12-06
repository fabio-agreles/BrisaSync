import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { api } from "../lib/bridge";
import { Conflicts } from "../views/Conflicts";

describe("Conflicts: esvaziar a lixeira", () => {
  afterEach(() => vi.restoreAllMocks());

  it("erro ao esvaziar mantém a lista e recarrega", async () => {
    const mensagem = "não foi possível esvaziar a lixeira: permissão negada";
    const item = { id: "t1", name: "velho.txt", relativePath: "x", size: 1, deletedAt: Date.now() };
    vi.spyOn(api, "scanConflicts").mockResolvedValue([]);
    const lista = vi.spyOn(api, "listTrash").mockResolvedValue([item] as never);
    vi.spyOn(api, "emptyTrash").mockRejectedValue(new Error(mensagem));
    const notify = vi.fn();
    render(<Conflicts notify={notify} />);

    fireEvent.click(await screen.findByRole("button", { name: "Esvaziar lixeira" }));
    const antes = lista.mock.calls.length;
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar" }));

    await waitFor(() => expect(notify).toHaveBeenCalledWith(mensagem, "error"));
    await waitFor(() => expect(lista.mock.calls.length).toBeGreaterThan(antes));
    expect(screen.getByText("velho.txt")).toBeInTheDocument();
    expect(notify).not.toHaveBeenCalledWith("Lixeira esvaziada.", "ok");
  });
});

import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { api } from "../lib/bridge";
import type { Account } from "../lib/types";
import { Files } from "../views/Files";

describe("Files: erro de listagem", () => {
  it("com a listagem falhando mostra o erro e não 'Pasta vazia'", async () => {
    vi.spyOn(api, "listRemote").mockRejectedValue({ message: "a autorização da conta expirou" });
    vi.spyOn(api, "folderSize").mockRejectedValue(new Error("x"));
    render(
      <Files
        accounts={[
          { name: "pessoal", provider: "onedrive", label: "Pessoal", clientOrigem: "brisasync" },
        ]}
        account="pessoal"
        path=""
        onAccount={() => {}}
        onPath={() => {}}
        onAddAccount={() => {}}
        notify={() => {}}
      />,
    );
    await waitFor(() => expect(screen.getByText(/Autorização expirada\./)).toBeInTheDocument());
    expect(screen.queryByText("Pasta vazia")).toBeNull();
  });

  it("acesso revogado no Google aparece em palavras, com o atalho para Contas", async () => {
    vi.spyOn(api, "listRemote").mockRejectedValue({
      message:
        "rclone operations/list: error in ListJSON: couldn't list directory: googleapi: Error 401: Request had invalid authentication credentials.",
    });
    vi.spyOn(api, "folderSize").mockRejectedValue(new Error("x"));
    const onOpenAccounts = vi.fn();
    render(
      <Files
        accounts={[{ name: "agnete", provider: "drive", label: "Agnete", clientOrigem: "brisasync" }]}
        account="agnete"
        path=""
        onAccount={() => {}}
        onPath={() => {}}
        onAddAccount={() => {}}
        onOpenAccounts={onOpenAccounts}
        notify={() => {}}
      />,
    );
    expect(await screen.findByText(/Autorização expirada\./)).toBeInTheDocument();
    expect(screen.queryByText(/googleapi/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Ir para Contas" }));
    expect(onOpenAccounts).toHaveBeenCalled();
  });

  it("erro de causa desconhecida continua com o texto como veio", async () => {
    vi.spyOn(api, "listRemote").mockRejectedValue({ message: "algo nunca visto" });
    vi.spyOn(api, "folderSize").mockRejectedValue(new Error("x"));
    render(
      <Files
        accounts={[{ name: "a", provider: "drive", label: "A", clientOrigem: "brisasync" }]}
        account="a"
        path=""
        onAccount={() => {}}
        onPath={() => {}}
        onAddAccount={() => {}}
        notify={() => {}}
      />,
    );
    expect(await screen.findByText("algo nunca visto")).toBeInTheDocument();
  });
});

describe("Files: troca de conta com listagem lenta", () => {
  it("a resposta atrasada da conta anterior não substitui a lista atual", async () => {
    const pendentes: Record<string, (lista: unknown) => void> = {};
    vi.spyOn(api, "listRemote").mockImplementation(
      (conta: string) => new Promise((resolve) => (pendentes[conta] = resolve as never)),
    );
    vi.spyOn(api, "folderSize").mockRejectedValue(new Error("x"));
    const contas: Account[] = [
      { name: "a", provider: "drive", label: "A", clientOrigem: "brisasync" },
      { name: "b", provider: "drive", label: "B", clientOrigem: "brisasync" },
    ];
    const props = {
      accounts: contas,
      path: "",
      onAccount: () => {},
      onPath: () => {},
      onAddAccount: () => {},
      notify: () => {},
    };
    const { rerender } = render(<Files {...props} account="a" />);
    await waitFor(() => expect(pendentes.a).toBeDefined());
    rerender(<Files {...props} account="b" />);
    await waitFor(() => expect(pendentes.b).toBeDefined());

    pendentes.b([{ name: "da-conta-b.txt", path: "da-conta-b.txt", isDir: false, size: 1 }]);
    expect(await screen.findByText("da-conta-b.txt")).toBeInTheDocument();
    // A conta A responde por último: a lista exibida continua sendo a da B.
    pendentes.a([{ name: "da-conta-a.txt", path: "da-conta-a.txt", isDir: false, size: 1 }]);
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByText("da-conta-a.txt")).toBeNull();
    expect(screen.getByText("da-conta-b.txt")).toBeInTheDocument();
  });
});

describe("Files: tamanho da pasta adiado", () => {
  it("navegar rápido pede o tamanho só da última pasta", async () => {
    vi.spyOn(api, "listRemote").mockResolvedValue([]);
    const tamanho = vi.spyOn(api, "folderSize").mockResolvedValue({ count: 0, bytes: 0, sizeless: 0 });
    const props = {
      accounts: [{ name: "a", provider: "drive", label: "A", clientOrigem: "brisasync" } as Account],
      account: "a",
      onAccount: () => {},
      onPath: () => {},
      onAddAccount: () => {},
      notify: () => {},
    };
    const { rerender } = render(<Files {...props} path="A" />);
    await new Promise((r) => setTimeout(r, 100));
    rerender(<Files {...props} path="B" />);
    await new Promise((r) => setTimeout(r, 1200));
    expect(tamanho).toHaveBeenCalledTimes(1);
    expect(tamanho).toHaveBeenCalledWith("a", "B");
  });
});

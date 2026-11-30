import "@testing-library/jest-dom/vitest";
import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { api } from "../lib/bridge";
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
    await waitFor(() => expect(screen.getByText(/a autorização da conta expirou/)).toBeInTheDocument());
    expect(screen.queryByText("Pasta vazia")).toBeNull();
  });
});

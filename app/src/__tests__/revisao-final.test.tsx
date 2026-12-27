import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AddFolderModal } from "../components/AddFolderModal";
import { CopiaEntreNuvens } from "../components/CopiaEntreNuvens";
import { CopiarParaNuvemModal } from "../components/CopiarParaNuvemModal";
import { VolumePorDia } from "../components/VolumePorDia";
import { api } from "../lib/bridge";
import { demoBackend } from "../lib/demo";
import { definirIdioma } from "../lib/i18n";
import type { Account, Profile, ProgressoDaCopia, Settings, TrashItem } from "../lib/types";
import { Files } from "../views/Files";
import { Folders } from "../views/Folders";
import { Trash } from "../views/Trash";
import { AbaSincronizacao } from "../views/settings/AbaSincronizacao";
import { Portabilidade } from "../views/settings/Portabilidade";

const contas: Account[] = [
  { name: "pessoal", provider: "drive", label: "Google Drive", clientOrigem: "usuario" },
  { name: "trabalho", provider: "onedrive", label: "OneDrive", clientOrigem: "usuario" },
];

const pasta: Profile = {
  id: "p1",
  account: "pessoal",
  remotePath: "Fotos",
  localPath: "/home/ana/Fotos",
  enabled: true,
  resyncNeeded: false,
  lastSync: 1,
  lastError: null,
  lastBytes: 0,
  modo: "paraNuvem",
};

const botao = (name: string | RegExp) => screen.getByRole("button", { name });

function montarPastas(profile: Profile) {
  const onUpdate = vi.fn(async () => true);
  render(
    <Folders
      profiles={[profile]}
      accounts={contas}
      onAddFolder={() => {}}
      onUpdate={onUpdate}
      onDelete={() => {}}
      onSync={() => {}}
      notify={() => {}}
    />,
  );
  return onUpdate;
}

beforeEach(() => localStorage.clear());

afterEach(() => {
  cleanup();
  definirIdioma("pt");
  vi.restoreAllMocks();
});

describe("escolher subpastas", () => {
  const abrir = () => {
    fireEvent.click(botao("Mais ações de Fotos"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Escolher subpastas" }));
    return screen.getByRole("dialog", { name: "Escolher subpastas" });
  };
  const subpasta = (path: string) => ({
    name: path.split("/").pop()!,
    path,
    size: 0,
    isDir: true,
    modified: null,
  });

  it("num backup do computador, lista as do computador, antes da primeira cópia", async () => {
    const nuvem = vi.spyOn(api, "listRemote");
    const pc = vi
      .spyOn(api, "listLocalSubfolders")
      .mockImplementation(async (_id, path) =>
        path === "" ? [subpasta("2025"), subpasta("Vídeos")] : [subpasta("2025/Brutos")],
      );
    const onUpdate = montarPastas({ ...pasta, lastSync: null });
    const dialogo = abrir();
    fireEvent.click(await within(dialogo).findByRole("checkbox", { name: "Vídeos" }));
    fireEvent.click(within(dialogo).getByRole("button", { name: "Abrir 2025" }));
    fireEvent.click(await within(dialogo).findByRole("checkbox", { name: "Brutos" }));
    fireEvent.click(within(dialogo).getByRole("button", { name: "Salvar seleção" }));
    await waitFor(() =>
      expect(onUpdate).toHaveBeenCalledWith(
        { id: "p1", excludedFolders: ["2025/Brutos", "Vídeos"] },
        expect.any(String),
      ),
    );
    expect(pc.mock.calls).toEqual([["p1", ""], ["p1", "2025"]]);
    expect(nuvem).not.toHaveBeenCalled();
  });

  it.each(["doisSentidos", "daNuvem"] as const)("em %s, continua listando a nuvem", async (modo) => {
    const nuvem = vi.spyOn(api, "listRemote").mockResolvedValue([subpasta("Fotos/2025")]);
    const pc = vi.spyOn(api, "listLocalSubfolders");
    montarPastas({ ...pasta, modo });
    abrir();
    await screen.findByRole("checkbox", { name: "2025" });
    expect(nuvem).toHaveBeenCalledWith("pessoal", expect.stringMatching(/^Fotos/));
    expect(pc).not.toHaveBeenCalled();
  });

  it("uma falha da nuvem aparece em palavras, sem dizer que não há subpastas", async () => {
    vi.spyOn(api, "listRemote").mockRejectedValue(new Error("error in ListJSON: directory not found"));
    montarPastas({ ...pasta, modo: "daNuvem" });
    const dialogo = abrir();
    expect(await within(dialogo).findByText(/Pasta não encontrada/)).toBeInTheDocument();
    expect(dialogo).not.toHaveTextContent("ListJSON");
    expect(dialogo).not.toHaveTextContent("Nenhuma subpasta");
  });
});

describe("interruptor da pasta", () => {
  it("diz qual pasta, e o nome não muda com o estado", () => {
    montarPastas(pasta);
    expect(screen.getByRole("switch", { name: "Pasta Fotos ativa" })).toBeChecked();
    cleanup();
    montarPastas({ ...pasta, enabled: false });
    expect(screen.getByRole("switch", { name: "Pasta Fotos ativa" })).not.toBeChecked();
  });
});

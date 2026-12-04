import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Profile } from "../lib/types";
import { Folders } from "../views/Folders";

const base: Profile = {
  id: "p1",
  account: "pessoal",
  remotePath: "Documentos",
  localPath: "/home/alguem/Documentos",
  enabled: true,
  resyncNeeded: false,
  lastSync: null,
  lastError: "a sincronização foi barrada porque apagaria mais da metade dos arquivos",
  lastBytes: 0,
};

function montar(profile: Profile) {
  const onSync = vi.fn();
  render(
    <Folders
      profiles={[profile]}
      accounts={[
        { name: "pessoal", provider: "drive", label: "Pessoal", clientOrigem: "brisasync" },
      ]}
      onAddFolder={() => {}}
      onUpdate={() => {}}
      onDelete={() => {}}
      onSync={onSync}
      notify={() => {}}
    />,
  );
  return onSync;
}

describe("Folders: exclusões barradas", () => {
  it("o aviso abre a escolha e confirmar manda force", () => {
    const onSync = montar({ ...base, deletesBlocked: true });
    fireEvent.click(screen.getByRole("button", { name: /Decidir sobre as exclusões/ }));
    expect(onSync).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Confirmar exclusões" }));
    expect(onSync).toHaveBeenCalledWith("p1", false, true);
  });

  it("restaurar pede uma ressincronização", () => {
    const onSync = montar({ ...base, deletesBlocked: true });
    fireEvent.click(screen.getByRole("button", { name: /Decidir sobre as exclusões/ }));
    fireEvent.click(screen.getByRole("button", { name: "Restaurar os arquivos" }));
    expect(onSync).toHaveBeenCalledWith("p1", true);
  });

  it("outros erros continuam ressincronizando direto", () => {
    const onSync = montar({ ...base, lastError: "cannot find prior listing" });
    fireEvent.click(screen.getByRole("button", { name: /Ressincronizar/ }));
    expect(onSync).toHaveBeenCalledWith("p1", true);
  });
});

describe("Folders: botão Sincronizar", () => {
  it("pasta marcada para ressincronizar não pede resync forçado (mantém a trava de lado vazio)", () => {
    const onSync = montar({ ...base, lastError: null, resyncNeeded: true, lastSync: 1 });
    fireEvent.click(screen.getByRole("button", { name: "Sincronizar Documentos" }));
    expect(onSync).toHaveBeenCalledWith("p1", false);
  });
});

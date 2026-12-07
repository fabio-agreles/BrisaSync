import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { AddAccountModal } from "../components/AddAccountModal";

function abrir() {
  const onOpenSettings = vi.fn();
  render(
    <AddAccountModal
      onClose={() => {}}
      onConnect={async () => {}}
      onOpenSettings={onOpenSettings}
    />,
  );
  return onOpenSettings;
}

describe("AddAccountModal: aviso por provedor", () => {
  it("Dropbox mostra o aviso do limite e 'Como contornar' leva à seção do Dropbox", () => {
    const onOpenSettings = abrir();
    fireEvent.click(screen.getByRole("button", { name: /Dropbox/ }));
    expect(screen.getByText(/500 contas/)).toBeInTheDocument();
    expect(screen.getByText(/Ajustes → Avançado/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Como contornar" }));
    expect(onOpenSettings).toHaveBeenCalledWith("settings-dropbox-oauth");
  });

  it("Google continua levando à seção do Google", () => {
    const onOpenSettings = abrir();
    fireEvent.click(screen.getByRole("button", { name: "Como contornar" }));
    expect(onOpenSettings).toHaveBeenCalledWith("settings-google-oauth");
  });

  it("OneDrive e Nextcloud não mostram aviso de verificação", () => {
    abrir();
    for (const nome of [/OneDrive/, /Nextcloud/]) {
      fireEvent.click(screen.getByRole("button", { name: nome }));
      expect(screen.queryByRole("button", { name: "Como contornar" })).toBeNull();
    }
  });
});

import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Settings as SettingsModel } from "../lib/types";
import { Settings } from "../views/Settings";

const AJUSTES: SettingsModel = {
  theme: "system",
  bandwidthUp: "",
  bandwidthDown: "",
  notifications: true,
  ignoreRules: ["*.tmp"],
  proxy: "",
  docsConversion: false,
  symlinks: false,
  autoRetry: true,
  autoSync: true,
  syncIntervalMin: 5,
  driveClientId: "",
  driveClientSecret: "",
  dropboxClientId: "",
  dropboxClientSecret: "",
  language: "pt",
  closeQuits: false,
  conflictPolicy: "ask",
};

function renderizar(requestedTab?: { tab: "geral" | "sync" | "contas" | "sobre"; nonce: number }) {
  return render(
    <Settings
      settings={AJUSTES}
      theme="system"
      engine={null}
      accounts={[]}
      autostart={false}
      autostartBusy={false}
      requestedTab={requestedTab ?? null}
      onUpdate={vi.fn()}
      onTheme={vi.fn()}
      onAutostart={vi.fn()}
      onAddAccount={vi.fn()}
      notify={vi.fn()}
    />,
  );
}

describe("Ajustes em abas", () => {
  it("mostra só a aba escolhida e troca ao clicar", () => {
    renderizar();
    expect(screen.getByRole("heading", { name: "Aparência e Notificações" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Banda e regras" })).not.toBeInTheDocument();

    const abas: [string, string][] = [
      ["Sincronização", "Banda e regras"],
      ["Contas e Avançado", "Avançado · Google Drive"],
      ["Sobre", "Sobre"],
      ["Geral", "Aplicativo e Sistema"],
    ];
    for (const [aba, titulo] of abas) {
      fireEvent.click(screen.getByRole("tab", { name: aba }));
      expect(screen.getByRole("tab", { name: aba })).toHaveAttribute("aria-selected", "true");
      expect(screen.getByRole("heading", { name: titulo })).toBeInTheDocument();
    }
  });

  it("navega entre as abas pelo teclado", () => {
    renderizar();
    const geral = screen.getByRole("tab", { name: "Geral" });
    expect(geral).toHaveAttribute("tabindex", "0");
    expect(screen.getByRole("tab", { name: "Sobre" })).toHaveAttribute("tabindex", "-1");
    expect(screen.getByRole("tabpanel")).toHaveAttribute("aria-labelledby", "aba-geral");

    fireEvent.keyDown(geral, { key: "ArrowRight" });
    expect(screen.getByRole("tab", { name: "Sincronização" })).toHaveFocus();
    expect(screen.getByRole("heading", { name: "Banda e regras" })).toBeInTheDocument();

    fireEvent.keyDown(screen.getByRole("tab", { name: "Sincronização" }), { key: "End" });
    expect(screen.getByRole("tab", { name: "Sobre" })).toHaveAttribute("aria-selected", "true");

    fireEvent.keyDown(screen.getByRole("tab", { name: "Sobre" }), { key: "ArrowRight" });
    expect(screen.getByRole("tab", { name: "Geral" })).toHaveFocus();
  });

  it("abre direto na aba pedida (atalho do modal de nova conta)", () => {
    renderizar({ tab: "contas", nonce: 1 });
    expect(screen.getByRole("heading", { name: "Avançado · Google Drive" })).toBeInTheDocument();
  });

  it("lista as regras de ignorar na aba Sincronização", () => {
    renderizar({ tab: "sync", nonce: 1 });
    expect(screen.getByText("*.tmp")).toBeInTheDocument();
  });

  it("salva o app próprio do Dropbox só com o par inteiro e sem espaços", () => {
    const onUpdate = vi.fn();
    const notify = vi.fn();
    render(
      <Settings
        settings={AJUSTES}
        theme="system"
        engine={null}
        accounts={[]}
        autostart={false}
        autostartBusy={false}
        requestedTab={{ tab: "contas", nonce: 1 }}
        onUpdate={onUpdate}
        onTheme={vi.fn()}
        onAutostart={vi.fn()}
        onAddAccount={vi.fn()}
        notify={notify}
      />,
    );
    expect(screen.getByRole("heading", { name: "Avançado · Dropbox" })).toBeInTheDocument();
    const salvar = screen.getByRole("button", { name: "Salvar app do Dropbox" });

    // Só a app key: recusa, nada é salvo.
    fireEvent.change(screen.getByLabelText("App key"), { target: { value: "minha_chave" } });
    fireEvent.click(salvar);
    expect(onUpdate).not.toHaveBeenCalled();
    expect(notify).toHaveBeenLastCalledWith(expect.stringContaining("juntos"), "error");

    // Rótulo colado junto do valor: recusa.
    fireEvent.change(screen.getByLabelText("App secret"), {
      target: { value: "App secret meu_segredo" },
    });
    fireEvent.click(salvar);
    expect(onUpdate).not.toHaveBeenCalled();

    // Par certo (com espaço só nas pontas): salva aparado.
    fireEvent.change(screen.getByLabelText("App secret"), { target: { value: " meu_segredo " } });
    fireEvent.click(salvar);
    expect(onUpdate).toHaveBeenCalledWith({
      dropboxClientId: "minha_chave",
      dropboxClientSecret: "meu_segredo",
    });
  });
});

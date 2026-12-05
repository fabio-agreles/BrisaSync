import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Settings as SettingsModel, UpdateInfo } from "../lib/types";
import { api } from "../lib/bridge";
import { Settings } from "../views/Settings";

const AJUSTES: SettingsModel = {
  theme: "system",
  bandwidthUp: "",
  bandwidthDown: "",
  notifications: true,
  ignoreRules: ["*.tmp"],
  proxy: "",
  autoRetry: true,
  autoSync: true,
  syncIntervalMin: 5,
  driveClientId: "",
  driveClientSecret: "",
  driveSecretSalvo: false,
  dropboxClientId: "",
  dropboxClientSecret: "",
  dropboxSecretSalvo: false,
  language: "pt",
  closeQuits: false,
  conflictPolicy: "ask",
  checkUpdates: true,
};

function renderizar(
  requestedTab?: { tab: "geral" | "sync" | "contas" | "sobre"; nonce: number },
  extra: { atualizacao?: UpdateInfo | null; onUpdate?: () => void } = {},
) {
  return render(
    <Settings
      settings={AJUSTES}
      theme="system"
      engine={null}
      accounts={[]}
      autostart={false}
      autostartBusy={false}
      requestedTab={requestedTab ?? null}
      atualizacao={extra.atualizacao ?? null}
      onAtualizacao={vi.fn()}
      onUpdate={extra.onUpdate ?? vi.fn()}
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
        atualizacao={null}
        onAtualizacao={vi.fn()}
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
      dropboxSecretSalvo: true,
    });
  });

  it("mostra a versão nova já achada pela procura automática e desliga a procura", () => {
    const onUpdate = vi.fn();
    renderizar(
      { tab: "sobre", nonce: 1 },
      {
        atualizacao: { version: "1.2.0-beta.7", url: "https://github.com/x", assetUrl: null, assetName: null },
        onUpdate,
      },
    );
    expect(screen.getByText("A versão 1.2.0-beta.7 já está publicada.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Baixar" })).toBeInTheDocument();

    const chave = screen.getByRole("switch", { name: "Procurar atualizações sozinho" });
    expect(chave).toHaveAttribute("aria-checked", "true");
    fireEvent.click(chave);
    expect(onUpdate).toHaveBeenCalledWith({ checkUpdates: false });
  });
});

function renderizarContas(
  ajustes: SettingsModel,
  onUpdate: (patch: Partial<SettingsModel>) => Promise<boolean>,
  notify = vi.fn(),
) {
  render(
    <Settings
      settings={ajustes}
      theme="system"
      engine={null}
      accounts={[]}
      autostart={false}
      autostartBusy={false}
      requestedTab={{ tab: "contas", nonce: 1 }}
      atualizacao={null}
      onAtualizacao={vi.fn()}
      onUpdate={onUpdate}
      onTheme={vi.fn()}
      onAutostart={vi.fn()}
      onAddAccount={vi.fn()}
      notify={notify}
    />,
  );
  return notify;
}

const COM_GOOGLE: SettingsModel = {
  ...AJUSTES,
  driveClientId: "123-abc.apps.googleusercontent.com",
  driveSecretSalvo: true,
};

describe("Ajustes: toast só depois do salvamento confirmado", () => {
  it("proxy: onUpdate falso não mostra toast verde", async () => {
    const onUpdate = vi.fn().mockResolvedValue(false);
    const notify = vi.fn();
    render(
      <Settings
        settings={AJUSTES}
        theme="system"
        engine={null}
        accounts={[]}
        autostart={false}
        autostartBusy={false}
        requestedTab={{ tab: "sync", nonce: 1 }}
        atualizacao={null}
        onAtualizacao={vi.fn()}
        onUpdate={onUpdate}
        onTheme={vi.fn()}
        onAutostart={vi.fn()}
        onAddAccount={vi.fn()}
        notify={notify}
      />,
    );
    fireEvent.change(screen.getByRole("textbox", { name: "Proxy" }), {
      target: { value: "proxy.empresa:3128" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Salvar proxy" }));
    await waitFor(() => expect(onUpdate).toHaveBeenCalled());
    expect(notify).not.toHaveBeenCalledWith(expect.anything(), "ok");
  });

  it("credenciais do Google: onUpdate falso não mostra toast verde", async () => {
    const onUpdate = vi.fn().mockResolvedValue(false);
    const notify = renderizarContas(COM_GOOGLE, onUpdate);
    fireEvent.click(screen.getByRole("button", { name: "Salvar credenciais" }));
    await waitFor(() => expect(onUpdate).toHaveBeenCalled());
    expect(notify).not.toHaveBeenCalledWith(expect.anything(), "ok");
  });

  it("Dropbox: onUpdate falso não mostra toast verde", async () => {
    const onUpdate = vi.fn().mockResolvedValue(false);
    const notify = renderizarContas(AJUSTES, onUpdate);
    fireEvent.change(screen.getByLabelText("App key"), { target: { value: "chave" } });
    fireEvent.change(screen.getByLabelText("App secret"), { target: { value: "segredo" } });
    fireEvent.click(screen.getByRole("button", { name: "Salvar app do Dropbox" }));
    await waitFor(() => expect(onUpdate).toHaveBeenCalled());
    expect(notify).not.toHaveBeenCalledWith(expect.anything(), "ok");
  });

  it("apagar credenciais do Google manda id e segredo vazios com flag falsa e relê o projeto em vigor", async () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    const oauthInfo = vi.spyOn(api, "oauthInfo").mockResolvedValue({
      fonte: "brisasync",
      clientId: "embutido.apps.googleusercontent.com",
      dropboxFonte: "rclone",
      dropboxClientId: null,
    } as never);
    const notify = renderizarContas(COM_GOOGLE, onUpdate);
    fireEvent.click(screen.getByRole("button", { name: "Apagar credenciais" }));
    expect(onUpdate).toHaveBeenCalledWith({
      driveClientId: "",
      driveClientSecret: "",
      driveSecretSalvo: false,
    });
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(expect.stringContaining("projeto do BrisaSync"), "ok"),
    );
    expect(oauthInfo).toHaveBeenCalled();
    expect(notify).not.toHaveBeenCalledWith(expect.stringContaining("projeto do rclone"), "ok");
  });
});

describe("Ajustes: segredo OAuth salvo", () => {
  it("campo vazio + flag mostra o marcador 'salvo' e salvar só o id mantém o segredo", async () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    renderizarContas(COM_GOOGLE, onUpdate);
    const campo = screen.getByLabelText("client_secret");
    expect(campo).toHaveValue("");
    expect(campo).toHaveAttribute("placeholder", "•••••••• (salvo)");
    fireEvent.click(screen.getByRole("button", { name: "Salvar credenciais" }));
    expect(onUpdate).toHaveBeenCalledWith({
      driveClientId: "123-abc.apps.googleusercontent.com",
      driveClientSecret: "",
      driveSecretSalvo: true,
    });
  });

  it("Dropbox salvo mostra o marcador e mantém o segredo ao salvar só a chave", () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    renderizarContas(
      { ...AJUSTES, dropboxClientId: "chave", dropboxSecretSalvo: true },
      onUpdate,
    );
    const campo = screen.getByLabelText("App secret");
    expect(campo).toHaveAttribute("placeholder", "•••••••• (salvo)");
    fireEvent.click(screen.getByRole("button", { name: "Salvar app do Dropbox" }));
    expect(onUpdate).toHaveBeenCalledWith({
      dropboxClientId: "chave",
      dropboxClientSecret: "",
      dropboxSecretSalvo: true,
    });
  });
});

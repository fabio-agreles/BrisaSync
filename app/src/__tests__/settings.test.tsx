import "@testing-library/jest-dom/vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { MudancaNosAjustes, Settings as SettingsModel, UpdateInfo } from "../lib/types";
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
  maxExclusoes: 500,
  janelaInicio: null,
  janelaFim: null,
  pausarNaBateria: null,
  pausarEmRedeLimitada: false,
};

function renderizar(
  requestedTab?: { tab: "geral" | "sync" | "contas" | "sobre"; nonce: number },
  extra: { atualizacao?: UpdateInfo | null; onUpdate?: () => Promise<boolean> } = {},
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
      onUpdate={extra.onUpdate ?? vi.fn().mockResolvedValue(true)}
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
    expect(screen.queryByRole("heading", { name: "Regras de ignorar" })).not.toBeInTheDocument();

    const abas: [string, string][] = [
      ["Sincronização", "Regras de ignorar"],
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
    expect(screen.getByRole("heading", { name: "Regras de ignorar" })).toBeInTheDocument();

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

  it("escolhe quantas exclusões param a sincronização", () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    renderizar({ tab: "sync", nonce: 1 }, { onUpdate });
    const limite = screen.getByRole("combobox", { name: "Limite de exclusões de uma vez" });
    expect(limite).toHaveValue("500");
    expect(screen.getByRole("option", { name: "Só se passar da metade" })).toHaveValue("0");
    fireEvent.change(limite, { target: { value: "100" } });
    expect(onUpdate).toHaveBeenCalledWith({ maxExclusoes: 100 });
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

  it("instalação por pacote mostra o comando e não oferece Atualizar agora", () => {
    renderizar(
      { tab: "sobre", nonce: 1 },
      {
        atualizacao: {
          version: "1.2.0-rc.4",
          url: "https://github.com/x",
          assetUrl: null,
          assetName: null,
          comando: "cd /tmp && curl -fL -o c.zst https://github.com/x/c.zst && sudo pacman -U ./c.zst",
        },
      },
    );
    expect(screen.getByText("cd /tmp && curl -fL -o c.zst https://github.com/x/c.zst && sudo pacman -U ./c.zst")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copiar comando" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Atualizar agora" })).toBeNull();
  });
});

/// A aba Contas lê `oauthInfo` ao montar. A resposta chega sem atraso e o
/// `act` vazio deixa o estado assentar antes do teste seguir, sem avisos de
/// atualização fora de `act(...)`.
async function renderizarContas(
  ajustes: SettingsModel,
  onUpdate: (mudanca: MudancaNosAjustes) => Promise<boolean>,
  notify = vi.fn(),
) {
  if (!vi.isMockFunction(api.oauthInfo)) {
    vi.spyOn(api, "oauthInfo").mockResolvedValue({ fonte: "rclone" } as never);
  }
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
  await act(async () => {});
  return notify;
}

const COM_GOOGLE: SettingsModel = {
  ...AJUSTES,
  driveClientId: "123-abc.apps.googleusercontent.com",
  driveSecretSalvo: true,
};

afterEach(() => {
  vi.restoreAllMocks();
});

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
    const notify = await renderizarContas(COM_GOOGLE, onUpdate);
    fireEvent.click(screen.getByRole("button", { name: "Salvar credenciais" }));
    await waitFor(() => expect(onUpdate).toHaveBeenCalled());
    expect(notify).not.toHaveBeenCalledWith(expect.anything(), "ok");
  });

  it("Dropbox: onUpdate falso não mostra toast verde", async () => {
    const onUpdate = vi.fn().mockResolvedValue(false);
    const notify = await renderizarContas(AJUSTES, onUpdate);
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
    const notify = await renderizarContas(COM_GOOGLE, onUpdate);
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
    expect(notify).not.toHaveBeenCalledWith(expect.stringContaining("projeto compartilhado"), "ok");
  });
});

describe("Ajustes: segredo OAuth salvo", () => {
  it("campo vazio + flag mostra o marcador 'salvo' e salvar só o id mantém o segredo", async () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    const notify = await renderizarContas(COM_GOOGLE, onUpdate);
    const campo = screen.getByLabelText("client_secret");
    expect(campo).toHaveValue("");
    expect(campo).toHaveAttribute("placeholder", "•••••••• (salvo)");
    fireEvent.click(screen.getByRole("button", { name: "Salvar credenciais" }));
    expect(onUpdate).toHaveBeenCalledWith({
      driveClientId: "123-abc.apps.googleusercontent.com",
      driveClientSecret: "",
      driveSecretSalvo: true,
    });
    await waitFor(() => expect(notify).toHaveBeenCalledWith(expect.any(String), "ok"));
  });

  it("Dropbox salvo mostra o marcador e mantém o segredo ao salvar só a chave", async () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    const notify = await renderizarContas(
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
    await waitFor(() => expect(notify).toHaveBeenCalledWith(expect.any(String), "ok"));
  });
});

describe("Ajustes: apagar só pelo botão próprio", () => {
  it("Google: id em branco com segredo salvo + Salvar dá erro e não altera nada", async () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    const notify = await renderizarContas(COM_GOOGLE, onUpdate);
    fireEvent.change(screen.getByLabelText("client_id"), { target: { value: "" } });
    fireEvent.click(screen.getByRole("button", { name: "Salvar credenciais" }));
    expect(onUpdate).not.toHaveBeenCalled();
    expect(notify).toHaveBeenCalledWith(expect.stringContaining("Apagar credenciais"), "error");
  });

  it("Dropbox: chave em branco com segredo salvo + Salvar dá erro e não altera nada", async () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    const notify = await renderizarContas(
      { ...AJUSTES, dropboxClientId: "chave", dropboxSecretSalvo: true },
      onUpdate,
    );
    fireEvent.change(screen.getByLabelText("App key"), { target: { value: "" } });
    fireEvent.click(screen.getByRole("button", { name: "Salvar app do Dropbox" }));
    expect(onUpdate).not.toHaveBeenCalled();
    expect(notify).toHaveBeenCalledWith(expect.stringContaining("Apagar credenciais"), "error");
  });

  it("Dropbox: 'Apagar credenciais' não aparece sem nada salvo", async () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    await renderizarContas(AJUSTES, onUpdate);
    expect(screen.queryAllByRole("button", { name: "Apagar credenciais" })).toHaveLength(0);
  });

  it("Dropbox salvo: apagar manda vazio + flag falsa e limpa a chave só após true", async () => {
    let resolver: (ok: boolean) => void = () => {};
    const onUpdate = vi.fn().mockImplementation(() => new Promise((r) => (resolver = r)));
    await renderizarContas({ ...AJUSTES, dropboxClientId: "chave", dropboxSecretSalvo: true }, onUpdate);
    fireEvent.click(screen.getByRole("button", { name: "Apagar credenciais" }));
    expect(onUpdate).toHaveBeenCalledWith({
      dropboxClientId: "",
      dropboxClientSecret: "",
      dropboxSecretSalvo: false,
    });
    expect(screen.getByLabelText("App key")).toHaveValue("chave");
    resolver(true);
    await waitFor(() => expect(screen.getByLabelText("App key")).toHaveValue(""));
  });

  it("Google: apagar com falha mantém o id nos campos", async () => {
    const onUpdate = vi.fn().mockResolvedValue(false);
    await renderizarContas(COM_GOOGLE, onUpdate);
    fireEvent.click(screen.getByRole("button", { name: "Apagar credenciais" }));
    await waitFor(() => expect(onUpdate).toHaveBeenCalled());
    expect(screen.getByLabelText("client_id")).toHaveValue("123-abc.apps.googleusercontent.com");
  });

  it("Google: apagar com sucesso limpa o id", async () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    vi.spyOn(api, "oauthInfo").mockResolvedValue({ fonte: "rclone" } as never);
    await renderizarContas(COM_GOOGLE, onUpdate);
    fireEvent.click(screen.getByRole("button", { name: "Apagar credenciais" }));
    await waitFor(() => expect(screen.getByLabelText("client_id")).toHaveValue(""));
  });

  it("depois de salvar, o segredo digitado some do campo (aparece '(salvo)')", async () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    await renderizarContas(COM_GOOGLE, onUpdate);
    const campo = screen.getByLabelText("client_secret");
    fireEvent.change(campo, { target: { value: "GOCSPX-novo" } });
    fireEvent.click(screen.getByRole("button", { name: "Salvar credenciais" }));
    await waitFor(() => expect(campo).toHaveValue(""));
    expect(campo).toHaveAttribute("placeholder", "•••••••• (salvo)");
  });

  it("depois de salvar, o app secret do Dropbox também some do campo", async () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    await renderizarContas(AJUSTES, onUpdate);
    fireEvent.change(screen.getByLabelText("App key"), { target: { value: "chave" } });
    fireEvent.change(screen.getByLabelText("App secret"), { target: { value: "segredo" } });
    fireEvent.click(screen.getByRole("button", { name: "Salvar app do Dropbox" }));
    await waitFor(() => expect(screen.getByLabelText("App secret")).toHaveValue(""));
  });
});

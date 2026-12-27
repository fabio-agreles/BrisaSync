import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { Activity } from "../views/Activity";
import { definirIdioma } from "../lib/i18n";
import { api } from "../lib/bridge";
import { AddFolderModal } from "../components/AddFolderModal";
import { Conflicts } from "../views/Conflicts";
import { Trash } from "../views/Trash";
import { Dashboard } from "../views/Dashboard";
import type { Account, ActivityEntry, Profile, Snapshot } from "../lib/types";

describe("UI smoke tests", () => {
  it("filters Activity entries by search query", () => {
    const entries: ActivityEntry[] = [
      {
        id: "1",
        kind: "upload",
        title: "Relatório enviado",
        detail: "Pasta Trabalho",
        at: Date.now(),
        profile: null,
        files: [{ name: "relatorio-2026.pdf", action: "sent" }],
      },
      {
        id: "2",
        kind: "download",
        title: "Foto baixada",
        detail: "Pasta Pessoal",
        at: Date.now(),
        profile: null,
        files: [{ name: "ferias.jpg", action: "received" }],
      },
    ];

    render(<Activity entries={entries} onClear={vi.fn().mockResolvedValue(undefined)} />);
    expect(screen.getByText("Relatório enviado")).toBeInTheDocument();
    expect(screen.getByText("Foto baixada")).toBeInTheDocument();

    const search = screen.getByPlaceholderText("Buscar na atividade...");
    fireEvent.change(search, { target: { value: "ferias" } });

    expect(screen.queryByText("Relatório enviado")).not.toBeInTheDocument();
    expect(screen.getByText("Foto baixada")).toBeInTheDocument();
  });

  it("expands Activity file lists progressively", () => {
    const files = Array.from({ length: 12 }, (_, index) => ({
      name: `arquivo-${index + 1}.txt`,
      action: "sent" as const,
    }));
    const entries: ActivityEntry[] = [
      {
        id: "1",
        kind: "sync",
        title: "Sincronização concluída",
        detail: "Pasta Trabalho",
        at: Date.now(),
        profile: null,
        files,
      },
    ];

    render(<Activity entries={entries} onClear={vi.fn().mockResolvedValue(undefined)} />);
    fireEvent.click(screen.getByText("Sincronização concluída").closest("button")!);

    expect(screen.getByText("arquivo-8.txt")).toBeInTheDocument();
    expect(screen.queryByText("arquivo-9.txt")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "+4 mostrar mais" }));

    expect(screen.getByText("arquivo-9.txt")).toBeInTheDocument();
    expect(screen.getByText("arquivo-12.txt")).toBeInTheDocument();
  });

  it("keeps Activity file lists outside the row toggle and accessible by keyboard", () => {
    const files = Array.from({ length: 10 }, (_, index) => ({
      name: `arquivo-${index + 1}.txt`,
      action: "sent" as const,
    }));
    const entries: ActivityEntry[] = [
      {
        id: "1",
        kind: "sync",
        title: "Sincronização concluída",
        detail: "Pasta Trabalho",
        at: Date.now(),
        profile: null,
        files,
      },
    ];

    render(<Activity entries={entries} onClear={vi.fn().mockResolvedValue(undefined)} />);
    const linha = screen.getByText("Sincronização concluída").closest("button")!;
    fireEvent.click(linha);
    expect(linha).toHaveAttribute("aria-expanded", "true");

    // Nenhum controle dentro de outro: o "mostrar mais" e os nomes ficam fora do botão da linha.
    const mais = screen.getByRole("button", { name: "+2 mostrar mais" });
    expect(linha.contains(mais)).toBe(false);
    expect(linha.contains(screen.getByText("arquivo-1.txt"))).toBe(false);
    expect(document.getElementById(linha.getAttribute("aria-controls")!)).toContainElement(mais);

    // Clicar num nome ou no "mostrar mais" não fecha a linha.
    fireEvent.click(screen.getByText("arquivo-1.txt"));
    fireEvent.click(mais);
    expect(linha).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText("arquivo-10.txt")).toBeInTheDocument();

    fireEvent.click(linha);
    expect(linha).toHaveAttribute("aria-expanded", "false");
  });

  it("finds Activity entries by the translated title when the app is in English", () => {
    const entries: ActivityEntry[] = [
      {
        id: "1",
        kind: "sync",
        title: "Sincronização concluída",
        detail: "Pasta Trabalho",
        at: Date.now(),
        profile: null,
      },
    ];
    act(() => definirIdioma("en"));
    try {
      render(<Activity entries={entries} onClear={vi.fn().mockResolvedValue(undefined)} />);
      fireEvent.change(screen.getByRole("searchbox"), { target: { value: "sync finished" } });
      expect(screen.getByText("Sync finished")).toBeInTheDocument();
      fireEvent.change(screen.getByRole("searchbox"), { target: { value: "sincronização" } });
      expect(screen.getByText("Sync finished")).toBeInTheDocument();
    } finally {
      act(() => definirIdioma("pt"));
    }
  });

  it("shows the real Activity totals when the engine kept only part of the names", () => {
    const files = Array.from({ length: 80 }, (_, index) => ({
      name: `arquivo-${index + 1}.txt`,
      action: "sent" as const,
    }));
    const entries: ActivityEntry[] = [
      {
        id: "1",
        kind: "sync",
        title: "Sincronização concluída",
        detail: "Pasta Trabalho",
        at: Date.now(),
        profile: null,
        files,
        filesOmitted: { sent: 420 },
      },
    ];

    render(<Activity entries={entries} onClear={vi.fn().mockResolvedValue(undefined)} />);
    expect(screen.getByText("500 enviados")).toBeInTheDocument();
    fireEvent.click(screen.getByText("Sincronização concluída").closest("button")!);
    expect(screen.queryByText("e mais 420 não listados")).not.toBeInTheDocument();
    for (let i = 0; i < 9; i += 1) {
      fireEvent.click(screen.getByRole("button", { name: /mostrar mais/ }));
    }
    expect(screen.getByText("arquivo-80.txt")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /mostrar mais/ })).not.toBeInTheDocument();
    expect(screen.getByText("e mais 420 não listados")).toBeInTheDocument();
  });

  it("filters Activity by account and counts syncs in Uploads and Downloads", () => {
    const accounts: Account[] = [
      { name: "Pessoa", provider: "drive", label: "Google Drive", clientOrigem: "usuario" },
      { name: "Teste1", provider: "drive", label: "Google Drive", clientOrigem: "usuario" },
    ];
    const pasta = (id: string, account: string) =>
      ({ id, account, remotePath: "", localPath: `/home/ana/${id}` }) as Profile;
    const profiles = [pasta("p1", "Pessoa"), pasta("p2", "Teste1")];
    const entries: ActivityEntry[] = [
      {
        id: "1",
        kind: "sync",
        title: "Sincronização concluída",
        detail: "Teste1 está em dia",
        at: Date.now(),
        profile: "p2",
        files: [{ name: "a.txt", action: "sent" }],
        filesOmitted: { sent: 844 },
      },
      {
        id: "2",
        kind: "sync",
        title: "Sincronização concluída",
        detail: "Pessoa está em dia",
        at: Date.now() - 1000,
        profile: "p1",
        files: [{ name: "b.png", action: "received" }],
      },
      {
        id: "3",
        kind: "account",
        title: "Conta conectada",
        detail: "Google Drive · Teste1",
        at: Date.now() - 2000,
        profile: null,
      },
    ];

    const { container } = render(
      <Activity
        entries={entries}
        onClear={vi.fn().mockResolvedValue(undefined)}
        accounts={accounts}
        profiles={profiles}
      />,
    );
    // Envios e Downloads contam as sincronizações que enviaram ou baixaram.
    expect(screen.getByRole("button", { name: /^Envios\s*1$/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Downloads\s*1$/ })).toBeInTheDocument();
    // Com todas as contas, cada registro diz de qual conta é.
    expect([...container.querySelectorAll(".feed-conta")].map((el) => el.textContent)).toEqual([
      "Teste1",
      "Pessoa",
      "Teste1",
    ]);

    fireEvent.click(screen.getByRole("button", { name: /^Envios\s*1$/ }));
    expect(screen.getByText("Teste1 está em dia")).toBeInTheDocument();
    expect(screen.queryByText("Pessoa está em dia")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /^Tudo$/ }));

    fireEvent.change(screen.getByRole("combobox", { name: "Conta" }), { target: { value: "Pessoa" } });
    expect(screen.getByText("Pessoa está em dia")).toBeInTheDocument();
    // Com uma conta escolhida, o nome dela não se repete em cada registro.
    expect(container.querySelectorAll(".feed-conta")).toHaveLength(0);
    expect(screen.queryByText("Teste1 está em dia")).not.toBeInTheDocument();
    expect(screen.queryByText("Conta conectada")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Envios\s*0$/ })).toBeInTheDocument();

    fireEvent.change(screen.getByRole("combobox", { name: "Conta" }), { target: { value: "Teste1" } });
    expect(screen.getByText("Teste1 está em dia")).toBeInTheDocument();
    expect(screen.getByText("Conta conectada")).toBeInTheDocument();
    expect(screen.queryByText("Pessoa está em dia")).not.toBeInTheDocument();
  });

  it("hides the account selector with a single account", () => {
    render(
      <Activity
        entries={[
          { id: "1", kind: "info", title: "Pasta adicionada", detail: "x", at: Date.now(), profile: null },
        ]}
        onClear={vi.fn().mockResolvedValue(undefined)}
        accounts={[{ name: "Pessoa", provider: "drive", label: "Google Drive", clientOrigem: "usuario" }]}
      />,
    );
    expect(screen.queryByRole("combobox", { name: "Conta" })).not.toBeInTheDocument();
  });

  it("renders fallback UI when ErrorBoundary catches an error", () => {
    const spy = vi.spyOn(console, "error").mockImplementation(() => undefined);
    function Boom(): never {
      throw new Error("falha simulada");
    }

    render(
      <ErrorBoundary>
        <Boom />
      </ErrorBoundary>,
    );

    expect(screen.getByText("Algo deu errado.")).toBeInTheDocument();
    expect(screen.getByText("falha simulada")).toBeInTheDocument();
    spy.mockRestore();
  });
});

const perfil: Profile = {
  id: "p1",
  account: "pessoal",
  remotePath: "Docs",
  localPath: "/tmp/docs",
  enabled: true,
  resyncNeeded: false,
  lastSync: null,
  lastError: null,
  lastBytes: 0,
};

const parado: Snapshot = {
  engineReady: true,
  paused: false,
  running: false,
  speed: 0,
  bytes: 0,
  totalBytes: 0,
  errors: 0,
  transfers: [],
  jobs: 0,
};

function montarDashboard(extra: {
  snapshot?: Partial<Snapshot>;
  profiles?: Profile[];
  usage?: import("../lib/types").AccountUsage[];
  usageErro?: boolean;
  onRefreshUsage?: () => void;
  onPauseFor?: (m: number) => void;
  onOpenFolders?: () => void;
  onSyncAll?: () => void;
}) {
  return render(
    <Dashboard
      snapshot={{ ...parado, ...extra.snapshot }}
      accounts={[{ name: "pessoal", provider: "drive", label: "P", clientOrigem: "brisasync" }]}
      profiles={extra.profiles ?? [perfil]}
      activity={[]}
      usage={extra.usage ?? []}
      usageErro={extra.usageErro}
      emails={{}}
      onRefreshUsage={extra.onRefreshUsage ?? (() => {})}
      onSyncAll={extra.onSyncAll ?? (() => {})}
      onTogglePause={() => {}}
      onPauseFor={extra.onPauseFor ?? (() => {})}
      onAddAccount={() => {}}
      onOpenActivity={() => {}}
      onOpenFolders={extra.onOpenFolders ?? (() => {})}
      onSyncProfile={() => {}}
      onDeleteAccount={async () => {}}
    />,
  );
}

describe("Dashboard: estado geral e armazenamento", () => {
  it("pasta ativa com erro mostra 'Uma pasta com erro'", () => {
    montarDashboard({ profiles: [{ ...perfil, lastError: "falhou" }] });
    expect(screen.getByRole("heading", { name: "Uma pasta com erro" })).toBeInTheDocument();
    expect(screen.queryByText("Tudo em dia")).toBeNull();
  });

  it("erro: o banner usa o tom de erro, não o verde de 'em dia'", () => {
    const { container } = montarDashboard({ profiles: [{ ...perfil, lastError: "falhou" }] });
    const hero = container.querySelector(".hero");
    expect(hero).toHaveClass("error");
    expect(hero).not.toHaveClass("idle");
  });

  it("erro: 'Ver o problema' abre Pastas e 'Sincronizar agora' continua disponível", () => {
    const onOpenFolders = vi.fn();
    const onSyncAll = vi.fn();
    montarDashboard({
      profiles: [{ ...perfil, lastError: "falhou" }],
      onOpenFolders,
      onSyncAll,
    });
    fireEvent.click(screen.getByRole("button", { name: "Ver o problema" }));
    expect(onOpenFolders).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Sincronizar agora" }));
    expect(onSyncAll).toHaveBeenCalledTimes(1);
  });

  it("sem erro e já sincronizada: banner 'idle' e nenhum botão 'Ver o problema'", () => {
    const { container } = montarDashboard({ profiles: [{ ...perfil, lastSync: 1 }] });
    expect(container.querySelector(".hero")).toHaveClass("idle");
    expect(screen.queryByRole("button", { name: "Ver o problema" })).toBeNull();
  });

  it("pasta que nunca sincronizou: banner neutro 'Aguardando a primeira sincronização'", () => {
    const { container } = montarDashboard({});
    expect(container.querySelector(".hero")).not.toHaveClass("idle");
    expect(screen.getByRole("heading", { name: "Aguardando a primeira sincronização" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Tudo em dia" })).toBeNull();
  });

  it("sem pastas: 'Nenhuma pasta ainda' em vez de 'Tudo em dia'", () => {
    montarDashboard({ profiles: [] });
    expect(screen.getByRole("heading", { name: "Nenhuma pasta ainda" })).toBeInTheDocument();
  });

  it("rodando sem total conhecido: barra indeterminada, sem '0%'", () => {
    montarDashboard({ snapshot: { running: true, jobs: 1, bytes: 0, totalBytes: 0 } });
    const barra = screen.getByRole("progressbar");
    expect(barra).not.toHaveAttribute("aria-valuenow");
    expect(barra).toHaveClass("indeterminate");
    expect(screen.getAllByText("Calculando o total…").length).toBeGreaterThan(0);
    expect(screen.queryByText("0%")).toBeNull();
  });

  it("rodando com total conhecido: porcentagem real na barra", () => {
    montarDashboard({ snapshot: { running: true, jobs: 1, bytes: 50, totalBytes: 200 } });
    const barra = screen.getByRole("progressbar");
    expect(barra).toHaveAttribute("aria-valuenow", "25");
    expect(screen.getByText("25%")).toBeInTheDocument();
  });

  it("rodada em preparo (runningProfiles) mostra 'Sincronizando agora'", () => {
    montarDashboard({ snapshot: { runningProfiles: ["p1"] } });
    expect(screen.getByRole("heading", { name: "Sincronizando agora" })).toBeInTheDocument();
  });

  it("usageErro sem dados mostra a mensagem e 'Tentar de novo'", () => {
    const onRefreshUsage = vi.fn();
    montarDashboard({ usageErro: true, onRefreshUsage });
    expect(screen.getByText("Não foi possível ler a cota.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(onRefreshUsage).toHaveBeenCalled();
    expect(screen.queryByText("Lendo a cota…")).toBeNull();
  });
});

describe("Dashboard: menu 'Pausar por…'", () => {
  it("fecha com Escape e com clique fora", () => {
    montarDashboard({});
    const abrir = () => fireEvent.click(screen.getByRole("button", { name: "Pausar por tempo" }));
    abrir();
    expect(screen.getByRole("menu")).toBeInTheDocument();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();

    abrir();
    expect(screen.getByRole("menu")).toBeInTheDocument();
    fireEvent.mouseDown(document.body);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("teclado: aria-haspopup, foco no 1º item, setas, Esc devolve o foco", () => {
    montarDashboard({});
    const gatilho = screen.getByRole("button", { name: "Pausar por tempo" });
    expect(gatilho).toHaveAttribute("aria-haspopup", "menu");
    fireEvent.click(gatilho);
    const itens = screen.getAllByRole("menuitem");
    expect(itens).toHaveLength(3);
    expect(document.activeElement).toBe(itens[0]);
    fireEvent.keyDown(itens[0], { key: "End" });
    expect(document.activeElement).toBe(itens[2]);
    fireEvent.keyDown(itens[2], { key: "ArrowDown" });
    expect(document.activeElement).toBe(itens[0]);
    fireEvent.keyDown(itens[0], { key: "Escape" });
    expect(document.activeElement).toBe(gatilho);
  });

  it("escolher '15 min' pausa por 15 e fecha", () => {
    const onPauseFor = vi.fn();
    montarDashboard({ onPauseFor });
    fireEvent.click(screen.getByRole("button", { name: "Pausar por tempo" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "15 min" }));
    expect(onPauseFor).toHaveBeenCalledWith(15);
    expect(screen.queryByRole("menu")).toBeNull();
  });
});

describe("Dashboard: remover conta", () => {
  it("avisa que a conexão também está no rclone.conf compartilhado", () => {
    montarDashboard({ profiles: [] });
    fireEvent.click(screen.getByRole("button", { name: "Remover a conta pessoal" }));
    expect(
      screen.getByText(
        "Esta conexão fica na configuração do rclone deste computador e é compartilhada com ele: programas, scripts ou montagens que usem “pessoal” também deixam de funcionar.",
      ),
    ).toBeInTheDocument();
  });
});

describe("Sidebar: closeQuits", () => {
  const props = {
    view: "dashboard" as const,
    onNavigate: () => {},
    folderCount: 0,
    conflictCount: 0,
    trashCount: 0,
    updateAvailable: false,
    engine: null,
  };

  it("com closeQuits diz que fechar a janela encerra o app", async () => {
    vi.resetModules();
    vi.doMock("../lib/bridge", async (original) => ({
      ...(await original<typeof import("../lib/bridge")>()),
      isDesktop: true,
    }));
    const { Sidebar: SidebarDesktop } = await import("../components/Sidebar");
    render(<SidebarDesktop {...props} closeQuits />);
    expect(screen.getByText("Fechar a janela encerra o app.")).toBeInTheDocument();
    expect(screen.queryByText("Fechar a janela não interrompe as pastas.")).toBeNull();
    vi.doUnmock("../lib/bridge");
  });

  it("sem closeQuits continua dizendo que fica na bandeja", async () => {
    vi.resetModules();
    vi.doMock("../lib/bridge", async (original) => ({
      ...(await original<typeof import("../lib/bridge")>()),
      isDesktop: true,
    }));
    const { Sidebar: SidebarDesktop } = await import("../components/Sidebar");
    render(<SidebarDesktop {...props} closeQuits={false} />);
    expect(screen.getByText("Fechar a janela não interrompe as pastas.")).toBeInTheDocument();
    vi.doUnmock("../lib/bridge");
  });
});

describe("Conflitos: lixeira e textos", () => {
  const conflito = {
    id: "c1",
    folder: "Docs",
    localFolder: "/tmp/docs",
    baseName: "a.txt",
    path1: "/tmp/docs/a.txt..path1",
    path2: "/tmp/docs/a.txt..path2",
    path1Size: 1,
    path2Size: 1,
    path1Modified: null,
    path2Modified: null,
  };
  const item = { id: "t1", name: "velho.txt", relativePath: "x", size: 1, deletedAt: Date.now() };

  it("Esvaziar lixeira pede confirmação; cancelar não chama emptyTrash", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValue([item] as never);
    const vazia = vi.spyOn(api, "emptyTrash").mockResolvedValue(undefined);
    render(<Trash notify={vi.fn()} onCountChange={vi.fn()} />);
    fireEvent.click(await screen.findByRole("button", { name: "Esvaziar lixeira" }));
    expect(vazia).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(vazia).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Esvaziar lixeira" }));
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar" }));
    await waitFor(() => expect(vazia).toHaveBeenCalledTimes(1));
  });

  it("pasta_sincronizando vira aviso informativo e recarrega a lixeira", async () => {
    const lista = vi.spyOn(api, "listTrash").mockResolvedValue([item] as never);
    vi.spyOn(api, "emptyTrash").mockRejectedValue({ code: "pasta_sincronizando", message: "x" });
    const notify = vi.fn();
    render(<Trash notify={notify} onCountChange={vi.fn()} />);
    fireEvent.click(await screen.findByRole("button", { name: "Esvaziar lixeira" }));
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar" }));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        "Algumas pastas estão sincronizando; a lixeira delas fica para depois.",
        "info",
      ),
    );
    expect(lista.mock.calls.length).toBeGreaterThanOrEqual(2);
  });

  it("resolver conflito avisa a lixeira e o texto fala da lixeira real", async () => {
    vi.spyOn(api, "scanConflicts").mockResolvedValue([conflito]);
    vi.spyOn(api, "resolveConflict").mockResolvedValue([]);
    const aviso = vi.fn();
    render(<Conflicts notify={vi.fn()} onTrashChanged={aviso} />);
    fireEvent.click(await screen.findByRole("button", { name: "Manter deste computador" }));
    expect(screen.getAllByText(/lixeira do provedor/).length).toBeGreaterThan(0);
    expect(screen.queryByText(/conflitos-resolvidos/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Resolver" }));
    await waitFor(() => expect(aviso).toHaveBeenCalledTimes(1));
  });

  it("Conflitos: falha na leitura é anunciada (role=alert)", async () => {
    vi.spyOn(api, "scanConflicts").mockRejectedValue(new Error("falhou a varredura"));
    render(<Conflicts notify={vi.fn()} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("falhou a varredura");
  });

  it("Conflitos não mostra mais a seção da lixeira", async () => {
    vi.spyOn(api, "scanConflicts").mockResolvedValue([]);
    const lista = vi.spyOn(api, "listTrash").mockResolvedValue([item] as never);
    render(<Conflicts notify={vi.fn()} />);
    await screen.findByText("Nenhum conflito");
    expect(screen.queryByText("Lixeira e versões anteriores")).toBeNull();
    expect(lista).not.toHaveBeenCalled();
  });

  it("Lixeira: falha na leitura não vira 'Nenhum arquivo' e oferece tentar de novo", async () => {
    const lista = vi
      .spyOn(api, "listTrash")
      .mockRejectedValueOnce(new Error("disco indisponível"))
      .mockResolvedValue([item] as never);
    const contagem = vi.fn();
    render(<Trash notify={vi.fn()} onCountChange={contagem} />);
    expect(await screen.findByText(/Não foi possível ler a lixeira/)).toBeInTheDocument();
    expect(screen.queryByText("Nenhum arquivo na lixeira.")).toBeNull();
    expect(contagem).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("velho.txt")).toBeInTheDocument();
    expect(screen.queryByText(/Não foi possível ler a lixeira/)).toBeNull();
    expect(lista).toHaveBeenCalledTimes(2);
  });

  it("Lixeira: falha depois de uma leitura boa mantém a lista na tela", async () => {
    vi.spyOn(api, "listTrash")
      .mockResolvedValueOnce([item] as never)
      .mockRejectedValue(new Error("falhou"));
    const { rerender } = render(<Trash notify={vi.fn()} onCountChange={vi.fn()} recarregar={0} />);
    await screen.findByText("velho.txt");
    rerender(<Trash notify={vi.fn()} onCountChange={vi.fn()} recarregar={1} />);
    expect(await screen.findByText(/Não foi possível ler a lixeira/)).toBeInTheDocument();
    expect(screen.getByText("velho.txt")).toBeInTheDocument();
  });

  it("Lixeira: mostra a pasta de origem e a data completa", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValue([
      { ...item, profileId: "p1", deletedAt: new Date(2026, 11, 7, 14, 32).getTime() },
    ] as never);
    render(
      <Trash
        notify={vi.fn()}
        onCountChange={vi.fn()}
        profiles={[{ ...perfil, id: "p1", account: "pessoal", remotePath: "Documentos" }]}
      />,
    );
    const linha = await screen.findByText(/pessoal:Documentos/);
    expect(linha).toHaveTextContent("07/12/2026");
    expect(linha).toHaveTextContent("14:32");
  });

  it("Lixeira: item com mais de 7 dias mostra a data uma vez só", async () => {
    const antigo = new Date(2026, 10, 28, 22, 52).getTime();
    vi.spyOn(api, "listTrash").mockResolvedValue([
      { ...item, deletedAt: Date.now() - 20 * 86_400_000 },
      { ...item, id: "t9", name: "velho2.txt", relativePath: "p/velho2.txt", deletedAt: antigo },
    ] as never);
    render(<Trash notify={vi.fn()} onCountChange={vi.fn()} />);
    await screen.findByText("velho2.txt");
    const linhas = screen.getAllByText(/\d{2}\/\d{2}\/\d{4}/);
    for (const linha of linhas) {
      expect(linha.textContent!.match(/\d{2}\/\d{2}\/\d{4}/g)).toHaveLength(1);
    }
  });

  it("Conflitos: falha na verificação não diz 'Nenhum conflito'", async () => {
    vi.spyOn(api, "scanConflicts").mockRejectedValue(new Error("rclone ausente"));
    render(<Conflicts notify={vi.fn()} />);
    expect(await screen.findByText("Não foi possível verificar os conflitos")).toBeInTheDocument();
    expect(screen.queryByText("Nenhum conflito")).toBeNull();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("restaurar na tela Lixeira atualiza a contagem", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValueOnce([item] as never).mockResolvedValue([]);
    vi.spyOn(api, "restoreTrashItem").mockResolvedValue("/tmp/demonstracao/velho.txt");
    const conta = vi.fn();
    render(<Trash notify={vi.fn()} onCountChange={conta} />);
    fireEvent.click(await screen.findByRole("button", { name: /^Restaurar / }));
    await waitFor(() => expect(conta).toHaveBeenLastCalledWith(0));
    expect(conta).toHaveBeenCalledWith(1);
  });

  it("Manter da nuvem manda a cópia local para 'Lixeira e versões anteriores'", async () => {
    vi.spyOn(api, "scanConflicts").mockResolvedValue([conflito]);
    vi.spyOn(api, "listTrash").mockResolvedValue([]);
    render(<Conflicts notify={vi.fn()} />);
    fireEvent.click(await screen.findByRole("button", { name: "Manter da nuvem" }));
    expect(screen.getAllByText(/Lixeira e versões anteriores/).length).toBeGreaterThan(0);
  });
});

describe("AddFolderModal: trocar a conta", () => {
  it("zera a pasta da nuvem digitada", async () => {
    vi.spyOn(api, "listRemote").mockResolvedValue([]);
    const contas: Account[] = [
      { name: "a", provider: "drive", label: "A", clientOrigem: "brisasync" },
      { name: "b", provider: "drive", label: "B", clientOrigem: "brisasync" },
    ];
    render(
      <AddFolderModal
        accounts={contas}
        onClose={() => {}}
        onCreate={async () => {}}
        notify={() => {}}
      />,
    );
    const campo = screen.getByLabelText("Pasta na nuvem");
    fireEvent.change(campo, { target: { value: "Projetos/X" } });
    expect(campo).toHaveValue("Projetos/X");
    fireEvent.change(screen.getByLabelText("Conta"), { target: { value: "b" } });
    expect(campo).toHaveValue("");
    await waitFor(() => expect(api.listRemote).toHaveBeenCalledWith("b", ""));
  });

  it("erro de autorização na lista vira texto em palavras", async () => {
    vi.spyOn(api, "listRemote").mockRejectedValue(
      "rclone operations/list: error in ListJSON: couldn't list directory: googleapi: Error 401: Request had invalid authentication credentials.",
    );
    render(
      <AddFolderModal
        accounts={[{ name: "a", provider: "drive", label: "A", clientOrigem: "brisasync" }]}
        onClose={() => {}}
        onCreate={async () => {}}
        notify={() => {}}
      />,
    );
    expect(await screen.findByText(/^Autorização expirada\. Remova as pastas/)).toBeInTheDocument();
    expect(screen.queryByText(/googleapi/)).not.toBeInTheDocument();
  });
});

describe("Conflitos: linguagem para leigos", () => {
  const conflito = {
    id: "c1",
    folder: "Docs",
    localFolder: "/tmp/docs",
    baseName: "a.txt",
    path1: "/tmp/docs/a.txt..path1",
    path2: "/tmp/docs/a.txt..path2",
    path1Size: 1,
    path2Size: 1,
    path1Modified: null,
    path2Modified: null,
  };
  it("não mostra bisync nem os sufixos ..path1/..path2 fora dos detalhes técnicos", async () => {
    vi.spyOn(api, "scanConflicts").mockResolvedValue([conflito]);
    const { container } = render(<Conflicts notify={() => {}} onCount={() => {}} onTrashChanged={() => {}} />);
    await screen.findByRole("button", { name: "Manter deste computador" });
    expect(container.textContent).not.toMatch(/bisync/i);
    const visivel = container.cloneNode(true) as HTMLElement;
    visivel.querySelectorAll("details").forEach((d) => d.remove());
    expect(visivel.textContent).not.toMatch(/path1|path2/);
  });

  it("nenhuma das ações é o botão primário (não empurra a escolha)", async () => {
    vi.spyOn(api, "scanConflicts").mockResolvedValue([conflito]);
    const { container } = render(<Conflicts notify={() => {}} onCount={() => {}} onTrashChanged={() => {}} />);
    await screen.findByRole("button", { name: "Manter deste computador" });
    expect(container.querySelectorAll(".conflict-foot .btn.primary")).toHaveLength(0);
  });
});

describe("Dashboard: sem ruído quando está tudo em dia", () => {
  const usoPessoal = { account: "pessoal", label: "P", used: 38_400_000_000, total: 100_000_000_000, error: null, stale: false };

  it("ocioso: sem 'Na fila' e sem velocidade/transferido; 'Pastas ativas' fica", () => {
    montarDashboard({});
    expect(screen.queryByRole("heading", { name: "Na fila" })).toBeNull();
    expect(screen.queryByText("Velocidade")).toBeNull();
    expect(screen.queryByText("Transferido")).toBeNull();
    expect(screen.getByText("Pastas ativas")).toBeInTheDocument();
  });

  it("sincronizando: 'Na fila', velocidade e transferido aparecem", () => {
    montarDashboard({ snapshot: { running: true, jobs: 1 } });
    expect(screen.getByRole("heading", { name: "Na fila" })).toBeInTheDocument();
    expect(screen.getByText("Velocidade")).toBeInTheDocument();
    expect(screen.getByText("Transferido")).toBeInTheDocument();
  });

  it("Contas e Armazenamento viram um cartão só, com a cota dentro da conta", () => {
    montarDashboard({ usage: [usoPessoal] as never });
    expect(screen.queryByRole("heading", { name: "Armazenamento" })).toBeNull();
    expect(screen.getByRole("heading", { name: "Contas" })).toBeInTheDocument();
    expect(screen.getByText("38% usado")).toBeInTheDocument();
  });

  it("cota ilimitada (total nulo, usado conhecido) mostra só o usado, sem 'lendo…'", () => {
    const { container } = montarDashboard({
      usage: [{ ...usoPessoal, total: null, free: null, used: 5 * 1024 ** 3, error: null }] as never,
    });
    expect(screen.queryByText("lendo…")).toBeNull();
    expect(screen.getByText(/usados$/)).toBeInTheDocument();
    expect(screen.queryByText(/% usado/)).toBeNull();
    expect(container.querySelector(".account-quota .progress")).toBeNull();
  });

  it("cota sem números e sem erro mostra 'uso não informado', não 'lendo…'", () => {
    montarDashboard({
      usage: [{ ...usoPessoal, total: null, free: null, used: null, error: null }] as never,
    });
    expect(screen.getByText("uso não informado")).toBeInTheDocument();
    expect(screen.queryByText("lendo…")).toBeNull();
  });

  it("conta em dia mostra só um ponto com a dica 'Conectada'; a exceção ganha texto", () => {
    montarDashboard({});
    expect(screen.getByRole("img", { name: "Conectada" })).toBeInTheDocument();
    expect(screen.queryByText("sem pasta")).toBeNull();
    cleanup();
    montarDashboard({ profiles: [] });
    expect(screen.queryByRole("img", { name: "Conectada" })).toBeNull();
    expect(screen.getByText("sem pasta")).toBeInTheDocument();
  });

  it("pasta com erro marca a conta com 'atenção'", () => {
    montarDashboard({ profiles: [{ ...perfil, lastError: "falhou" }] });
    expect(screen.getByText("atenção")).toBeInTheDocument();
  });
});

describe("Dashboard: plural do banner de erro", () => {
  it("uma pasta com erro: singular; duas: contagem", () => {
    montarDashboard({ profiles: [{ ...perfil, lastError: "falhou" }] });
    expect(screen.getByText("Uma pasta com erro")).toBeInTheDocument();
    cleanup();
    montarDashboard({
      profiles: [
        { ...perfil, id: "a", lastError: "falhou" },
        { ...perfil, id: "b", lastError: "falhou também" },
      ],
    });
    expect(screen.getByText("2 pastas com erro")).toBeInTheDocument();
  });
});

import "@testing-library/jest-dom/vitest";
import { act, fireEvent, render, renderHook, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Profile, Settings, Snapshot } from "../lib/types";

// O bridge inteiro é trocado: os eventos do backend viram `emitir(...)` e cada
// chamada ao motor vira um `vi.fn` que o teste controla.
const handlers = new Map<string, (payload: unknown) => void>();
const api = vi.hoisted(() => ({}) as Record<string, ReturnType<typeof vi.fn>>);

vi.mock("../lib/bridge", () => ({
  api,
  isDesktop: false,
  subscribe: (event: string, handler: (payload: unknown) => void) => {
    handlers.set(event, handler);
    return () => handlers.delete(event);
  },
  errorMessage: (e: unknown) =>
    e instanceof Error ? e.message : ((e as { message?: string })?.message ?? String(e)),
  errorCode: (e: unknown) => (e as { code?: string } | null)?.code,
}));

import App from "../App";
import { useEngineStatus } from "../hooks/useEngineStatus";
import { useProfiles } from "../hooks/useProfiles";

const AJUSTES = {
  theme: "system",
  bandwidthUp: "",
  bandwidthDown: "",
  notifications: false,
  ignoreRules: [],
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
} as Settings;

const SNAP: Snapshot = {
  engineReady: true,
  paused: false,
  running: false,
  speed: 0,
  bytes: 0,
  totalBytes: 0,
  errors: 0,
  transfers: [],
  jobs: 0,
  runningProfiles: [],
};

const perfil = (id: string, extra: Partial<Profile> = {}): Profile => ({
  id,
  account: "pessoal",
  remotePath: `Pasta-${id}`,
  localPath: `/tmp/${id}`,
  enabled: true,
  resyncNeeded: false,
  lastSync: 1,
  lastError: null,
  lastBytes: 0,
  ...extra,
});

function emitir(evento: string, payload: unknown = undefined) {
  act(() => handlers.get(evento)?.(payload));
}

function configurar(profiles: Profile[] = [perfil("p1")], snapshot: Snapshot = SNAP) {
  Object.assign(api, {
    engineStatus: vi.fn().mockResolvedValue({ available: true, version: "1", binary: "r", accounts: 1 }),
    listAccounts: vi.fn().mockResolvedValue([{ name: "pessoal", provider: "drive", label: "P", clientOrigem: "rclone" }]),
    listProfiles: vi.fn().mockResolvedValue(profiles),
    getSettings: vi.fn().mockResolvedValue(AJUSTES),
    saveSettings: vi.fn(async (s: Settings) => s),
    autostartEnabled: vi.fn().mockResolvedValue(false),
    recentActivity: vi.fn().mockResolvedValue([]),
    syncStatus: vi.fn().mockResolvedValue(snapshot),
    scanConflicts: vi.fn().mockResolvedValue([]),
    listTrash: vi.fn().mockResolvedValue([]),
    cloudTrashUsage: vi.fn().mockResolvedValue({ count: 0, bytes: 0, sizeless: 0 }),
    emptyCloudTrash: vi.fn().mockResolvedValue({ liberou: false, adiado: false, naLixeiraDoProvedor: false }),
    cancelCloudTrashUsage: vi.fn().mockResolvedValue(undefined),
    cloudTrashEmptying: vi.fn().mockResolvedValue([]),
    accountUsage: vi.fn().mockResolvedValue([]),
    volumeHistory: vi.fn().mockResolvedValue([]),
    accountEmails: vi.fn().mockResolvedValue({}),
    pendingUpdate: vi.fn().mockResolvedValue(null),
    setTrayTheme: vi.fn().mockResolvedValue(undefined),
    startSync: vi.fn().mockResolvedValue(snapshot),
    updateProfile: vi.fn(),
    setPaused: vi.fn().mockResolvedValue(snapshot),
  });
}

async function abrir() {
  render(<App />);
  // A abertura terminou quando o último passo (varredura de conflitos) rodou.
  await waitFor(() => expect(api.scanConflicts).toHaveBeenCalled());
  await act(async () => {});
}

beforeEach(() => {
  handlers.clear();
  localStorage.clear();
  window.matchMedia = vi.fn().mockReturnValue({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    addListener: vi.fn(),
    removeListener: vi.fn(),
  });
  configurar();
});

afterEach(() => {
  vi.useRealTimers();
  Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
  document.querySelectorAll("[data-teste-dialogo]").forEach((el) => el.remove());
});

describe("App: abertura", () => {
  it("inicializa_mesmo_sem_rclone", async () => {
    api.listAccounts.mockRejectedValue(new Error("rclone não encontrado"));
    api.engineStatus.mockResolvedValue({ available: false, version: null, binary: null, accounts: 0 });
    render(<App />);
    await waitFor(() => expect(api.scanConflicts).toHaveBeenCalled());
    // Aviso de erro do motor e estado inicial carregado (perfis, atividade).
    expect(await screen.findByText("rclone não encontrado")).toBeInTheDocument();
    expect(api.listProfiles).toHaveBeenCalled();
    expect(api.recentActivity).toHaveBeenCalled();
    fireEvent.keyDown(window, { key: "3", code: "Digit3", altKey: true });
    expect(await screen.findByText("Pasta-p1")).toBeInTheDocument();
  });
});

describe("App: eventos", () => {
  it("settings_changed_nao_desfaz_fila", async () => {
    await abrir();
    // A chamada n devolve o idioma n: a 2ª leitura é a mais nova ("en").
    const respostas = [{ ...AJUSTES, language: "pt" }, { ...AJUSTES, language: "en" }] as Settings[];
    const pendentes: Array<() => void> = [];
    let chamadas = 0;
    api.getSettings.mockImplementation(() => {
      const valor = respostas[chamadas++];
      return new Promise<Settings>((resolver) => pendentes.push(() => resolver(valor)));
    });
    emitir("settings://changed");
    emitir("settings://changed");
    // O backend responde fora de ordem: sempre a leitura mais recente primeiro.
    for (let rodada = 0; rodada < 4; rodada++) {
      await act(async () => {
        pendentes.pop()?.();
      });
    }
    await waitFor(() =>
      expect(document.querySelector(".topbar-titles h1")).toHaveTextContent("Overview"),
    );
  });

  it("sync_changed_nao_varre_conflitos_sem_rodada", async () => {
    await abrir();
    vi.useFakeTimers();
    api.scanConflicts.mockClear();
    api.listAccounts.mockClear();
    api.listProfiles.mockClear();
    emitir("sync://changed", { concluidas: 0 });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1100);
    });
    expect(api.listProfiles).toHaveBeenCalledTimes(1);
    expect(api.scanConflicts).not.toHaveBeenCalled();
    expect(api.listAccounts).not.toHaveBeenCalled();
  });

  it.each([[{ concluidas: 1 }], [{ concluidas: 0, cota: true }]])(
    "o_que_muda_a_nuvem_rele_a_cota_e_confere_de_novo (%j)",
    async (payload) => {
      await abrir();
      vi.useFakeTimers();
      api.accountUsage.mockClear();
      emitir("sync://changed", payload);
      await act(async () => {
        await vi.advanceTimersByTimeAsync(1100);
      });
      expect(api.accountUsage).toHaveBeenCalledTimes(1);
      // Sem forçar: quem decide se consulta o provedor é o backend.
      expect(api.accountUsage).toHaveBeenLastCalledWith(false);
      await act(async () => {
        await vi.advanceTimersByTimeAsync(65_000);
      });
      expect(api.accountUsage).toHaveBeenCalledTimes(2);
    },
  );

  it("sync_changed_sem_mudanca_na_nuvem_nao_rele_a_cota", async () => {
    await abrir();
    vi.useFakeTimers();
    api.accountUsage.mockClear();
    emitir("sync://changed", undefined);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(70_000);
    });
    expect(api.accountUsage).not.toHaveBeenCalled();
  });

  it("cota_lida_por_ultimo_vence_a_resposta_atrasada", async () => {
    const { useUsage } = await import("../hooks/useUsage");
    const { result } = renderHook(() => useUsage());
    const respostas: Array<(v: unknown) => void> = [];
    api.accountUsage.mockImplementation(() => new Promise((r) => respostas.push(r)));
    act(() => {
      void result.current.refreshUsage();
      void result.current.refreshUsage(true);
    });
    expect(result.current.usageLendo).toBe(true);
    await act(async () => respostas[1]([{ account: "novo" }]));
    await act(async () => respostas[0]([{ account: "velho" }]));
    expect(result.current.usage).toEqual([{ account: "novo" }]);
    expect(result.current.usageLendo).toBe(false);
  });

  it("releitura_automatica_nao_desfaz_a_que_a_pessoa_pediu", async () => {
    const { useUsage } = await import("../hooks/useUsage");
    const { result } = renderHook(() => useUsage());
    const respostas: Array<(v: unknown) => void> = [];
    api.accountUsage.mockImplementation(() => new Promise((r) => respostas.push(r)));
    act(() => {
      void result.current.refreshUsage(true);
      void result.current.refreshUsage();
    });
    expect(respostas).toHaveLength(1);
    await act(async () => respostas[0]([{ account: "novo" }]));
    expect(result.current.usage).toEqual([{ account: "novo" }]);
    await act(async () => void result.current.refreshUsage());
    expect(respostas).toHaveLength(2);
  });

  it("sync_changed_rele_o_volume_mesmo_sem_rodada_concluida", async () => {
    await abrir();
    expect(api.volumeHistory).toHaveBeenCalledTimes(1);
    vi.useFakeTimers();
    // Envio pela aba Arquivos e rodada parada avisam sem `concluidas`.
    api.volumeHistory.mockRejectedValue(new Error("motor"));
    emitir("sync://changed", undefined);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1100);
    });
    expect(api.volumeHistory).toHaveBeenCalledTimes(2);
  });

  it("sync_changed_sem_payload_e_leve_e_com_rodada_e_completo", async () => {
    await abrir();
    vi.useFakeTimers();
    api.scanConflicts.mockClear();
    api.listAccounts.mockClear();
    emitir("sync://changed", undefined);
    emitir("sync://changed", { concluidas: 0 });
    emitir("sync://changed", { concluidas: 2 });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1100);
    });
    // Rajada agrupada em um só ciclo, completo porque uma rodada terminou.
    expect(api.scanConflicts).toHaveBeenCalledTimes(1);
    expect(api.listAccounts).toHaveBeenCalledTimes(1);
  });
});

describe("App: varredura de conflitos", () => {
  it("abertura não espera a varredura de conflitos", async () => {
    api.scanConflicts.mockReturnValue(new Promise(() => undefined));
    render(<App />);
    // Os passos finais da abertura (uso da conta) rodam com a varredura pendurada.
    await waitFor(() => expect(api.accountUsage).toHaveBeenCalled());
    expect(api.scanConflicts).toHaveBeenCalledTimes(1);
  });

  it("conclusões durante uma varredura geram só mais uma", async () => {
    await abrir();
    vi.useFakeTimers();
    let liberar: (v: never[]) => void = () => undefined;
    api.scanConflicts.mockReset();
    api.scanConflicts.mockImplementation(() => new Promise((r) => (liberar = r)));
    for (let i = 0; i < 3; i++) {
      emitir("sync://changed", { concluidas: 1 });
      await act(async () => {
        await vi.advanceTimersByTimeAsync(1100);
      });
    }
    expect(api.scanConflicts).toHaveBeenCalledTimes(1);
    await act(async () => {
      liberar([]);
    });
    expect(api.scanConflicts).toHaveBeenCalledTimes(2);
    await act(async () => {
      liberar([]);
    });
    expect(api.scanConflicts).toHaveBeenCalledTimes(2);
  });
});

describe("App: polling", () => {
  it("polling_para_com_janela_oculta", async () => {
    configurar([perfil("p1")], { ...SNAP, running: true, jobs: 1 });
    // Relógio falso desde o início, para o intervalo criado na abertura.
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await abrir();
    api.syncStatus.mockClear();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2100);
    });
    expect(api.syncStatus).toHaveBeenCalled();

    api.syncStatus.mockClear();
    Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(6100);
    });
    expect(api.syncStatus).not.toHaveBeenCalled();
  });

  it("nao_consulta_sem_rodada_em_andamento", async () => {
    await abrir();
    vi.useFakeTimers();
    api.syncStatus.mockClear();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(6100);
    });
    expect(api.syncStatus).not.toHaveBeenCalled();
  });
});

describe("App: atalhos e sincronizar tudo", () => {
  it("número sozinho não navega (WCAG 2.1.4); Alt+número navega", async () => {
    await abrir();
    fireEvent.keyDown(window, { key: "3", code: "Digit3" });
    fireEvent.keyDown(window, { key: "/" });
    expect(document.querySelector(".topbar-titles h1")).toHaveTextContent("Visão geral");
    expect(screen.queryByRole("dialog", { name: "Paleta de comandos" })).toBeNull();
    fireEvent.keyDown(window, { key: "3", code: "Digit3", altKey: true });
    expect(document.querySelector(".topbar-titles h1")).toHaveTextContent("Pastas");
  });

  it("atalho_ignorado_com_modal", async () => {
    await abrir();
    const dialogo = document.createElement("div");
    dialogo.setAttribute("role", "dialog");
    dialogo.setAttribute("data-teste-dialogo", "1");
    document.body.appendChild(dialogo);
    fireEvent.keyDown(window, { key: "7", code: "Digit7", altKey: true });
    expect(document.querySelector(".topbar-titles h1")).toHaveTextContent("Visão geral");
    dialogo.remove();
    fireEvent.keyDown(window, { key: "7", code: "Digit7", altKey: true });
    expect(document.querySelector(".topbar-titles h1")).toHaveTextContent("Ajustes");
  });

  it("Ctrl+K não abre a paleta por cima de outro diálogo", async () => {
    await abrir();
    const dialogo = document.createElement("div");
    dialogo.setAttribute("role", "dialog");
    document.body.appendChild(dialogo);
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(screen.queryByRole("dialog", { name: "Paleta de comandos" })).toBeNull();
    dialogo.remove();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(await screen.findByRole("dialog", { name: "Paleta de comandos" })).toBeInTheDocument();
  });

  it("paleta: combobox com opção ativa, Tab preso no campo e foco devolvido ao fechar", async () => {
    await abrir();
    const origem = screen.getByTitle("Pastas (Alt+3)");
    origem.focus();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    const paleta = await screen.findByRole("dialog", { name: "Paleta de comandos" });
    const campo = within(paleta).getByRole("combobox");
    await waitFor(() => expect(campo).toHaveFocus());
    expect(within(paleta).getByRole("listbox")).toBeInTheDocument();
    const opcoes = within(paleta).getAllByRole("option");
    expect(opcoes[0]).toHaveAttribute("aria-selected", "true");
    expect(campo).toHaveAttribute("aria-activedescendant", opcoes[0].id);
    fireEvent.keyDown(campo, { key: "ArrowDown" });
    expect(campo).toHaveAttribute("aria-activedescendant", opcoes[1].id);
    expect(opcoes[1]).toHaveAttribute("aria-selected", "true");
    fireEvent.keyDown(campo, { key: "Tab" });
    expect(campo).toHaveFocus();
    fireEvent.keyDown(campo, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Paleta de comandos" })).toBeNull());
    expect(origem).toHaveFocus();
  });

  it("tecla 6 abre a Lixeira e 7 abre Ajustes", async () => {
    await abrir();
    fireEvent.keyDown(window, { key: "6", code: "Digit6", altKey: true });
    expect(document.querySelector(".topbar-titles h1")).toHaveTextContent("Lixeira");
    // A Lixeira lê os itens ao abrir: deixa a leitura assentar antes de sair dela.
    await act(async () => {});
    fireEvent.keyDown(window, { key: "7", code: "Digit7", altKey: true });
    expect(document.querySelector(".topbar-titles h1")).toHaveTextContent("Ajustes");
  });

  it("barra lateral e paleta abrem a mesma tela que o número", async () => {
    await abrir();
    const titulos = ["Visão geral", "Arquivos", "Pastas", "Atividade", "Conflitos", "Lixeira", "Ajustes"];
    for (const [i, titulo] of titulos.entries()) {
      fireEvent.click(screen.getByTitle(`${titulo} (Alt+${i + 1})`));
      expect(document.querySelector(".topbar-titles h1")).toHaveTextContent(titulo);
      // Algumas telas leem dados ao abrir: deixa a leitura assentar.
      await act(async () => {});
    }
    fireEvent.keyDown(window, { key: "1", code: "Digit1", altKey: true });
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    const paleta = await screen.findByRole("dialog", { name: "Paleta de comandos" });
    expect(paleta).toHaveTextContent("Lixeira");
    fireEvent.click(within(paleta).getByText("Lixeira"));
    expect(document.querySelector(".topbar-titles h1")).toHaveTextContent("Lixeira");
    await act(async () => {});
  });

  it("barra lateral mostra a contagem da lixeira e some com zero", async () => {
    const item = { id: "t1", name: "a.txt", relativePath: "x", size: 1, deletedAt: Date.now() };
    api.listTrash.mockResolvedValue([item, { ...item, id: "t2" }, { ...item, id: "t3", relativePath: "y" }]);
    api.emptyTrash = vi.fn().mockResolvedValue(undefined);
    await abrir();
    const botao = screen.getByTitle("Lixeira (Alt+6)");
    await waitFor(() => expect(botao.querySelector(".nav-count")).toHaveTextContent("2"));
    fireEvent.click(botao);
    fireEvent.click(await screen.findByRole("button", { name: "Esvaziar lixeira" }));
    fireEvent.click(screen.getByRole("button", { name: "Esvaziar" }));
    await waitFor(() => expect(botao.querySelector(".nav-count")).toBeNull());
  });

  it("resolver um conflito faz a contagem da lixeira subir", async () => {
    const conflito = {
      id: "c1", baseName: "a.txt", folder: "docs", localFolder: "/tmp/docs",
      path1: "/tmp/docs/a.txt..path1", path2: "/tmp/docs/a.txt..path2",
      path1Size: 1, path2Size: 1, path1Modified: null, path2Modified: null,
    };
    api.scanConflicts.mockResolvedValue([conflito]);
    api.resolveConflict = vi.fn().mockImplementation(async () => {
      api.listTrash.mockResolvedValue([{ id: "t1", name: "a.txt", relativePath: "x", size: 1, deletedAt: 1 }]);
      return [];
    });
    await abrir();
    const botao = screen.getByTitle("Lixeira (Alt+6)");
    expect(botao.querySelector(".nav-count")).toBeNull();
    fireEvent.click(screen.getByTitle("Conflitos (Alt+5)"));
    fireEvent.click(await screen.findByRole("button", { name: "Manter deste computador" }));
    fireEvent.click(screen.getByRole("button", { name: "Resolver" }));
    await waitFor(() => expect(botao.querySelector(".nav-count")).toHaveTextContent("1"));
  });

  it("lixeira aberta recarrega a lista na releitura pesada", async () => {
    api.listTrash.mockResolvedValue([]);
    await abrir();
    fireEvent.click(screen.getByTitle("Lixeira (Alt+6)"));
    await waitFor(() => expect(document.querySelector(".topbar-titles h1")).toHaveTextContent("Lixeira"));
    vi.useFakeTimers();
    api.listTrash.mockResolvedValue([{ id: "t1", name: "novo.txt", relativePath: "x", size: 1, deletedAt: 1 }]);
    emitir("sync://changed", { concluidas: 1 });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1100);
    });
    expect(screen.getByText("novo.txt")).toBeInTheDocument();
  });

  it("conflitos abertos recarregam a lista quando uma rodada termina", async () => {
    const conflito = {
      id: "c1", baseName: "novo-conflito.txt", folder: "docs", localFolder: "/tmp/docs",
      path1: "/tmp/docs/a..path1", path2: "/tmp/docs/a..path2",
      path1Size: 1, path2Size: 1, path1Modified: null, path2Modified: null,
    };
    await abrir();
    const botao = screen.getByTitle("Conflitos (Alt+5)");
    fireEvent.click(botao);
    await waitFor(() => expect(document.querySelector(".topbar-titles h1")).toHaveTextContent("Conflitos"));
    vi.useFakeTimers();
    api.scanConflicts.mockResolvedValue([conflito]);
    emitir("sync://changed", { concluidas: 1 });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1100);
    });
    expect(screen.getAllByText("novo-conflito.txt")).toHaveLength(2);
    expect(botao.querySelector(".nav-count")).toHaveTextContent("1");
  });

  it("conflitos abertos: contador segue a lista mais recente mesmo com respostas fora de ordem", async () => {
    const conflito = {
      id: "c1", baseName: "a.txt", folder: "docs", localFolder: "/tmp/docs",
      path1: "/tmp/docs/a..path1", path2: "/tmp/docs/a..path2",
      path1Size: 1, path2Size: 1, path1Modified: null, path2Modified: null,
    };
    api.scanConflicts.mockResolvedValue([conflito]);
    await abrir();
    const botao = screen.getByTitle("Conflitos (Alt+5)");
    fireEvent.click(botao);
    expect(await screen.findAllByText("a.txt")).toHaveLength(2);
    // Duas leituras: a primeira (antiga, com o conflito) responde por último.
    const pendentes: Array<() => void> = [];
    api.scanConflicts.mockImplementationOnce(
      () => new Promise((r) => pendentes.push(() => r([conflito]))),
    );
    api.scanConflicts.mockImplementationOnce(
      () => new Promise((r) => pendentes.push(() => r([]))),
    );
    fireEvent.click(screen.getByRole("button", { name: "Verificar de novo" }));
    vi.useFakeTimers();
    emitir("sync://changed", { concluidas: 1 });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1100);
    });
    expect(pendentes).toHaveLength(2);
    await act(async () => {
      pendentes[1]();
    });
    await act(async () => {
      pendentes[0]();
    });
    expect(screen.queryAllByText("a.txt")).toHaveLength(0);
    expect(botao.querySelector(".nav-count")).toBeNull();
  });

  it("syncAll_pula_pasta_barrada", async () => {
    configurar([perfil("p1", { deletesBlocked: true }), perfil("p2")]);
    await abrir();
    emitir("ui://sync-all");
    await waitFor(() => expect(api.startSync).toHaveBeenCalledTimes(1));
    expect(api.startSync).toHaveBeenCalledWith("p2", false);
  });

  it("sincronizar agora em pausa retoma e pede cada pasta ativa uma vez", async () => {
    configurar([
      perfil("p1"),
      perfil("p2"),
      perfil("p3", { enabled: false }),
      perfil("p4", { deletesBlocked: true }),
    ]);
    await abrir();
    emitir("sync://snapshot", { ...SNAP, paused: true });
    // Retomado, o automático ainda espera a tomada: só o pedido da pessoa passa.
    api.setPaused.mockResolvedValue({ ...SNAP, esperando: "bateria" });
    emitir("ui://sync-all");
    await waitFor(() => expect(api.startSync).toHaveBeenCalledTimes(2));
    await act(async () => {});
    // O motor não dispara a retomada dele: as mesmas pastas rodariam duas vezes.
    expect(api.setPaused.mock.calls).toEqual([[false, undefined, false]]);
    expect(api.startSync.mock.calls).toEqual([
      ["p1", false],
      ["p2", false],
    ]);
  });
});

describe("useProfiles.updateProfile", () => {
  it("devolve false em erro e a mensagem passada em sucesso", async () => {
    const notify = vi.fn();
    const { result } = renderHook(() => useProfiles(notify, vi.fn()));
    const p = perfil("p1");
    act(() => result.current.setProfiles([p]));
    api.updateProfile.mockRejectedValueOnce(new Error("falhou"));
    let ok = true;
    await act(async () => {
      ok = await result.current.updateProfile(p);
    });
    expect(ok).toBe(false);
    expect(notify).toHaveBeenCalledWith("falhou", "error");

    api.updateProfile.mockResolvedValueOnce(p);
    await act(async () => {
      ok = await result.current.updateProfile(p, "Filtros salvos.");
    });
    expect(ok).toBe(true);
    expect(notify).toHaveBeenLastCalledWith("Filtros salvos.", "ok");

    api.updateProfile.mockResolvedValueOnce({ ...p, enabled: false });
    await act(async () => {
      await result.current.updateProfile({ ...p, enabled: false });
    });
    expect(notify).toHaveBeenLastCalledWith("Pasta desativada.", "ok");

    api.updateProfile.mockResolvedValueOnce({ ...p, enabled: false });
    await act(async () => {
      await result.current.updateProfile({ ...p, enabled: false, remotePath: "x" });
    });
    expect(notify).toHaveBeenLastCalledWith("Alterações salvas.", "ok");
  });
});

describe("useProfiles.updateProfile: edições seguidas da mesma pasta", () => {
  it("duas alterações rápidas não desfazem uma à outra", async () => {
    const { result } = renderHook(() => useProfiles(vi.fn(), vi.fn()));
    const p = perfil("p1", { syncIntervalMin: null });
    act(() => result.current.setProfiles([p]));
    // O backend devolve o que recebeu, mas só quando o teste libera.
    const pendentes: Array<() => void> = [];
    api.updateProfile.mockImplementation(
      (enviado: Profile) => new Promise((r) => pendentes.push(() => r(enviado))),
    );
    let a!: Promise<boolean>;
    let b!: Promise<boolean>;
    act(() => {
      // Interruptor e intervalo, como a tela Pastas manda: só o campo alterado.
      a = result.current.updateProfile({ id: "p1", enabled: false });
      b = result.current.updateProfile({ id: "p1", syncIntervalMin: 15 });
    });
    for (let i = 0; i < 2; i++) {
      await waitFor(() => expect(pendentes).toHaveLength(1));
      await act(async () => {
        pendentes.shift()?.();
      });
    }
    await act(async () => {
      await Promise.all([a, b]);
    });
    expect(api.updateProfile).toHaveBeenCalledTimes(2);
    expect(api.updateProfile.mock.calls[1][0]).toMatchObject({ enabled: false, syncIntervalMin: 15 });
    expect(result.current.profiles[0]).toMatchObject({ enabled: false, syncIntervalMin: 15 });
  });

  it("alteração parcial preserva o que o backend atualizou depois (ex.: lastSync)", async () => {
    const { result } = renderHook(() => useProfiles(vi.fn(), vi.fn()));
    act(() => result.current.setProfiles([perfil("p1", { lastSync: 1 })]));
    // Uma releitura trouxe a pasta mais nova enquanto o modal estava aberto.
    act(() => result.current.setProfiles([perfil("p1", { lastSync: 99 })]));
    api.updateProfile.mockImplementation(async (enviado: Profile) => enviado);
    await act(async () => {
      await result.current.updateProfile({ id: "p1", excludedFolders: ["Fotos"] });
    });
    expect(api.updateProfile).toHaveBeenLastCalledWith(
      expect.objectContaining({ lastSync: 99, excludedFolders: ["Fotos"], remotePath: "Pasta-p1" }),
    );
  });
});

describe("pasta já sincronizando (pasta_sincronizando)", () => {
  const ocupada = { code: "pasta_sincronizando", message: "Essa pasta já está sincronizando." };

  it("syncProfile avisa como info, sem dizer que iniciou", async () => {
    const notify = vi.fn();
    const { result } = renderHook(() => useProfiles(notify, vi.fn()));
    api.startSync.mockRejectedValueOnce(ocupada);
    await act(async () => {
      await result.current.syncProfile("p1");
    });
    expect(notify).toHaveBeenCalledTimes(1);
    expect(notify).toHaveBeenCalledWith(ocupada.message, "info");
  });

  it("confirmar exclusões com outra pasta na vez avisa como info, com o texto do app", async () => {
    const notify = vi.fn();
    const setSnapshot = vi.fn();
    const { result } = renderHook(() => useProfiles(notify, setSnapshot));
    const depois = {
      code: "confirmar_depois",
      message: "Outra pasta está sincronizando. Confirme quando ela terminar.",
    };
    api.startSync.mockRejectedValueOnce(depois);
    await act(async () => {
      await result.current.syncProfile("p1", false, true);
    });
    expect(notify).toHaveBeenCalledTimes(1);
    expect(notify).toHaveBeenCalledWith(depois.message, "info");
    expect(setSnapshot).not.toHaveBeenCalled();
  });

  it("sincronizar pasta que espera a escolha sobre as exclusões avisa como info", async () => {
    const notify = vi.fn();
    const { result } = renderHook(() => useProfiles(notify, vi.fn()));
    api.startSync.mockRejectedValueOnce({ code: "escolha_pendente", message: "escolha" });
    await act(async () => {
      await result.current.syncProfile("p1");
    });
    expect(notify).toHaveBeenCalledWith("escolha", "info");
  });

  it("syncAll só com pastas ocupadas avisa como info; com alguma iniciada, diz que iniciou", async () => {
    const notify = vi.fn();
    const perfis = [perfil("p1"), perfil("p2")];
    const { result } = renderHook(() => useEngineStatus(perfis, notify));
    api.startSync.mockRejectedValue(ocupada);
    await act(async () => {
      await result.current.syncAll();
    });
    expect(notify).toHaveBeenCalledTimes(1);
    expect(notify).toHaveBeenLastCalledWith(ocupada.message, "info");

    notify.mockClear();
    api.startSync.mockReset();
    api.startSync.mockRejectedValueOnce(ocupada).mockResolvedValueOnce(SNAP);
    await act(async () => {
      await result.current.syncAll();
    });
    expect(notify).toHaveBeenCalledWith("Sincronização iniciada.", "ok");
  });

  it("em pausa: a recusa de retomar não pede nada, e só retomar deixa as pastas com o motor", async () => {
    const notify = vi.fn();
    const { result } = renderHook(() => useEngineStatus([perfil("p1")], notify));
    act(() => result.current.setSnapshot({ ...SNAP, paused: true }));
    api.setPaused.mockRejectedValueOnce({ message: "o app está se atualizando" });
    await act(() => result.current.syncAll());
    expect(notify).toHaveBeenLastCalledWith("o app está se atualizando", "error");
    expect(api.startSync).not.toHaveBeenCalled();

    api.setPaused.mockClear();
    await act(() => result.current.togglePause());
    expect(api.setPaused.mock.calls).toEqual([[false]]);
    expect(api.startSync).not.toHaveBeenCalled();
  });
});

import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Profile } from "../lib/types";
import { api } from "../lib/bridge";
import { Folders } from "../views/Folders";

const base: Profile = {
  id: "p1",
  account: "pessoal",
  remotePath: "Documentos",
  localPath: "/home/alguem/Documentos",
  enabled: true,
  resyncNeeded: false,
  lastSync: null,
  lastError: "a sincronização foi barrada porque apagaria muitos arquivos de uma vez",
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
      onUpdate={async () => true}
      onDelete={() => {}}
      onSync={onSync}
      notify={() => {}}
    />,
  );
  return onSync;
}

function abrirMenu() {
  fireEvent.click(screen.getByRole("button", { name: /Mais ações de/ }));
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

  it("todos os arquivos mudados: o aviso fala das alterações e confirmar manda force", () => {
    const onSync = montar({
      ...base,
      lastError:
        "a sincronização foi barrada porque todos os arquivos de um dos lados mudaram de uma vez.",
      lastErrorCode: "todos_mudaram",
      deletesBlocked: true,
    });
    fireEvent.click(screen.getByRole("button", { name: /Decidir sobre as alterações/ }));
    expect(onSync).not.toHaveBeenCalled();
    expect(screen.getByText("Confirmar as alterações?")).toBeInTheDocument();
    expect(screen.queryByText(/muitos arquivos de uma vez/)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Confirmar alterações" }));
    expect(onSync).toHaveBeenCalledWith("p1", false, true);
  });

  it("todos os arquivos mudados: ressincronizar é a outra saída", () => {
    const onSync = montar({
      ...base,
      lastErrorCode: "todos_mudaram",
      deletesBlocked: true,
    });
    fireEvent.click(screen.getByRole("button", { name: /Decidir sobre as alterações/ }));
    fireEvent.click(screen.getByRole("button", { name: "Ressincronizar" }));
    expect(onSync).toHaveBeenCalledWith("p1", true);
  });

  it("erro que pede resync abre a confirmação antes", () => {
    const onSync = montar({ ...base, lastError: "cannot find prior listing" });
    fireEvent.click(screen.getByRole("button", { name: /Ressincronizar Documentos/ }));
    expect(onSync).not.toHaveBeenCalled();
    expect(screen.getByText("Ressincronizar Documentos?")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Ressincronizar" }));
    expect(onSync).toHaveBeenCalledWith("p1", true);
  });
});

describe("Folders: botão Sincronizar", () => {
  it("pasta marcada para ressincronizar não pede resync forçado (mantém a trava de lado vazio)", () => {
    const onSync = montar({ ...base, lastError: null, resyncNeeded: true, lastSync: 1 });
    fireEvent.click(screen.getByRole("button", { name: "Sincronizar Documentos" }));
    expect(onSync).toHaveBeenCalledWith("p1", false);
  });

  it("pasta em que o rclone exigiu resync pede confirmação", () => {
    const onSync = montar({
      ...base,
      lastError: "Bisync aborted. Must run --resync to recover.",
      lastErrorCode: "ressincronizar",
      resyncNeeded: true,
      lastSync: 1,
    });
    fireEvent.click(screen.getByRole("button", { name: "Sincronizar Documentos" }));
    expect(onSync).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(onSync).not.toHaveBeenCalled();
    expect(screen.queryByText("Ressincronizar Documentos?")).not.toBeInTheDocument();
  });
});

describe("Folders: toasts só depois do salvamento", () => {
  function montarComUpdate(
    onUpdate: (p: Pick<Profile, "id"> & Partial<Profile>, mensagem?: string) => Promise<boolean>,
  ) {
    const notify = vi.fn();
    render(
      <Folders
        profiles={[{ ...base, lastError: null }]}
        accounts={[
          { name: "pessoal", provider: "drive", label: "Pessoal", clientOrigem: "brisasync" },
        ]}
        onAddFolder={() => {}}
        onUpdate={onUpdate}
        onDelete={() => {}}
        onSync={() => {}}
        notify={notify}
      />,
    );
    return notify;
  }

  it("trocar o intervalo passa a mensagem 'Intervalo da pasta salvo.'", () => {
    const onUpdate = vi.fn().mockResolvedValue(true);
    montarComUpdate(onUpdate);
    abrirMenu();
    fireEvent.click(screen.getByRole("menuitemradio", { name: "15 min" }));
    expect(onUpdate).toHaveBeenCalledWith(
      expect.objectContaining({ id: "p1", syncIntervalMin: 15 }),
      "Intervalo da pasta salvo.",
    );
  });

  it("seleção salva: a mensagem vai junto e a janela fica aberta se o salvamento falha", async () => {
    vi.spyOn(api, "listRemote").mockResolvedValue([]);
    const onUpdate = vi.fn().mockResolvedValue(false);
    const notify = montarComUpdate(onUpdate);
    abrirMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Escolher subpastas" }));
    fireEvent.click(await screen.findByRole("button", { name: "Salvar seleção" }));
    await waitFor(() =>
      expect(onUpdate).toHaveBeenCalledWith(
        expect.objectContaining({ id: "p1" }),
        expect.stringContaining("Seleção salva"),
      ),
    );
    expect(notify).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Salvar seleção" })).toBeInTheDocument();
  });

  it("seleção salva: fecha a janela só depois do salvamento confirmado", async () => {
    vi.spyOn(api, "listRemote").mockResolvedValue([]);
    const onUpdate = vi.fn().mockResolvedValue(true);
    montarComUpdate(onUpdate);
    abrirMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Escolher subpastas" }));
    fireEvent.click(await screen.findByRole("button", { name: "Salvar seleção" }));
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Salvar seleção" })).toBeNull(),
    );
  });
});

describe("Folders: menu de ações", () => {
  it("a linha mostra só sincronizar, ativar e o menu", () => {
    montar({ ...base, lastError: null });
    expect(screen.getByRole("button", { name: "Sincronizar Documentos" })).toBeInTheDocument();
    expect(screen.getByRole("switch")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Escolher subpastas" })).toBeNull();
    expect(screen.queryByLabelText("Intervalo desta pasta")).toBeNull();
  });

  it("abre com foco no primeiro item, navega por setas e fecha com Esc devolvendo o foco", () => {
    montar({ ...base, lastError: null });
    const gatilho = screen.getByRole("button", { name: /Mais ações de/ });
    fireEvent.click(gatilho);
    expect(gatilho).toHaveAttribute("aria-expanded", "true");
    const itens = screen.getAllByRole("menuitem");
    expect(document.activeElement).toBe(itens[0]);
    fireEvent.keyDown(itens[0], { key: "ArrowDown" });
    expect(document.activeElement).toBe(itens[1]);
    fireEvent.keyDown(itens[1], { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(gatilho);
  });

  it("perto do fim da janela, o menu sobe para caber inteiro", () => {
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(430);
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
      bottom: window.innerHeight - 20,
      right: 900,
    } as DOMRect);
    montar({ ...base, lastError: null });
    abrirMenu();
    expect(screen.getByRole("menu").style.top).toBe(`${window.innerHeight - 430 - 8}px`);
    vi.restoreAllMocks();
  });

  it("marca o intervalo atual e Remover pede confirmação", () => {
    montar({ ...base, lastError: null, syncIntervalMin: 5 });
    abrirMenu();
    expect(screen.getByRole("menuitemradio", { name: "5 min" })).toHaveAttribute("aria-checked", "true");
    fireEvent.click(screen.getByRole("menuitem", { name: "Remover" }));
    expect(screen.getByText("Remover pasta?")).toBeInTheDocument();
  });
});

describe("Folders: erro com causa conhecida", () => {
  it("mostra a causa e o que fazer; o clique só tenta de novo (sem resync forçado)", () => {
    const onSync = montar({ ...base, lastError: "dial tcp: lookup graph.microsoft.com: no such host" });
    expect(screen.getByText("Sem conexão com a nuvem")).toBeInTheDocument();
    expect(screen.getByText("Confira a internet. O BrisaSync tenta de novo na próxima rodada automática.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Tentar de novo em/ }));
    expect(onSync).toHaveBeenCalledWith("p1", false);
  });

  it("erro de listagem anterior mostra a causa e pede ressincronização confirmada", () => {
    const onSync = montar({ ...base, lastError: "cannot find prior listing" });
    expect(screen.getByText("Precisa refazer a comparação")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Ressincronizar Documentos/ }));
    fireEvent.click(screen.getByRole("button", { name: "Ressincronizar" }));
    expect(onSync).toHaveBeenCalledWith("p1", true);
  });

  it("erro desconhecido mostra o começo do texto bruto e só tenta de novo", () => {
    const onSync = montar({ ...base, lastError: "algo nunca visto antes pelo motor" });
    expect(screen.getByText("algo nunca visto antes pelo motor")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Tentar de novo em/ }));
    expect(onSync).toHaveBeenCalledWith("p1", false);
  });

  it("senha recusada pelo Nextcloud é falha de autorização", () => {
    montar({ ...base, lastError: "webdav: Unauthorized: 401 Unauthorized" });
    expect(screen.getByText("Autorização expirada")).toBeInTheDocument();
  });
});

describe("Folders: erro de autorização", () => {
  function montarComContas(profile: Profile, extra: { repeticao?: boolean } = {}) {
    const onSync = vi.fn();
    const onOpenAccounts = vi.fn();
    render(
      <Folders
        profiles={[profile]}
        accounts={[
          { name: "pessoal", provider: "drive", label: "Pessoal", clientOrigem: "brisasync" },
        ]}
        onAddFolder={() => {}}
        onUpdate={async () => true}
        onDelete={() => {}}
        onSync={onSync}
        notify={() => {}}
        onOpenAccounts={onOpenAccounts}
        repeticaoAutomatica={extra.repeticao}
      />,
    );
    return { onSync, onOpenAccounts };
  }

  it("a frase amigável do backend abre Contas e nunca pede ressincronização", () => {
    const { onSync, onOpenAccounts } = montarComContas({
      ...base,
      lastError:
        "a autorização da conta expirou ou foi recusada. Remova as pastas que usam a conta, depois remova a conta em Visão geral → Contas e conecte de novo.",
    });
    expect(screen.getByText("Autorização expirada")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Abrir Contas/ }));
    expect(onOpenAccounts).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Ir para Contas" }));
    expect(onOpenAccounts).toHaveBeenCalledTimes(2);
    expect(onSync).not.toHaveBeenCalled();
  });

  it("o código do backend vale mesmo com texto desconhecido", () => {
    const { onSync, onOpenAccounts } = montarComContas({
      ...base,
      lastError: "mensagem que a tela nunca viu",
      lastErrorCode: "autorizacao",
    });
    fireEvent.click(screen.getByRole("button", { name: /Abrir Contas/ }));
    expect(onOpenAccounts).toHaveBeenCalled();
    expect(onSync).not.toHaveBeenCalled();
  });

  it("sem repetição automática a dica de rede não promete tentar sozinho", () => {
    montarComContas(
      { ...base, lastError: "x", lastErrorCode: "rede" },
      { repeticao: false },
    );
    expect(screen.getByText("Confira a internet e toque em tentar de novo.")).toBeInTheDocument();
    expect(screen.queryByText(/tenta de novo na próxima/)).toBeNull();
  });
});

describe("Folders: subpastas acessíveis", () => {
  it("o botão de entrar na subpasta tem nome próprio, diferente do checkbox", async () => {
    vi.spyOn(api, "listRemote").mockResolvedValue([
      { name: "Fotos", path: "Documentos/Fotos", isDir: true, size: 0, modified: null },
    ] as never);
    montar({ ...base, lastError: null });
    abrirMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Escolher subpastas" }));
    expect(await screen.findByRole("checkbox", { name: "Fotos" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Abrir Fotos" })).toBeInTheDocument();
  });
});

describe("Folders: selo na fila", () => {
  const pasta = (id: string, remotePath: string): Profile => ({
    ...base,
    id,
    remotePath,
    lastError: null,
    lastSync: 1,
  });
  const dica = (rodando: string[]) => {
    const { unmount } = render(
      <Folders
        profiles={[pasta("p1", "Documentos"), pasta("p2", "Fotos"), pasta("p3", "")]}
        accounts={[]}
        onAddFolder={() => {}}
        onUpdate={async () => true}
        onDelete={() => {}}
        onSync={() => {}}
        runningProfiles={rodando}
        queuedProfiles={["p1"]}
        notify={() => {}}
      />,
    );
    const texto = screen.getByText("na fila").getAttribute("title");
    unmount();
    return texto;
  };

  it("a dica diz qual pasta está na frente", () => {
    expect(dica(["p2"])).toBe("Começa quando a outra pasta terminar: Fotos.");
    // Raiz da conta: vale o nome da conta. Mais de uma: todas.
    expect(dica(["p2", "p3"])).toBe("Sincronizando agora: Fotos, pessoal.");
    // Sem saber qual (entre uma rodada e outra), o texto de sempre.
    expect(dica([])).toBe("Começa quando a outra pasta terminar.");
  });
});

import "@testing-library/jest-dom/vitest";
import { act, fireEvent, render, renderHook, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { AddFolderModal } from "../components/AddFolderModal";
import { PreviaModal } from "../components/PreviaModal";
import { useEngineStatus } from "../hooks/useEngineStatus";
import { useProfiles } from "../hooks/useProfiles";
import { api } from "../lib/bridge";
import { demoBackend } from "../lib/demo";
import { causaDaPasta, causaDoErro, mensagemDoErro } from "../lib/erros";
import { esperaDecisao, estadoDaPasta } from "../lib/estadoDaPasta";
import { definirIdioma, traduzir } from "../lib/i18n";
import { MODOS } from "../lib/modoDaPasta";
import type { Account, Previa, Profile } from "../lib/types";
import { Dashboard } from "../views/Dashboard";
import { Folders } from "../views/Folders";

const EN = "en" as const;

const contas: Account[] = [
  { name: "pessoal", provider: "drive", label: "Google Drive", clientOrigem: "brisasync" },
];

const backup: Profile = {
  id: "b1",
  account: "pessoal",
  remotePath: "Fotos",
  localPath: "/home/alguem/Fotos",
  enabled: true,
  resyncNeeded: false,
  lastSync: 1,
  lastError: null,
  lastBytes: 0,
  modo: "paraNuvem",
};

// Os textos que o motor grava na pasta, sempre com o código da causa.
const ORIGEM_VAZIA =
  "a pasta do computador está vazia (disco desconectado?). O backup na nuvem não foi alterado. Se o vazio for intencional, confirme em Pastas.";
const DESTINO_TROCADO =
  "a pasta /home/alguem/Fotos não parece ser a que guarda este backup (disco desconectado ou trocado?). Nada foi gravado nela. Reconecte o disco ou, se for a pasta certa, confirme em Pastas.";
const PENDENTE =
  "a última cópia parou no meio e algumas versões ainda não voltaram para pessoal:Fotos. Elas estão guardadas na lixeira; a próxima cópia só começa depois de devolvê-las: dial tcp: no such host";

const botao = (nome: string | RegExp) => screen.getByRole("button", { name: nome });

function montar(profile: Profile, extra: Partial<Parameters<typeof Folders>[0]> = {}) {
  const acoes = { onSync: vi.fn(), onDelete: vi.fn(), onUpdate: vi.fn(async () => true) };
  const tela = render(
    <Folders
      profiles={[profile]}
      accounts={contas}
      onAddFolder={() => {}}
      notify={() => {}}
      {...acoes}
      {...extra}
    />,
  );
  return { ...acoes, ...tela };
}

beforeEach(() => {
  window.matchMedia = vi.fn().mockReturnValue({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  });
});

afterEach(() => {
  definirIdioma("pt");
  vi.restoreAllMocks();
});

describe("escolher o modo ao adicionar", () => {
  function abrir() {
    const onCreate = vi.fn(async () => {});
    render(<AddFolderModal accounts={contas} onClose={() => {}} onCreate={onCreate} notify={() => {}} />);
    fireEvent.change(screen.getByLabelText("Pasta local"), { target: { value: "/tmp/x" } });
    return onCreate;
  }
  const opcoes = () => screen.getAllByRole("radio");

  it("dois sentidos vem marcada, e as três dizem o que acontece ao apagar", async () => {
    const onCreate = abrir();
    expect(opcoes()).toHaveLength(3);
    expect(screen.getByRole("radio", { name: /Dois sentidos/ })).toBeChecked();
    expect(screen.getByText("O que você apagar no computador continua na nuvem.")).toBeVisible();
    expect(screen.getByText("O que for apagado na nuvem continua no computador.")).toBeVisible();
    expect(screen.getByText(/não muda depois/)).toBeVisible();
    expect(screen.queryByText(/Se você editar a cópia/)).not.toBeInTheDocument();
    fireEvent.click(botao("Adicionar"));
    await waitFor(() =>
      expect(onCreate).toHaveBeenCalledWith(expect.objectContaining({ modo: "doisSentidos" }), false),
    );
  });

  it("escolher backup avisa da edição na cópia e do espaço na lixeira", async () => {
    const onCreate = abrir();
    fireEvent.click(screen.getByRole("radio", { name: /Backup da nuvem/ }));
    expect(screen.getByText(/Se você editar a cópia/)).toBeVisible();
    expect(screen.getByText(/ocupa espaço na lixeira por 30 dias/)).toBeVisible();
    fireEvent.click(botao("Adicionar e ver antes"));
    await waitFor(() =>
      expect(onCreate).toHaveBeenCalledWith(expect.objectContaining({ modo: "daNuvem" }), true),
    );
  });

  it("a janela abre com o foco na opção marcada", () => {
    abrir();
    expect(screen.getByRole("radio", { name: /Dois sentidos/ })).toHaveFocus();
  });

  it("as setas andam entre as opções, dão a volta e só a marcada recebe Tab", () => {
    abrir();
    const [dois, sobe, desce] = opcoes();
    expect(opcoes().map((item) => item.tabIndex)).toEqual([0, -1, -1]);
    act(() => dois.focus());
    fireEvent.keyDown(dois, { key: "ArrowDown" });
    expect(sobe).toBeChecked();
    expect(sobe).toHaveFocus();
    expect(opcoes().map((item) => item.tabIndex)).toEqual([-1, 0, -1]);
    fireEvent.keyDown(sobe, { key: "ArrowRight" });
    expect(desce).toHaveFocus();
    fireEvent.keyDown(desce, { key: "ArrowDown" });
    expect(dois).toBeChecked();
    fireEvent.keyDown(dois, { key: "ArrowUp" });
    expect(desce).toBeChecked();
    fireEvent.keyDown(desce, { key: "Home" });
    expect(dois).toHaveFocus();
  });

  it("pela tela inteira, o modo chega a createProfile e a primeira vez não é forçada", async () => {
    const criar = vi.spyOn(demoBackend, "createProfile");
    const rodar = vi.spyOn(demoBackend, "startSync");
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /^Pastas/ }));
    const abrirJanela = await screen.findAllByRole("button", { name: "Adicionar pasta" });
    await waitFor(() => expect(abrirJanela[0]).toBeEnabled());
    fireEvent.click(abrirJanela[0]);
    fireEvent.click(await screen.findByRole("radio", { name: /Backup do computador/ }));
    fireEvent.change(screen.getByLabelText("Pasta local"), { target: { value: "/tmp/copia" } });
    fireEvent.click(botao("Adicionar"));
    await waitFor(() => expect(rodar).toHaveBeenCalled());
    expect(criar.mock.calls[0][0]).toMatchObject({ modo: "paraNuvem", enabled: true });
    expect(rodar.mock.calls[0].slice(1)).toEqual([false, false]);
    expect(await screen.findByText("Backup iniciado.")).toBeInTheDocument();
  });

  it("tem tradução em inglês", () => {
    definirIdioma("en");
    render(<AddFolderModal accounts={contas} onClose={() => {}} onCreate={async () => {}} notify={() => {}} />);
    expect(screen.getByRole("radio", { name: /Two-way/ })).toBeChecked();
    expect(screen.getByText("What you delete on the computer stays in the cloud.")).toBeVisible();
    expect(screen.getByText("What is deleted in the cloud stays on the computer.")).toBeVisible();
    for (const modo of MODOS) {
      for (const texto of [modo.titulo, modo.descricao, modo.curto]) {
        expect(traduzir(EN, texto)).not.toBe(texto);
      }
    }
  });
});

describe("a pasta de backup na lista", () => {
  it("mostra o modo e a direção, sem ↔", () => {
    const { container, unmount } = montar(backup);
    expect(screen.getByText("Backup na nuvem")).toBeVisible();
    expect(container.querySelector(".folder-path")).toHaveTextContent("pessoal ← /home/alguem/Fotos");
    unmount();
    montar({ ...backup, modo: "daNuvem" });
    expect(screen.getByText("Backup no computador")).toBeVisible();
    expect(screen.getByText("pessoal → /home/alguem/Fotos")).toBeVisible();
  });

  it("dois sentidos aparece também quando o motor não manda o modo", () => {
    montar({ ...backup, modo: undefined });
    expect(screen.getByText("Dois sentidos")).toBeVisible();
    expect(screen.getByText("pessoal ↔ /home/alguem/Fotos")).toBeVisible();
  });

  it("modo de uma versão mais nova não passa por dois sentidos", () => {
    montar({ ...backup, modo: "espelho" as Profile["modo"], deletesBlocked: true });
    expect(screen.getByText("Modo desconhecido")).toBeVisible();
    expect(screen.queryByText("Dois sentidos")).not.toBeInTheDocument();
  });

  it("nunca feita diz primeiro backup, e não em dia", () => {
    expect(estadoDaPasta({ ...backup, lastSync: null }, [])).toBe("primeira");
    montar({ ...backup, lastSync: null });
    expect(screen.getByText("primeiro backup")).toBeVisible();
  });

  it("restos do outro motor não pedem ressincronizar nem confirmar exclusões", () => {
    const suja: Profile = {
      ...backup,
      resyncNeeded: true,
      deletesBlocked: true,
      lastError: "falha ao copiar must run --resync.txt",
      lastErrorCode: null,
    };
    expect(esperaDecisao(suja)).toBe(false);
    expect(esperaDecisao({ ...suja, modo: "doisSentidos" })).toBe(true);
    expect(causaDaPasta(suja)).toBeNull();
    const { onSync } = montar(suja);
    expect(screen.queryByText(/ressincroniz/i)).not.toBeInTheDocument();
    fireEvent.click(botao(/Tentar de novo em Fotos/));
    expect(onSync).toHaveBeenCalledWith("b1", false);
    expect(estadoDaPasta({ ...suja, lastError: null }, [])).toBe("emDia");
  });

  it("origem vazia: explica, e só continua depois da escolha", () => {
    const { onSync } = montar({ ...backup, lastError: ORIGEM_VAZIA, lastErrorCode: "origem_vazia" });
    const aviso = botao(/Decidir sobre o backup de Fotos/);
    expect(aviso).toHaveTextContent("Pasta de origem vazia");
    expect(aviso.title + aviso.getAttribute("aria-label")).not.toMatch(/ressincroniz/i);
    fireEvent.click(aviso);
    const janela = screen.getByRole("dialog", { name: "Fazer o backup de Fotos mesmo assim?" });
    expect(janela).toHaveTextContent("nada é apagado do backup");
    expect(janela).toHaveTextContent("receber arquivos e ficar vazia de novo");
    expect(janela).not.toHaveTextContent(/enquanto a pasta estiver vazia/);
    expect(onSync).not.toHaveBeenCalled();
    fireEvent.click(within(janela).getByRole("button", { name: "Fazer o backup mesmo assim" }));
    expect(onSync).toHaveBeenCalledWith("b1", true);
  });

  it("destino trocado: a janela diz o que acontece com a pasta; tentar de novo não força", () => {
    const { onSync } = montar({ ...backup, modo: "daNuvem", lastError: DESTINO_TROCADO, lastErrorCode: "destino_trocado" });
    expect(screen.getByText("Confira a pasta do backup")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Fazer o backup mesmo assim" }));
    const janela = screen.getByRole("dialog");
    expect(janela).toHaveTextContent("baixa o que faltar");
    expect(janela).toHaveTextContent("/home/alguem/Fotos");
    fireEvent.click(within(janela).getByRole("button", { name: "Tentar de novo" }));
    expect(onSync).toHaveBeenCalledWith("b1", false);
  });

  it("devolução pendente só tenta de novo", () => {
    const { onSync } = montar({ ...backup, lastError: PENDENTE, lastErrorCode: "devolucao_pendente" });
    expect(screen.queryByRole("button", { name: "Fazer o backup mesmo assim" })).toBeNull();
    fireEvent.click(botao(/Tentar de novo em Fotos/));
    expect(onSync).toHaveBeenCalledWith("b1", false);
  });

  it("remover mostra espera e trava os botões da pasta", () => {
    const { onDelete, rerender } = montar(backup);
    fireEvent.click(botao(/Mais ações de Fotos/));
    fireEvent.click(screen.getByRole("menuitem", { name: "Remover" }));
    expect(screen.getByRole("dialog")).toHaveTextContent("Nada é apagado");
    fireEvent.click(botao("Remover"));
    expect(onDelete).toHaveBeenCalledWith("b1");
    rerender(
      <Folders profiles={[backup]} accounts={contas} onAddFolder={() => {}} onUpdate={async () => true}
        onDelete={() => {}} onSync={() => {}} notify={() => {}} removendo={["b1"]} />,
    );
    expect(screen.getByText("removendo…")).toBeVisible();
    expect(screen.getByText(/até um minuto/)).toBeVisible();
    expect(botao("Fazer backup de Fotos")).toBeDisabled();
    expect(screen.getByRole("switch")).toBeDisabled();
    expect(screen.queryByRole("button", { name: /Mais ações/ })).toBeNull();
  });

  it("escolher subpastas mostra o modo, sem controle, e fala em backup", async () => {
    vi.spyOn(api, "listLocalSubfolders").mockResolvedValue([]);
    montar(backup);
    fireEvent.click(botao(/Mais ações de Fotos/));
    fireEvent.click(screen.getByRole("menuitem", { name: "Escolher subpastas" }));
    const janela = screen.getByRole("dialog");
    expect(within(janela).getByText("Backup na nuvem")).toBeVisible();
    expect(within(janela).queryByRole("radio")).toBeNull();
    expect(janela).toHaveTextContent("não devem entrar no backup");
    await waitFor(() => expect(api.listLocalSubfolders).toHaveBeenCalledWith("b1", ""));
  });

  it("a Visão geral mostra o modo do backup", () => {
    render(
      <Dashboard
        snapshot={{ engineReady: true, paused: false, running: false, speed: 0, bytes: 0, totalBytes: 0, errors: 0, transfers: [], jobs: 0 }}
        accounts={contas} profiles={[{ ...backup, lastSync: null }]} activity={[]} usage={[]} emails={{}}
        onRefreshUsage={() => {}} onSyncAll={() => {}} onTogglePause={() => {}} onAddAccount={() => {}}
        onOpenActivity={() => {}} onOpenFolders={() => {}} onSyncProfile={() => {}} onDeleteAccount={async () => {}}
      />,
    );
    expect(screen.getByText("Backup na nuvem")).toBeVisible();
    expect(screen.getByText("primeiro backup")).toBeVisible();
    expect(botao("Fazer backup de Fotos")).toBeEnabled();
  });
});

describe("erros do backup em palavras", () => {
  it.each([
    [ORIGEM_VAZIA, "origem_vazia"],
    [DESTINO_TROCADO, "destino_trocado"],
    ["“timeout 503.pst” não foi copiado: i/o timeout", "arquivo_falhou"],
    ["parte da origem não pôde ser lida: “permission denied”", "origem_parcial"],
    ["uma cópia iniciada na última vez pode ainda estar em andamento", "motor_anterior"],
    [PENDENTE, "devolucao_pendente"],
  ])("reconhece pelo código, não pela frase: %s", (texto, id) => {
    const causa = causaDoErro(texto, id)!;
    expect(causa.id).toBe(id);
    expect(causaDoErro("outra frase", id)?.id).toBe(id);
    expect(causaDoErro(texto)?.id).not.toBe(id);
    expect(traduzir(EN, causa.titulo)).not.toBe(causa.titulo);
    expect(traduzir(EN, causa.acao)).not.toBe(causa.acao);
  });

  it.each([
    ["arquivo_falhou", "Arquivo não copiado"],
    ["origem_parcial", "Backup incompleto"],
    ["sinal_ocupado", "Uma pasta no lugar errado"],
  ])("%s: título curto, a mensagem inteira no cartão, e o botão tenta de novo", (codigo, titulo) => {
    const texto =
      "“Contas/i-o timeout e rate limit.pst” não foi copiado (e mais 2 arquivo(s)): está aberto em outro programa. Feche-o e tente de novo. O resto do backup continua.";
    const { onSync } = montar({ ...backup, lastError: texto, lastErrorCode: codigo });
    expect(screen.getByText(titulo)).toBeVisible();
    expect(screen.getByText(texto)).toBeVisible();
    expect(screen.queryByText(/provedor|conexão/i)).toBeNull();
    fireEvent.click(botao(/Tentar de novo em Fotos/));
    expect(onSync).toHaveBeenCalledWith("b1", false);
  });

  it("código que a tela não conhece: a causa vem do texto, com a saída dela", () => {
    const adiada = "não foi possível listar a nuvem agora; a rodada fica para depois: ";
    const rede = causaDoErro(`${adiada}dial tcp: lookup x: no such host`, "listagem_adiada");
    expect(rede?.id).toBe("rede");
    const onOpenAccounts = vi.fn();
    montar(
      { ...backup, lastError: `${adiada}oauth2: "invalid_grant"`, lastErrorCode: "listagem_adiada" },
      { onOpenAccounts },
    );
    expect(screen.getByText("Autorização expirada")).toBeVisible();
    fireEvent.click(botao("Ir para Contas"));
    expect(onOpenAccounts).toHaveBeenCalled();
    expect(causaDoErro("nada conhecido", "listagem_adiada")).toBeNull();
    // Estas duas a tela trata de outro jeito.
    expect(causaDoErro("too many deletes: permission denied", "exclusoes")).toBeNull();
    expect(causaDoErro("i/o timeout", "todos_mudaram")).toBeNull();
  });

  it.each([
    "Links fora do backup",
    "Confira o seu backup",
    "Cópia anterior ainda em andamento",
    "Backup incompleto",
  ])("a atividade traduz o título gravado: %s", (titulo) => {
    expect(traduzir(EN, titulo)).not.toBe(titulo);
  });

  it("o aviso na tela não manda escolher Ressincronizar; os outros erros ficam como vieram", () => {
    const aviso = mensagemDoErro({ code: "origem_vazia", message: ORIGEM_VAZIA });
    expect(aviso).toMatch(/^Pasta de origem vazia\./);
    expect(aviso).toMatch(/abra Pastas/);
    expect(aviso).not.toMatch(/ressincroniz/i);
    expect(mensagemDoErro({ code: "rede", message: "texto do motor" })).toBe("texto do motor");
  });
});

describe("pedidos de backup", () => {
  it("o aviso diz backup, e o erro de origem vazia usa o texto da tela", async () => {
    vi.spyOn(api, "listProfiles").mockResolvedValue([backup]);
    const rodar = vi.spyOn(api, "startSync").mockResolvedValue({} as never);
    const notify = vi.fn();
    const { result } = renderHook(() => useProfiles(notify, () => {}));
    await act(() => result.current.refreshProfiles());
    await act(() => result.current.syncProfile("b1"));
    expect(notify).toHaveBeenLastCalledWith("Backup iniciado.", "ok");
    rodar.mockRejectedValue({ code: "origem_vazia", message: ORIGEM_VAZIA });
    await act(() => result.current.syncProfile("b1"));
    expect(notify.mock.lastCall?.[0]).not.toMatch(/ressincroniz/i);
  });

  it("enquanto remove, a pasta aparece em removendo; depois sai, mesmo se falhar", async () => {
    let recusar = (_: unknown) => {};
    vi.spyOn(api, "deleteProfile").mockReturnValue(new Promise((_, nao) => (recusar = nao)));
    const { result } = renderHook(() => useProfiles(vi.fn(), () => {}));
    let fim = Promise.resolve();
    act(() => void (fim = result.current.deleteProfile("b1")));
    expect(result.current.removendo).toEqual(["b1"]);
    await act(async () => {
      recusar(new Error("não deu"));
      await fim;
    });
    expect(result.current.removendo).toEqual([]);
  });

  it("Sincronizar agora inclui o backup com restos do outro motor", async () => {
    const rodar = vi.spyOn(api, "startSync").mockResolvedValue({} as never);
    const { result } = renderHook(() => useEngineStatus([{ ...backup, deletesBlocked: true }], vi.fn()));
    await act(() => result.current.syncAll());
    expect(rodar).toHaveBeenCalledWith("b1", false);
  });
});

describe("prévia de um backup", () => {
  const vazio = { quantos: 0, bytes: 0, nomes: [] };
  const previa: Previa = {
    enviar: vazio, baixar: vazio, apagarAqui: vazio, apagarNaNuvem: vazio, conflitos: vazio,
    barrada: null, ressincroniza: false, parcial: false, feitaEm: 1,
  };
  function abrir() {
    const onSync = vi.fn(async () => {});
    render(
      <PreviaModal profile={backup} profiles={[backup]} onClose={() => {}} onSync={onSync} onDelete={async () => {}} />,
    );
    return onSync;
  }

  it("tamanho desconhecido não vira 0 B, e o texto fala do backup", async () => {
    vi.spyOn(api, "previewSync").mockResolvedValue({
      ...previa,
      enviar: { quantos: 2, bytes: null, nomes: ["a", "b"] },
    });
    const onSync = abrir();
    expect(await screen.findByText(/2 arquivos vão para a nuvem/)).toBeVisible();
    expect(screen.getByRole("dialog")).not.toHaveTextContent("0 B");
    expect(screen.getByText(/Nada é apagado no backup/)).toBeVisible();
    fireEvent.click(botao("Fazer backup agora"));
    await waitFor(() => expect(onSync).toHaveBeenCalledWith(false));
  });

  it("sem nada a copiar, não diz que os dois lados estão iguais", async () => {
    vi.spyOn(api, "previewSync").mockResolvedValue(previa);
    abrir();
    expect(await screen.findByText(/Nada a copiar/)).toBeVisible();
    expect(screen.queryByText(/dois lados estão iguais/)).toBeNull();
  });

  it("origem vazia oferece a saída ali mesmo", async () => {
    vi.spyOn(api, "previewSync").mockRejectedValue({ code: "origem_vazia", message: ORIGEM_VAZIA });
    const onSync = abrir();
    fireEvent.click(await screen.findByRole("button", { name: "Fazer o backup mesmo assim" }));
    await waitFor(() => expect(onSync).toHaveBeenCalledWith(true));
    expect(screen.queryByText(/ressincroniz/i)).toBeNull();
  });
});

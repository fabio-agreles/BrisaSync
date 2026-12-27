import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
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

describe("erro ao adicionar pasta", () => {
  const abrir = (onCreate = vi.fn(async () => {})) =>
    render(<AddFolderModal accounts={contas} onClose={() => {}} onCreate={onCreate} notify={() => {}} />);

  it("fica fora da parte que rola, é anunciado, e o foco vai ao campo que falta", () => {
    abrir();
    fireEvent.click(botao("Adicionar"));
    const aviso = screen.getByRole("alert");
    expect(aviso).toHaveTextContent("Escolha a pasta local.");
    expect(aviso.closest(".modal-body")).toBeNull();
    expect(aviso.closest('[role="dialog"]')).not.toBeNull();
    expect(screen.getByLabelText("Pasta local")).toHaveFocus();
  });

  it("o erro do motor aparece no mesmo lugar", async () => {
    abrir(vi.fn(async () => Promise.reject(new Error("esta pasta local já está em outra"))));
    fireEvent.change(screen.getByLabelText("Pasta local"), { target: { value: "/tmp/x" } });
    fireEvent.click(botao("Adicionar"));
    const aviso = await screen.findByRole("alert");
    expect(aviso).toHaveTextContent("já está em outra");
    expect(aviso.closest(".modal-body")).toBeNull();
  });

  it("só o backup do computador não promete criar a pasta", () => {
    abrir();
    expect(screen.getByText("A pasta é criada se não existir.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("radio", { name: /Backup do computador/ }));
    expect(screen.queryByText("A pasta é criada se não existir.")).toBeNull();
    fireEvent.click(screen.getByRole("radio", { name: /Backup da nuvem/ }));
    expect(screen.getByText("A pasta é criada se não existir.")).toBeInTheDocument();
  });
});

describe("foco devolvido", () => {
  it("ao fechar Adicionar pasta, que abre com o foco numa opção", () => {
    function Tela() {
      const [aberta, setAberta] = useState(false);
      return (
        <>
          <button onClick={() => setAberta(true)}>Abrir</button>
          {aberta ? (
            <AddFolderModal
              accounts={contas}
              onClose={() => setAberta(false)}
              onCreate={async () => {}}
              notify={() => {}}
            />
          ) : null}
        </>
      );
    }
    render(<Tela />);
    act(() => botao("Abrir").focus());
    fireEvent.click(botao("Abrir"));
    expect(screen.getByRole("radio", { name: /Dois sentidos/ })).toHaveFocus();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(botao("Abrir")).toHaveFocus();
  });

  it("ao fechar Importar configurações", async () => {
    render(<Portabilidade notify={() => {}} />);
    act(() => botao("Importar").focus());
    fireEvent.click(botao("Importar"));
    // Um botão desligado perderia o foco no navegador.
    expect(botao("Importar")).toBeEnabled();
    await screen.findByRole("dialog");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(botao("Importar")).toHaveFocus();
  });
});

describe("linha de pasta em Arquivos", () => {
  it.each(["Enter", " "])("a tecla %j num botão da linha não abre a pasta", async (key) => {
    vi.spyOn(api, "listRemote").mockResolvedValue([
      { name: "Projetos", path: "Projetos", size: 0, isDir: true, modified: null },
    ]);
    const onPath = vi.fn();
    render(
      <Files
        accounts={contas}
        account="pessoal"
        path=""
        onAccount={() => {}}
        onPath={onPath}
        onAddAccount={() => {}}
        notify={() => {}}
      />,
    );
    const copiar = await screen.findByRole("button", { name: "Copiar Projetos para outra nuvem" });
    // `false` = alguém chamou `preventDefault`, e o navegador não clicaria no botão.
    expect(fireEvent.keyDown(copiar, { key })).toBe(true);
    expect(onPath).not.toHaveBeenCalled();
    fireEvent.keyDown(copiar.closest("tr")!, { key });
    expect(onPath).toHaveBeenCalledWith("Projetos");
  });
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

describe("erro gravado em outro idioma", () => {
  const erro = {
    lastErrorCode: "arquivo_falhou",
    lastError: "“Outlook/caixa.pst” não foi copiado: está aberto em outro programa. Feche-o e tente de novo.",
  };
  it("mostra a mensagem inteira no mesmo idioma e o conselho traduzido no outro", () => {
    montarPastas({ ...pasta, ...erro });
    expect(screen.getByText(/Feche-o e tente de novo/)).toBeInTheDocument();
    cleanup();
    definirIdioma("en");
    montarPastas({ ...pasta, ...erro });
    expect(screen.queryByText(/Feche-o e tente de novo/)).toBeNull();
    expect(screen.getByText("Check the file and try again.")).toBeInTheDocument();
    // O nome do arquivo continua à mão, na dica.
    expect(screen.getByText("File not copied").closest("button")!.title).toContain("caixa.pst");
  });
});

describe("cópia entre nuvens", () => {
  const copia: ProgressoDaCopia = {
    id: 1,
    origem: { conta: "pessoal", caminho: "Projetos" },
    destino: { conta: "trabalho", caminho: "" },
    nome: "Projetos",
    fase: "terminada",
    feitos: 3,
    total: 3,
    bytes: 1,
    totalBytes: 1,
    pastas: [],
    cancelando: false,
    resultado: {
      copiados: 3,
      iguais: 0,
      iguaisSoNoTamanho: false,
      diferentes: 0,
      semComoSaber: 0,
      ocupados: 0,
      falhas: 0,
      nomesDiferentes: [],
      nomesSemComoSaber: [],
      nomesOcupados: [],
      detalhesDasFalhas: [],
      conferencia: { conferem: 2, divergem: 1, semComoSaber: 0, soTamanho: false, nomes: ["a.txt"] },
      conferenciaPulada: false,
      cancelada: false,
      erro: null,
      sobrou: false,
    },
  };
  const mostrar = (item: ProgressoDaCopia) =>
    render(
      <CopiaEntreNuvens copia={item} profiles={[]} onCancelar={() => {}} onPular={() => {}} onDispensar={() => {}} />,
    );

  it("conferência com diferença não vira só “Cópia concluída”", () => {
    mostrar(copia);
    expect(screen.getByRole("status")).toHaveTextContent("Cópia concluída com diferenças. 3 arquivos copiados.");
    expect(screen.getByText("Na conferência, 1 está diferente da origem ou falta no destino.")).toBeInTheDocument();
  });

  it("o aviso de demora aparece quando os arquivos vão ao lugar", () => {
    mostrar({ ...copia, fase: "enviando", resultado: null });
    expect(screen.queryByText(/Muitos arquivos pequenos/)).toBeNull();
    cleanup();
    mostrar({ ...copia, fase: "movendo", resultado: null });
    expect(screen.getByText(/Muitos arquivos pequenos/)).toBeInTheDocument();
  });

  const janela = (conta: string) =>
    render(
      <CopiarParaNuvemModal
        contas={contas.filter((outra) => outra.name !== conta)}
        conta={conta}
        deGoogle={conta === "pessoal"}
        item={{ name: "Projetos", path: "Projetos", size: 0, isDir: true, modified: null }}
        onClose={() => {}}
        onComecou={() => {}}
      />,
    );

  it("só fala dos documentos do Google quando a origem é o Google Drive", () => {
    janela("pessoal");
    expect(screen.getByText(/viram arquivos do Office/)).toBeInTheDocument();
    expect(screen.getByText(/Pastas vazias não são copiadas/)).toBeInTheDocument();
    cleanup();
    janela("trabalho");
    expect(screen.queryByText(/viram arquivos do Office/)).toBeNull();
    expect(screen.getByText(/Pastas vazias não são copiadas/)).toBeInTheDocument();
    expect(screen.getByText(/Deixe o app aberto até terminar/)).toBeInTheDocument();
  });

  it("o erro fica acima dos botões", async () => {
    vi.spyOn(api, "copyBetweenClouds").mockRejectedValue(new Error("esta conta está ocupada"));
    janela("trabalho");
    fireEvent.click(botao("Copiar"));
    expect((await screen.findByRole("alert")).closest(".modal-body")).toBeNull();
  });
});

describe("Lixeira", () => {
  const item = (id: string, profileId: string, dias: number): TrashItem => ({
    id,
    name: "a.txt",
    relativePath: `${profileId}/a.txt`,
    size: 10,
    deletedAt: Date.now() - dias * 86_400_000,
    profileId,
  });
  const abrir = async (itens: TrashItem[]) => {
    vi.spyOn(api, "listTrash").mockResolvedValue(itens);
    const onCountChange = vi.fn();
    render(
      <Trash notify={() => {}} onCountChange={onCountChange} profiles={[pasta]} accounts={contas} />,
    );
    await screen.findAllByText("a.txt");
    return onCountChange;
  };

  it("com a pasta no app, as versões ficam só na janela de versões", async () => {
    const contar = await abrir([item("1", "p1", 1), item("2", "p1", 2), item("3", "p1", 3)]);
    expect(botao("Versões anteriores de a.txt")).toHaveTextContent("Versões anteriores (3)");
    expect(screen.queryByRole("button", { name: /versões guardadas de/ })).toBeNull();
    // O contador da barra lateral conta o que a lista mostra.
    expect(contar).toHaveBeenLastCalledWith(1);
  });

  it("sem a pasta no app, as versões antigas continuam ao alcance", async () => {
    await abrir([item("1", "saiu", 1), item("2", "saiu", 2)]);
    expect(screen.queryByRole("button", { name: /^Versões anteriores de/ })).toBeNull();
    fireEvent.click(botao("2 versões guardadas de a.txt"));
    expect(screen.getAllByRole("button", { name: /^Restaurar a\.txt/ })).toHaveLength(2);
  });

  it("esvaziar avisa que as versões anteriores vão junto", async () => {
    await abrir([item("1", "p1", 1)]);
    fireEvent.click(botao("Esvaziar lixeira"));
    expect(screen.getByRole("dialog")).toHaveTextContent(/versões anteriores/);
  });
});

describe("Ajustes: Mais opções", () => {
  const abrir = async (extra: Partial<Settings> = {}) => {
    const settings = { ...(await demoBackend.getSettings()), ...extra };
    const tela = render(<AbaSincronizacao settings={settings} onUpdate={vi.fn()} notify={vi.fn()} />);
    await act(async () => {});
    const trocar = (mais: Partial<Settings>) =>
      tela.rerender(
        <AbaSincronizacao settings={{ ...settings, ...mais }} onUpdate={vi.fn()} notify={vi.fn()} />,
      );
    return { grupo: screen.getByText("Mais opções").closest("details")!, trocar };
  };

  it("fechado sem nada ligado; regras e modelos ficam à vista", async () => {
    const { grupo } = await abrir();
    expect(grupo).not.toHaveAttribute("open");
    for (const titulo of ["Quando sincronizar sozinho", "Banda", "Rede"]) {
      expect(grupo).toContainElement(screen.getByRole("heading", { name: titulo, hidden: true }));
    }
    expect(grupo).not.toContainElement(screen.getByRole("heading", { name: "Regras de ignorar" }));
    expect(grupo).not.toContainElement(screen.getByRole("switch", { name: "Modelo Office" }));
  });

  it.each<Partial<Settings>>([
    { janelaInicio: 0, janelaFim: 60 },
    { pausarNaBateria: 30 },
    { pausarEmRedeLimitada: true },
    { bandwidthUp: "5M" },
    { bandwidthDown: "800k" },
    { proxy: "http://proxy.empresa:3128" },
    { proxy: "ftp://ruim" },
  ])("abre sozinho com %j", async (extra) => {
    expect((await abrir(extra)).grupo).toHaveAttribute("open");
  });

  it("abre quando o ajuste chega depois e não se fecha ao desligar", async () => {
    const { grupo, trocar } = await abrir();
    trocar({ pausarNaBateria: 30 });
    expect(grupo).toHaveAttribute("open");
    trocar({ pausarNaBateria: null });
    expect(grupo).toHaveAttribute("open");
  });

  it("o limite diz o que acontece nas pastas enormes", async () => {
    await abrir();
    expect(
      screen.getByText(
        "Para e pergunta antes de apagar mais que isto ou mais da metade da pasta. Em pastas muito grandes, só a partir de 1% dos arquivos.",
      ),
    ).toBeInTheDocument();
  });

  it("as regras do modelo aparecem na confirmação", async () => {
    await abrir({ ignoreRules: [] });
    expect(screen.queryByText(/__pycache__/)).toBeNull();
    fireEvent.click(screen.getByRole("switch", { name: "Modelo Programação" }));
    expect(screen.getByRole("dialog")).toHaveTextContent("__pycache__/");
  });
});

describe("volume na Visão geral", () => {
  it("vem recolhido e lembra a escolha", () => {
    const { unmount } = render(<VolumePorDia historico={[]} />);
    const abrir = botao("Dados copiados por dia");
    expect(abrir).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText(/A contagem começa/)).toBeNull();
    fireEvent.click(abrir);
    expect(abrir).toHaveAttribute("aria-expanded", "true");
    unmount();
    render(<VolumePorDia historico={[]} />);
    expect(screen.getByText(/A contagem começa/)).toBeInTheDocument();
    fireEvent.click(botao("Dados copiados por dia"));
    cleanup();
    render(<VolumePorDia historico={[]} />);
    expect(screen.queryByText(/A contagem começa/)).toBeNull();
  });
});

describe("chegar a um ajuste pela busca", () => {
  it("Ctrl+K leva a Ajustes, e o que está em uso em Mais opções já aparece aberto", async () => {
    window.matchMedia = vi.fn().mockReturnValue({
      matches: false,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    });
    const base = await demoBackend.getSettings();
    vi.spyOn(demoBackend, "getSettings").mockResolvedValue({ ...base, pausarNaBateria: 30 });
    render(<App />);
    await screen.findByRole("button", { name: /^Ajustes/ });
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    fireEvent.change(await screen.findByRole("combobox"), { target: { value: "ajustes" } });
    fireEvent.click(await screen.findByRole("option", { name: /Ajustes/ }));
    fireEvent.click(await screen.findByRole("tab", { name: "Sincronização" }));
    await waitFor(() =>
      expect(screen.getByText("Mais opções").closest("details")).toHaveAttribute("open"),
    );
    expect(screen.getByRole("combobox", { name: "Esperar a tomada com pouca bateria" })).toHaveValue("30");
  });
});

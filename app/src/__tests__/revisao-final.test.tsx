import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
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

import "@testing-library/jest-dom/vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CopiaEntreNuvens } from "../components/CopiaEntreNuvens";
import { useCopiaEntreNuvens } from "../hooks/useCopiaEntreNuvens";
import { api } from "../lib/bridge";
import type { Account, Profile, ProgressoDaCopia, ResultadoDaCopia } from "../lib/types";
import { Files } from "../views/Files";

const contas: Account[] = [
  { name: "pessoal", provider: "drive", label: "Google Drive", clientOrigem: "brisasync" },
  { name: "trabalho", provider: "onedrive", label: "OneDrive", clientOrigem: "brisasync" },
];

const resultado = (extra: Partial<ResultadoDaCopia> = {}): ResultadoDaCopia => ({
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
  conferencia: { conferem: 3, divergem: 0, semComoSaber: 0, soTamanho: false, nomes: [] },
  conferenciaPulada: false,
  cancelada: false,
  erro: null,
  sobrou: false,
  ...extra,
});

const copia = (extra: Partial<ProgressoDaCopia> = {}): ProgressoDaCopia => ({
  id: 1,
  origem: { conta: "pessoal", caminho: "Projetos" },
  destino: { conta: "trabalho", caminho: "Documentos" },
  nome: "Projetos",
  fase: "enviando",
  feitos: 0,
  total: 4,
  bytes: 1024 * 1024,
  totalBytes: 4 * 1024 * 1024,
  pastas: [],
  cancelando: false,
  resultado: null,
  ...extra,
});

const nada = () => {};

function tela(accounts = contas, extra = {}) {
  return render(
    <Files
      accounts={accounts}
      account="pessoal"
      path=""
      onAccount={nada}
      onPath={nada}
      onAddAccount={nada}
      notify={nada}
      {...extra}
    />,
  );
}

function painel(c: ProgressoDaCopia, profiles: Profile[] = []) {
  const acoes = { onCancelar: vi.fn(), onPular: vi.fn(), onDispensar: vi.fn() };
  render(<CopiaEntreNuvens copia={c} profiles={profiles} {...acoes} />);
  return acoes;
}

beforeEach(() => {
  vi.spyOn(api, "listRemote").mockImplementation(async (conta, caminho) =>
    conta === "pessoal" && caminho === ""
      ? [
          { name: "Projetos", path: "Projetos", size: 0, isDir: true, modified: null },
          { name: "nota.txt", path: "nota.txt", size: 5, isDir: false, modified: null },
        ]
      : caminho === ""
        ? [{ name: "Documentos", path: "Documentos", size: 0, isDir: true, modified: null }]
        : [],
  );
  vi.spyOn(api, "folderSize").mockRejectedValue(new Error("x"));
});
afterEach(() => vi.restoreAllMocks());

describe("Arquivos: copiar para outra nuvem", () => {
  it("só oferece a ação com duas contas", async () => {
    const { unmount } = tela([contas[0]]);
    await screen.findByText("nota.txt");
    expect(screen.queryByRole("button", { name: /Copiar .* para outra nuvem/ })).toBeNull();
    unmount();
    tela();
    expect(
      await screen.findByRole("button", { name: "Copiar Projetos para outra nuvem" }),
    ).toBeEnabled();
    expect(screen.getByRole("button", { name: "Copiar nota.txt para outra nuvem" })).toBeEnabled();
  });

  it("escolhe conta e pasta, avisa antes e começa", async () => {
    const copiar = vi.spyOn(api, "copyBetweenClouds").mockResolvedValue(7);
    const onCopiaIniciada = vi.fn();
    tela(contas, { onCopiaIniciada });
    fireEvent.click(await screen.findByRole("button", { name: "Copiar Projetos para outra nuvem" }));
    const dialogo = within(screen.getByRole("dialog"));
    // Só as outras contas.
    expect(dialogo.getAllByRole("option").map((o) => o.textContent)).toEqual([
      "trabalho · OneDrive",
    ]);
    expect(dialogo.getByText(/passam por este computador/)).toBeInTheDocument();
    expect(dialogo.getByText(/arquivos do Office/)).toBeInTheDocument();
    expect(dialogo.getByText(/Nada é apagado nem substituído/)).toBeInTheDocument();
    expect(dialogo.getByText(/Muitos arquivos pequenos demoram/)).toBeInTheDocument();
    expect(dialogo.getByText(/no destino esperam até a cópia terminar/)).toBeInTheDocument();
    fireEvent.click(await dialogo.findByTitle("Usar Documentos"));
    fireEvent.click(dialogo.getByRole("button", { name: "Copiar" }));
    await waitFor(() => expect(onCopiaIniciada).toHaveBeenCalled());
    expect(copiar).toHaveBeenCalledWith(
      { conta: "pessoal", caminho: "Projetos" },
      { conta: "trabalho", caminho: "Documentos" },
    );
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("uma recusa fica no diálogo", async () => {
    vi.spyOn(api, "copyBetweenClouds").mockRejectedValue({ message: "já há uma cópia" });
    tela();
    fireEvent.click(await screen.findByRole("button", { name: "Copiar nota.txt para outra nuvem" }));
    fireEvent.click(screen.getByRole("button", { name: "Copiar" }));
    expect(await screen.findByText("já há uma cópia")).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("com uma cópia em curso não começa outra", async () => {
    tela(contas, { copiando: true });
    const botao = await screen.findByRole("button", { name: "Copiar Projetos para outra nuvem" });
    expect(botao).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(botao);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("ao começar, o foco volta ao botão da linha e fica nele", async () => {
    vi.spyOn(api, "copyBetweenClouds").mockResolvedValue(7);
    const Tela = () => {
      const [copiando, setCopiando] = useState(false);
      return (
        <Files
          accounts={contas}
          account="pessoal"
          path=""
          onAccount={nada}
          onPath={nada}
          onAddAccount={nada}
          notify={nada}
          copiando={copiando}
          onCopiaIniciada={() => setCopiando(true)}
        />
      );
    };
    render(<Tela />);
    const botao = await screen.findByRole("button", { name: "Copiar Projetos para outra nuvem" });
    botao.focus();
    fireEvent.click(botao);
    fireEvent.click(screen.getByRole("button", { name: "Copiar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(botao).toHaveAttribute("aria-disabled", "true");
    // Desabilitado de verdade, o navegador tiraria o foco dele.
    expect(botao).not.toBeDisabled();
    expect(botao).toHaveFocus();
  });

  it("o erro do diálogo também chega em palavras", async () => {
    vi.spyOn(api, "copyBetweenClouds").mockRejectedValue({
      message: "rclone operations/fsinfo: dial tcp: lookup x: no such host",
    });
    tela();
    fireEvent.click(await screen.findByRole("button", { name: "Copiar nota.txt para outra nuvem" }));
    fireEvent.click(screen.getByRole("button", { name: "Copiar" }));
    expect(await screen.findByText(/Sem conexão com a nuvem\. Confira a internet/)).toBeInTheDocument();
    expect(screen.queryByText(/rclone/)).toBeNull();
  });
});

describe("painel da cópia", () => {
  it("mostra o andamento, as pastas que esperam e cancela", () => {
    const pasta = { id: "p1", account: "trabalho", remotePath: "Documentos" } as Profile;
    const acoes = painel(copia({ pastas: ["p1"] }), [pasta]);
    expect(screen.getByText("Enviando: 1,0 MB de 4,0 MB")).toBeInTheDocument();
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "25");
    expect(screen.getByText(/trabalho:Documentos espera a cópia terminar/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(acoes.onCancelar).toHaveBeenCalled();
  });

  it("sem o tamanho total não inventa porcentagem", () => {
    painel(copia({ totalBytes: null }));
    expect(screen.getByText("Enviando: 1,0 MB")).toBeInTheDocument();
    expect(screen.getByRole("progressbar")).not.toHaveAttribute("aria-valuenow");
  });

  it("a conferência final pode ser pulada", () => {
    const acoes = painel(copia({ fase: "verificando" }));
    fireEvent.click(screen.getByRole("button", { name: "Pular conferência" }));
    expect(acoes.onPular).toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Cancelar" })).toBeNull();
  });

  it("separa copiados, iguais, diferentes, sem saber, ocupados e falhas", () => {
    const acoes = painel(
      copia({
        fase: "terminada",
        resultado: resultado({
          iguais: 2,
          iguaisSoNoTamanho: true,
          diferentes: 1,
          nomesDiferentes: ["b.txt"],
          semComoSaber: 1,
          nomesSemComoSaber: ["ata.docx"],
          ocupados: 1,
          nomesOcupados: ["c.txt"],
          falhas: 2,
          detalhesDasFalhas: [
            { nome: "d.txt", motivo: "não chegou inteiro" },
            { nome: "e.txt", motivo: "mudou" },
          ],
          conferencia: { conferem: 1, divergem: 1, semComoSaber: 1, soTamanho: true, nomes: ["x"] },
        }),
      }),
    );
    for (const texto of [
      "3 arquivos copiados.",
      "2 já existiam, com o mesmo tamanho.",
      /1 já existia com outro conteúdo e ficou como estava/,
      /1 já existia e não dá para saber se é igual/,
      /1 não foi copiado porque o lugar foi ocupado/,
      /2 não foram copiados/,
      /1 está diferente da origem/,
      /1 confere pelo tamanho/,
      /1 não deu para conferir/,
    ]) {
      expect(screen.getByText(texto)).toBeInTheDocument();
    }
    for (const nome of [/b\.txt/, /ata\.docx/, /c\.txt/, /d\.txt \(não chegou inteiro\)/]) {
      expect(screen.getByText(nome)).toBeInTheDocument();
    }
    fireEvent.click(screen.getByRole("button", { name: "Fechar" }));
    expect(acoes.onDispensar).toHaveBeenCalled();
  });

  it("pular a conferência não é falha, e cancelada diz o que sobra", () => {
    painel(
      copia({
        fase: "terminada",
        resultado: resultado({
          copiados: 0,
          conferencia: null,
          cancelada: true,
          sobrou: true,
        }),
      }),
    );
    expect(screen.getByText("Cópia cancelada")).toBeInTheDocument();
    expect(screen.getByText(/Repetir a cópia aproveita/)).toBeInTheDocument();
    expect(screen.queryByText(/não foram copiados/)).toBeNull();
  });

  it("o motor que parou aparece como erro", () => {
    painel(copia({ fase: "terminada", resultado: resultado({ erro: "o motor parou" }) }));
    expect(screen.getByText("A cópia parou antes do fim")).toBeInTheDocument();
    expect(screen.getByText("o motor parou")).toBeInTheDocument();
  });
});

describe("leitor de tela e textos do motor", () => {
  const mostrar = (c: ProgressoDaCopia) => (
    <CopiaEntreNuvens copia={c} profiles={[]} onCancelar={nada} onPular={nada} onDispensar={nada} />
  );

  it("anuncia só a mudança de fase e o fim, sem os números que correm", () => {
    const { rerender } = render(mostrar(copia()));
    const anuncio = screen.getByRole("status");
    expect(anuncio).toHaveTextContent("Copiando “Projetos”: enviando os arquivos");
    const antes = anuncio.textContent;
    rerender(mostrar(copia({ bytes: 3 * 1024 * 1024 })));
    expect(screen.getByRole("status")).toBe(anuncio);
    expect(anuncio.textContent).toBe(antes);
    rerender(mostrar(copia({ fase: "movendo", feitos: 1 })));
    expect(anuncio).toHaveTextContent("pondo os arquivos no lugar");
    rerender(mostrar(copia({ fase: "terminada", resultado: resultado() })));
    expect(screen.getByRole("status")).toBe(anuncio);
    expect(anuncio).toHaveTextContent("Cópia concluída. 3 arquivos copiados.");
  });

  it("cancelando, o botão segue com o foco", () => {
    const { rerender } = render(mostrar(copia()));
    const botao = screen.getByRole("button", { name: "Cancelar" });
    botao.focus();
    rerender(mostrar(copia({ cancelando: true })));
    expect(screen.getByRole("button", { name: "Cancelando…" })).toHaveFocus();
    expect(botao).not.toBeDisabled();
  });

  it("um texto do motor que escape vira causa e saída", () => {
    render(
      mostrar(
        copia({
          fase: "terminada",
          resultado: resultado({
            erro: "googleapi: Error 403: storageQuotaExceeded",
            falhas: 1,
            detalhesDasFalhas: [{ nome: "a.txt", motivo: "open /x: permission denied" }],
          }),
        }),
      ),
    );
    expect(screen.getByText(/Sem espaço\. Libere espaço/)).toBeInTheDocument();
    expect(screen.getByText(/a\.txt \(Sem permissão\./)).toBeInTheDocument();
    expect(screen.queryByText(/googleapi|permission denied/)).toBeNull();
  });
});

describe("acompanhar a cópia", () => {
  function Sonda() {
    const { copia: atual, dispensar } = useCopiaEntreNuvens(nada);
    return (
      <button onClick={() => void dispensar()}>{atual ? atual.fase : "nenhuma"}</button>
    );
  }

  it("acha a cópia ao abrir, segue até o fim e some ao dispensar", async () => {
    vi.useFakeTimers();
    try {
      const estado = vi.spyOn(api, "cloudCopyStatus").mockResolvedValue(copia());
      const dispensar = vi.spyOn(api, "dismissCloudCopy").mockResolvedValue();
      render(<Sonda />);
      await act(async () => {});
      expect(screen.getByText("enviando")).toBeInTheDocument();
      estado.mockResolvedValue(copia({ fase: "terminada", resultado: resultado() }));
      await act(async () => void (await vi.advanceTimersByTimeAsync(1100)));
      expect(screen.getByText("terminada")).toBeInTheDocument();
      const vezes = estado.mock.calls.length;
      await act(async () => void (await vi.advanceTimersByTimeAsync(5000)));
      expect(estado.mock.calls.length).toBe(vezes);
      estado.mockResolvedValue(null);
      await act(async () => void fireEvent.click(screen.getByRole("button")));
      expect(dispensar).toHaveBeenCalled();
      expect(screen.getByText("nenhuma")).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });
});

import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { VersoesModal } from "../components/VersoesModal";
import { api } from "../lib/bridge";
import type { Account, Modo, Profile, TrashItem, Versao } from "../lib/types";
import * as escolha from "../lib/escolherPasta";
import * as formato from "../lib/format";
import { diasDaVersao } from "../lib/format";
import { agruparPorCaminho, arquivoNaPasta, formasDoCaminho } from "../lib/versoes";
import { Files } from "../views/Files";
import { Trash } from "../views/Trash";

const pasta = (id: string, account: string, remotePath: string, modo?: Modo) =>
  ({ id, account, remotePath, localPath: `/home/ana/${id}`, modo }) as unknown as Profile;

const QUANDO = new Date(2026, 11, 22, 10, 10).getTime();
const versao = (id: string, extra: Partial<Versao> = {}): Versao => ({
  id,
  quando: QUANDO,
  soDia: false,
  tamanho: 2048,
  onde: "computador",
  ...extra,
});
const daNuvem = versao("nuvem:p/2026-12-21/a.txt", {
  quando: Date.UTC(2026, 11, 21, 12),
  soDia: true,
  tamanho: 1024,
  onde: "nuvem",
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("arquivoNaPasta", () => {
  const contas = [
    { name: "g", provider: "drive" },
    { name: "o", provider: "onedrive" },
  ] as Account[];
  const pastas = [pasta("raiz", "o", ""), pasta("docs", "g", "Docs/2026"), pasta("novo", "g", "X", "tresSentidos" as Modo)];
  const achar = (conta: string, caminho: string) => {
    const achado = arquivoNaPasta(pastas, contas, conta, caminho);
    return achado && [achado.pasta.id, achado.caminho];
  };

  it("diz a pasta e o caminho dentro dela", () => {
    expect(achar("g", "Docs/2026/sub/a.txt")).toEqual(["docs", "sub/a.txt"]);
    expect(achar("o", "a.txt")).toEqual(["raiz", "a.txt"]);
    // Nome parecido, outra conta e a própria pasta não são de dentro dela.
    expect(achar("g", "Docs/2026b/a.txt")).toBeNull();
    expect(achar("g", "Docs/2026")).toBeNull();
    expect(achar("x", "a.txt")).toBeNull();
  });

  it("no OneDrive e no Dropbox, maiúsculas não separam pastas; no Google Drive, sim", () => {
    expect(achar("g", "docs/2026/a.txt")).toBeNull();
    expect(arquivoNaPasta([pasta("d", "o", "Docs")], contas, "o", "docs/A.txt")?.caminho).toBe("A.txt");
  });

  it("um modo que esta versão não conhece não oferece versões", () => {
    expect(achar("g", "X/a.txt")).toBeNull();
  });
});

it("procura o nome com o acento junto e com ele separado", () => {
  expect(formasDoCaminho("a.txt")).toEqual(["a.txt"]);
  const [junto, separado] = ["Relat\u00f3rio.txt", "Relato\u0301rio.txt"];
  expect(formasDoCaminho(junto)).toEqual([junto, separado]);
  expect(formasDoCaminho(separado)).toEqual([separado, junto]);
});

const item = (id: string, relativePath: string, deletedAt: number, profileId: string | null = "p") =>
  ({ id, name: relativePath.split("/").pop(), relativePath, size: 1024, deletedAt, profileId }) as TrashItem;

describe("Trash: várias versões do mesmo arquivo", () => {
  const lista = [
    item("p/r3/sub/a.txt", "p/sub/a.txt", 3000),
    item("p/r1/b.txt", "p/b.txt", 2500),
    item("p/r2/sub/a.txt", "p/sub/a.txt", 2000),
    item("p/sub/a.txt", "p/sub/a.txt", 1000),
    item("conflitos/1/a.txt", "conflitos/1/a.txt", 900, null),
    item("conflitos/2/a.txt", "conflitos/2/a.txt", 800, null),
  ];

  it("agrupa sem perder nenhuma e mostra a mais recente primeiro", () => {
    const grupos = agruparPorCaminho([lista[3], ...lista.slice(0, 3), ...lista.slice(4)]);
    expect(grupos.map((g) => g.map((i) => i.id))).toEqual([
      ["p/r3/sub/a.txt", "p/r2/sub/a.txt", "p/sub/a.txt"],
      ["p/r1/b.txt"],
      ["conflitos/1/a.txt"],
      ["conflitos/2/a.txt"],
    ]);
  });

  it("sem a pasta no app, as outras versões abrem na lista e também se restauram", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValue(lista);
    const restaurar = vi.spyOn(api, "restoreTrashItem").mockResolvedValue("/tmp/a.txt");
    const contar = vi.fn();
    render(<Trash notify={vi.fn()} onCountChange={contar} profiles={[]} />);

    const abrir = await screen.findByRole("button", { name: "3 versões guardadas de a.txt" });
    // A contagem é a de linhas da lista.
    expect(contar).toHaveBeenCalledWith(4);
    expect(screen.getAllByRole("button", { name: "Restaurar a.txt" })).toHaveLength(3);
    expect(abrir).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(abrir);
    expect(abrir).toHaveAttribute("aria-expanded", "true");
    const outras = screen.getAllByRole("button", { name: /^Restaurar a\.txt, guardada em / });
    expect(outras).toHaveLength(2);
    fireEvent.click(outras[1]);
    await waitFor(() => expect(restaurar).toHaveBeenCalledWith("p/sub/a.txt", expect.any(String)));
  });

  it("Versões anteriores só onde a pasta ainda está no app", async () => {
    vi.spyOn(api, "listTrash").mockResolvedValue([...lista, item("z/r/c.txt", "z/c.txt", 1, "z")]);
    const locais = vi.spyOn(api, "listVersions").mockResolvedValue([]);
    vi.spyOn(api, "listCloudVersions").mockResolvedValue([]);
    render(<Trash notify={vi.fn()} onCountChange={vi.fn()} profiles={[pasta("p", "g", "Docs")]} />);
    const botoes = await screen.findAllByRole("button", { name: /^Versões anteriores de/ });
    expect(botoes.map((b) => b.getAttribute("aria-label"))).toEqual([
      "Versões anteriores de a.txt",
      "Versões anteriores de b.txt",
    ]);
    fireEvent.click(botoes[0]);
    await waitFor(() => expect(locais).toHaveBeenCalledWith("p", ["sub/a.txt"]));
    expect(screen.getByRole("dialog", { name: "Versões anteriores" })).toBeInTheDocument();
  });
});

describe("Files: versões anteriores", () => {
  const contas = [{ name: "g", provider: "drive", label: "Google", clientOrigem: "usuario" }] as Account[];
  const entradas = [
    { name: "sub", path: "Docs/sub", isDir: true, size: 0, modified: null },
    { name: "a.txt", path: "Docs/a.txt", isDir: false, size: 10, modified: null },
  ];
  const tela = (path: string, pastas: Profile[]) => {
    vi.spyOn(api, "listRemote").mockResolvedValue(entradas as never);
    vi.spyOn(api, "folderSize").mockResolvedValue({ count: 0, bytes: 0, sizeless: 0 });
    const nada = vi.fn();
    render(
      <Files accounts={contas} account="g" path={path} onAccount={nada} onPath={nada} onAddAccount={nada} notify={nada} profiles={pastas} />,
    );
  };

  it("aparece no arquivo de uma pasta do app, nos três modos", async () => {
    const locais = vi.spyOn(api, "listVersions").mockResolvedValue([]);
    vi.spyOn(api, "listCloudVersions").mockResolvedValue([]);
    for (const modo of [undefined, "paraNuvem", "daNuvem"] as (Modo | undefined)[]) {
      tela("Docs", [pasta("p", "g", "Docs", modo)]);
      const botoes = await screen.findAllByRole("button", { name: /^Versões anteriores de/ });
      expect(botoes).toHaveLength(1);
      fireEvent.click(botoes[0]);
      await waitFor(() => expect(locais).toHaveBeenLastCalledWith("p", ["a.txt"]));
      cleanup();
    }
  });

  it("não aparece fora das pastas do app", async () => {
    tela("Docs", [pasta("p", "g", "Outra")]);
    await screen.findByText("a.txt");
    expect(screen.queryByRole("button", { name: /^Versões anteriores de/ })).toBeNull();
  });
});

describe("VersoesModal", () => {
  const abrir = (modo?: Modo, extra: { aoRestaurar?: () => void } = {}) => {
    const notify = vi.fn();
    render(
      <VersoesModal pasta={pasta("p", "g", "Docs", modo)} caminho="sub/a.txt" notify={notify} onClose={vi.fn()} {...extra} />,
    );
    return notify;
  };

  it("mostra quando, tamanho e onde, da mais recente para a mais antiga", async () => {
    vi.spyOn(api, "listVersions").mockResolvedValue([versao("computador:1")]);
    vi.spyOn(api, "listCloudVersions").mockResolvedValue([
      versao("nuvem:2", { onde: "nuvem", quando: QUANDO + 60_000 }),
      daNuvem,
    ]);
    abrir();
    await waitFor(() => expect(screen.getAllByRole("listitem")).toHaveLength(3));
    const linhas = screen.getAllByRole("listitem").map((li) => li.textContent);
    expect(linhas[0]).toMatch(/^Guardada em 22\/12\/2026.*10:11.*2,0 KB.*Na nuvem/);
    expect(linhas[1]).toMatch(/22\/12\/2026.*10:10.*2,0 KB.*Neste computador/);
    // Só se sabe o dia: a hora não é inventada.
    expect(linhas[2]).toMatch(/^Guardada .*21\/12\/2026.*1,0 KB.*Na nuvem/);
    expect(linhas[2]).not.toMatch(/\d\d:\d\d/);
    expect(screen.getByText(/até 20 por arquivo/)).toHaveTextContent(/as 3 mais recentes sempre, e as outras enquanto couberem em 500 MB/);
    expect(screen.getByText(/dia em que a versão deu lugar a outra/)).toBeInTheDocument();
    expect(screen.getByText(/feitas fora do BrisaSync não aparecem/)).toBeInTheDocument();
  });

  it("a pasta do dia de Greenwich vira os dias possíveis daqui, nunca um futuro", async () => {
    const dias = (fuso: string, agora?: number) => diasDaVersao(daNuvem.quando, agora, fuso);
    const [de, ate] = ["20/12/2026", "21/12/2026"];
    expect(dias("America/Sao_Paulo", Date.UTC(2026, 11, 30))).toEqual([de, ate]);
    // 22h de 20/12 em São Paulo: em Greenwich já é 21/12.
    expect(dias("America/Sao_Paulo", Date.UTC(2026, 11, 21, 1))).toEqual([de]);
    expect(dias("America/Sao_Paulo", Date.UTC(2026, 11, 21, 5))).toEqual([de, ate]);
    expect(dias("Asia/Tokyo", Date.UTC(2026, 11, 21, 1))).toEqual([ate]);
    expect(dias("UTC", Date.UTC(2026, 11, 30))).toEqual([ate]);

    vi.spyOn(formato, "diasDaVersao").mockReturnValue([de, ate]);
    vi.spyOn(api, "listVersions").mockResolvedValue([]);
    vi.spyOn(api, "listCloudVersions").mockResolvedValue([daNuvem]);
    abrir();
    expect(await screen.findByText(`Guardada entre ${de} e ${ate}`)).toBeVisible();
    const botao = `Restaurar como cópia a versão guardada entre ${de} e ${ate}`;
    expect(screen.getByRole("button", { name: botao })).toBeVisible();
  });

  it("as do computador aparecem sem esperar a nuvem, e a falha dela só avisa", async () => {
    vi.spyOn(api, "listVersions").mockResolvedValue([versao("computador:1")]);
    let falhar: (e: unknown) => void = () => undefined;
    const nuvem = vi
      .spyOn(api, "listCloudVersions")
      .mockImplementationOnce(() => new Promise((_, r) => (falhar = r)))
      .mockResolvedValue([daNuvem]);
    abrir();
    expect(await screen.findByRole("listitem")).toBeInTheDocument();
    expect(screen.getByText("Procurando na nuvem…")).toBeInTheDocument();
    falhar(new Error("dial tcp: i/o timeout"));
    const aviso = await screen.findByRole("alert");
    expect(aviso).toHaveTextContent(/Não foi possível ver as versões guardadas na nuvem/);
    // Quem tenta de novo aqui é a pessoa, e não a próxima sincronização.
    expect(aviso).toHaveTextContent(/Sem conexão com a nuvem\./);
    expect(aviso).not.toHaveTextContent(/rodada/);
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    expect(screen.queryByText(/Nenhuma versão guardada/)).toBeNull();
    fireEvent.click(within(aviso).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(screen.getAllByRole("listitem")).toHaveLength(2));
    expect(nuvem).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("vazio é explicado só depois de olhar os dois lados", async () => {
    vi.spyOn(api, "listVersions").mockResolvedValue([]);
    let achar: (v: Versao[]) => void = () => undefined;
    vi.spyOn(api, "listCloudVersions").mockImplementation(() => new Promise((r) => (achar = r)));
    abrir();
    await screen.findByText("Procurando na nuvem…");
    expect(screen.queryByText(/Nenhuma versão guardada/)).toBeNull();
    achar([]);
    expect(await screen.findByText(/Nenhuma versão guardada/)).toBeInTheDocument();
  });

  it("falha ao ler as do computador não vira lista vazia", async () => {
    vi.spyOn(api, "listVersions").mockRejectedValue(new Error("disco"));
    vi.spyOn(api, "listCloudVersions").mockResolvedValue([]);
    abrir();
    expect(await screen.findByRole("alert")).toHaveTextContent(/versões guardadas neste computador/);
    expect(screen.queryByText(/Nenhuma versão guardada/)).toBeNull();
  });

  it("backup não promete o limite; o da nuvem no computador nem olha a nuvem", async () => {
    vi.spyOn(api, "listVersions").mockResolvedValue([versao("computador:1")]);
    const nuvem = vi.spyOn(api, "listCloudVersions").mockResolvedValue([]);
    abrir("daNuvem");
    await screen.findByRole("listitem");
    expect(nuvem).not.toHaveBeenCalled();
    expect(screen.queryByText(/até 20 por arquivo/)).toBeNull();
    expect(screen.queryByText("Procurando na nuvem…")).toBeNull();
  });

  it("restaura como cópia, uma vez por clique, e a versão continua na lista", async () => {
    vi.spyOn(api, "listVersions").mockResolvedValue([versao("computador:1"), versao("computador:0", { quando: 1000 })]);
    vi.spyOn(api, "listCloudVersions").mockResolvedValue([]);
    let terminar: (v: string) => void = () => undefined;
    const restaurar = vi
      .spyOn(api, "restoreVersion")
      .mockImplementationOnce(() => new Promise((r) => (terminar = r)))
      .mockRejectedValue(new Error("a pasta está vazia"));
    const aoRestaurar = vi.fn();
    const notify = abrir(undefined, { aoRestaurar });
    const botoes = await screen.findAllByRole("button", { name: /^Restaurar como cópia a versão guardada em / });
    fireEvent.click(botoes[0]);
    fireEvent.click(botoes[0]);
    fireEvent.click(botoes[1]);
    expect(restaurar).toHaveBeenCalledTimes(1);
    expect(restaurar).toHaveBeenCalledWith("computador:1");
    terminar("/home/ana/p/sub/a (guardada em 22-12-2026 10h10).txt");
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        "Cópia criada: /home/ana/p/sub/a (guardada em 22-12-2026 10h10).txt",
        "ok",
      ),
    );
    expect(aoRestaurar).toHaveBeenCalledTimes(1);
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    fireEvent.click(botoes[1]);
    await waitFor(() => expect(notify).toHaveBeenCalledWith("a pasta está vazia", "error"));
    expect(aoRestaurar).toHaveBeenCalledTimes(1);
  });

  it("a segunda opção escolhe onde pôr, e a versão continua na lista", async () => {
    vi.spyOn(api, "listVersions").mockResolvedValue([versao("computador:1")]);
    vi.spyOn(api, "listCloudVersions").mockResolvedValue([]);
    const escolher = vi
      .spyOn(escolha, "escolherPastaParaRestaurar")
      .mockResolvedValueOnce(null)
      .mockResolvedValue("/mnt/outro");
    const restaurar = vi.spyOn(api, "restoreVersionTo").mockResolvedValue("/mnt/outro/a.txt");
    const notify = abrir();
    const botao = await screen.findByRole("button", {
      name: /^Escolher onde pôr a versão guardada em 22\/12\/2026/,
    });
    expect(botao).toHaveTextContent("Escolher onde pôr");
    // Desistiu da escolha: nada acontece.
    fireEvent.click(botao);
    await waitFor(() => expect(botao).toHaveAttribute("aria-disabled", "false"));
    expect(restaurar).not.toHaveBeenCalled();
    fireEvent.click(botao);
    fireEvent.click(botao);
    await waitFor(() => expect(notify).toHaveBeenCalledWith("Cópia criada: /mnt/outro/a.txt", "ok"));
    expect(escolher).toHaveBeenCalledTimes(2);
    expect(restaurar).toHaveBeenCalledTimes(1);
    expect(restaurar).toHaveBeenCalledWith("computador:1", "/mnt/outro");
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
  });
});

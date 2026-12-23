import "@testing-library/jest-dom/vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const ponte = vi.hoisted(() => ({
  ouvintes: new Map<string, (payload: unknown) => void>(),
  cancelar: vi.fn(async () => {}),
  copiar: vi.fn(async (_texto: string) => true),
}));

vi.mock("../lib/bridge", () => ({
  api: { cancelAuthorization: ponte.cancelar, openUrl: vi.fn(async () => {}) },
  errorMessage: (erro: unknown) => String(erro),
  subscribe: (evento: string, handler: (payload: unknown) => void) => {
    ponte.ouvintes.set(evento, handler);
    return () => ponte.ouvintes.delete(evento);
  },
}));
vi.mock("../components/Doacoes", () => ({ copiarTexto: ponte.copiar }));

import { DriveSetupWizard } from "../components/DriveSetupWizard";
import { AJUDA_DO_GOOGLE } from "../lib/ajudaDoGoogle";
import { traduzir } from "../lib/i18n";

const URL_LOGIN = "https://accounts.google.com/o/oauth2/auth?state=abc";
const AVISO = "O navegador não abriu. Copie o link e cole nele.";

/** Promessa de conexão que o teste resolve ou rejeita quando quiser. */
function conexao() {
  let falhar: (motivo: string) => void = () => {};
  const onConnect = vi.fn(
    () =>
      new Promise<void>((_, rejeitar) => {
        falhar = rejeitar;
      }),
  );
  return { onConnect, falhar: (motivo: string) => act(async () => falhar(motivo)) };
}

const clicar = (nome: RegExp) => fireEvent.click(screen.getByRole("button", { name: nome }));

function preencherCredenciais() {
  fireEvent.change(screen.getByLabelText("Client ID"), {
    target: { value: "1-a.apps.googleusercontent.com" },
  });
  fireEvent.change(screen.getByLabelText("Client Secret"), { target: { value: "s" } });
}

/** Leva o assistente até a espera da autorização, no modo pedido. */
function ateAEspera(modo: "personal" | "avancado", onConnect: () => Promise<void>) {
  render(<DriveSetupWizard name="Drive" onClose={vi.fn()} onConnect={onConnect} />);
  if (modo === "avancado") {
    fireEvent.click(screen.getByRole("radio", { name: /Projeto compartilhado/ }));
  }
  clicar(/^Continuar/);
  if (modo === "avancado") clicar(/Já fiz tudo isso/);
  preencherCredenciais();
  clicar(/^Continuar/);
  if (modo === "personal") clicar(/^Continuar/);
  clicar(/Autorizar no navegador/);
}

const emitir = (abriu: boolean, provedor = "drive") =>
  act(async () => {
    ponte.ouvintes.get("oauth://endereco")?.({ provedor, url: URL_LOGIN, abriu });
  });

const botaoDoCaso = (titulo: RegExp) =>
  screen.getByText(titulo).closest("li")!.querySelector("button");

beforeEach(() => {
  ponte.cancelar.mockClear();
  ponte.copiar.mockClear();
  ponte.copiar.mockResolvedValue(true);
});

describe("espera do login do Google", () => {
  it("mostra Copiar link sempre e copia o endereço recebido", async () => {
    ateAEspera("personal", conexao().onConnect);
    expect(screen.getByRole("button", { name: /Copiar link/ })).toBeDisabled();
    await emitir(true);
    expect(screen.queryByText(AVISO)).toBeNull();
    expect(screen.getByText(/só vale neste computador/)).toBeInTheDocument();
    await act(async () => clicar(/Copiar link/));
    expect(ponte.copiar).toHaveBeenCalledWith(URL_LOGIN);
    expect(screen.getByRole("button", { name: /Link copiado/ })).toBeInTheDocument();
  });

  it("avisa quando o navegador não abre", async () => {
    ateAEspera("personal", conexao().onConnect);
    await emitir(true);
    await emitir(false);
    expect(screen.getByText(AVISO)).toBeInTheDocument();
  });

  it("se copiar falhar, mostra o endereço para selecionar", async () => {
    ponte.copiar.mockResolvedValue(false);
    ateAEspera("personal", conexao().onConnect);
    await emitir(false);
    await act(async () => clicar(/Copiar link/));
    expect(screen.getByDisplayValue(URL_LOGIN)).toBeInTheDocument();
  });

  it("ignora o endereço de outro provedor", async () => {
    ateAEspera("personal", conexao().onConnect);
    await emitir(false, "onedrive");
    expect(screen.queryByText(AVISO)).toBeNull();
  });

  it("terminar o login apaga o endereço e mantém a ajuda", async () => {
    const { onConnect, falhar } = conexao();
    ateAEspera("personal", onConnect);
    await emitir(false);
    await falhar("a autorização não terminou a tempo.");
    expect(screen.queryByRole("button", { name: /Copiar link/ })).toBeNull();
    expect(screen.queryByText(AVISO)).toBeNull();
    expect(screen.getByText("O que apareceu na página do Google?")).toBeInTheDocument();
    // Uma nova tentativa não reaproveita o link da anterior.
    clicar(/Autorizar no navegador/);
    expect(screen.getByRole("button", { name: /Copiar link/ })).toBeDisabled();
  });
});

describe("ajuda do Google", () => {
  it("lista os seis casos, todos com tradução", () => {
    ateAEspera("personal", conexao().onConnect);
    expect(AJUDA_DO_GOOGLE).toHaveLength(6);
    for (const caso of AJUDA_DO_GOOGLE) {
      expect(screen.getByText(caso.titulo)).toBeInTheDocument();
      const ingles = "en" as const;
      for (const texto of [caso.titulo, caso.solucao]) {
        expect(traduzir(ingles, texto)).not.toBe(texto);
        expect(texto.toLowerCase()).not.toMatch(/limite de usu|user limit/);
      }
    }
  });

  it("no modo pessoal não oferece o passo de usuários de teste, que não existe", () => {
    ateAEspera("personal", conexao().onConnect);
    expect(botaoDoCaso(/Acesso bloqueado/)).toBeNull();
  });

  it("no projeto compartilhado leva aos usuários de teste e desiste da espera", async () => {
    const { onConnect, falhar } = conexao();
    ateAEspera("avancado", onConnect);
    fireEvent.click(botaoDoCaso(/Acesso bloqueado/)!);
    expect(ponte.cancelar).toHaveBeenCalled();
    expect(screen.getByRole("heading", { name: "Adicionar os usuários de teste" })).toBeInTheDocument();
    // A recusa da espera abandonada não volta a aparecer como erro.
    await falhar("a autorização foi cancelada");
    clicar(/Já fiz tudo isso/);
    clicar(/^Continuar/);
    expect(screen.queryByText(/foi cancelada/)).toBeNull();
    expect(screen.getByRole("button", { name: /Autorizar no navegador/ })).toBeInTheDocument();
  });

  it("redirect_uri_mismatch leva à criação do cliente no projeto compartilhado", () => {
    ateAEspera("avancado", conexao().onConnect);
    fireEvent.click(botaoDoCaso(/redirect_uri_mismatch/)!);
    expect(screen.getByRole("heading", { name: "Criar o cliente e baixar o JSON" })).toBeInTheDocument();
  });

  it("no modo pessoal, os botões levam às credenciais", () => {
    ateAEspera("personal", conexao().onConnect);
    fireEvent.click(botaoDoCaso(/redirect_uri_mismatch/)!);
    expect(screen.getByRole("button", { name: /Importar (outro )?arquivo/ })).toBeInTheDocument();
  });
});

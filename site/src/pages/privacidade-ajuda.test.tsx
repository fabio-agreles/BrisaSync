import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/react";
import { LANG_KEY, LangProvider } from "@/i18n";
import { findLeaks, visibleTexts } from "@/test/leaks";
import Privacidade from "./privacidade";
import Ajuda from "./ajuda";
import NotFound from "./not-found";
import Recursos from "./recursos";
import Versoes from "./versoes";

class IO {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return [];
  }
}

const PAGES = [
  {
    name: "Privacidade",
    Page: Privacidade,
    ptTitle: "Política de privacidade — BrisaSync",
    enTitle: "Privacy Policy — BrisaSync",
    ptH1: "Política de privacidade do BrisaSync",
    enH1: "BrisaSync Privacy Policy",
    toc: ["dados", "escopo-google", "o-que-sai", "uso", "compartilhamento", "protecao", "uso-limitado", "diagnostico", "retencao", "contato"],
    // Factual content that must survive translation untouched (same as PRIVACIDADE.md).
    keep: [
      "https://api.github.com",
      "https://www.googleapis.com/auth/drive",
      "drive.file",
      "~/.config/rclone/rclone.conf",
      "~/.config/app.brisasync.BrisaSync",
      "0600",
      "client_secret",
      "myaccount.google.com/permissions",
      "account.live.com/consent/Manage",
      "github.com/fabio-agreles/BrisaSync/issues",
      "https://developers.google.com/terms/api-services-user-data-policy",
    ],
    same: ["Google", "Microsoft", "%APPDATA%\\rclone", "%APPDATA%\\app.brisasync.BrisaSync", "%APPDATA%", "client_secret", "https://api.github.com", "https://www.googleapis.com/auth/drive", "drive.file", "0600", "rclone.conf", "HTTPS", "OAuth", "MIT", "~/.config/rclone", "(Windows:", "(Google)", "(Microsoft).", "myaccount.google.com/permissions", "account.live.com/consent/Manage", "github.com/fabio-agreles/BrisaSync/issues", ".brisasync-lixeira" /* nome de pasta criada pelo app: igual nos dois idiomas */,
      /* caminhos, escopos, nomes de provedor e links: iguais nos dois idiomas */
      "(Flatpak:", "; Windows:", "lixeira/conflitos", "Google Drive.", "OneDrive (Microsoft).", "offline_access", "Dropbox.", "Nextcloud.", "(Google),", "dropbox.com/account/connected_apps",
      "Linux (.deb, .rpm, Arch, AppImage)", "lixeira/", "OneDrive (Microsoft)",
      /* pedaços dos caminhos da tabela "Onde os arquivos ficam" (quebra de linha em "/" e ".") */
      "config/", "brisasync.", "rclone/", "rclone.", "conf", "BrisaSync/", "%APPDATA%\\", "rclone\\"],
  },
  {
    name: "Ajuda",
    Page: Ajuda,
    ptTitle: "Ajuda — BrisaSync",
    enTitle: "Help — BrisaSync",
    ptH1: "Ajuda, sem pressa.",
    enH1: "Help, no rush.",
    toc: [],
    keep: ["/guia-oauth.html", "/guia-oauth-dropbox.html", "/privacidade.html", "client_secret", "github.com/fabio-agreles/BrisaSync"],
    same: ["client_secret"],
  },
  {
    name: "Recursos",
    Page: Recursos,
    ptTitle: "Tudo o que o BrisaSync faz — recursos",
    enTitle: "Everything BrisaSync does — features",
    ptH1: "Tudo o que ele faz, sem letra miúda.",
    enH1: "Everything it does, no fine print.",
    toc: ["contas", "sincronizar", "protecoes", "recuperar", "arquivos", "ritmo", "acompanhar", "dia-a-dia", "privacidade", "limites"],
    keep: ["Alt+1", "Ctrl+K", "/versoes/"],
    same: ["Proxy"],
  },
  {
    name: "Versões",
    Page: Versoes,
    ptTitle: "Histórico de versões — BrisaSync",
    enTitle: "Release history — BrisaSync",
    ptH1: "O que mudou, versão por versão.",
    enH1: "What changed, version by version.",
    toc: ["v1-3-0", "v1-2-1", "v1-2-0", "v1-0-0"],
    keep: ["releases/tag/v1.3.0", ".brisasync-lixeira", "Emerson Comar", "/recursos/"],
    same: [],
  },
] as const;

const PT_MARKERS = ["você", "Passo", "Ajuda", "Início", "Problemas", "nesta página", "Ilustração", "Suporte", "Segurança", "Privacidade", "Travou", "Voltar", "software livre", "Pular", " não ", "Baixar", "Ajustes", "Sobre", "Visão geral", "Contas", "Dúvidas", "Última", "Política", "dados", "Guia", "Relate", "pressa", "Ainda"];

beforeEach(() => {
  localStorage.clear();
  vi.stubGlobal("IntersectionObserver", IO);
  vi.stubGlobal("ResizeObserver", IO);
  vi.stubGlobal("matchMedia", (q: string) => ({
    matches: false,
    media: q,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
    onchange: null,
    dispatchEvent: () => false,
  }));
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function renderPage(Page: () => ReactElement, lang: "pt" | "en") {
  localStorage.setItem(LANG_KEY, lang);
  return render(
    <LangProvider>
      <Page />
    </LangProvider>,
  );
}

for (const g of PAGES) {
  describe(`${g.name} em português`, () => {
    it("usa pt-BR, título e h1 em português, e mantém os ids do sumário", () => {
      const c = renderPage(g.Page, "pt");
      expect(document.documentElement.lang).toBe("pt-BR");
      expect(document.title).toBe(g.ptTitle);
      expect(c.container.querySelector("h1")?.textContent).toBe(g.ptH1);
      for (const id of g.toc) expect(c.container.querySelector(`#${id}`), id).not.toBeNull();
      expect(c.container.textContent).toContain("Pular para o conteúdo");
      expect(c.container.textContent ?? "").not.toMatch(/beta/i);
    });
  });

  describe(`${g.name} em inglês`, () => {
    it("usa lang=en, título e h1 em inglês, sem português nem 'beta'", () => {
      const c = renderPage(g.Page, "en");
      expect(document.documentElement.lang).toBe("en");
      expect(document.title).toBe(g.enTitle);
      expect(c.container.querySelector("h1")?.textContent).toBe(g.enH1);
      for (const id of g.toc) expect(c.container.querySelector(`#${id}`), id).not.toBeNull();
      const text = c.container.textContent ?? "";
      for (const m of PT_MARKERS) expect(text, m).not.toContain(m);
      expect(text).not.toMatch(/beta/i);
    });

    it("mantém intactos URLs, comandos e caminhos", () => {
      const pt = renderPage(g.Page, "pt").container.innerHTML.replaceAll("<wbr>", "");
      cleanup();
      const en = renderPage(g.Page, "en").container.innerHTML.replaceAll("<wbr>", "");
      for (const k of g.keep) {
        expect(pt, `PT ${k}`).toContain(k);
        expect(en, `EN ${k}`).toContain(k);
      }
    });

    it("troca de idioma pelo seletor e persiste a escolha", () => {
      const c = renderPage(g.Page, "pt");
      fireEvent.click(c.getAllByTestId("lang-en")[0]);
      expect(c.container.querySelector("h1")?.textContent).toBe(g.enH1);
      expect(localStorage.getItem(LANG_KEY)).toBe("en");
      expect(document.documentElement.lang).toBe("en");
    });
  });

  describe(`${g.name} PT x EN`, () => {
    it("nenhum texto visível em EN é idêntico ao de PT (fora da lista de marcas)", () => {
      const pt = renderPage(g.Page, "pt");
      const ptTexts = visibleTexts(pt.container);
      cleanup();
      const en = renderPage(g.Page, "en");
      expect(findLeaks(ptTexts, visibleTexts(en.container), g.same)).toEqual([]);
    });
  });
}

describe("Privacidade: cópia de segurança na nuvem (.brisasync-lixeira)", () => {
  it("PT e EN citam a pasta, o prazo de 30 dias e a tabela de dados", () => {
    const pt = renderPage(Privacidade, "pt");
    const ptText = pt.container.textContent ?? "";
    const ptRows = pt.container.querySelectorAll("table tbody tr").length;
    cleanup();
    const en = renderPage(Privacidade, "en");
    const enText = en.container.textContent ?? "";
    const enRows = en.container.querySelectorAll("table tbody tr").length;
    expect(ptText).toContain(".brisasync-lixeira");
    expect(ptText).toContain("30 dias");
    expect(ptText).toContain("sua própria conta");
    expect(enText).toContain(".brisasync-lixeira");
    expect(enText).toContain("30 days");
    expect(enText).toContain("your own cloud account");
    // Seis linhas na tabela de dados e três na de caminhos por instalação.
    expect(ptRows).toBe(9);
    expect(enRows).toBe(9);
  });
});

describe("Privacidade: Uso Limitado (lim_p1)", () => {
  const section = (lang: "pt" | "en") => {
    const c = renderPage(Privacidade, lang);
    const t = c.container.querySelector("#uso-limitado")?.closest("section")?.querySelector("p")?.textContent ?? "";
    cleanup();
    return t;
  };
  it("PT cobre uso e transferência a qualquer outro aplicativo", () => {
    const t = section("pt");
    expect(t).toContain("transferência");
    expect(t).toContain("qualquer outro aplicativo");
    expect(t).toContain("Uso Limitado");
    expect(t).not.toContain("está em conformidade");
  });
  it("EN permanece igual", () => {
    expect(section("en")).toBe(
      "BrisaSync's use and transfer to any other app of information received from Google APIs will adhere to the Google API Services User Data Policy, including the Limited Use requirements.",
    );
  });
});

describe("Ajuda: links dos cards em EN apontam para as mesmas rotas", () => {
  it("mantém href dos guias, da política, do suporte e da segurança", () => {
    const hrefs = (lang: "pt" | "en") => {
      const c = renderPage(Ajuda, lang);
      const out = [...c.container.querySelectorAll("a")].map((a) => a.getAttribute("href")).filter((h) => h && /guia-oauth|privacidade|issues|SECURITY/.test(h));
      cleanup();
      return out;
    };
    expect(hrefs("en")).toEqual(hrefs("pt"));
    expect(hrefs("pt").length).toBeGreaterThanOrEqual(5);
  });
});

describe("Página 404", () => {
  it("em português: lang pt-BR e textos em português", () => {
    const c = renderPage(NotFound, "pt");
    expect(document.documentElement.lang).toBe("pt-BR");
    expect(document.title).toBe("Página não encontrada — BrisaSync");
    expect(c.container.querySelector("h1")?.textContent).toBe("404 Página não encontrada");
  });

  it("em inglês: lang en, sem português", () => {
    const pt = renderPage(NotFound, "pt");
    const ptTexts = visibleTexts(pt.container);
    cleanup();
    const en = renderPage(NotFound, "en");
    expect(document.documentElement.lang).toBe("en");
    expect(document.title).toBe("Page not found — BrisaSync");
    expect(en.container.querySelector("h1")?.textContent).toBe("404 Page not found");
    const text = en.container.textContent ?? "";
    for (const m of ["Página", "encontrada", "Voltar", "início", "não"]) expect(text, m).not.toContain(m);
    expect(findLeaks(ptTexts, visibleTexts(en.container))).toEqual([]);
  });
});

import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/react";
import { LANG_KEY, LangProvider } from "@/i18n";
import { findLeaks, visibleTexts } from "@/test/leaks";
import GuiaOauth from "./guia-oauth";
import GuiaOauthDropbox from "./guia-oauth-dropbox";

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
    name: "Guia Google",
    Page: GuiaOauth,
    ptTitle: "Como usar sua própria chave do Google — BrisaSync",
    enTitle: "How to use your own Google key — BrisaSync",
    ptH1: "Como usar sua própria chave do Google",
    enH1: "How to use your own Google key",
    toc: ["passo-1", "passo-2", "passo-3", "passo-4", "passo-5", "problemas"],
    // Technical content that must survive translation untouched.
    keep: ["console.cloud.google.com", "client_id", "client_secret", ".apps.googleusercontent.com", "Google Drive API"],
    // Identifiers and Google console labels that the PT guide also shows in English
    // (as the italic "(New Project)" hints and as mock UI), plus the same values in EN.
    same: [
      "client_id",
      "client_secret",
      "access_denied",
      "New Project",
      "Create",
      "Enable",
      "APIs & Services → Library",
      "External",
      "Test users",
      "Testing",
      "Publish App",
      "OAuth consent screen",
      "Application type",
      "Desktop app",
      "· Google Enterprise API","Google Drive API", "Google Cloud Console", "Client ID", "Client Secret", "GOCSPX-xxxxxxxxxxxxxxxxxxxx", "GOCSPX-••••••••••••••••••••", "BrisaSync Personal", "BrisaSync Personal ▾"],
  },
  {
    name: "Guia Dropbox",
    Page: GuiaOauthDropbox,
    ptTitle: "Como usar seu próprio app do Dropbox — BrisaSync",
    enTitle: "How to use your own Dropbox app — BrisaSync",
    ptH1: "Como usar seu próprio app do Dropbox",
    enH1: "How to use your own Dropbox app",
    toc: ["passo-1", "passo-2", "passo-3", "passo-4", "passo-5", "problemas"],
    keep: [
      "dropbox.com/developers/apps",
      "http://localhost:53682/",
      "http://127.0.0.1:53682/",
      "BRISASYNC_DROPBOX_CLIENT_ID",
      "BRISASYNC_DROPBOX_CLIENT_SECRET",
      "files.metadata.write",
      "Scoped access",
      "Full Dropbox",
    ],
    same: [
      "dropbox.com/developers/apps",
      "Choose an API",
      "Choose the type of access",
      "Permissions",
      "Settings",
      "OAuth 2 → Redirect URIs",
      "localhost",
      "Show",
      "••••••••••••••••  Show",
      "BRISASYNC_DROPBOX_CLIENT_ID",
      "BRISASYNC_DROPBOX_CLIENT_SECRET",
      "Scoped access",
      "App folder",
      "Full Dropbox",
      "Create app",
      "App key",
      "App secret",
      "redirect_uri_mismatch",
      "Create a new app",
      "App settings",
      "BrisaSync Personal",
      "/Apps/BrisaSync Personal",
      "your_app_key_here",
      "http://localhost:53682/",
      "http://127.0.0.1:53682/",
    ],
  },
] as const;

// Portuguese fragments that must not show up in the English page.
const PT_MARKERS = ["você", "Passo", "Ajuda", "Início", "Problemas", "Ativar", "Salvar", "nesta página", "Ilustração", "Suporte", "Segurança", "Privacidade", "Travou", "Voltar", "software livre", "Pular", " não ", "Baixar", "Novidades"];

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

    it("mantém intactos URLs, comandos e nomes técnicos", () => {
      const pt = renderPage(g.Page, "pt").container.innerHTML;
      cleanup();
      const en = renderPage(g.Page, "en").container.innerHTML;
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

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { Router as WouterRouter } from "wouter";
import { memoryLocation } from "wouter/memory-location";
import { LANG_KEY, LangProvider } from "@/i18n";
import { Router } from "./App";

class IO {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return [];
  }
}

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem(LANG_KEY, "pt");
  vi.stubGlobal("IntersectionObserver", IO);
  vi.stubGlobal("ResizeObserver", IO);
  vi.stubGlobal("matchMedia", (q: string) => ({
    matches: false, media: q, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false,
  }));
  window.scrollTo = (() => undefined) as typeof window.scrollTo;
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function at(path: string) {
  const { hook } = memoryLocation({ path, static: true });
  return render(
    <LangProvider>
      <WouterRouter hook={hook}>
        <Router />
      </WouterRouter>
    </LangProvider>,
  );
}

describe("rotas (o GitHub Pages serve index.html em /index.html e /ajuda/index.html)", () => {
  it.each([
    ["/", /Suas\s*pastas/],
    ["/index.html", /Suas\s*pastas/],
    ["/ajuda", /Ajuda, sem pressa/],
    ["/ajuda/", /Ajuda, sem pressa/],
    ["/ajuda/index.html", /Ajuda, sem pressa/],
    ["/recursos", /Tudo o que ele faz/],
    ["/recursos/", /Tudo o que ele faz/],
    ["/recursos/index.html", /Tudo o que ele faz/],
    ["/versoes", /O que mudou/],
    ["/versoes/", /O que mudou/],
    ["/versoes/index.html", /O que mudou/],
  ])("%s mostra a página certa", (path, h1) => {
    const c = at(path);
    expect(c.container.querySelector("h1")?.textContent ?? "").toMatch(h1);
    expect(c.container.textContent).not.toContain("Página não encontrada");
  });

  it("uma URL desconhecida continua mostrando o 404", () => {
    expect(at("/nao-existe").container.textContent).toContain("404");
  });
});

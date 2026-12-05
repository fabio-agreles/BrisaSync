import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { LANG_KEY, LangProvider } from "@/i18n";
import { PACKAGES, PKGBUILD_URL, VERSION } from "@/lib/release";
import { findLeaks, visibleTexts } from "@/test/leaks";
import Home from "./home";

class IO {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return [];
  }
}

function renderHome(lang: "pt" | "en") {
  localStorage.setItem(LANG_KEY, lang);
  return render(
    <LangProvider>
      <Home />
    </LangProvider>,
  );
}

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

async function pick(c: ReturnType<typeof render>, os: "linux" | "windows", id: string) {
  fireEvent.click(c.getByTestId(`tab-os-${os}`));
  fireEvent.click(c.getByTestId(`button-pkg-${id}`));
  const pkg = PACKAGES.find((p) => p.id === id)!;
  await waitFor(() => expect(c.getByTestId("button-download-file").getAttribute("href")).toBe(pkg.href));
  return pkg;
}

describe("Home em português", () => {
  it("mostra a rc.1, sem 'beta', e o card do Arch com o .pkg.tar.zst e pacman -U", async () => {
    const c = renderHome("pt");
    expect(c.container.textContent).toContain(VERSION);
    expect(c.container.textContent ?? "").not.toMatch(/beta/i);
    expect(c.container.textContent).toContain("Arch, Manjaro, EndeavourOS");
    await pick(c, "linux", "arch");
    await waitFor(() => expect(c.container.textContent).toContain("sudo pacman -U ./brisasync-1.2.0rc1-1-x86_64.pkg.tar.zst"));
    expect(c.container.textContent).not.toContain("makepkg");
    const btn = c.getByTestId("button-download-file");
    expect(btn.getAttribute("href")?.endsWith(".pkg.tar.zst")).toBe(true);
    expect(btn.textContent).toContain("Baixar .pkg.tar.zst");
    expect(c.getByTestId("button-pkg-arch").textContent).toContain("Arch");
    expect(c.getByTestId("button-pkg-arch").textContent).not.toContain("PKGBUILD");
    const link = c.getByTestId("link-pkgbuild");
    expect(link.getAttribute("href")).toBe(PKGBUILD_URL);
    expect(link.getAttribute("target")).toBe("_blank");
    expect(link.getAttribute("rel")).toBe("noopener noreferrer");
    expect(link.textContent).toContain("Ver PKGBUILD");
    fireEvent.click(c.getByTestId("button-pkg-deb"));
    await waitFor(() => expect(c.queryByTestId("link-pkgbuild")).toBeNull());
  });

  it("o botão de download aponta para o href do pacote escolhido", async () => {
    const c = renderHome("pt");
    for (const p of PACKAGES) await pick(c, p.os, p.id);
  });

  it("tem a seção de novidades e o bloco do Pix", () => {
    const c = renderHome("pt");
    expect(c.container.querySelector("#novidades")).not.toBeNull();
    expect(c.container.textContent).toContain("Novidades da 1.2.0-rc.1");
    expect(c.container.textContent).toContain("Apoie o projeto");
  });
});

describe("Home em inglês", () => {
  it("não vaza português nem 'beta'", () => {
    const c = renderHome("en");
    const text = c.container.textContent ?? "";
    for (const m of [" você ", "Baixar", "Privacidade", " não ", "Novidades", "Fotos", "nuvem", "Relatório", "Documentos"]) expect(text).not.toContain(m);
    expect(text).not.toMatch(/beta/i);
    expect(text).toContain("What’s new in 1.2.0-rc.1");
    expect(text).not.toContain("Pix");
  });

  it("usa a captura em inglês e o botão aponta para o href escolhido", async () => {
    const c = renderHome("en");
    expect(c.getByTestId("img-screenshot").getAttribute("src")).toBe("/assets/images/en/visao-geral.webp");
    for (const p of PACKAGES) await pick(c, p.os, p.id);
    expect(c.getByTestId("button-download-file").textContent).toContain("Download");
  });

  it("card do Arch em EN: .pkg.tar.zst, pacman -U e link View PKGBUILD", async () => {
    const c = renderHome("en");
    await pick(c, "linux", "arch");
    await waitFor(() => expect(c.container.textContent).toContain("sudo pacman -U ./brisasync-1.2.0rc1-1-x86_64.pkg.tar.zst"));
    const btn = c.getByTestId("button-download-file");
    expect(btn.getAttribute("href")?.endsWith(".pkg.tar.zst")).toBe(true);
    expect(btn.textContent).toContain("Download .pkg.tar.zst");
    const link = c.getByTestId("link-pkgbuild");
    expect(link.getAttribute("href")).toBe(PKGBUILD_URL);
    expect(link.getAttribute("rel")).toBe("noopener noreferrer");
    expect(link.textContent).toContain("View PKGBUILD");
    expect(c.container.textContent).not.toContain("Ver PKGBUILD");
  });
});

// Texts allowed to be identical in PT and EN on this page (on top of the shared brand list):
// hints made of distro names, package names and file names that are not UI text.
const HOME_SAME_IN_BOTH = ["Arch", "Debian, Ubuntu, Linux Mint, Pop!_OS", "Fedora, openSUSE, RHEL", "Arch, Manjaro, EndeavourOS", "node_modules"];

describe("Home PT x EN", () => {
  it("nenhum texto visível em EN é idêntico ao de PT (fora da lista de marcas)", () => {
    const pt = renderHome("pt");
    const ptTexts = visibleTexts(pt.container);
    cleanup();
    const en = renderHome("en");
    expect(findLeaks(ptTexts, visibleTexts(en.container), HOME_SAME_IN_BOTH)).toEqual([]);
  });
});

describe("Home layout no celular (regressão)", () => {
  it("o cartão de pacotes usa coluna única no mobile e os filhos podem encolher (min-w-0)", () => {
    const c = renderHome("pt");
    const grid = c.getByTestId("button-pkg-deb").closest("div.grid") as HTMLElement;
    expect(grid.className).toContain("grid-cols-1");
    expect(grid.className).toContain("md:grid-cols-[1fr_1.15fr]");
    for (const child of Array.from(grid.children)) expect(child.className).toContain("min-w-0");
    expect(c.getByTestId("button-copy-cmd").previousElementSibling?.className).toMatch(/min-w-0.*overflow-x-auto|overflow-x-auto.*min-w-0/);
  });

  it("o seletor de idioma não quebra linha e tem rótulo curto abaixo de sm", () => {
    const c = renderHome("pt");
    const pt = c.getByTestId("lang-pt");
    expect(pt.className).toContain("whitespace-nowrap");
    expect(pt.getAttribute("aria-label")).toBe("Português (Brasil)");
    expect(c.getByTestId("lang-en").getAttribute("aria-label")).toBe("English");
    const spans = pt.querySelectorAll("span");
    expect(spans[0].textContent).toBe("PT");
    expect(spans[0].className).toContain("sm:hidden");
    expect(spans[1].textContent).toBe("PT-BR");
    expect(spans[1].className).toContain("hidden sm:inline");
  });

  it("o botão Baixar do cabeçalho vira só ícone em telas muito estreitas, mantendo o nome acessível", () => {
    const c = renderHome("en");
    const b = c.getByTestId("button-nav-download");
    expect(b.getAttribute("aria-label")).toBe("Download");
    expect(b.querySelector("span")?.className).toContain("hidden min-[440px]:inline");
  });
});

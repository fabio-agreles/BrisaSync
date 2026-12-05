import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { LANG_KEY, LangProvider, defineDict, detectLang, useT } from "./index";
import { LangSwitch } from "@/components/lang-switch";

describe("detectLang", () => {
  it("prefere o idioma salvo", () => {
    expect(detectLang("en", ["pt-BR"])).toBe("en");
  });
  it("usa o idioma do navegador quando nada foi salvo", () => {
    expect(detectLang(null, ["en-US"])).toBe("en");
    expect(detectLang(null, ["pt-BR", "en"])).toBe("pt");
  });
  it("cai para pt com valor inválido", () => {
    expect(detectLang("xx", [])).toBe("pt");
  });
});

const dict = defineDict({ hello: "Olá" }, { hello: "Hello" });

function Probe() {
  const t = useT(dict);
  return <p data-testid="probe">{t.hello}</p>;
}

describe("LangProvider", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.spyOn(navigator, "languages", "get").mockReturnValue(["pt-BR"]);
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("troca para inglês, persiste e atualiza <html lang>", () => {
    render(
      <LangProvider>
        <LangSwitch />
        <Probe />
      </LangProvider>,
    );
    expect(screen.getByTestId("probe").textContent).toBe("Olá");
    fireEvent.click(screen.getByTestId("lang-en"));
    expect(localStorage.getItem(LANG_KEY)).toBe("en");
    expect(document.documentElement.lang).toBe("en");
    expect(screen.getByTestId("probe").textContent).toBe("Hello");
    expect(screen.getByTestId("lang-en").getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByTestId("lang-pt").getAttribute("aria-pressed")).toBe("false");
  });
});

describe("LangProvider: lang do documento na montagem", () => {
  it("com idioma salvo 'en', define document.documentElement.lang como en ao montar", async () => {
    const { render, cleanup } = await import("@testing-library/react");
    localStorage.clear();
    localStorage.setItem(LANG_KEY, "en");
    document.documentElement.lang = "pt-BR";
    render(<LangProvider><span /></LangProvider>);
    expect(document.documentElement.lang).toBe("en");
    cleanup();
  });
});

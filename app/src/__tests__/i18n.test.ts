import { renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { definirIdioma, t, traduzir, useT } from "../lib/i18n";

describe("i18n", () => {
  afterEach(() => {
    definirIdioma("pt");
  });

  it("translates known keys to English and interpolates values", () => {
    definirIdioma("en");
    expect(t("Ajustes")).toBe("Settings");
    expect(t("{n} itens", { n: 5 })).toBe("5 items");
  });

  it("keeps Portuguese text when language is pt", () => {
    definirIdioma("pt");
    expect(t("Ajustes")).toBe("Ajustes");
    expect(t("{n} itens", { n: 3 })).toBe("3 itens");
  });

  it("useT devolve a mesma referência entre renders sem troca de idioma", () => {
    const { result, rerender } = renderHook(() => useT());
    const primeira = result.current;
    rerender();
    expect(result.current).toBe(primeira);
  });

  it("chaves do protótipo não vazam do dicionário", () => {
    expect(traduzir("en", "constructor")).toBe("constructor");
    expect(traduzir("en", "toString")).toBe("toString");
  });
});

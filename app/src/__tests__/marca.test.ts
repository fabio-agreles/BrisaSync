import { describe, expect, it } from "vitest";
import { seloDaVersao } from "../lib/marca";

describe("seloDaVersao", () => {
  it("mostra RC na versão candidata, Beta nas de teste e nada na final", () => {
    expect(seloDaVersao("1.2.0-rc.1")).toBe("RC");
    expect(seloDaVersao("1.2.0-beta.6")).toBe("Beta");
    expect(seloDaVersao("1.2.0-alpha.1")).toBe("Beta");
    expect(seloDaVersao("1.2.0")).toBeNull();
  });
});

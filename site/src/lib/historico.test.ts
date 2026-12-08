import { describe, expect, it } from "vitest";
import { EM_TESTE, ESTAVEIS, formatarData } from "./historico";
import { IS_RC, VERSION } from "./release";

describe("histórico de versões do site", () => {
  it("em RC, a candidata mais nova é a versão do site; fora de RC, não há versão em teste", () => {
    if (IS_RC) {
      expect(EM_TESTE?.candidatas[0].versao).toBe(VERSION);
      expect(VERSION.startsWith(`${EM_TESTE?.versao}-`)).toBe(true);
    } else {
      expect(EM_TESTE).toBeNull();
      expect(ESTAVEIS[0].versao).toBe(VERSION);
    }
  });

  it("toda entrada tem texto nos dois idiomas e datas da mais nova para a mais antiga", () => {
    const todas = [...(EM_TESTE?.candidatas ?? []), ...ESTAVEIS];
    for (const v of todas) {
      expect(v.texto.pt.length).toBeGreaterThan(20);
      expect(v.texto.en.length).toBeGreaterThan(20);
      expect(v.texto.en).not.toBe(v.texto.pt);
    }
    const datas = todas.map((v) => v.data);
    expect([...datas].sort().reverse()).toEqual(datas);
  });

  it("formata a data sem fuso", () => {
    expect(formatarData("2026-12-08", "pt")).toBe("08/12/2026");
    expect(formatarData("2026-12-08", "en")).toBe("Dec 8, 2026");
  });
});

import { describe, expect, it } from "vitest";
import { estadoDaPasta } from "../lib/estadoDaPasta";
import type { Profile } from "../lib/types";

const base = {
  id: "p1",
  enabled: true,
  resyncNeeded: false,
  lastSync: 1_700_000_000_000,
  lastError: null,
} as unknown as Profile;

const com = (extra: Partial<Profile>) => ({ ...base, ...extra }) as Profile;

describe("estadoDaPasta", () => {
  it("pasta nova em sua primeira rodada aparece como sincronizando", () => {
    const nova = com({ resyncNeeded: true, lastSync: null });
    expect(estadoDaPasta(nova, ["p1"])).toBe("sincronizando");
  });

  it("pasta nova parada diz primeira sincronização, não ressincronizar", () => {
    const nova = com({ resyncNeeded: true, lastSync: null });
    expect(estadoDaPasta(nova, [])).toBe("primeira");
  });

  it("pasta que já sincronizou e pede resync continua avisando", () => {
    expect(estadoDaPasta(com({ resyncNeeded: true }), [])).toBe("ressincronizar");
  });

  it("sincronizando tem prioridade sobre erro antigo", () => {
    const comErro = com({ lastError: "falhou" });
    expect(estadoDaPasta(comErro, ["p1"])).toBe("sincronizando");
    expect(estadoDaPasta(comErro, [])).toBe("erro");
  });

  it("pasta desativada nunca aparece sincronizando", () => {
    expect(estadoDaPasta(com({ enabled: false }), ["p1"])).toBe("desativada");
  });

  it("pasta esperando a vez aparece na fila, e sincronizando vale mais", () => {
    expect(estadoDaPasta(base, ["p2"], ["p1"])).toBe("naFila");
    expect(estadoDaPasta(com({ lastError: "falhou" }), [], ["p1"])).toBe("naFila");
    expect(estadoDaPasta(base, ["p1"], ["p1"])).toBe("sincronizando");
    expect(estadoDaPasta(com({ enabled: false }), [], ["p1"])).toBe("desativada");
  });

  it("rodada de outra pasta não muda esta", () => {
    expect(estadoDaPasta(base, ["p2"])).toBe("emDia");
  });
});

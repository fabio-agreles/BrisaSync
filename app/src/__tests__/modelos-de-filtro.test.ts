import { describe, expect, it } from "vitest";
import { MODELOS, aplicarModelo, estadoDoModelo } from "../lib/modelosDeFiltro";

const modelo = (id: string) => MODELOS.find((m) => m.id === id)!;

describe("modelos de regras de ignorar", () => {
  it("trazem exatamente estas regras", () => {
    expect(MODELOS).toEqual([
      {
        id: "temporarios",
        regras: ["*.tmp", "*.temp", "*.part", "*.crdownload", "Thumbs.db", "desktop.ini", ".DS_Store"],
      },
      {
        id: "programacao",
        regras: [".git/", "node_modules/", "__pycache__/", ".venv/", ".gradle/"],
      },
      { id: "office", regras: ["~$*", ".~lock.*#"] },
    ]);
  });

  it("diz se as regras estão todas, algumas ou nenhuma", () => {
    const office = modelo("office");
    expect(estadoDoModelo([], office)).toBe("nenhuma");
    expect(estadoDoModelo(["*.iso"], office)).toBe("nenhuma");
    expect(estadoDoModelo(["~$*"], office)).toBe("algumas");
    expect(estadoDoModelo([".~lock.*#", "*.iso", "~$*"], office)).toBe("todas");
  });

  it("ligar completa o que falta, sem duplicar e sem mexer na ordem", () => {
    const antes = ["*.iso", "*.tmp", "build/"];
    const depois = aplicarModelo(antes, modelo("temporarios"), true);
    expect(depois.slice(0, 3)).toEqual(antes);
    expect(depois.slice(3)).toEqual(["*.temp", "*.part", "*.crdownload", "Thumbs.db", "desktop.ini", ".DS_Store"]);
    expect(new Set(depois).size).toBe(depois.length);
    expect(aplicarModelo(depois, modelo("temporarios"), true)).toEqual(depois);
    expect(antes).toEqual(["*.iso", "*.tmp", "build/"]);
  });

  it("desligar só tira as do modelo e preserva as digitadas", () => {
    const antes = ["*.iso", "~$*", "build/", ".~lock.*#", "~$rascunho*"];
    expect(aplicarModelo(antes, modelo("office"), false)).toEqual(["*.iso", "build/", "~$rascunho*"]);
  });
});

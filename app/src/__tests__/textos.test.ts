import { describe, expect, it } from "vitest";
import { DICIONARIO_EN } from "../lib/i18n";

const pares: [string, string][] = Object.entries(DICIONARIO_EN);
// Títulos que versões antigas gravaram na Atividade: só a tradução deles aparece.
const GRAVADOS = ["Trava antiga do bisync removida"];
const com = (termo: RegExp) =>
  pares
    .filter(([pt, en]) => termo.test(GRAVADOS.includes(pt) ? en : `${pt} ${en}`))
    .map(([pt]) => pt);

describe("textos das telas", () => {
  it("sem nome do motor nem jargão que a pessoa não conhece", () => {
    expect(com(/rclone|bisync|bidirecional|sincronização seletiva|selective sync|raiz da/i)).toEqual([]);
  });

  it("inglês dos Estados Unidos", () => {
    expect(com(/cancell(ed|ing)|behaviour|colour/i)).toEqual([]);
  });

  it("restaurar como cópia: a mesma frase em inglês com um dia ou dois", () => {
    const frases = pares.filter(([pt]) => pt.startsWith("Restaurar como cópia a versão"));
    expect(frases).toHaveLength(2);
    for (const [, en] of frases) expect(en).toMatch(/^Restore the version kept .+ as a copy$/);
  });
});

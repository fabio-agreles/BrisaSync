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
});

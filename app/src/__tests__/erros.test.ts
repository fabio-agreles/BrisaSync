import { describe, expect, it } from "vitest";
import { causaDoErro } from "../lib/erros";

describe("causaDoErro", () => {
  it.each([
    ["bisync aborted: couldn't fetch token: invalid_grant", "autorizacao", false],
    ["dial tcp: lookup graph.microsoft.com: no such host", "rede", false],
    ["googleapi: Error 403: storageQuotaExceeded", "espaco", false],
    ["Error 429: Too Many Requests", "limite", false],
    ["open /x: permission denied", "permissao", false],
    ["error listing: directory not found", "pasta-ausente", false],
    ["cannot find prior listing", "ressincronizar", true],
    ["Bisync critical error: empty prior Path1 listing", "ressincronizar", true],
  ])("%s → %s", (texto, id, resync) => {
    const causa = causaDoErro(texto);
    expect(causa?.id).toBe(id);
    expect(causa?.pedeResync).toBe(resync);
  });

  it("texto desconhecido devolve null", () => {
    expect(causaDoErro("algo nunca visto")).toBeNull();
  });

  it("autorização vence a lista de ressincronização", () => {
    expect(causaDoErro("bisync aborted: couldn't fetch token, --resync")?.id).toBe("autorizacao");
  });
});

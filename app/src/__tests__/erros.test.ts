import { describe, expect, it } from "vitest";
import { causaDoErro } from "../lib/erros";

describe("causaDoErro", () => {
  it.each([
    ["bisync aborted: couldn't fetch token: invalid_grant", "autorizacao", false],
    [
      "rclone operations/list: error in ListJSON: couldn't list directory: googleapi: Error 401: Request had invalid authentication credentials. More details: Reason: authError, Message: Invalid Credentials",
      "autorizacao",
      false,
    ],
    ["webdav: Unauthorized: 401 Unauthorized", "autorizacao", false],
    ["dial tcp: lookup graph.microsoft.com: no such host", "rede", false],
    ["googleapi: Error 403: storageQuotaExceeded", "espaco", false],
    ["Error 429: Too Many Requests", "limite", false],
    ["open /x: permission denied", "permissao", false],
    ["error listing: directory not found", "pasta_ausente", false],
    ["cannot find prior listing", "ressincronizar", true],
    ["Bisync critical error: empty prior Path1 listing", "ressincronizar", true],
  ])("%s → %s", (texto, id, resync) => {
    const causa = causaDoErro(texto);
    expect(causa?.id).toBe(id);
    expect(causa?.pedeResync).toBe(resync);
  });

  it("as frases amigáveis do backend (PT e EN) também são reconhecidas", () => {
    expect(
      causaDoErro(
        "a autorização da conta expirou ou foi recusada. Remova as pastas que usam a conta, depois remova a conta em Visão geral → Contas e conecte de novo.",
      )?.id,
    ).toBe("autorizacao");
    expect(
      causaDoErro(
        "the account authorization expired or was refused. Remove the folders that use the account, then remove the account in Overview → Accounts and connect it again.",
      )?.id,
    ).toBe("autorizacao");
    expect(causaDoErro("o motor de sincronização parou no meio da sincronização")?.id).toBe("motor_parou");
    expect(causaDoErro("the OneDrive account was connected without choosing a drive.")?.id).toBe("onedrive_drive");
  });

  it("o código do backend manda; texto que contradiz o código não vence", () => {
    expect(causaDoErro("texto qualquer", "rede")?.id).toBe("rede");
    expect(causaDoErro("dial tcp: no such host", "autorizacao")?.id).toBe("autorizacao");
  });

  it("código sem explicação na tela (exclusões) não cai no palpite por texto", () => {
    expect(causaDoErro("couldn't fetch token", "exclusoes")).toBeNull();
  });

  it("só a autorização e a conta OneDrive incompleta levam à tela de Contas", () => {
    expect(causaDoErro("", "autorizacao")?.naConta).toBe(true);
    expect(causaDoErro("", "onedrive_drive")?.naConta).toBe(true);
    expect(causaDoErro("", "rede")?.naConta).toBeUndefined();
  });

  it("texto desconhecido devolve null", () => {
    expect(causaDoErro("algo nunca visto")).toBeNull();
  });

  it("autorização vence a lista de ressincronização", () => {
    expect(causaDoErro("bisync aborted: couldn't fetch token, --resync")?.id).toBe("autorizacao");
  });
});

import { afterEach, describe, expect, it } from "vitest";
import { errorMessage } from "../lib/bridge";
import { definirIdioma } from "../lib/i18n";

describe("errorMessage", () => {
  afterEach(() => definirIdioma("pt"));

  it("tira o nome do motor e da chamada que vêm na frente do erro", () => {
    expect(errorMessage({ message: "rclone operations/list: algo que não conhecemos" })).toBe(
      "algo que não conhecemos",
    );
    expect(errorMessage("rclone job/status: HTTP 500")).toBe("HTTP 500");
    expect(errorMessage(new Error("a pasta rclone operations/list: x"))).toBe("a pasta rclone operations/list: x");
  });

  it("o texto genérico segue o idioma escolhido", () => {
    definirIdioma("pt");
    expect(errorMessage(null)).toBe("Algo deu errado.");
    definirIdioma("en");
    expect(errorMessage(null)).toBe("Something went wrong.");
  });
});

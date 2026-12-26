import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { erroDoProxy } from "../lib/proxy";
import type { Settings as SettingsModel } from "../lib/types";
import { AbaSincronizacao } from "../views/settings/AbaSincronizacao";

const AJUSTES: SettingsModel = {
  theme: "system",
  bandwidthUp: "",
  bandwidthDown: "",
  notifications: true,
  ignoreRules: [],
  proxy: "",
  autoRetry: true,
  autoSync: true,
  syncIntervalMin: 5,
  driveClientId: "",
  driveClientSecret: "",
  driveSecretSalvo: false,
  dropboxClientId: "",
  dropboxClientSecret: "",
  dropboxSecretSalvo: false,
  language: "pt",
  closeQuits: false,
  conflictPolicy: "ask",
  checkUpdates: true,
  maxExclusoes: 500,
  janelaInicio: null,
  janelaFim: null,
  pausarNaBateria: null,
  pausarEmRedeLimitada: false,
};

describe("erroDoProxy (mesmas regras do Rust)", () => {
  it("aceita vazio, host:porta e http(s)", () => {
    expect(erroDoProxy("")).toBeNull();
    expect(erroDoProxy("proxy.empresa:3128")).toBeNull();
    expect(erroDoProxy("https://ana:segredo@p.exemplo:8443")).toBeNull();
  });
  it("recusa SOCKS e endereço quebrado", () => {
    expect(erroDoProxy("socks5://127.0.0.1:1080")).toBe("esquema");
    expect(erroDoProxy("http://")).toBe("invalido");
    expect(erroDoProxy("http://exemplo:porta")).toBe("invalido");
  });
});

describe("campo de proxy", () => {
  it("salva o proxy válido e bloqueia o inválido", () => {
    const onUpdate = vi.fn();
    render(<AbaSincronizacao settings={AJUSTES} onUpdate={onUpdate} notify={vi.fn()} />);
    const campo = screen.getByRole("textbox", { name: "Proxy" });
    const salvar = screen.getByRole("button", { name: "Salvar proxy" });
    expect(salvar).toBeDisabled();

    fireEvent.change(campo, { target: { value: "socks5://127.0.0.1:1080" } });
    expect(screen.getByRole("alert")).toHaveTextContent("http:// ou https://");
    expect(campo).toHaveAttribute("aria-invalid", "true");
    expect(salvar).toBeDisabled();

    fireEvent.change(campo, { target: { value: " proxy.empresa:3128 " } });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    fireEvent.click(salvar);
    expect(onUpdate).toHaveBeenCalledWith({ proxy: "proxy.empresa:3128" });
  });
});

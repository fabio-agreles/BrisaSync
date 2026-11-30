import "@testing-library/jest-dom/vitest";
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { TopBar } from "../components/TopBar";
import type { Profile, Snapshot } from "../lib/types";

const perfil: Profile = {
  id: "p1",
  account: "pessoal",
  remotePath: "Documentos",
  localPath: "/home/alguem/Documentos",
  enabled: true,
  resyncNeeded: false,
  lastSync: null,
  lastError: null,
  lastBytes: 0,
};

function montar(profiles: Profile[], snapshot: Partial<Snapshot> = {}) {
  render(
    <TopBar
      title="Visão geral"
      subtitle=""
      snapshot={{ paused: false, running: false, jobs: 0, ...snapshot } as Snapshot}
      profiles={profiles}
      theme="light"
      onToggleTheme={() => {}}
      onOpenPalette={() => {}}
      onStatusClick={() => {}}
    />,
  );
}

describe("TopBar: selo de status", () => {
  it("pasta ativa com erro não diz 'Tudo em dia'", () => {
    montar([{ ...perfil, lastError: "falhou" }]);
    expect(screen.getByText("Uma pasta com erro")).toBeInTheDocument();
    expect(screen.queryByText("Tudo em dia")).toBeNull();
  });

  it("sem erro continua 'Tudo em dia'", () => {
    montar([perfil]);
    expect(screen.getByText("Tudo em dia")).toBeInTheDocument();
  });

  it("pasta desativada com erro não conta", () => {
    montar([{ ...perfil, enabled: false, lastError: "falhou" }]);
    expect(screen.getByText("Tudo em dia")).toBeInTheDocument();
  });
});

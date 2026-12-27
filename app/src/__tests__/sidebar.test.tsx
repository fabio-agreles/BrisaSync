import "@testing-library/jest-dom/vitest";
import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { EngineStatus } from "../lib/types";

vi.mock("../lib/bridge", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/bridge")>()),
  isDesktop: true,
}));

import { Sidebar } from "../components/Sidebar";

function montar(engine: EngineStatus | null) {
  return render(
    <Sidebar
      view="dashboard"
      onNavigate={() => {}}
      folderCount={0}
      conflictCount={0}
      trashCount={0}
      updateAvailable={false}
      engine={engine}
    />,
  );
}

describe("Sidebar: o motor só aparece quando há problema", () => {
  it("com o motor disponível não mostra rclone nem versão", () => {
    const { container } = montar({ available: true, version: "v1.70.0", binary: "/x", accounts: 1 });
    expect(container.textContent).not.toMatch(/rclone/i);
    expect(screen.queryByText("v1.70.0")).toBeNull();
    expect(screen.queryByText("Falta uma parte do BrisaSync")).toBeNull();
  });

  it("sem o motor avisa, com status acessível", () => {
    montar({ available: false, version: null, binary: null, accounts: 0 });
    expect(screen.getByText("Falta uma parte do BrisaSync").closest("[role=status]")).not.toBeNull();
  });
});

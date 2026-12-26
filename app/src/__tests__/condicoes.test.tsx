import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TopBar } from "../components/TopBar";
import { api } from "../lib/bridge";
import { demoBackend } from "../lib/demo";
import { esperaDaPasta, estadoDaPasta, estadoGeral } from "../lib/estadoDaPasta";
import { definirIdioma } from "../lib/i18n";
import type { Espera, Profile, Settings, Snapshot } from "../lib/types";
import { Dashboard } from "../views/Dashboard";
import { Folders } from "../views/Folders";
import { AbaSincronizacao } from "../views/settings/AbaSincronizacao";

const pasta: Profile = {
  id: "p1",
  account: "pessoal",
  remotePath: "Documentos",
  localPath: "/home/ana/Documentos",
  enabled: true,
  resyncNeeded: false,
  lastSync: 1,
  lastError: null,
  lastBytes: 0,
};
const parado = {
  engineReady: true,
  paused: false,
  running: false,
  jobs: 0,
  transfers: [],
  runningProfiles: [],
} as unknown as Snapshot;

afterEach(() => {
  cleanup();
  definirIdioma("pt");
  vi.restoreAllMocks();
});

function selo(snapshot: Partial<Snapshot>, profiles = [pasta]) {
  const { container } = render(
    <TopBar
      title=""
      subtitle=""
      snapshot={{ ...parado, ...snapshot }}
      profiles={profiles}
      theme="light"
      onToggleTheme={() => {}}
      onOpenPalette={() => {}}
      onStatusClick={() => {}}
    />,
  );
  const texto = container.querySelector(".pill")?.textContent;
  cleanup();
  return texto;
}

describe("o automático esperando", () => {
  it("o selo diz o motivo", () => {
    const motivos: [Espera, string, string][] = [
      ["horario", "Esperando o horário", "Waiting for the scheduled time"],
      ["bateria", "Esperando a tomada", "Waiting for power"],
      ["rede", "Rede limitada", "Metered network"],
    ];
    for (const [esperando, pt, en] of motivos) {
      expect(selo({ esperando })).toBe(pt);
      definirIdioma("en");
      expect(selo({ esperando })).toBe(en);
      definirIdioma("pt");
    }
    expect(selo({ esperando: null })).toBe("Tudo em dia");
    expect(selo({})).toBe("Tudo em dia");
  });

  it("pausa, rodada em curso, erro e falta de pasta valem mais", () => {
    const geral = (snapshot: Partial<Snapshot>, profiles: Profile[]) =>
      estadoGeral({ ...parado, esperando: "horario", ...snapshot }, profiles);
    expect(geral({}, [pasta])).toBe("esperando");
    expect(geral({}, [{ ...pasta, lastSync: null }])).toBe("esperando");
    expect(geral({ paused: true }, [pasta])).toBe("pausado");
    expect(geral({ running: true }, [pasta])).toBe("sincronizando");
    expect(geral({}, [{ ...pasta, lastError: "falhou" }])).toBe("erro");
    expect(geral({}, [])).toBe("semPastas");
    expect(geral({}, [{ ...pasta, enabled: false }])).toBe("semAtivas");
  });

  it("na pasta também: rodada pedida, erro e desativada valem mais", () => {
    const da = (extra: Partial<Profile>, rodando: string[] = [], fila: string[] = []) =>
      estadoDaPasta({ ...pasta, ...extra }, rodando, fila, "bateria");
    expect(da({})).toBe("esperando");
    // O que a pasta precisa continua à vista; o motivo da espera está no alto.
    expect(da({ lastSync: null, resyncNeeded: true })).toBe("primeira");
    expect(da({ modo: "paraNuvem", lastSync: null })).toBe("primeira");
    expect(da({ resyncNeeded: true })).toBe("ressincronizar");
    expect(da({}, ["p1"])).toBe("sincronizando");
    expect(da({}, [], ["p1"])).toBe("naFila");
    expect(da({ lastError: "falhou" })).toBe("erro");
    expect(da({ enabled: false })).toBe("desativada");
  });

  it("a Visão geral explica e deixa sincronizar agora", () => {
    const onSyncAll = vi.fn();
    render(
      <Dashboard
        snapshot={{ ...parado, esperando: "horario" }}
        profiles={[pasta]}
        accounts={[]}
        activity={[]}
        usage={[]}
        emails={{}}
        onRefreshUsage={() => {}}
        onSyncAll={onSyncAll}
        onTogglePause={() => {}}
        onAddAccount={() => {}}
        onOpenActivity={() => {}}
        onOpenFolders={() => {}}
        onSyncProfile={() => {}}
        onDeleteAccount={async () => {}}
      />,
    );
    expect(screen.getByRole("heading", { name: "Esperando o horário" })).toBeInTheDocument();
    expect(screen.getByText(/“Sincronizar agora” continua funcionando/)).toBeInTheDocument();
    expect(screen.getByText("esperando")).toHaveAttribute(
      "title",
      expect.stringContaining("horário escolhido"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Sincronizar agora" }));
    expect(onSyncAll).toHaveBeenCalled();
  });

  it("Pastas explica uma vez, e o botão da pasta segue ligado", () => {
    const onSync = vi.fn();
    const abrir = (esperando: Espera | null) =>
      render(
        <Folders
          profiles={[pasta, { ...pasta, id: "p2", remotePath: "Fotos" }]}
          accounts={[]}
          onAddFolder={() => {}}
          onUpdate={async () => true}
          onDelete={() => {}}
          onSync={onSync}
          esperando={esperando}
          notify={() => {}}
        />,
      );
    abrir("bateria");
    expect(screen.getAllByText("esperando a tomada")).toHaveLength(2);
    expect(screen.getAllByText(/continua funcionando/)).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "Sincronizar Documentos" }));
    expect(onSync).toHaveBeenCalledWith("p1", false);
    cleanup();
    abrir(null);
    expect(screen.queryByText(/continua funcionando/)).toBeNull();
  });
});

describe("automático desligado, com uma nova tentativa adiada", () => {
  const outra = { ...pasta, id: "p2", remotePath: "Fotos" };
  const espera = { esperando: "bateria" as const, esperandoPastas: ["p1"] };

  it("só a pasta adiada aparece esperando", () => {
    expect(selo(espera, [pasta, outra])).toBe("Tudo em dia");
    expect(esperaDaPasta({ ...parado, ...espera }, "p1")).toBe("bateria");
    expect(esperaDaPasta({ ...parado, ...espera }, "p2")).toBeNull();
    expect(esperaDaPasta({ ...parado, esperando: "rede", esperandoPastas: null }, "p2")).toBe(
      "rede",
    );
    render(
      <Folders
        profiles={[pasta, outra]}
        accounts={[]}
        onAddFolder={() => {}}
        onUpdate={async () => true}
        onDelete={() => {}}
        onSync={() => {}}
        esperando="bateria"
        esperandoPastas={["p1"]}
        notify={() => {}}
      />,
    );
    const seloDela = screen.getAllByText("esperando a tomada");
    expect(seloDela).toHaveLength(1);
    expect(seloDela[0].getAttribute("title")).toContain("continua funcionando");
    expect(screen.getAllByText(/^em dia/)).toHaveLength(1);
    // O aviso do alto fala de todas.
    expect(screen.queryByRole("status")).toBeNull();
  });
});

describe("pasta com erro cuja nova tentativa espera", () => {
  const comErro = { ...pasta, lastError: "dial tcp: i/o timeout", lastErrorCode: "rede" };
  const mostrar = (profile: typeof comErro, esperandoPastas: string[] | null) =>
    render(
      <Folders
        profiles={[profile]}
        accounts={[]}
        onAddFolder={() => {}}
        onUpdate={async () => true}
        onDelete={() => {}}
        onSync={() => {}}
        esperando="bateria"
        esperandoPastas={esperandoPastas}
        notify={() => {}}
      />,
    );

  it("diz junto do erro que ela espera a tomada", () => {
    mostrar(comErro, ["p1"]);
    expect(screen.getByText("Sem conexão com a nuvem")).toBeInTheDocument();
    expect(screen.getByText("A nova tentativa espera a tomada.")).toBeInTheDocument();
  });

  it("não diz se não é ela que espera, nem se ela espera uma decisão", () => {
    const { unmount } = mostrar(comErro, ["p2"]);
    expect(screen.queryByText(/A nova tentativa espera/)).toBeNull();
    unmount();
    mostrar({ ...comErro, deletesBlocked: true, lastErrorCode: "exclusoes" }, ["p1"]);
    expect(screen.queryByText(/A nova tentativa espera/)).toBeNull();
  });
});

describe("Ajustes: quando sincronizar sozinho", () => {
  async function abrir(extra: Partial<Settings> = {}, sabeDaRede = true) {
    vi.spyOn(api, "meteredSupported").mockResolvedValue(sabeDaRede);
    const onUpdate = vi.fn().mockResolvedValue(true);
    const settings = { ...(await demoBackend.getSettings()), ...extra };
    render(<AbaSincronizacao settings={settings} onUpdate={onUpdate} notify={vi.fn()} />);
    await waitFor(() => expect(api.meteredSupported).toHaveBeenCalled());
    await screen.findByText("Esperar em rede limitada");
    return onUpdate;
  }

  it("tudo desligado por padrão", async () => {
    await abrir();
    expect(screen.getByRole("switch", { name: "Só neste horário" })).not.toBeChecked();
    expect(screen.queryByRole("combobox", { name: "Início do horário" })).toBeNull();
    expect(screen.getByRole("combobox", { name: "Esperar a tomada com pouca bateria" })).toHaveValue(
      "",
    );
    expect(await screen.findByRole("switch", { name: "Esperar em rede limitada" })).not.toBeChecked();
  });

  it("liga e desliga o horário com os dois juntos", async () => {
    let onUpdate = await abrir();
    fireEvent.click(screen.getByRole("switch", { name: "Só neste horário" }));
    expect(onUpdate).toHaveBeenCalledWith({ janelaInicio: 1320, janelaFim: 360 });
    cleanup();

    // Um horário fora das opções (de um arquivo importado) aparece como está.
    onUpdate = await abrir({ janelaInicio: 1325, janelaFim: 360 });
    const inicio = screen.getByRole("combobox", { name: "Início do horário" });
    expect(inicio).toHaveValue("1325");
    expect(inicio).toHaveDisplayValue("22:05");
    fireEvent.change(inicio, { target: { value: "0" } });
    expect(onUpdate).toHaveBeenCalledWith({ janelaInicio: 0 });
    fireEvent.change(screen.getByRole("combobox", { name: "Fim do horário" }), {
      target: { value: "480" },
    });
    expect(onUpdate).toHaveBeenCalledWith({ janelaFim: 480 });
    fireEvent.click(screen.getByRole("switch", { name: "Só neste horário" }));
    expect(onUpdate).toHaveBeenCalledWith({ janelaInicio: null, janelaFim: null });
  });

  it("horários iguais: diz que é o dia todo", async () => {
    await abrir({ janelaInicio: 480, janelaFim: 480 });
    expect(screen.getByText(/dia todo/)).toBeInTheDocument();
  });

  it("escolhe o limite da bateria e volta a desligar", async () => {
    const onUpdate = await abrir({ pausarNaBateria: 25 });
    const limite = screen.getByRole("combobox", { name: "Esperar a tomada com pouca bateria" });
    expect(limite).toHaveDisplayValue("Abaixo de 25%");
    fireEvent.change(limite, { target: { value: "50" } });
    expect(onUpdate).toHaveBeenCalledWith({ pausarNaBateria: 50 });
    fireEvent.change(limite, { target: { value: "" } });
    expect(onUpdate).toHaveBeenCalledWith({ pausarNaBateria: null });
  });

  it("rede limitada só tem a opção quando o sistema sabe responder", async () => {
    const onUpdate = await abrir();
    fireEvent.click(await screen.findByRole("switch", { name: "Esperar em rede limitada" }));
    expect(onUpdate).toHaveBeenCalledWith({ pausarEmRedeLimitada: true });
    cleanup();

    await abrir({}, false);
    expect(await screen.findByText(/Este sistema não informa/)).toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: "Esperar em rede limitada" })).toBeNull();
  });

  it("ligada, dá para desligar mesmo sem resposta do sistema", async () => {
    const onUpdate = await abrir({ pausarEmRedeLimitada: true }, false);
    await screen.findByText(/Este sistema não informa/);
    fireEvent.click(screen.getByRole("switch", { name: "Esperar em rede limitada" }));
    expect(onUpdate).toHaveBeenCalledWith({ pausarEmRedeLimitada: false });
  });
});

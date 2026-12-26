import { useCallback, useEffect, useState } from "react";
import { api, errorCode, errorMessage } from "../lib/bridge";
import { t as tr } from "../lib/i18n";
import { mensagemDoErro } from "../lib/erros";
import { esperaDecisao } from "../lib/estadoDaPasta";
import type { EngineStatus, Profile, Snapshot } from "../lib/types";

const EMPTY_SNAPSHOT: Snapshot = {
  engineReady: false,
  paused: false,
  running: false,
  speed: 0,
  bytes: 0,
  totalBytes: 0,
  errors: 0,
  transfers: [],
  jobs: 0,
  runningProfiles: [],
};

type NotifyFn = (message: string, kind?: "info" | "ok" | "error") => void;

export function useEngineStatus(profiles: Profile[], notify: NotifyFn) {
  const [engine, setEngine] = useState<EngineStatus | null>(null);
  const [snapshot, setSnapshot] = useState<Snapshot>(EMPTY_SNAPSHOT);

  // Só consulta enquanto há rodada em andamento e a janela está visível; os
  // eventos `sync://snapshot` e `sync://changed` cobrem o resto.
  const rodando = snapshot.running;
  useEffect(() => {
    if (!rodando) return;
    const consultar = () => {
      if (document.visibilityState !== "visible") return;
      void api
        .syncStatus()
        .then(setSnapshot)
        .catch(() => undefined);
    };
    const timer = setInterval(consultar, 2000);
    document.addEventListener("visibilitychange", consultar);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", consultar);
    };
  }, [rodando]);

  const syncAll = useCallback(async () => {
    if (snapshot.paused) {
      // Retoma e segue para os pedidos: a retomada é automática e pode esperar o
      // horário, a tomada ou outra rede; o pedido da pessoa não. Sem a retomada do
      // motor, que rodaria as mesmas pastas outra vez.
      try {
        setSnapshot(await api.setPaused(false, undefined, false));
      } catch (cause) {
        notify(errorMessage(cause), "error");
        return;
      }
    }
    const ativas = profiles.filter((profile) => profile.enabled);
    // Pasta com exclusões barradas espera a decisão do usuário: rodar de novo
    // só repetiria o bloqueio. A que espera confirmar um resync também, e o
    // backend a recusaria.
    const targets = ativas.filter((profile) => !esperaDecisao(profile));
    const barradas = ativas.length - targets.length;
    if (targets.length === 0) {
      if (snapshot.paused) notify(tr("Sincronização retomada."), "ok");
      notify(
        barradas > 0
          ? tr("Pastas que esperam uma decisão sua ficaram de fora. Decida em Pastas.")
          : tr("Adicione uma pasta antes de sincronizar."),
        "info",
      );
      return;
    }
    const results = await Promise.allSettled(
      // Sem resync forçado: a pasta marcada para ressincronizar é ressincronizada
      // pelo backend, que mantém a trava de lado vazio.
      targets.map((profile) => api.startSync(profile.id, false)),
    );
    const rejeitadas = results.flatMap((result) =>
      result.status === "rejected" ? [result.reason] : [],
    );
    // Pasta que já estava sincronizando não é falha: se foi só isso e nada
    // começou, avisa sem dizer "Sincronização iniciada".
    const falha = rejeitadas.find((motivo) => errorCode(motivo) !== "pasta_sincronizando");
    if (falha !== undefined) {
      notify(mensagemDoErro(falha), "error");
    } else if (rejeitadas.length === results.length) {
      notify(errorMessage(rejeitadas[0]), "info");
    } else {
      notify(tr("Sincronização iniciada."), "ok");
    }
    if (barradas > 0) {
      notify(tr("Pastas que esperam uma decisão sua ficaram de fora. Decida em Pastas."), "info");
    }
  }, [notify, profiles, snapshot.paused]);

  const togglePause = useCallback(async () => {
    try {
      setSnapshot(await api.setPaused(!snapshot.paused));
      notify(
        snapshot.paused ? tr("Sincronização retomada.") : tr("Sincronização pausada."),
        "ok",
      );
    } catch (cause) {
      notify(errorMessage(cause), "error");
    }
  }, [notify, snapshot.paused]);

  const pauseFor = useCallback(
    async (minutes: number) => {
      try {
        setSnapshot(await api.setPaused(true, minutes));
        notify(tr("Sincronização pausada."), "ok");
      } catch (cause) {
        notify(errorMessage(cause), "error");
      }
    },
    [notify],
  );

  return {
    engine,
    setEngine,
    snapshot,
    setSnapshot,
    syncAll,
    togglePause,
    pauseFor,
  };
}

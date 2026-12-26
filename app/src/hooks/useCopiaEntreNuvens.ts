import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../lib/bridge";
import type { ProgressoDaCopia } from "../lib/types";

type NotifyFn = (message: string, kind?: "info" | "ok" | "error") => void;

/// A cópia entre nuvens corre no motor, não na tela: aqui só se lê o andamento, ao
/// abrir, quando uma começa e enquanto ela durar.
export function useCopiaEntreNuvens(notify: NotifyFn) {
  const [copia, setCopia] = useState<ProgressoDaCopia | null>(null);

  const reler = useCallback(async () => {
    try {
      setCopia(await api.cloudCopyStatus());
    } catch {
      // Fica o último andamento; a próxima leitura corrige.
    }
  }, []);

  useEffect(() => {
    void reler();
  }, [reler]);

  const andando = copia !== null && copia.fase !== "terminada";
  useEffect(() => {
    if (!andando) return;
    const timer = setInterval(() => void reler(), 1000);
    return () => clearInterval(timer);
  }, [andando, reler]);

  const pedir = useCallback(
    async (acao: () => Promise<void>) => {
      try {
        await acao();
      } catch (cause) {
        notify(errorMessage(cause), "error");
      }
      await reler();
    },
    [notify, reler],
  );

  return {
    copia,
    andando,
    reler,
    cancelar: useCallback(() => pedir(() => api.cancelCloudCopy()), [pedir]),
    pular: useCallback(() => pedir(() => api.skipCloudCopyCheck()), [pedir]),
    dispensar: useCallback(() => pedir(() => api.dismissCloudCopy()), [pedir]),
  };
}

import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/bridge";
import type { DiaDeVolume } from "../lib/types";

/// O histórico já está na memória do motor: reler custa quase nada. Sem resposta, o
/// cartão segue com o que já tinha (`null` = ainda não leu).
export function useVolume() {
  const [volume, setVolume] = useState<DiaDeVolume[] | null>(null);

  const refreshVolume = useCallback(async () => {
    try {
      setVolume(await api.volumeHistory());
    } catch {
      // Acessório: não vale um aviso.
    }
  }, []);

  useEffect(() => {
    void refreshVolume();
  }, [refreshVolume]);

  return { volume, refreshVolume };
}

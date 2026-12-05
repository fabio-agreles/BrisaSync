import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/bridge";
import type { AccountUsage } from "../lib/types";

/// A cota muda devagar. Cada leitura roda `rclone config dump` e um
/// `operations/about` por conta (que dividem o limite de pedidos com a
/// sincronização e gastam a cota da API), então a tela relê com folga e só
/// quando está visível. O backend ainda guarda cada leitura por 10 minutos.
const INTERVALO_MS = 5 * 60_000;

export function useUsage() {
  const [usage, setUsage] = useState<AccountUsage[]>([]);
  // A última leitura falhou: a tela distingue "sem dados" de "não deu para ler".
  const [usageErro, setUsageErro] = useState(false);

  const refreshUsage = useCallback(async (forcar = false) => {
    try {
      setUsage(await api.accountUsage(forcar));
      setUsageErro(false);
    } catch {
      // O cartão de armazenamento segue com o que já foi lido.
      setUsageErro(true);
    }
  }, []);

  useEffect(() => {
    // A primeira leitura pode cair no momento em que o rclone está subindo: uma
    // segunda tentativa logo depois evita o cartão vazio por vários minutos.
    const primeira = setTimeout(() => void refreshUsage(), 3000);
    const timer = setInterval(() => {
      if (document.visibilityState === "visible") void refreshUsage();
    }, INTERVALO_MS);
    // Voltou à janela: relê (o backend devolve o guardado se for recente).
    const aoMostrar = () => {
      if (document.visibilityState === "visible") void refreshUsage();
    };
    document.addEventListener("visibilitychange", aoMostrar);
    return () => {
      clearTimeout(primeira);
      clearInterval(timer);
      document.removeEventListener("visibilitychange", aoMostrar);
    };
  }, [refreshUsage]);

  return { usage, setUsage, usageErro, refreshUsage };
}

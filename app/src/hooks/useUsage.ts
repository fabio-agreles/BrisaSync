import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../lib/bridge";
import type { AccountUsage } from "../lib/types";

/// A cota muda devagar. Cada leitura roda `rclone config dump` e um
/// `operations/about` por conta (que dividem o limite de pedidos com a
/// sincronização e gastam a cota da API), então a tela relê com folga e só
/// quando está visível. O backend ainda guarda cada leitura por 10 minutos.
const INTERVALO_MS = 5 * 60_000;

/// Depois de uma mudança na nuvem, a segunda leitura: o backend não consulta a mesma
/// conta mais de uma vez por minuto, e o provedor pode demorar a recalcular.
const CONFERIR_MS = 65_000;

export function useUsage() {
  const [usage, setUsage] = useState<AccountUsage[]>([]);
  // A última leitura falhou: a tela distingue "sem dados" de "não deu para ler".
  const [usageErro, setUsageErro] = useState(false);
  const [usageLendo, setUsageLendo] = useState(false);
  const ultima = useRef(0);
  const forcando = useRef(false);
  const conferir = useRef<ReturnType<typeof setTimeout> | null>(null);

  const refreshUsage = useCallback(async (forcar = false) => {
    // Quem pediu agora não recebe de volta o número guardado.
    if (!forcar && forcando.current) return;
    if (forcar) forcando.current = true;
    // A resposta de um pedido mais antigo não desfaz a do mais novo.
    const esta = ++ultima.current;
    setUsageLendo(true);
    try {
      const lida = await api.accountUsage(forcar);
      if (esta !== ultima.current) return;
      setUsage(lida);
      setUsageErro(false);
    } catch {
      // O cartão de armazenamento segue com o que já foi lido.
      if (esta === ultima.current) setUsageErro(true);
    } finally {
      if (esta === ultima.current) {
        forcando.current = false;
        setUsageLendo(false);
      }
    }
  }, []);

  /// A nuvem mudou: relê agora e confere de novo depois da última mudança.
  const cotaMudou = useCallback(() => {
    if (conferir.current !== null) clearTimeout(conferir.current);
    conferir.current = setTimeout(() => {
      conferir.current = null;
      if (document.visibilityState === "visible") void refreshUsage();
    }, CONFERIR_MS);
    if (document.visibilityState === "visible") void refreshUsage();
  }, [refreshUsage]);

  useEffect(
    () => () => {
      if (conferir.current !== null) clearTimeout(conferir.current);
    },
    [],
  );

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

  return { usage, usageErro, usageLendo, refreshUsage, cotaMudou };
}

import type { Profile } from "./types";

/**
 * O que o selo de uma pasta deve dizer agora.
 *
 * `resyncNeeded` sozinho não basta: toda pasta nova nasce com ele ligado,
 * porque a primeira rodada do bisync é sempre uma ressincronização. Mostrar
 * "ressincronizar" nesse caso parece um problema (ou uma ordem) enquanto a
 * pasta está, na verdade, sincronizando pela primeira vez.
 *
 * - `sincronizando`: há rodada em preparo ou em andamento para esta pasta
 *   (vem de `snapshot.runningProfiles`); vale mais que um erro antigo, que
 *   volta a aparecer se a nova rodada também falhar.
 * - `primeira`: nunca sincronizou e ainda não está rodando.
 * - `ressincronizar`: já sincronizou e precisa de uma ressincronização de fato
 *   (pastas excluídas mudaram, o rclone pediu etc.).
 */
export type EstadoDaPasta =
  | "sincronizando"
  | "erro"
  | "desativada"
  | "primeira"
  | "ressincronizar"
  | "emDia";

export function estadoDaPasta(
  profile: Profile,
  emAndamento: readonly string[] | undefined,
): EstadoDaPasta {
  if (profile.enabled && emAndamento?.includes(profile.id)) return "sincronizando";
  if (profile.lastError) return "erro";
  if (!profile.enabled) return "desativada";
  if (profile.resyncNeeded) return profile.lastSync == null ? "primeira" : "ressincronizar";
  return "emDia";
}

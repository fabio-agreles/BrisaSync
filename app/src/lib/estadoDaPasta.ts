import { eBackup, eDoisSentidos } from "./modoDaPasta";
import type { Espera, Profile, Snapshot } from "./types";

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
 * - `naFila`: a rodada foi pedida e espera a de outra pasta terminar (vem de
 *   `snapshot.queuedProfiles`); as pastas sincronizam uma de cada vez.
 * - `esperando`: a sincronização automática espera o horário, a tomada ou outra
 *   rede (ver `esperaDaPasta`). Não é erro, e o pedido da pessoa funciona. Só no
 *   lugar de "em dia": o que a pasta precisa continua à vista.
 * - `primeira`: nunca sincronizou e ainda não está rodando.
 * - `ressincronizar`: já sincronizou e precisa de uma ressincronização de fato
 *   (pastas excluídas mudaram, o rclone pediu etc.). Só em dois sentidos.
 */
export type EstadoDaPasta =
  | "sincronizando"
  | "naFila"
  | "erro"
  | "desativada"
  | "esperando"
  | "primeira"
  | "ressincronizar"
  | "emDia";

export function estadoDaPasta(
  profile: Profile,
  emAndamento: readonly string[] | undefined,
  naFila?: readonly string[],
  esperando?: Espera | null,
): EstadoDaPasta {
  if (profile.enabled && emAndamento?.includes(profile.id)) return "sincronizando";
  if (profile.enabled && naFila?.includes(profile.id)) return "naFila";
  if (profile.lastError) return "erro";
  if (!profile.enabled) return "desativada";
  // O backup não nasce com `resyncNeeded`: a primeira vez é a que falta em `lastSync`.
  if (eBackup(profile) ? profile.lastSync == null : profile.resyncNeeded) {
    return profile.lastSync == null ? "primeira" : "ressincronizar";
  }
  return esperando ? "esperando" : "emDia";
}

/** A dica do selo "na fila": qual pasta está sincronizando na frente. */
export function dicaDaFila(
  profiles: readonly Profile[],
  emAndamento: readonly string[] | undefined,
  tr: (texto: string, valores?: Record<string, string | number>) => string,
): string {
  const nomes = profiles
    .filter((profile) => emAndamento?.includes(profile.id))
    .map((profile) => profile.remotePath || profile.account);
  if (nomes.length === 0) return tr("Começa quando a outra pasta terminar.");
  if (nomes.length === 1) {
    return tr("Começa quando a outra pasta terminar: {pasta}.", { pasta: nomes[0] });
  }
  return tr("Sincronizando agora: {pastas}.", { pastas: nomes.join(", ") });
}

/**
 * Uma rodada falhou e o rclone exigiu `--resync`: a pasta espera o usuário
 * confirmar, porque o resync junta os dois lados e traria de volta o que foi
 * apagado. Nada roda sozinho nela (o backend recusa uma rodada comum), então
 * a tela leva ao diálogo de confirmação. É `Profile::espera_ressincronizar`.
 */
export function esperaRessincronizar(profile: Profile): boolean {
  return (
    eDoisSentidos(profile) && profile.resyncNeeded && profile.lastErrorCode === "ressincronizar"
  );
}

/** A pasta parou na trava de exclusões ou de mudanças em massa, que só existe
 *  em dois sentidos: o backup não apaga nada. */
export function barrada(profile: Profile): boolean {
  return eDoisSentidos(profile) && profile.deletesBlocked === true;
}

/** Uma rodada comum seria recusada até a pessoa escolher no aviso da pasta. */
export function esperaDecisao(profile: Profile): boolean {
  return barrada(profile) || esperaRessincronizar(profile);
}

/**
 * A pasta parou numa trava do bisync que só cede com `force` (`deletesBlocked`)
 * porque todos os arquivos de um lado mudaram de uma vez ("all files were
 * changed"), e não por exclusões em massa. A escolha é a mesma (confirmar ou
 * ressincronizar), mas o texto não pode falar em exclusões.
 */
export function barradaPorTodasAsMudancas(profile: Profile): boolean {
  return barrada(profile) && profile.lastErrorCode === "todos_mudaram";
}

/**
 * O estado geral do app, o mesmo na TopBar e na Visão geral.
 *
 * Pausa vale mais que tudo; depois vem "sincronizando" (rodada em andamento ou
 * ainda em preparo, quando `running` não subiu mas `runningProfiles` já tem
 * pasta); depois "erro" (alguma pasta ativa com falha). Só então vem o que
 * "Tudo em dia" não pode dizer: nenhuma pasta (`semPastas`), nenhuma ativa
 * (`semAtivas`), a automática esperando o horário, a tomada ou outra rede
 * (`esperando`) ou nenhuma ativa que já tenha sincronizado (`aguardando`).
 * Senão "emDia".
 */
export type EstadoGeral =
  | "pausado"
  | "sincronizando"
  | "erro"
  | "semPastas"
  | "semAtivas"
  | "esperando"
  | "aguardando"
  | "emDia";

export function estadoGeral(snapshot: Snapshot, profiles: readonly Profile[]): EstadoGeral {
  if (snapshot.paused) return "pausado";
  if (snapshot.running || (snapshot.runningProfiles?.length ?? 0) > 0) return "sincronizando";
  if (profiles.some((profile) => profile.enabled && profile.lastError)) return "erro";
  if (profiles.length === 0) return "semPastas";
  const ativas = profiles.filter((profile) => profile.enabled);
  if (ativas.length === 0) return "semAtivas";
  if (snapshot.esperando && !snapshot.esperandoPastas) return "esperando";
  if (ativas.every((profile) => profile.lastSync == null)) return "aguardando";
  return "emDia";
}

/// Quantas pastas ativas estão com erro (a mesma regra de `estadoGeral`).
export function pastasComErro(profiles: readonly Profile[]): number {
  return profiles.filter((profile) => profile.enabled && profile.lastError).length;
}

/// "Uma pasta com erro" / "3 pastas com erro", para o banner e o selo da barra.
export function textoDePastasComErro(
  profiles: readonly Profile[],
  tr: (texto: string, valores?: Record<string, string | number>) => string,
): string {
  const quantas = pastasComErro(profiles);
  return quantas > 1
    ? tr("{n} pastas com erro", { n: quantas })
    : tr("Uma pasta com erro");
}

/** Por que esta pasta espera; `null` = não espera. */
export function esperaDaPasta(
  { esperando, esperandoPastas }: Pick<Snapshot, "esperando" | "esperandoPastas">,
  id: string,
): Espera | null {
  return esperando && (esperandoPastas?.includes(id) ?? true) ? esperando : null;
}

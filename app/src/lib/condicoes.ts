import type { Espera } from "./types";

type Tr = (texto: string, valores?: Record<string, string | number>) => string;

/** Por que a sincronização automática está esperando, no selo e na Visão geral. */
export function tituloDaEspera(espera: Espera | null | undefined, tr: Tr): string {
  if (espera === "bateria") return tr("Esperando a tomada");
  if (espera === "rede") return tr("Rede limitada");
  return tr("Esperando o horário");
}

/** O mesmo, no selo de cada pasta. */
export function seloDaEspera(espera: Espera | null | undefined, tr: Tr): string {
  if (espera === "bateria") return tr("esperando a tomada");
  if (espera === "rede") return tr("rede limitada");
  return tr("esperando o horário");
}

/** O que está acontecendo e a saída. */
export function explicacaoDaEspera(espera: Espera | null | undefined, tr: Tr): string {
  const motivo =
    espera === "bateria"
      ? tr("A bateria está abaixo do limite dos Ajustes: as mudanças são copiadas quando você ligar na tomada.")
      : espera === "rede"
        ? tr("Esta rede está marcada como limitada no sistema: as mudanças são copiadas em outra rede.")
        : tr("As mudanças são copiadas no horário escolhido nos Ajustes.");
  return `${motivo} ${tr("“Sincronizar agora” continua funcionando.")}`;
}

/** Junto do erro de uma pasta: a tentativa automática não vem agora. */
export function esperaDaNovaTentativa(espera: Espera, tr: Tr): string {
  if (espera === "bateria") return tr("A nova tentativa espera a tomada.");
  if (espera === "rede") return tr("A nova tentativa espera outra rede.");
  return tr("A nova tentativa espera o horário escolhido nos Ajustes.");
}

/** `1320` → `22:00`, como o idioma escreve as horas. */
export function horaDoDia(minutos: number, lang: string): string {
  return new Date(2026, 0, 1, Math.floor(minutos / 60), minutos % 60).toLocaleTimeString(lang, {
    hour: "2-digit",
    minute: "2-digit",
  });
}

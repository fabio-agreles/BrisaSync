import type { IconName } from "../components/Icons";
import type { Modo, Profile } from "./types";

/// Os modos de uma pasta, na ordem da tela de adicionar. Os textos são chaves de
/// tradução; `curto` é o que a lista de pastas mostra.
export const MODOS: {
  id: Modo;
  icone: IconName;
  titulo: string;
  descricao: string;
  curto: string;
  /** Da nuvem (à esquerda) para o computador (à direita). */
  seta: string;
}[] = [
  {
    id: "doisSentidos",
    icone: "both-ways",
    titulo: "Dois sentidos",
    descricao: "Os dois lados ficam iguais: o que muda ou é apagado em um também muda no outro.",
    curto: "Dois sentidos",
    seta: "↔",
  },
  {
    id: "paraNuvem",
    icone: "upload",
    titulo: "Backup do computador na nuvem",
    descricao: "O que você apagar no computador continua na nuvem.",
    curto: "Backup na nuvem",
    seta: "←",
  },
  {
    id: "daNuvem",
    icone: "download",
    titulo: "Backup da nuvem no computador",
    descricao: "O que for apagado na nuvem continua no computador.",
    curto: "Backup no computador",
    seta: "→",
  },
];

type ComModo = Pick<Profile, "modo">;

/// Sem modo = dois sentidos.
export function eDoisSentidos({ modo }: ComModo): boolean {
  return (modo ?? "doisSentidos") === "doisSentidos";
}

export function eBackup({ modo }: ComModo): boolean {
  return modo === "paraNuvem" || modo === "daNuvem";
}

/// `undefined` = modo de uma versão mais nova, que esta não conhece.
export function modoDaPasta({ modo }: ComModo) {
  return MODOS.find((item) => item.id === (modo ?? "doisSentidos"));
}

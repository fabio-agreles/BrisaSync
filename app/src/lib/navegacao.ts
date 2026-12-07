import type { IconName } from "../components/Icons";
import type { ViewId } from "./types";

// Lista única das telas: barra lateral, atalhos de teclado e paleta leem daqui.
// `label` é chave em português; quem desenha traduz.
export const TELAS: { id: ViewId; label: string; icon: IconName; shortcut: string }[] = [
  { id: "dashboard", label: "Visão geral", icon: "dashboard", shortcut: "Alt+1" },
  { id: "files", label: "Arquivos", icon: "folder", shortcut: "Alt+2" },
  { id: "folders", label: "Pastas", icon: "layers", shortcut: "Alt+3" },
  { id: "activity", label: "Atividade", icon: "activity", shortcut: "Alt+4" },
  { id: "conflicts", label: "Conflitos", icon: "conflict", shortcut: "Alt+5" },
  { id: "trash", label: "Lixeira", icon: "trash", shortcut: "Alt+6" },
  { id: "settings", label: "Ajustes", icon: "settings", shortcut: "Alt+7" },
];

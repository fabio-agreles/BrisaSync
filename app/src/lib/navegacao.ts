import type { IconName } from "../components/Icons";
import type { ViewId } from "./types";

// Lista única das telas: barra lateral, atalhos de teclado e paleta leem daqui.
// `label` é chave em português; quem desenha traduz.
export const TELAS: { id: ViewId; label: string; icon: IconName; shortcut: string }[] = [
  { id: "dashboard", label: "Visão geral", icon: "dashboard", shortcut: "1" },
  { id: "files", label: "Arquivos", icon: "folder", shortcut: "2" },
  { id: "folders", label: "Pastas", icon: "layers", shortcut: "3" },
  { id: "activity", label: "Atividade", icon: "activity", shortcut: "4" },
  { id: "conflicts", label: "Conflitos", icon: "conflict", shortcut: "5" },
  { id: "trash", label: "Lixeira", icon: "trash", shortcut: "6" },
  { id: "settings", label: "Ajustes", icon: "settings", shortcut: "7" },
];

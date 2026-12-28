import { open } from "@tauri-apps/plugin-dialog";
import { isDesktop } from "./bridge";

/// Pergunta em que pasta do computador pôr o que vai ser restaurado. `null` = a pessoa
/// desistiu.
export async function escolherPastaParaRestaurar(titulo: string): Promise<string | null> {
  if (!isDesktop) return "/tmp/demonstracao";
  const pasta = await open({ directory: true, title: titulo });
  return typeof pasta === "string" ? pasta : null;
}

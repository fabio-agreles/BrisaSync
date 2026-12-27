import { modoDaPasta } from "./modoDaPasta";
import type { Account, Profile, TrashItem } from "./types";

/// A pasta do app que cobre o arquivo `caminho` da conta, e o caminho dentro dela.
/// `null` = nenhuma, ou uma de modo que esta versão não conhece.
export function arquivoNaPasta(
  pastas: Profile[],
  contas: Account[],
  conta: string,
  caminho: string,
): { pasta: Profile; caminho: string } | null {
  // No OneDrive e no Dropbox, `docs` e `Docs` são a mesma pasta.
  const provedor = contas.find((item) => item.name === conta)?.provider;
  const semCaixa = provedor === "onedrive" || provedor === "dropbox";
  const igualar = (texto: string) => (semCaixa ? texto.toLowerCase() : texto);
  for (const pasta of pastas) {
    if (pasta.account !== conta || !modoDaPasta(pasta)) continue;
    const raiz = pasta.remotePath.split("/").filter(Boolean).join("/");
    const comeco = raiz ? `${raiz}/` : "";
    const dentro = caminho.slice(comeco.length);
    if (dentro && igualar(caminho.slice(0, comeco.length)) === igualar(comeco)) {
      return { pasta, caminho: dentro };
    }
  }
  return null;
}

/// O caminho como veio, com o acento junto da letra e com ele separado (arquivo vindo
/// de um Mac): a nuvem e o disco podem guardar o mesmo nome de jeitos diferentes.
export function formasDoCaminho(caminho: string): string[] {
  return [...new Set([caminho, caminho.normalize("NFC"), caminho.normalize("NFD")])];
}

/// Os itens da lixeira por arquivo, cada grupo da versão mais recente para a mais
/// antiga, e os grupos pela mais recente deles. Nenhum item fica de fora.
export function agruparPorCaminho(itens: TrashItem[]): TrashItem[][] {
  const grupos = new Map<string, TrashItem[]>();
  // A ordenação mantém a ordem em que vieram os de mesma data.
  for (const item of [...itens].sort((a, b) => b.deletedAt - a.deletedAt)) {
    const grupo = grupos.get(item.relativePath);
    if (grupo) grupo.push(item);
    else grupos.set(item.relativePath, [item]);
  }
  return [...grupos.values()];
}

/// Quantos arquivos a Lixeira mostra: as versões de um mesmo arquivo são uma linha só.
export function arquivosNaLixeira(itens: TrashItem[]): number {
  return agruparPorCaminho(itens).length;
}

import pacote from "../../package.json";

/**
 * Nome que aparece para quem usa o app.
 *
 * O **identificador** é `app.brisasync.BrisaSync` e o binário é `brisasync`.
 * O nome de exibição é só isto — e precisa bater com o site e com a
 * marca no console do Google.
 */
export const NOME = "BrisaSync";

/** Versão do `package.json`, a mesma que o Tauri põe no binário. */
export const VERSAO: string = pacote.version;

/**
 * Selo da pré-release, na barra lateral e na aba Sobre: "RC" para versão
 * candidata (`-rc.1`), "Beta" para as de teste. Na versão final some sozinho.
 */
export function seloDaVersao(versao: string): "RC" | "Beta" | null {
  if (/-rc\b/i.test(versao)) return "RC";
  if (/-(alpha|beta)\b/i.test(versao)) return "Beta";
  return null;
}

export const SELO = seloDaVersao(VERSAO);

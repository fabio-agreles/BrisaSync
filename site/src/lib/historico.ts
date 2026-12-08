/**
 * Histórico de versões do site, curto e nos dois idiomas. O detalhe fica no
 * CHANGELOG.md e nas Releases do GitHub.
 *
 * Durante o ciclo de RC, as candidatas aparecem dentro da versão "em teste",
 * a mais nova em cima (um teste garante que a primeira é a `VERSION` do site).
 * Quando a versão estável sair: troque `EM_TESTE` por uma entrada em `ESTAVEIS`
 * com o resumo do ciclo inteiro, e as RCs saem do site.
 */
export type Linha = { pt: string; en: string };
export type Versao = { versao: string; data: string; texto: Linha };

export const EM_TESTE: { versao: string; candidatas: Versao[] } | null = {
  versao: "1.2.0",
  candidatas: [
    {
      versao: "1.2.0-rc.5",
      data: "2026-12-08",
      texto: {
        pt: "Arquivos apagados não voltam sozinhos: ressincronizar só com a sua confirmação. Erros em destaque, ícone certo no Wayland e atalhos Alt+1 a Alt+7.",
        en: "Deleted files don't come back on their own: resyncing only with your confirmation. Errors stand out, the right icon on Wayland and Alt+1 to Alt+7 shortcuts.",
      },
    },
    {
      versao: "1.2.0-rc.4",
      data: "2026-12-07",
      texto: {
        pt: "Lixeira com item próprio na barra lateral, aviso do limite do Dropbox, OneDrive mais rápido e comando de atualização para Arch e rpm.",
        en: "Trash gets its own sidebar entry, Dropbox limit notice, faster OneDrive and an update command for Arch and rpm.",
      },
    },
    {
      versao: "1.2.0-rc.3",
      data: "2026-12-06",
      texto: {
        pt: "Envios e restaurações nunca sobrescrevem um arquivo existente, e o relatório de diagnóstico esconde senhas e tokens.",
        en: "Uploads and restores never overwrite an existing file, and the diagnostic report hides passwords and tokens.",
      },
    },
    {
      versao: "1.2.0-rc.2",
      data: "2026-12-06",
      texto: {
        pt: "Pausar, atualizar e fechar o app só seguem quando o motor confirma que parou; mudanças detectadas não se perdem.",
        en: "Pausing, updating and quitting only go on once the engine confirms it stopped; detected changes are never lost.",
      },
    },
    {
      versao: "1.2.0-rc.1",
      data: "2026-12-04",
      texto: {
        pt: "Primeira candidata, com as correções de uma auditoria completa: pastas sobrepostas recusadas e fechar o app com calma durante a sincronização.",
        en: "First candidate, with fixes from a full audit: overlapping folders are refused and quitting during a sync is handled gently.",
      },
    },
  ],
};

export const ESTAVEIS: Versao[] = [
  {
    versao: "1.0.0",
    data: "2026-11-20",
    texto: {
      pt: "Dropbox e Nextcloud, sincronização seletiva de subpastas, detecção rápida de mudanças na nuvem e atualização pelo próprio app.",
      en: "Dropbox and Nextcloud, selective sync of subfolders, fast cloud change detection and updates from within the app.",
    },
  },
];

/** "2026-12-08" -> "08/12/2026" (pt) ou "Dec 8, 2026" (en), sem fuso. */
export function formatarData(iso: string, lang: "pt" | "en"): string {
  const [a, m, d] = iso.split("-").map(Number);
  if (lang === "pt") return `${String(d).padStart(2, "0")}/${String(m).padStart(2, "0")}/${a}`;
  const meses = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  return `${meses[m - 1]} ${d}, ${a}`;
}

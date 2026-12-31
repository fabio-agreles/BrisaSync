import { defineDict } from "@/i18n";

/** Textos fixos da página /versoes/. As notas em si ficam em `lib/historico.ts`. */
export const versoesDict = defineDict(
  {
    meta_title: "Histórico de versões — BrisaSync",
    meta_desc: "O que mudou em cada versão do BrisaSync, da mais nova para a mais antiga: recursos novos, correções e contribuições.",
    eyebrow: "Versões",
    title_a: "O que mudou, ",
    title_i: "versão por versão.",
    lead: "Da mais nova para a mais antiga. As versões de teste ficam nas notas do GitHub.",
    current: "versão atual",
    download: "Baixar esta versão",
    files: "Arquivos e assinaturas no GitHub",
    more_kicker: "Quer ver tudo reunido?",
    more_title: "Tudo o que o BrisaSync faz",
  },
  {
    meta_title: "Release history — BrisaSync",
    meta_desc: "What changed in each version of BrisaSync, newest first: new features, fixes and contributions.",
    eyebrow: "Releases",
    title_a: "What changed, ",
    title_i: "version by version.",
    lead: "Newest first. Test versions are in the GitHub release notes.",
    current: "current version",
    download: "Download this version",
    files: "Files and signatures on GitHub",
    more_kicker: "Want to see it all together?",
    more_title: "Everything BrisaSync does",
  },
);

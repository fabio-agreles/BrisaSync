import { defineDict } from "@/i18n";

/**
 * Fixed texts of the shared doc shell (header, breadcrumb, footer, table of contents,
 * support card) and of the doc blocks (steps, mock figure, FAQ heading). Every doc page
 * (guides, privacy, help) reuses this dictionary through `useT(docsCommonDict)`.
 */
export const docsCommonDict = defineDict(
  {
    skip: "Pular para o conteúdo",

    /* header / footer navigation (the href list lives in doc-shell) */
    nav_features: "Recursos",
    nav_releases: "Versões",
    nav_help: "Ajuda",
    nav_google: "Chave Google",
    nav_dropbox: "App Dropbox",
    nav_privacy: "Privacidade",
    nav_help_label: "Ajuda",
    nav_help_mobile_label: "Ajuda (celular)",
    back_site: "Site",
    footer_label: "Rodapé",
    footer_free: "BrisaSync · software livre",
    footer_home: "Início",
    footer_support: "Suporte",
    footer_security: "Segurança",

    /* breadcrumb, table of contents */
    crumb_label: "Trilha",
    crumb_home: "Início",
    toc_label: "Nesta página",
    toc_title: "nesta página",

    /* support card */
    support_stuck: "Travou em algum passo?",
    support_issue: "Abrir uma issue",

    /* blocks */
    step_word: "Passo",
    mock_illustration: "Ilustração",
    faq_title: "Problemas comuns",
  },
  {
    skip: "Skip to content",

    nav_features: "Features",
    nav_releases: "Releases",
    nav_help: "Help",
    nav_google: "Google key",
    nav_dropbox: "Dropbox app",
    nav_privacy: "Privacy",
    nav_help_label: "Help",
    nav_help_mobile_label: "Help (mobile)",
    back_site: "Website",
    footer_label: "Footer",
    footer_free: "BrisaSync · free software",
    footer_home: "Home",
    footer_support: "Support",
    footer_security: "Security",

    crumb_label: "Breadcrumb",
    crumb_home: "Home",
    toc_label: "On this page",
    toc_title: "on this page",

    support_stuck: "Stuck on a step?",
    support_issue: "Open an issue",

    step_word: "Step",
    mock_illustration: "Illustration",
    faq_title: "Common problems",
  },
);

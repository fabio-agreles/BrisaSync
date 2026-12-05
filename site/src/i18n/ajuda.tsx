import { defineDict } from "@/i18n";

/**
 * Texts of the help hub. There is no earlier site version of this page: PT is the Revamp text,
 * EN was written to follow it with no new claims. Hrefs, file names and the client_secret
 * identifier are the same in both languages.
 */
export const ajudaDict = defineDict(
  {
    meta_title: "Ajuda — BrisaSync",
    meta_desc:
      "Guias para usar sua própria chave do Google e seu próprio app do Dropbox no BrisaSync, política de privacidade, suporte e segurança.",
    eyebrow: "Ajuda",
    title_a: "Ajuda, ",
    title_i: "sem pressa.",
    lead: "O BrisaSync funciona sem nenhuma configuração extra. Estes guias são para quem quer ir além: credenciais próprias, mais cota, mais controle. Tudo o que você copiar daqui vai apenas para o aplicativo de desktop.",

    g1_k: "Guia · Google Drive",
    g1_t: "Usar sua própria chave do Google",
    g1_d: "Para quem atingiu o limite de 100 contas ou sincroniza muitos arquivos e quer uma cota de requisições própria. Cinco passos no Google Cloud Console.",
    g2_k: "Guia · Dropbox",
    g2_t: "Usar seu próprio app do Dropbox",
    g2_d: "Cota de requisições só sua ou acesso limitado a uma única pasta. Permissões, endereços de retorno e onde colar App key e App secret.",
    g3_k: "Política",
    g3_t: "Política de privacidade",
    g3_d: "Que dados o aplicativo acessa, o que sai do seu computador, o escopo do Google Drive e como apagar tudo.",

    doubt: "Ainda com dúvida?",
    issues_t: "Suporte no GitHub",
    issues_d: "Relate um problema ou tire dúvidas abrindo uma issue. Não inclua tokens, senhas nem o seu client_secret.",
    security_t: "Política de segurança",
    security_d: "Encontrou uma vulnerabilidade? Veja como reportar de forma responsável.",
  },
  {
    meta_title: "Help — BrisaSync",
    meta_desc:
      "Guides for using your own Google key and your own Dropbox app with BrisaSync, the privacy policy, support, and security.",
    eyebrow: "Help",
    title_a: "Help, ",
    title_i: "no rush.",
    lead: "BrisaSync works with no extra setup. These guides are for those who want to go further: your own credentials, more quota, more control. Everything you copy from here goes only into the desktop app.",

    g1_k: "Guide · Google Drive",
    g1_t: "Use your own Google key",
    g1_d: "For those who reached the 100-account limit or sync many files and want a request quota of their own. Five steps in the Google Cloud Console.",
    g2_k: "Guide · Dropbox",
    g2_t: "Use your own Dropbox app",
    g2_d: "A request quota just for you, or access limited to a single folder. Permissions, redirect URIs, and where to paste the App key and App secret.",
    g3_k: "Policy",
    g3_t: "Privacy policy",
    g3_d: "What data the app accesses, what leaves your computer, the Google Drive scope, and how to delete everything.",

    doubt: "Still have questions?",
    issues_t: "Support on GitHub",
    issues_d: "Report a problem or ask questions by opening an issue. Do not include tokens, passwords, or your client_secret.",
    security_t: "Security policy",
    security_d: "Found a vulnerability? See how to report it responsibly.",
  },
);

/** Not translated: guide hrefs. Kept next to the dictionary so page and tests share them. */
export const ajudaCardKeys = [
  { href: "/guia-oauth.html", k: "g1_k", t: "g1_t", d: "g1_d" },
  { href: "/guia-oauth-dropbox.html", k: "g2_k", t: "g2_t", d: "g2_d" },
  { href: "/privacidade.html", k: "g3_k", t: "g3_t", d: "g3_d" },
] as const;

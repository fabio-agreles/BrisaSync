/** Onde o botão de um caso tenta levar, quando o modo do assistente tem esse passo. */
export type DestinoDaAjuda = "usuarios" | "cliente" | "autorizar";

export interface CasoDeAjuda {
  id: string;
  /** O que a pessoa viu na página do Google (chave do dicionário). */
  titulo: string;
  /** O que fazer (chave do dicionário). */
  solucao: string;
  passo?: DestinoDaAjuda;
  /** Sem botão para o passo, oferece o link da página Público do Console. */
  linkPublico?: boolean;
}

/**
 * Erros que o Google mostra na autorização. Várias telas começam por “Acesso
 * bloqueado”: o que distingue um caso do outro é o código do erro.
 */
export const AJUDA_DO_GOOGLE: CasoDeAjuda[] = [
  {
    id: "teste",
    titulo: "“Erro 403: access_denied” (app em teste)",
    solucao:
      "No Console do Google, em Público (Audience), quem administra o projeto precisa adicionar esta conta aos usuários de teste ou clicar em Publicar app (Publish app).",
    passo: "usuarios",
    linkPublico: true,
  },
  {
    id: "redirect",
    titulo: "“Erro 400: redirect_uri_mismatch”",
    solucao:
      "O cliente OAuth precisa ser do tipo App para computador (Desktop app). Crie um desse tipo e importe o JSON dele.",
    passo: "cliente",
  },
  {
    id: "interno",
    titulo: "“Erro 403: org_internal”",
    solucao:
      "O projeto é Interno: entre com uma conta da organização ou mude o público para Externo, em Público (Audience).",
    linkPublico: true,
  },
  {
    id: "organizacao",
    titulo: "“Erro 400: admin_policy_enforced”",
    solucao: "É uma conta de empresa ou escola: o administrador precisa liberar o acesso.",
  },
  {
    id: "nao-verificado",
    titulo: "Aviso de que o Google não verificou o app",
    solucao:
      "Clique em Avançado e depois em Acessar. Faça isso só se o projeto for seu ou de alguém em quem você confia.",
  },
  {
    id: "outra-conta",
    titulo: "Entrei com uma conta diferente da que criou o projeto pessoal",
    solucao: "Autorize de novo e escolha a mesma conta Google que criou o projeto.",
    passo: "autorizar",
  },
  {
    id: "nada",
    titulo: "Nada apareceu",
    solucao:
      "Durante a espera, clique em Copiar link e cole no navegador deste computador. Se a espera já terminou, autorize de novo para gerar outro link.",
  },
];

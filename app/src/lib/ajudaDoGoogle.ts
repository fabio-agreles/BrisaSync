/** Onde o botão de um caso tenta levar, quando o modo do assistente tem esse passo. */
export type DestinoDaAjuda = "usuarios" | "cliente" | "mesma-conta";

export interface CasoDeAjuda {
  id: string;
  /** O que a pessoa viu na página do Google (chave do dicionário). */
  titulo: string;
  /** O que fazer (chave do dicionário). */
  solucao: string;
  passo?: DestinoDaAjuda;
}

/** Erros que o Google mostra a quem usa um projeto próprio. */
export const AJUDA_DO_GOOGLE: CasoDeAjuda[] = [
  {
    id: "bloqueado",
    titulo: "“Acesso bloqueado” ou “app em teste”",
    solucao:
      "No Console do Google, em Público (Audience), adicione esta conta aos usuários de teste ou clique em Publicar app (Publish app).",
    passo: "usuarios",
  },
  {
    id: "nao-verificado",
    titulo: "“App não verificado”",
    solucao: "Clique em Avançado e depois em Acessar. O app é o seu próprio projeto.",
  },
  {
    id: "outra-conta",
    titulo: "Entrei com uma conta diferente da que criou o projeto pessoal",
    solucao: "Comece de novo e escolha a mesma conta Google que criou o projeto.",
    passo: "mesma-conta",
  },
  {
    id: "redirect",
    titulo: "“redirect_uri_mismatch”",
    solucao:
      "O cliente OAuth precisa ser do tipo App para computador (Desktop app). Crie um desse tipo e importe o JSON dele.",
    passo: "cliente",
  },
  {
    id: "organizacao",
    titulo: "“Acesso restrito pela organização”",
    solucao:
      "Em contas de empresa ou escola, quem libera o acesso é o administrador. Peça a liberação a ele ou use uma conta pessoal.",
  },
  {
    id: "nada",
    titulo: "Nada apareceu",
    solucao:
      "Durante a espera, clique em Copiar link e cole no navegador deste computador. Se a espera já terminou, autorize de novo para gerar outro link.",
  },
];

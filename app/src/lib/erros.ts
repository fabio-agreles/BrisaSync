/// Traduz o texto bruto do motor (rclone) em causa + o que fazer. O texto bruto
/// continua disponível no tooltip e no relatório de diagnóstico; aqui só se
/// decide o que a pessoa lê na linha da pasta.

export type CausaDoErro = {
  id:
    | "autorizacao"
    | "rede"
    | "espaco"
    | "limite"
    | "permissao"
    | "pasta-ausente"
    | "ressincronizar"
    | "trava"
    | "desconhecida";
  /** Chave de tradução do título curto (vai no selo). */
  titulo: string;
  /** Chave de tradução do que fazer (vai abaixo do selo). */
  acao: string;
  /** `true` quando o conserto é aceitar o estado atual das duas pastas. */
  pedeResync: boolean;
};

const REGRAS: { id: CausaDoErro["id"]; agulhas: string[]; titulo: string; acao: string; pedeResync: boolean }[] = [
  {
    id: "autorizacao",
    agulhas: ["couldn't fetch token", "invalid_grant", "token expired", "autorização expirou"],
    titulo: "Autorização expirada",
    acao: "Reconecte a conta em Ajustes → Contas e tente de novo.",
    pedeResync: false,
  },
  {
    id: "rede",
    agulhas: [
      "no such host",
      "dial tcp",
      "i/o timeout",
      "network is unreachable",
      "connection refused",
      "connection reset",
      "tls handshake",
      "temporary failure in name resolution",
      "sem conexão",
    ],
    titulo: "Sem conexão com a nuvem",
    acao: "Confira a internet. O BrisaSync tenta de novo sozinho.",
    pedeResync: false,
  },
  {
    id: "espaco",
    agulhas: ["storagequotaexceeded", "insufficient storage", "quota exceeded", "storage full", "no space left"],
    titulo: "Sem espaço",
    acao: "Libere espaço na nuvem ou neste computador e tente de novo.",
    pedeResync: false,
  },
  {
    id: "limite",
    agulhas: ["ratelimit", "rate limit", "too many requests", "429"],
    titulo: "O provedor pediu uma pausa",
    acao: "Aguarde alguns minutos. A próxima sincronização continua de onde parou.",
    pedeResync: false,
  },
  {
    id: "permissao",
    agulhas: ["permission denied", "access is denied", "operation not permitted", "forbidden"],
    titulo: "Sem permissão",
    acao: "Confira se o BrisaSync pode ler e gravar nesta pasta.",
    pedeResync: false,
  },
  {
    id: "pasta-ausente",
    agulhas: ["directory not found", "couldn't find root", "no such file or directory"],
    titulo: "Pasta não encontrada",
    acao: "A pasta pode ter sido apagada ou renomeada. Remova o par e adicione de novo.",
    pedeResync: false,
  },
  {
    id: "trava",
    agulhas: ["lock file", "não terminou", "did not finish"],
    titulo: "Uma execução anterior não terminou",
    acao: "Tente de novo: a trava é removida na próxima sincronização.",
    pedeResync: false,
  },
  {
    id: "ressincronizar",
    agulhas: ["--resync", "prior listing", "cannot find prior", "listing not found", "previous listing", "empty prior"],
    titulo: "Precisa refazer a comparação",
    acao: "Ressincronizar aceita o estado atual das duas pastas.",
    pedeResync: true,
  },
];

/// `null` quando o texto não é de uma causa conhecida: a tela mostra o começo
/// do texto bruto, como antes.
export function causaDoErro(texto: string): CausaDoErro | null {
  const baixo = texto.toLowerCase();
  const regra = REGRAS.find((item) => item.agulhas.some((agulha) => baixo.includes(agulha)));
  return regra
    ? { id: regra.id, titulo: regra.titulo, acao: regra.acao, pedeResync: regra.pedeResync }
    : null;
}

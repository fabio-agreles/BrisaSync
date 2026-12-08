/// Traduz a causa de um erro do motor em título + o que fazer.
///
/// A fonte preferida é o `lastErrorCode` que o backend grava junto do erro
/// (`monitor::texto::codigo_do_erro`): estável e independente do idioma. Erros
/// gravados por versões anteriores não têm código; para eles a causa é
/// reconhecida pelo texto, inclusive pelas frases amigáveis que o backend já
/// escrevia (PT e EN). O texto bruto continua no tooltip.

export type IdCausa =
  | "autorizacao"
  | "onedrive_protegido"
  | "onedrive_drive"
  | "trava"
  | "motor_parou"
  | "ressincronizar"
  | "rede"
  | "espaco"
  | "limite"
  | "permissao"
  | "pasta_ausente";

export type CausaDoErro = {
  id: IdCausa;
  /** Chave de tradução do título curto (vai no selo). */
  titulo: string;
  /** Chave de tradução do que fazer. */
  acao: string;
  /** Variante para quando nada tenta de novo sozinho (repetição e sincronização automática desligadas). */
  acaoManual?: string;
  /** `true` quando o conserto é aceitar o estado atual das duas pastas. */
  pedeResync: boolean;
  /** `true` quando o conserto é na conta (a tela oferece ir até Contas). */
  naConta?: boolean;
};

const CAUSAS: Record<IdCausa, Omit<CausaDoErro, "id">> = {
  autorizacao: {
    titulo: "Autorização expirada",
    acao: "Remova as pastas desta conta, depois remova a conta em Visão geral → Contas e conecte de novo.",
    pedeResync: false,
    naConta: true,
  },
  onedrive_protegido: {
    titulo: "Pasta protegida pelo OneDrive",
    acao: "Exclua essa pasta na sincronização seletiva ou sincronize uma subpasta específica.",
    pedeResync: false,
  },
  onedrive_drive: {
    titulo: "Conta OneDrive incompleta",
    acao: "O BrisaSync tenta completar sozinho. Se voltar, remova a conta em Visão geral → Contas e conecte de novo.",
    pedeResync: false,
    naConta: true,
  },
  trava: {
    titulo: "Uma execução anterior não terminou",
    acao: "Tente de novo: a trava é removida na próxima sincronização.",
    pedeResync: false,
  },
  motor_parou: {
    titulo: "O motor parou no meio da sincronização",
    acao: "Tente de novo. Se repetir, reinicie o BrisaSync.",
    pedeResync: false,
  },
  ressincronizar: {
    titulo: "Precisa refazer a comparação",
    acao: "Ressincronizar compara as duas pastas do zero. Arquivos apagados desde a última sincronização voltam.",
    pedeResync: true,
  },
  rede: {
    titulo: "Sem conexão com a nuvem",
    acao: "Confira a internet. O BrisaSync tenta de novo na próxima rodada automática.",
    acaoManual: "Confira a internet e toque em tentar de novo.",
    pedeResync: false,
  },
  espaco: {
    titulo: "Sem espaço",
    acao: "Libere espaço na nuvem ou neste computador e tente de novo.",
    pedeResync: false,
  },
  limite: {
    titulo: "O provedor pediu uma pausa",
    acao: "Aguarde alguns minutos. A próxima sincronização continua de onde parou.",
    acaoManual: "Aguarde alguns minutos e toque em tentar de novo.",
    pedeResync: false,
  },
  permissao: {
    titulo: "Sem permissão",
    acao: "Confira se o BrisaSync pode ler e gravar nesta pasta.",
    pedeResync: false,
  },
  pasta_ausente: {
    titulo: "Pasta não encontrada",
    acao: "A pasta pode ter sido apagada ou renomeada. Remova o par e adicione de novo.",
    pedeResync: false,
  },
};

/// Reconhecimento pelo texto, na ordem de precedência do backend. Cobre o texto
/// bruto do rclone e as frases amigáveis (PT e EN) de `friendly_error`.
const POR_TEXTO: { id: IdCausa; agulhas: string[] }[] = [
  {
    id: "autorizacao",
    agulhas: [
      "couldn't fetch token",
      "invalid_grant",
      "token expired",
      // WebDAV/Nextcloud: senha de aplicativo errada ou revogada.
      "401 unauthorized",
      // Google: token revogado (Error 401 … authError).
      "invalid authentication credentials",
      "autorização da conta expirou",
      "account authorization expired",
    ],
  },
  {
    id: "onedrive_protegido",
    agulhas: ["objecthandle is invalid", "invalidresourceid", "pasta protegida", "protected folder"],
  },
  {
    id: "onedrive_drive",
    agulhas: ["drive_id and drive_type", "sem escolher o drive", "without choosing a drive"],
  },
  {
    id: "trava",
    agulhas: [
      "prior lock file",
      "is locked by",
      "execução anterior desta pasta não terminou",
      "previous run of this folder did not finish",
    ],
  },
  {
    id: "motor_parou",
    agulhas: ["motor de sincronização parou", "sync engine stopped"],
  },
  {
    id: "ressincronizar",
    agulhas: ["--resync", "prior listing", "cannot find prior", "listing not found", "previous listing", "empty prior"],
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
    ],
  },
  {
    id: "espaco",
    agulhas: ["storagequotaexceeded", "insufficient storage", "quota exceeded", "storage full", "no space left"],
  },
  { id: "limite", agulhas: ["ratelimitexceeded", "rate limit", "too many requests"] },
  { id: "permissao", agulhas: ["permission denied", "access is denied"] },
  { id: "pasta_ausente", agulhas: ["directory not found", "couldn't find root"] },
];

function montar(id: IdCausa): CausaDoErro {
  return { id, ...CAUSAS[id] };
}

/// `codigo` é o `lastErrorCode` do backend. `null` quando a causa é desconhecida
/// (ou é a trava de exclusões em massa, que a tela trata por `deletesBlocked`):
/// a linha mostra o começo do texto bruto, como antes.
export function causaDoErro(texto: string, codigo?: string | null): CausaDoErro | null {
  if (codigo && Object.hasOwn(CAUSAS, codigo)) return montar(codigo as IdCausa);
  // Código de uma causa que a tela não explica (ex.: "exclusoes"): sem fallback
  // por texto, que adivinharia outra coisa.
  if (codigo) return null;
  const baixo = texto.toLowerCase();
  const regra = POR_TEXTO.find((item) => item.agulhas.some((agulha) => baixo.includes(agulha)));
  return regra ? montar(regra.id) : null;
}

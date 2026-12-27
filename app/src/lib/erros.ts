/// Traduz a causa de um erro do motor em título + o que fazer.
///
/// A fonte preferida é o `lastErrorCode` que o backend grava junto do erro
/// (`monitor::texto::codigo_do_erro`): estável e independente do idioma. Erros
/// gravados por versões anteriores não têm código; para eles a causa é
/// reconhecida pelo texto, inclusive pelas frases amigáveis que o backend já
/// escrevia (PT e EN). O texto bruto continua no tooltip.

import { errorCode, errorMessage } from "./bridge";
import { idiomaAtual, t } from "./i18n";
import { eDoisSentidos } from "./modoDaPasta";
import type { Profile } from "./types";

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
  | "pasta_ausente"
  | "origem_vazia"
  | "destino_trocado"
  | "sinal_ocupado"
  | "devolucao_pendente"
  | "arquivo_falhou"
  | "origem_parcial"
  | "motor_anterior";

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
  /** Há a saída de fazer o backup mesmo assim: chave do texto que diz o que acontece. */
  insistir?: string;
  /** A mensagem gravada já diz o que fazer e com qual arquivo: o cartão a mostra inteira no lugar da ação. */
  mensagemInteira?: boolean;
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
  origem_vazia: {
    titulo: "Pasta de origem vazia",
    acao: "O backup não foi alterado. Confira a pasta (se for um disco externo, conecte-o) e tente de novo.",
    pedeResync: false,
    insistir:
      "Se ela está vazia de propósito, pode continuar: nada é apagado do backup. O aviso só volta se ela receber arquivos e ficar vazia de novo.",
  },
  destino_trocado: {
    titulo: "Confira a pasta do backup",
    acao: "Nada foi gravado nela. Se for um disco externo, conecte-o e tente de novo.",
    pedeResync: false,
    insistir: "Se é esta mesmo a pasta, pode continuar: o BrisaSync passa a usá-la e baixa o que faltar.",
  },
  sinal_ocupado: {
    titulo: "Uma pasta no lugar errado",
    acao: "Tire a pasta .brisasync-backup de lá e tente de novo.",
    pedeResync: false,
    mensagemInteira: true,
  },
  devolucao_pendente: {
    titulo: "O backup parou no meio",
    acao: "Algumas versões ainda estão na lixeira e voltam antes do próximo backup. Confira a internet e tente de novo. Se continuar, remova a pasta e adicione de novo.",
    pedeResync: false,
  },
  arquivo_falhou: {
    titulo: "Arquivo não copiado",
    acao: "Confira o arquivo e tente de novo.",
    pedeResync: false,
    mensagemInteira: true,
  },
  origem_parcial: {
    titulo: "Backup incompleto",
    acao: "Confira a permissão das pastas da origem e tente de novo.",
    pedeResync: false,
    mensagemInteira: true,
  },
  motor_anterior: {
    titulo: "Esperando a cópia anterior",
    acao: "Uma cópia da última vez que o BrisaSync abriu pode ainda estar em andamento. O backup espera ela terminar. Se houver outro BrisaSync aberto, feche-o.",
    pedeResync: false,
  },
};

/// Reconhecimento pelo texto, na ordem de precedência do backend. Cobre o texto
/// bruto do rclone e as frases amigáveis (PT e EN) de `friendly_error`. As causas
/// próprias do backup não estão aqui: chegam sempre com o código.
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
/// (ou é uma trava que só cede com `force`, "exclusoes" ou "todos_mudaram", que a
/// tela trata por `deletesBlocked`). Um código que a tela não conhece, como o que
/// embrulha a falha ao listar a nuvem, cede a vez ao texto:
/// a linha mostra o começo do texto bruto, como antes.
export function causaDoErro(texto: string, codigo?: string | null): CausaDoErro | null {
  if (codigo && Object.hasOwn(CAUSAS, codigo)) return montar(codigo as IdCausa);
  if (codigo === "exclusoes" || codigo === "todos_mudaram") return null;
  const baixo = texto.toLowerCase();
  const regra = POR_TEXTO.find((item) => item.agulhas.some((agulha) => baixo.includes(agulha)));
  return regra ? montar(regra.id) : null;
}

/// O que toda mensagem mostrada inteira (`mensagemInteira`) tem em cada idioma.
const NO_IDIOMA = {
  pt: /não foi copiado|parte da origem|há uma pasta chamada/,
  en: /was not copied|part of the source|there is a folder named/,
};

/// A causa do erro gravado na pasta. Num backup, o texto pode trazer um nome de
/// arquivo que imita um erro do outro motor: ressincronizar e trava não valem.
export function causaDaPasta(profile: Profile): CausaDoErro | null {
  if (!profile.lastError) return null;
  const causa = causaDoErro(profile.lastError, profile.lastErrorCode);
  const doOutroMotor = causa?.id === "ressincronizar" || causa?.id === "trava";
  if (doOutroMotor && !eDoisSentidos(profile)) return null;
  // O texto foi gravado no idioma de quando o erro aconteceu. Se ele mudou, vale o
  // conselho traduzido; o texto original segue na dica.
  return causa?.mensagemInteira && !NO_IDIOMA[idiomaAtual()].test(profile.lastError)
    ? { ...causa, mensagemInteira: false }
    : causa;
}

/// O que muda no conselho quando o erro é de uma cópia entre nuvens: ela não tenta de
/// novo sozinha.
const ACAO_NA_COPIA: Partial<Record<IdCausa, string>> = {
  rede: "Confira a internet e repita a cópia.",
  limite: "Aguarde alguns minutos e repita a cópia.",
  pasta_ausente: "Atualize a lista de arquivos e repita a cópia.",
};

/// Um erro ou motivo da cópia entre nuvens. O motor do app já o manda em palavras; se
/// escapar um texto técnico, a causa conhecida toma o lugar dele.
export function textoDaCopia(texto: string): string {
  const causa = causaDoErro(texto);
  return causa ? `${t(causa.titulo)}. ${t(ACAO_NA_COPIA[causa.id] ?? causa.acao)}` : texto;
}

/// O texto de um pedido recusado, para os avisos: quando há uma escolha a fazer, o
/// que aconteceu e onde escolher.
export function mensagemDoErro(cause: unknown): string {
  const texto = errorMessage(cause);
  const causa = causaDoErro(texto, errorCode(cause));
  if (!causa?.insistir) return texto;
  return `${t(causa.titulo)}. ${t(causa.acao)} ${t("Para decidir, abra Pastas.")}`;
}

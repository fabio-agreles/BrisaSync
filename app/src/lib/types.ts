export type Account = {
  name: string;
  provider: string;
  label: string;
  /** Projeto OAuth que autorizou a conta: o do rclone (cota estourada), o do
   *  BrisaSync (embutido no build) ou o do próprio usuário. */
  clientOrigem: "rclone" | "brisasync" | "usuario";
};

/** Em que sentido os arquivos da pasta andam. Escolhido na criação e fixo depois. */
export type Modo = "doisSentidos" | "paraNuvem" | "daNuvem";

export type Profile = {
  id: string;
  account: string;
  remotePath: string;
  localPath: string;
  enabled: boolean;
  resyncNeeded: boolean;
  lastSync: number | null;
  lastError: string | null;
  /** Causa estável de `lastError`, gravada pelo backend; ausente em erros de versões anteriores. */
  lastErrorCode?: string | null;
  lastBytes: number;
  excludedFolders?: string[];
  syncIntervalMin?: number | null;
  /** O bisync barrou uma rodada que apagaria arquivos demais de um lado; a pasta espera o usuário confirmar ou restaurar. */
  deletesBlocked?: boolean;
  /** O backend sempre manda. Pode trazer um valor de uma versão mais nova: devolva-o como veio. */
  modo?: Modo;
};

export type NewProfile = {
  account: string;
  remotePath: string;
  localPath: string;
  enabled: boolean;
  excludedFolders?: string[];
  /** Ausente = dois sentidos. */
  modo?: Modo;
};

export type Transfer = {
  name: string;
  size: number;
  bytes: number;
  percent: number;
  speed: number;
  eta: number | null;
};

/** Mudança nos Ajustes. A função recebe os ajustes mais recentes, já dentro da
 *  fila de gravação: use-a quando o valor novo depende do atual (listas). */
export type MudancaNosAjustes = Partial<Settings> | ((atuais: Settings) => Partial<Settings>);

export type Snapshot = {
  engineReady: boolean;
  paused: boolean;
  pauseUntil?: number | null;
  running: boolean;
  speed: number;
  bytes: number;
  totalBytes: number;
  errors: number;
  transfers: Transfer[];
  jobs: number;
  /** Pastas com rodada em preparo ou em andamento (vazio em pausa). */
  runningProfiles?: string[];
  /** Pastas que esperam outra terminar para começar (vazio em pausa). */
  queuedProfiles?: string[];
  /** Por que a sincronização automática está esperando. */
  esperando?: Espera | null;
  /** Só estas pastas esperam (automático desligado, com uma nova tentativa
   *  adiada); ausente ou `null` = todas. */
  esperandoPastas?: string[] | null;
};

/** O que falta para a sincronização automática voltar. */
export type Espera = "horario" | "bateria" | "rede";

export type EngineStatus = {
  available: boolean;
  version: string | null;
  binary: string | null;
  accounts: number;
};

export type FileChange = {
  name: string;
  action: "sent" | "received" | "deletedRemote" | "deletedLocal";
};

export type ActivityEntry = {
  id: string;
  kind: string;
  title: string;
  detail: string;
  at: number;
  profile: string | null;
  /** O que cada arquivo fez nesta sincronização (vazio = nada mudou). */
  files?: FileChange[];
  /** Mudanças de cada ação além das listadas em `files` (o motor guarda só os
   *  primeiros nomes). Ausente quando a lista está completa. */
  filesOmitted?: Partial<Record<FileChange["action"], number>>;
};

export type Settings = {
  theme: string;
  bandwidthUp: string;
  bandwidthDown: string;
  notifications: boolean;
  ignoreRules: string[];
  proxy: string;
  autoRetry: boolean;
  autoSync: boolean;
  syncIntervalMin: number;
  /** Credenciais OAuth próprias do Google Drive; vazias = projeto do rclone. */
  driveClientId: string;
  /** Sempre vazio ao ler: o segredo fica no Rust. Preencha só para trocá-lo. */
  driveClientSecret: string;
  /** Há um segredo do Drive gravado. Ao salvar, segredo vazio + flag ligada mantém o gravado. */
  driveSecretSalvo: boolean;
  /** App próprio do Dropbox (App Console). Vazios = app do BrisaSync ou do rclone. */
  dropboxClientId: string;
  dropboxClientSecret: string;
  /** Idem `driveSecretSalvo`, para o app secret do Dropbox. */
  dropboxSecretSalvo: boolean;
  /** Idioma da interface: "pt" (padrão) ou "en". */
  language: string;
  /** Fechar a janela encerra o app (padrão: vai para a bandeja). */
  closeQuits: boolean;
  /** Política de conflito: "ask" (padrão), "newer", "remote" ou "local". */
  conflictPolicy: "ask" | "newer" | "remote" | "local";
  /** Procura atualização sozinho, ao abrir e uma vez por dia (padrão: ligado). */
  checkUpdates: boolean;
  /** Quantos arquivos uma rodada apaga antes de pedir confirmação; 0 = só
   *  quando passar da metade, que vale sempre. */
  maxExclusoes: number;
  /** Sozinho, só sincroniza neste horário, em minutos desde a meia-noite.
   *  `null` = a qualquer hora; iguais = o dia todo. */
  janelaInicio: number | null;
  janelaFim: number | null;
  /** Sozinho, espera a tomada com a bateria abaixo desta porcentagem. */
  pausarNaBateria: number | null;
  /** Sozinho, espera sair de uma rede marcada como limitada no sistema. */
  pausarEmRedeLimitada: boolean;
};

/** O que a importação de um arquivo de configurações faria (nada foi alterado). */
export type ResumoDaImportacao = {
  ajustes: { campo: AjusteQueViaja; de: ValorDeAjuste; para: ValorDeAjuste }[];
  /** Vieram com um valor que não serve aqui: ficam como estão. */
  ajustesRecusados: AjusteQueViaja[];
  /** Só as que ainda não existem neste computador. */
  regras: string[];
  regrasRecusadas: string[];
  pastas: {
    conta: string;
    provedor: string;
    nuvem: string;
    local: string;
    modo: Modo;
    /** Subpastas fora da sincronização. */
    excluidas: string[];
    /** `null` = o intervalo dos Ajustes. */
    intervaloMin: number | null;
    /** Por que fica de fora; `null` = entra, desativada. */
    motivo: string | null;
  }[];
  /** Este computador já tem pastas no BrisaSync. */
  haPastas: boolean;
  /** Identifica este resumo; volta em `EscolhasDaImportacao`. */
  conferencia: string;
};

/** `null` = desligado. */
export type ValorDeAjuste = string | number | boolean | null;

/** Os ajustes que vão no arquivo exportado. Senhas e credenciais nunca vão. */
export type AjusteQueViaja = Exclude<
  keyof Settings,
  | "ignoreRules"
  | "driveClientId"
  | "driveClientSecret"
  | "driveSecretSalvo"
  | "dropboxClientId"
  | "dropboxClientSecret"
  | "dropboxSecretSalvo"
>;

export type EscolhasDaImportacao = {
  ajustes: boolean;
  regras: boolean;
  pastas: boolean;
  conferencia: string;
};

/** Quantos de cada entraram. */
export type ResultadoDaImportacao = {
  ajustes: number;
  regras: number;
  pastas: number;
  /** As pastas entraram, mas o resto não pôde ser gravado. */
  falha: string | null;
};

/** Um tipo de mudança na prévia: todos contados, só os primeiros com nome. */
export type GrupoDaPrevia = {
  quantos: number;
  /** Soma aproximada; `null` quando o tamanho de algum não é conhecido. */
  bytes: number | null;
  nomes: string[];
};

/** O que a próxima sincronização de uma pasta faria (nada foi alterado). */
export type Previa = {
  enviar: GrupoDaPrevia;
  baixar: GrupoDaPrevia;
  apagarAqui: GrupoDaPrevia;
  apagarNaNuvem: GrupoDaPrevia;
  /** Mudaram dos dois lados: as duas versões ficam. */
  conflitos: GrupoDaPrevia;
  /** Trava de segurança em que a sincronização pararia. */
  barrada: "exclusoes" | "todos_mudaram" | null;
  /** A sincronização junta os dois lados e não apaga nada. */
  ressincroniza: boolean;
  /** O motor parou antes de decidir as cópias: só as exclusões estão na lista. */
  parcial: boolean;
  feitaEm: number;
};

export type FolderSize = {
  count: number;
  bytes: number;
  sizeless: number;
};

/** Resultado do Esvaziar da lixeira na nuvem. */
export type EsvaziamentoDaNuvem = {
  /** Algo foi apagado (ou foi para a lixeira do provedor): a cota muda. */
  liberou: boolean;
  /** Ficou a lixeira de pastas sincronizando agora ou dos envios em curso. */
  adiado: boolean;
  /** Parte foi para a lixeira do provedor: o espaço só volta quando ela for esvaziada lá. */
  naLixeiraDoProvedor: boolean;
  /** Parte não pôde ser apagada (falha parcial). */
  erro?: string;
};

/** Um lugar numa conta conectada. */
export type Local = { conta: string; caminho: string };

export type FaseDaCopia =
  | "comparando"
  | "enviando"
  | "conferindo"
  | "movendo"
  | "verificando"
  | "terminada";

/** Uma cópia entre nuvens, em curso ou terminada e ainda não dispensada. */
export type ProgressoDaCopia = {
  id: number;
  origem: Local;
  destino: Local;
  nome: string;
  fase: FaseDaCopia;
  /** Arquivos já no lugar, de `total`. */
  feitos: number;
  total: number;
  bytes: number;
  /** `null` quando algum tem tamanho desconhecido. */
  totalBytes: number | null;
  /** Pastas sincronizadas que esperam a cópia terminar. */
  pastas: string[];
  cancelando: boolean;
  resultado: ResultadoDaCopia | null;
};

export type ResultadoDaCopia = {
  copiados: number;
  /** Já existiam no destino, iguais. */
  iguais: number;
  /** Os iguais foram comparados só pelo tamanho. */
  iguaisSoNoTamanho: boolean;
  /** Já existiam, com outro conteúdo. */
  diferentes: number;
  /** Já existiam, e não há como comparar. */
  semComoSaber: number;
  /** O lugar foi ocupado durante a cópia. */
  ocupados: number;
  falhas: number;
  nomesDiferentes: string[];
  nomesSemComoSaber: string[];
  nomesOcupados: string[];
  detalhesDasFalhas: { nome: string; motivo: string }[];
  conferencia: {
    conferem: number;
    divergem: number;
    semComoSaber: number;
    soTamanho: boolean;
    nomes: string[];
  } | null;
  conferenciaPulada: boolean;
  cancelada: boolean;
  /** A cópia parou antes do fim. */
  erro: string | null;
  /** Ficou guardado na conta de destino algo que subiu e não foi para o lugar. */
  sobrou: boolean;
};

export type RemoteEntry = {
  name: string;
  path: string;
  size: number;
  isDir: boolean;
  modified: string | null;
};

export type Conflict = {
  id: string;
  folder: string;
  localFolder: string;
  baseName: string;
  path1: string | null;
  path2: string | null;
  path1Size: number | null;
  path2Size: number | null;
  path1Modified: number | null;
  path2Modified: number | null;
};

export type TrashItem = {
  id: string;
  name: string;
  relativePath: string;
  size: number;
  deletedAt: number;
  profileId: string | null;
};

/** Uma versão antiga de um arquivo, guardada numa das lixeiras do app. */
export type Versao = {
  id: string;
  /** Quando ela deu lugar a outra, ou foi apagada (ms). */
  quando: number;
  /** Só se sabe o dia. */
  soDia: boolean;
  tamanho: number;
  onde: "computador" | "nuvem";
};

export type AccountUsage = {
  account: string;
  label: string;
  provider: string;
  total: number | null;
  used: number | null;
  free: number | null;
  error: string | null;
  /** Os números vieram de uma leitura anterior (a atual falhou). */
  stale: boolean;
  /** Nuvem quase cheia (90%) ou praticamente cheia (98%). Ausente no modo de demonstração. */
  nivel?: "normal" | "alta" | "critica";
};

/** O que uma conta copiou num dia. Dia sem dados não vem. */
export type DiaDeVolume = {
  /** `AAAA-MM-DD`, na data deste computador. */
  dia: string;
  conta: string;
  bytes: number;
  enviados: number;
  recebidos: number;
};

export type ViewId =
  | "dashboard"
  | "files"
  | "folders"
  | "activity"
  | "conflicts"
  | "trash"
  | "settings";

export type UpdateInfo = {
  /** Versão publicada, sem o `v` do tag. */
  version: string;
  /** Página da release, para abrir no navegador. */
  url: string;
  /** URL direta do pacote compatível com este sistema (quando disponível). */
  assetUrl?: string | null;
  /** Nome do arquivo do pacote compatível. */
  assetName?: string | null;
  /** Comando de terminal, quando o app veio de um gerenciador de pacotes. */
  comando?: string | null;
};

/** Qual projeto OAuth do Google está em uso no Google Drive. */
export type OAuthInfo = {
  /** "usuario" (credenciais coladas em Ajustes), "brisasync" (projeto embutido no
   *  build) ou "rclone" (projeto compartilhado, com cota estourada). */
  fonte: "usuario" | "brisasync" | "rclone";
  /** client_id em vigor — público, vai na URL de autorização. */
  clientId: string | null;
  /** Mesma origem, para o app do Dropbox. */
  dropboxFonte: "usuario" | "brisasync" | "rclone";
  /** app key do Dropbox em vigor — pública. */
  dropboxClientId: string | null;
};

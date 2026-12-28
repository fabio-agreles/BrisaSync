import type {
  Account,
  ActivityEntry,
  Conflict,
  DiaDeVolume,
  Espera,
  EscolhasDaImportacao,
  GrupoDaPrevia,
  Local,
  NewProfile,
  Previa,
  Profile,
  ProgressoDaCopia,
  RemoteEntry,
  ResultadoDaImportacao,
  ResumoDaImportacao,
  Settings,
  Snapshot,
  Transfer,
  Versao,
} from "./types";
import { eBackup, modoDaPasta } from "./modoDaPasta";
import { nomeDoDia } from "./volume";

const now = () => Date.now();

const delay = (ms = 90) => new Promise((resolve) => setTimeout(resolve, ms));

const GB = 1024 ** 3;
const MB = 1024 ** 2;

const initialTransfers: Transfer[] = [
  {
    name: "Projetos/Relatório anual 2026.pdf",
    size: 48 * MB,
    bytes: 21 * MB,
    percent: 43,
    speed: 2.1 * MB,
    eta: 14,
  },
  {
    name: "Fotos/viagem/serra-do-rio.jpg",
    size: 12 * MB,
    bytes: 9 * MB,
    percent: 76,
    speed: 1.4 * MB,
    eta: 3,
  },
  {
    name: "OneDrive/Documentos/notas-reunião.md",
    size: 240 * 1024,
    bytes: 90 * 1024,
    percent: 37,
    speed: 120 * 1024,
    eta: 2,
  },
];

/**
 * Backend de demonstração: simula o motor para que a UI possa ser aberta
 * no navegador (npm run dev) sem rclone, contas ou OAuth.
 */
/// Cenários para conferir estados da interface no modo demonstração:
/// `?estado=novo` (pasta que nunca sincronizou), `vazio` (sem pastas),
/// `desativadas` (nenhuma ativa), `auth` e `rede` (pasta com erro), `backup`
/// (pastas de backup em dia, novas e com cada erro próprio delas).
function cenarioDasPastas(lista: Profile[]): Profile[] {
  const estado =
    typeof window !== "undefined" ? new URLSearchParams(window.location.search).get("estado") : null;
  switch (estado) {
    case "vazio":
      return [];
    case "novo":
      return [{ ...lista[0], lastSync: null, resyncNeeded: true }];
    case "desativadas":
      return lista.map((p) => ({ ...p, enabled: false }));
    case "auth":
      return lista.map((p, i) =>
        i === 0
          ? {
              ...p,
              lastError:
                "a autorização da conta expirou ou foi recusada. Remova as pastas que usam a conta, depois remova a conta em Visão geral → Contas e conecte de novo.",
              lastErrorCode: "autorizacao",
            }
          : p,
      );
    case "rede":
      return lista.map((p, i) =>
        i === 0 ? { ...p, lastError: "dial tcp: lookup www.googleapis.com: no such host", lastErrorCode: "rede" } : p,
      );
    case "backup":
      return [lista[0], ...pastasDeBackup(lista[1])];
    default:
      return lista;
  }
}

/// `?estado=horario`, `bateria` ou `rede-limitada`: a sincronização automática esperando.
function esperaDeDemonstracao(): Espera | null {
  if (typeof window === "undefined") return null;
  const estado = new URLSearchParams(window.location.search).get("estado");
  if (estado === "rede-limitada") return "rede";
  return estado === "horario" || estado === "bateria" ? estado : null;
}

/// Os erros vêm como o motor os grava na pasta, com o código da causa.
function pastasDeBackup(base: Profile): Profile[] {
  const pasta = (id: string, nome: string, extra: Partial<Profile>): Profile => ({
    ...base,
    id,
    remotePath: nome,
    localPath: `~/BrisaSync/${nome}`,
    modo: "paraNuvem",
    ...extra,
  });
  return [
    pasta("backup-1", "Fotos", {}),
    pasta("backup-2", "Contratos", { modo: "daNuvem" }),
    pasta("backup-3", "Notas fiscais", { lastSync: null }),
    pasta("backup-4", "Disco externo", {
      lastErrorCode: "origem_vazia",
      lastError:
        "a pasta do computador está vazia (disco desconectado?). O backup na nuvem não foi alterado. Se o vazio for intencional, confirme em Pastas.",
    }),
    pasta("backup-5", "Arquivo da família", {
      modo: "daNuvem",
      lastErrorCode: "destino_trocado",
      lastError:
        "a pasta ~/BrisaSync/Arquivo da família não parece ser a que guarda este backup (disco desconectado ou trocado?). Nada foi gravado nela. Reconecte o disco ou, se for a pasta certa, confirme em Pastas.",
    }),
    pasta("backup-6", "Projetos antigos", {
      lastErrorCode: "devolucao_pendente",
      lastError:
        "a última cópia parou no meio e algumas versões ainda não voltaram para pessoal:Projetos antigos. Elas estão guardadas na lixeira; a próxima cópia só começa depois de devolvê-las: dial tcp: i/o timeout",
    }),
    pasta("backup-7", "E-mails", {
      lastErrorCode: "arquivo_falhou",
      lastError:
        "“Outlook/caixa.pst” não foi copiado (e mais 2 arquivo(s)): está aberto em outro programa. Feche-o e tente de novo. O resto do backup continua.",
    }),
  ];
}

/// Trinta dias inventados, sempre os mesmos: um dia sem nada por semana, um pico
/// e a segunda conta só em alguns. `?estado=vazio` ainda não copiou nada.
function volumeDeDemonstracao(): DiaDeVolume[] {
  if (typeof window !== "undefined" && window.location.search.includes("estado=vazio")) return [];
  const dias: DiaDeVolume[] = [];
  for (let atras = 29; atras >= 0; atras -= 1) {
    const dia = nomeDoDia(new Date(), atras);
    const parte = (atras * 37 + 11) % 23;
    if (atras % 7 === 3) continue;
    dias.push({
      dia,
      conta: "pessoal",
      bytes: (atras === 12 ? 6.2 * GB : 0) + (40 + parte * 31) * MB,
      enviados: 3 + parte,
      recebidos: parte % 5,
    });
    if (atras % 3 === 0) {
      dias.push({
        dia,
        conta: "trabalho",
        bytes: (15 + parte * 12) * MB,
        enviados: parte % 4,
        recebidos: 2 + (parte % 6),
      });
    }
  }
  return dias;
}

class DemoBackend {
  accounts: Account[] = [
    { name: "pessoal", provider: "drive", label: "Google Drive", clientOrigem: "rclone" },
    { name: "trabalho", provider: "onedrive", label: "OneDrive", clientOrigem: "rclone" },
  ];

  profiles: Profile[] = cenarioDasPastas([
    {
      id: "demo-1",
      account: "pessoal",
      remotePath: "Projetos",
      localPath: "~/BrisaSync/Projetos",
      enabled: true,
      resyncNeeded: false,
      lastSync: now() - 6 * 60_000,
      lastError: null,
      lastBytes: 3.4 * GB,
    },
    {
      id: "demo-2",
      account: "pessoal",
      remotePath: "Fotos",
      localPath: "~/BrisaSync/Fotos",
      enabled: true,
      resyncNeeded: false,
      lastSync: now() - 2 * 60 * 60_000,
      lastError: null,
      lastBytes: 12.8 * GB,
    },
    {
      id: "demo-3",
      account: "trabalho",
      remotePath: "Documentos",
      localPath: "~/BrisaSync/Trabalho",
      enabled: true,
      resyncNeeded: false,
      lastSync: now() - 26 * 60 * 60_000,
      lastError: null,
      lastBytes: 980 * MB,
    },
    {
      id: "demo-4",
      account: "trabalho",
      remotePath: "Backup antigo",
      localPath: "~/BrisaSync/Backup antigo",
      enabled: false,
      resyncNeeded: true,
      lastSync: null,
      lastError: null,
      lastBytes: 0,
    },
  ]);

  activity: ActivityEntry[] = [
    {
      id: "a1",
      kind: "sync",
      title: "Sincronização concluída",
      detail: "pessoal:Projetos está em dia",
      at: now() - 6 * 60_000,
      profile: "demo-1",
      files: [
        { name: "Orçamento 2026.ods", action: "sent" },
        { name: "briefing/escopo.md", action: "sent" },
        { name: "briefing/reunião-12.md", action: "received" },
        { name: "rascunho-antigo.txt", action: "deletedRemote" },
      ],
    },
    {
      id: "a2",
      kind: "upload",
      title: "3 arquivos enviados",
      detail: "pessoal:Fotos · 41 MB",
      at: now() - 2 * 60 * 60_000,
      profile: "demo-2",
      files: [
        { name: "2026/01/praia.jpg", action: "sent" },
        { name: "2026/01/trilha.jpg", action: "sent" },
        { name: "2026/01/vídeo.mp4", action: "sent" },
      ],
    },
    {
      id: "a3",
      kind: "conflict",
      title: "Conflito detectado",
      detail: "Relatório final.docx tem duas versões",
      at: now() - 5 * 60 * 60_000,
      profile: "demo-1",
    },
    {
      id: "a4",
      kind: "error",
      title: "Falha na sincronização",
      detail: "trabalho:Documentos · cota da conta excedida",
      at: now() - 26 * 60 * 60_000,
      profile: "demo-3",
    },
    {
      id: "a5",
      kind: "account",
      title: "Conta conectada",
      detail: "OneDrive · trabalho",
      at: now() - 4 * 86_400_000,
      profile: null,
    },
  ];

  settings: Settings = {
    theme: "light",
    bandwidthUp: "",
    bandwidthDown: "",
    notifications: true,
    ignoreRules: ["*.tmp", ".git/", "node_modules/"],
    proxy: "",
    autoRetry: true,
    autoSync: true,
    syncIntervalMin: 5,
    driveClientId: "",
    driveClientSecret: "",
    driveSecretSalvo: false,
    dropboxClientId: "",
    dropboxClientSecret: "",
    dropboxSecretSalvo: false,
    language: "pt",
    closeQuits: false,
    conflictPolicy: "ask",
    checkUpdates: true,
    maxExclusoes: 500,
    janelaInicio: null,
    janelaFim: null,
    pausarNaBateria: null,
    pausarEmRedeLimitada: false,
  };

  private paused = false;
  private pauseUntil: number | null = null;
  // Com `?estado=…` o demo começa parado, para os estados em repouso aparecerem.
  private running =
    typeof window === "undefined" || !new URLSearchParams(window.location.search).get("estado");
  private transfers: Transfer[] = initialTransfers.map((item) => ({ ...item }));
  private bytes = initialTransfers.reduce((sum, item) => sum + item.bytes, 0);
  private totalBytes = initialTransfers.reduce((sum, item) => sum + item.size, 0);

  async engineStatus() {
    await delay();
    return {
      available: true,
      version: "v1.76.1",
      binary: "/usr/bin/rclone",
      accounts: this.accounts.length,
    };
  }

  async listAccounts() {
    await delay();
    return [...this.accounts];
  }

  async connectAccount(
    provider: string,
    name: string,
    extra?: { url?: string; user?: string; pass?: string; clientId?: string; clientSecret?: string },
  ) {
    await delay(700);
    const label =
      provider === "drive"
        ? "Google Drive"
        : provider === "onedrive"
          ? "OneDrive"
          : provider === "dropbox"
            ? "Dropbox"
            : provider === "nextcloud"
              ? "Nextcloud"
              : provider;
    const account: Account = {
      name: name.trim() || `${label} ${this.accounts.length + 1}`,
      provider,
      label,
      clientOrigem:
        (provider === "drive" && Boolean(extra?.clientId?.trim() || this.settings.driveClientId.trim())) ||
        (provider === "dropbox" && Boolean(this.settings.dropboxClientId.trim()))
          ? "usuario"
          : "rclone",
    };
    this.accounts = [...this.accounts, account];
    this.pushActivity("account", "Conta conectada", `${label} · ${account.name}`, null);
    return account;
  }

  async listProfiles() {
    await delay();
    return this.profiles.map((profile) => ({ ...profile }));
  }

  async createProfile(input: NewProfile) {
    await delay(200);
    const profile: Profile = {
      id: `demo-${now()}-${this.profiles.length}`,
      account: input.account,
      remotePath: input.remotePath,
      localPath: input.localPath,
      enabled: input.enabled,
      resyncNeeded: !eBackup(input),
      lastSync: null,
      lastError: null,
      lastBytes: 0,
      modo: input.modo ?? "doisSentidos",
    };
    this.profiles = [...this.profiles, profile];
    this.pushActivity("info", "Pasta adicionada", `${profile.remotePath} → ${profile.localPath}`, profile.id);
    return { ...profile };
  }

  async updateProfile(profile: Profile) {
    await delay(120);
    const prev = this.profiles.find((item) => item.id === profile.id);
    const excludedChanged =
      JSON.stringify(prev?.excludedFolders ?? []) !==
      JSON.stringify(profile.excludedFolders ?? []);
    const next = excludedChanged && !eBackup(profile) ? { ...profile, resyncNeeded: true } : { ...profile };
    this.profiles = this.profiles.map((item) => (item.id === profile.id ? next : item));
    return next;
  }

  async deleteProfile(id: string) {
    // Um backup parado no meio devolve arquivos antes de sair.
    const pendente = this.profiles.find((item) => item.id === id)?.lastError?.includes("devolvê-las");
    await delay(pendente ? 4000 : 120);
    this.profiles = this.profiles.filter((item) => item.id !== id);
  }

  async startSync(id: string, resync = false, force = false) {
    await delay(220);
    this.paused = false;
    this.running = true;
    this.transfers = initialTransfers.map((item) => ({
      ...item,
      bytes: 0,
      percent: 0,
    }));
    this.bytes = 0;
    this.totalBytes = this.transfers.reduce((sum, item) => sum + item.size, 0);
    const profile = this.profiles.find((item) => item.id === id);
    if (resync || force) {
      this.profiles = this.profiles.map((item) =>
        item.id === id ? { ...item, deletesBlocked: false, lastError: null } : item,
      );
    }
    this.pushActivity(
      "sync",
      profile && eBackup(profile)
        ? "Backup iniciado"
        : resync
        ? "Ressincronização iniciada"
        : force
          ? "Exclusões confirmadas"
          : "Sincronização iniciada",
      profile
        ? `${profile.account}:${profile.remotePath} ${modoDaPasta(profile)?.seta} ${profile.localPath}`
        : "pasta",
      id,
    );
    return this.snapshot();
  }

  private previasCanceladas = new Set<number>();

  async previewSync(id: string, pedido: number): Promise<Previa> {
    for (let passo = 0; passo < 9; passo += 1) {
      await delay(100);
      if (this.previasCanceladas.delete(pedido)) {
        throw { code: "previa_cancelada", message: "a prévia foi cancelada" };
      }
    }
    const grupo = (bytes: number | null = 0, ...nomes: string[]): GrupoDaPrevia => ({
      quantos: nomes.length,
      bytes,
      nomes,
    });
    const pasta = this.profiles.find((item) => item.id === id);
    if (pasta && eBackup(pasta)) {
      if (pasta.lastErrorCode === "origem_vazia" || pasta.lastErrorCode === "destino_trocado") {
        throw { code: pasta.lastErrorCode, message: pasta.lastError };
      }
      const sobe = pasta.modo === "paraNuvem";
      const copiar = grupo(null, "2026/12/praia.jpg", "2026/12/trilha.jpg", "2026/12/vídeo.mp4");
      return {
        enviar: sobe ? copiar : grupo(),
        baixar: sobe ? grupo() : copiar,
        apagarAqui: grupo(),
        apagarNaNuvem: grupo(),
        conflitos: grupo(),
        barrada: null,
        ressincroniza: false,
        parcial: false,
        feitaEm: now(),
      };
    }
    const ressincroniza = pasta?.resyncNeeded ?? false;
    return {
      enviar: grupo(3.1 * MB, "Orçamento 2026.ods", "briefing/escopo.md"),
      baixar: grupo(
        18.4 * MB,
        "Fotos/serra-do-rio.jpg",
        "briefing/reunião-12.md",
        "Relatório anual 2026.pdf",
      ),
      apagarAqui: ressincroniza ? grupo() : grupo(12 * 1024, "rascunho-antigo.txt"),
      apagarNaNuvem: grupo(),
      conflitos: ressincroniza ? grupo() : grupo(null, "Relatório final.docx"),
      barrada: null,
      ressincroniza,
      parcial: false,
      feitaEm: now(),
    };
  }

  async cancelPreview(pedido: number) {
    this.previasCanceladas.add(pedido);
    await delay(100);
  }

  async setPaused(paused: boolean, durationMin?: number) {
    await delay(150);
    this.paused = paused;
    this.pauseUntil =
      paused && durationMin && durationMin > 0 ? Date.now() + durationMin * 60_000 : null;
    this.running = false;
    this.pushActivity(
      "info",
      paused ? "Sincronização pausada" : "Sincronização retomada",
      paused ? "Todas as tarefas foram paradas." : "As pastas ativas voltaram a sincronizar.",
      null,
    );
    return this.snapshot();
  }

  async stopAll() {
    await delay(120);
    this.running = false;
    return this.snapshot();
  }

  async syncStatus() {
    await delay(40);
    this.advance();
    return this.snapshot();
  }

  async recentActivity() {
    await delay();
    return [...this.activity].sort((left, right) => right.at - left.at);
  }

  async clearActivity() {
    await delay(80);
    this.activity = [];
  }

  async getSettings() {
    await delay();
    return { ...this.settings };
  }

  async brokenRules() {
    return this.settings.ignoreRules.filter((regra) => regra.includes("***"));
  }

  /// `?estado=bateria` mostra a tela de um sistema que não informa.
  async meteredSupported() {
    return esperaDeDemonstracao() !== "bateria";
  }

  async saveSettings(settings: Settings) {
    await delay(120);
    this.settings = { ...settings };
    return { ...this.settings };
  }

  async deleteAccount(account: string) {
    await delay(120);
    if (this.profiles.some((profile) => profile.account === account)) {
      throw new Error("remova antes as pastas que usam esta conta.");
    }
    this.accounts = this.accounts.filter((item) => item.name !== account);
  }

  async setAutostart(enabled: boolean) {
    await delay(80);
    return enabled;
  }

  async autostartEnabled() {
    await delay(60);
    return false;
  }

  async folderSize(account: string, path: string) {
    await delay(160);
    const listing = TREE[`${account}:${path}`] ?? [];
    const bytes = listing.reduce((sum, entry) => sum + entry.size, 0);
    return { count: listing.length, bytes, sizeless: 0 };
  }

  async uploadFile(account: string, remoteDir: string, localPath: string, _overwrite?: boolean) {
    await delay(600);
    const name = localPath.split("/").pop() ?? "arquivo";
    const entry = {
      name,
      path: remoteDir ? `${remoteDir}/${name}` : name,
      size: 512 * 1024,
      isDir: false,
      modified: new Date().toISOString(),
    };
    const key = `${account}:${remoteDir}`;
    TREE[key] = [entry, ...(TREE[key] ?? [])];
    return entry.path;
  }

  async downloadFile(_account: string, remotePath: string, localDir: string) {
    await delay(600);
    return `${localDir}/${remotePath.split("/").pop() ?? "arquivo"}`;
  }

  private copia: ProgressoDaCopia | null = copiaDeDemonstracao();

  async copyBetweenClouds(origem: Local, destino: Local) {
    await delay(300);
    this.copia = {
      ...copiaEmCurso,
      origem,
      destino,
      nome: origem.caminho.split("/").pop() ?? "",
      bytes: 0,
      feitos: 0,
      fase: "comparando",
    };
    return 1;
  }

  /// Cada leitura avança um pouco, até o resultado.
  async cloudCopyStatus() {
    await delay(40);
    const { copia } = this;
    if (copia && !cenarioDaCopia()) this.copia = avancarCopia(copia);
    return copia;
  }

  async cancelCloudCopy() {
    if (this.copia) this.copia = { ...this.copia, cancelando: true };
  }

  async skipCloudCopyCheck() {}

  async dismissCloudCopy() {
    this.copia = null;
  }

  async listRemote(account: string, path: string) {
    await delay(180);
    const key = `${account}:${path}`;
    const listing = TREE[key] ?? [];
    return listing.map((entry) => ({ ...entry }));
  }

  /// O computador da demonstração tem as mesmas subpastas em toda pasta de backup.
  async listLocalSubfolders(path: string): Promise<RemoteEntry[]> {
    await delay(180);
    const nomes: Record<string, string[]> = { "": ["2025", "2026", "Vídeos"], "2026": ["Viagem"] };
    return (nomes[path] ?? []).map((name) => ({
      name,
      path: path ? `${path}/${name}` : name,
      size: 0,
      isDir: true,
      modified: null,
    }));
  }

  private conflicts: Conflict[] = [
    {
      id: "demo::Relatório final.docx",
      folder: "pessoal:Projetos",
      localFolder: "~/BrisaSync/Projetos",
      baseName: "Relatório final.docx",
      path1: "~/BrisaSync/Projetos/Relatório final.docx..path1",
      path2: "~/BrisaSync/Projetos/Relatório final.docx..path2",
      path1Size: 2.4 * MB,
      path2Size: 2.7 * MB,
      path1Modified: now() - 5 * 60 * 60_000,
      path2Modified: now() - 40 * 60_000,
    },
  ];

  async scanConflicts(): Promise<Conflict[]> {
    await delay(200);
    return this.conflicts.map((conflict) => ({ ...conflict }));
  }

  async resolveConflict(
    action: "remote" | "local" | "both",
    conflict: Conflict,
  ): Promise<Conflict[]> {
    await delay(350);
    this.conflicts = this.conflicts.filter((item) => item.id !== conflict.id);
    this.pushActivity(
      "conflict",
      "Conflito resolvido",
      `${conflict.baseName} · ${
        action === "remote"
          ? "mantida a versão da nuvem"
          : action === "local"
            ? "mantida a versão local"
            : "mantidas as duas versões"
      }`,
      null,
    );
    if (this.profiles.length > 0) {
      void this.startSync(this.profiles[0].id);
    }
    return this.conflicts.map((item) => ({ ...item }));
  }

  async accountEmails() {
    await delay(60);
    // O OneDrive fica de fora de propósito: nem toda conta tem e-mail legível, e
    // a interface precisa ficar bem sem ele.
    return { pessoal: "ana.silva@gmail.com" };
  }

  // Guardada no backend de demonstração: restaurar e esvaziar mexem nela.
  private trash: import("./types").TrashItem[] = [
    {
      id: "t1",
      name: "Relatório final (antigo).docx",
      relativePath: "demo-3/Relatórios/Relatório final (antigo).docx",
      size: 2.4 * MB,
      deletedAt: now() - 3 * 60 * 60_000,
      profileId: "demo-3",
    },
    {
      id: "t3",
      name: "Relatório final (antigo).docx",
      relativePath: "demo-3/Relatórios/Relatório final (antigo).docx",
      size: 2.3 * MB,
      deletedAt: now() - 26 * 60 * 60_000,
      profileId: "demo-3",
    },
    {
      id: "t4",
      name: "Relatório final (antigo).docx",
      relativePath: "demo-3/Relatórios/Relatório final (antigo).docx",
      size: 1.9 * MB,
      deletedAt: now() - 12 * 24 * 60 * 60_000,
      profileId: "demo-3",
    },
    {
      id: "t2",
      name: "IMG_0412.jpg",
      relativePath: "demo-2/viagem/IMG_0412.jpg",
      size: 6.1 * MB,
      deletedAt: now() - 9 * 24 * 60 * 60_000,
      profileId: "demo-2",
    },
  ];

  async listTrash(): Promise<import("./types").TrashItem[]> {
    return this.trash.map((item) => ({ ...item }));
  }

  async restoreTrashItem(id: string, destinationDir: string): Promise<string> {
    const item = this.trash.find((t) => t.id === id);
    this.trash = this.trash.filter((t) => t.id !== id);
    return `${destinationDir}/${item?.name ?? "restaurado"}`;
  }

  async emptyTrash(): Promise<void> {
    this.trash = [];
  }

  async listVersions(profileId: string, [caminho]: string[]): Promise<Versao[]> {
    await delay(120);
    return this.trash
      .filter((item) => item.relativePath === `${profileId}/${caminho}`)
      .map((item) => ({
        id: `computador:${item.id}`,
        quando: item.deletedAt,
        soDia: false,
        tamanho: item.size,
        onde: "computador" as const,
      }));
  }

  // A conta do OneDrive da demonstração não responde: mostra o aviso da tela.
  async listCloudVersions(profileId: string, [caminho]: string[]): Promise<Versao[]> {
    await delay(700);
    const conta = this.profiles.find((item) => item.id === profileId)?.account;
    if (conta === "trabalho") throw new Error("dial tcp: i/o timeout");
    const dia = 24 * 60 * 60_000;
    return [2, 5].map((dias) => ({
      id: `nuvem:${profileId}/${dias}/${caminho}`,
      quando: Math.floor(now() / dia - dias) * dia + dia / 2,
      soDia: true,
      tamanho: (3 - dias / 5) * MB,
      onde: "nuvem" as const,
    }));
  }

  async restoreVersion(id: string): Promise<string> {
    await delay(500);
    return id.startsWith("nuvem:")
      ? "pessoal:Fotos/viagem/IMG_0412 (guardada em 22-12-2026).jpg"
      : "~/BrisaSync/Trabalho/Relatórios/Relatório final (guardada em 22-12-2026 10h10).docx";
  }

  async restoreVersionTo(id: string, destinationDir: string): Promise<string> {
    const criado = await this.restoreVersion(id);
    return `${destinationDir}/${criado.split("/").pop()}`;
  }

  // Lixeira na nuvem do modo demonstração: só a primeira conta tem algo.
  private lixeiraDaNuvem: Record<string, { count: number; bytes: number; sizeless: number }> = {};

  async cloudTrashUsage(account: string) {
    await delay(220);
    const vazia = { count: 0, bytes: 0, sizeless: 0 };
    if (!(account in this.lixeiraDaNuvem)) {
      this.lixeiraDaNuvem[account] = account === this.accounts[0]?.name ? { count: 37, bytes: 1.8 * 1024 * MB, sizeless: 0 } : vazia;
    }
    return this.lixeiraDaNuvem[account];
  }

  private esvaziandoNaNuvem = new Set<string>();

  async cloudTrashEmptying(): Promise<string[]> {
    return [...this.esvaziandoNaNuvem];
  }

  async emptyCloudTrash(account: string) {
    this.esvaziandoNaNuvem.add(account);
    try {
      await delay(500);
      this.lixeiraDaNuvem[account] = { count: 0, bytes: 0, sizeless: 0 };
      return { liberou: true, adiado: false, naLixeiraDoProvedor: false };
    } finally {
      this.esvaziandoNaNuvem.delete(account);
    }
  }

  /// Os números da demonstração são fixos: forçar a releitura não muda nada.
  async accountUsage(_forcar?: boolean) {
    await delay(120);
    return [
      {
        account: "pessoal",
        label: "Google Drive",
        provider: "drive",
        total: 100 * GB,
        used: 38.4 * GB,
        free: 61.6 * GB,
        error: null,
        stale: false,
      },
      {
        account: "trabalho",
        label: "OneDrive",
        provider: "onedrive",
        total: 1024 * GB,
        used: 212 * GB,
        free: 812 * GB,
        error: null,
        stale: false,
      },
    ];
  }

  async volumeHistory() {
    await delay();
    return volumeDeDemonstracao();
  }

  async revealPath() {
    await delay(40);
  }

  async openConfigFolder() {
    await delay(40);
    return "~/.config/app.brisasync.BrisaSync";
  }

  async saveDiagnostics() {
    await delay(120);
    return "~/Documentos/brisasync-diagnostico-2026-10-30-1830.txt";
  }

  async exportConfig() {
    await delay(200);
  }

  async inspectConfig(): Promise<ResumoDaImportacao> {
    await delay(300);
    const item = (nuvem: string, extra: Partial<ResumoDaImportacao["pastas"][number]> = {}) => ({
      conta: "pessoal",
      provedor: "Google Drive",
      nuvem,
      local: `/home/ana/BrisaSync/${nuvem}`,
      modo: "doisSentidos" as const,
      excluidas: [],
      intervaloMin: null,
      motivo: null,
      ...extra,
    });
    const jaExiste = (nuvem: string) => this.profiles.some((item) => item.remotePath === nuvem);
    const { autoSync, syncIntervalMin, bandwidthUp, conflictPolicy, ignoreRules } = this.settings;
    const ajustes: ResumoDaImportacao["ajustes"] = [
      { campo: "bandwidthUp", de: bandwidthUp, para: "5M" },
      { campo: "autoSync", de: autoSync, para: false },
      { campo: "syncIntervalMin", de: syncIntervalMin, para: 30 },
      { campo: "conflictPolicy", de: conflictPolicy, para: "newer" },
      { campo: "janelaInicio", de: this.settings.janelaInicio, para: 1320 },
      { campo: "janelaFim", de: this.settings.janelaFim, para: 360 },
      { campo: "pausarNaBateria", de: this.settings.pausarNaBateria, para: 30 },
    ];
    return {
      ajustes: ajustes.filter(({ de, para }) => de !== para),
      ajustesRecusados: ["proxy"],
      regras: ["*.iso", "~$*"].filter((regra) => !ignoreRules.includes(regra)),
      regrasRecusadas: ["[a"],
      pastas: [
        item("Receitas", jaExiste("Receitas") ? { motivo: "esta pasta já está no BrisaSync" } : {}),
        item("Contratos/2026", {
          modo: "paraNuvem",
          excluidas: ["Rascunhos", "Modelos antigos"],
          intervaloMin: 30,
          motivo: jaExiste("Contratos/2026") ? "esta pasta já está no BrisaSync" : null,
        }),
        item("Projetos", { motivo: "esta pasta já está no BrisaSync" }),
        item("Fotos da família", {
          conta: "casa",
          provedor: "Dropbox",
          motivo: "a conta “casa” (Dropbox) não está conectada neste computador",
        }),
        item("Planilhas", {
          local: "D:\\Trabalho\\Planilhas",
          motivo: "o caminho da pasta local é de outro sistema",
        }),
      ],
      haPastas: this.profiles.length > 0,
      conferencia: "demo",
    };
  }

  async importConfig(escolhas: EscolhasDaImportacao): Promise<ResultadoDaImportacao> {
    const resumo = await this.inspectConfig();
    const entram = resumo.pastas.filter((pasta) => pasta.motivo === null);
    if (escolhas.pastas) {
      for (const { conta, nuvem, local, modo, excluidas } of entram) {
        await this.createProfile({
          account: conta,
          remotePath: nuvem,
          localPath: local,
          enabled: false,
          excludedFolders: excluidas,
          modo,
        });
      }
    }
    if (escolhas.ajustes) {
      const novos = Object.fromEntries(resumo.ajustes.map(({ campo, para }) => [campo, para]));
      this.settings = { ...this.settings, ...novos };
    }
    if (escolhas.regras) {
      const ignoreRules = [...this.settings.ignoreRules, ...resumo.regras];
      this.settings = { ...this.settings, ignoreRules };
    }
    return {
      ajustes: escolhas.ajustes ? resumo.ajustes.length : 0,
      regras: escolhas.regras ? resumo.regras.length : 0,
      pastas: escolhas.pastas ? entram.length : 0,
      falha: null,
    };
  }

  async checkUpdate() {
    await delay(300);
    return null;
  }

  async pendingUpdate() {
    return null;
  }

  async installUpdate() {
    await delay(400);
    return "/tmp/BrisaSync-demo.deb";
  }

  async openUrl(url: string) {
    window.open(url, "_blank", "noopener,noreferrer");
  }

  async oauthInfo() {
    await delay(30);
    return {
      fonte: "rclone" as const,
      clientId: null,
      dropboxFonte: this.settings.dropboxClientId.trim() ? ("usuario" as const) : ("rclone" as const),
      dropboxClientId: this.settings.dropboxClientId.trim() || null,
    };
  }

  async quitApp() {
    await delay(40);
  }

  private advance() {
    if (this.paused || !this.running) return;

    this.transfers = this.transfers.map((transfer) => {
      const step = 4 + Math.random() * 9;
      const percent = Math.min(100, transfer.percent + step);
      const bytes = Math.round((transfer.size * percent) / 100);
      return {
        ...transfer,
        percent,
        bytes,
        speed: transfer.speed,
        eta: percent >= 100 ? 0 : Math.max(1, Math.round(((100 - percent) / 100) * transfer.size / transfer.speed)),
      };
    });

    this.bytes = this.transfers.reduce((sum, item) => sum + item.bytes, 0);
    const done = this.transfers.every((transfer) => transfer.percent >= 100);
    if (done) {
      this.running = false;
      const stamp = now();
      this.profiles = this.profiles.map((profile) =>
        profile.enabled ? { ...profile, lastSync: stamp, resyncNeeded: false, lastError: null } : profile,
      );
      this.pushActivity("sync", "Sincronização concluída", "Todas as pastas ativas estão em dia.", null);
      this.transfers = [];
    }
  }

  private pushActivity(kind: string, title: string, detail: string, profile: string | null) {
    this.activity = [
      { id: `demo-${now()}-${Math.random().toString(16).slice(2, 6)}`, kind, title, detail, at: now(), profile },
      ...this.activity,
    ].slice(0, 200);
  }

  private snapshot(): Snapshot {
    const speed = this.transfers.reduce((sum, item) => sum + item.speed, 0);
    return {
      engineReady: true,
      paused: this.paused,
      pauseUntil: this.pauseUntil,
      running: this.running && !this.paused,
      speed: this.running && !this.paused ? speed : 0,
      bytes: this.bytes,
      totalBytes: this.totalBytes,
      errors: 0,
      transfers: this.running && !this.paused ? this.transfers.map((item) => ({ ...item })) : [],
      jobs: this.running && !this.paused ? this.transfers.length : 0,
      runningProfiles:
        this.running && !this.paused
          ? this.profiles.filter((profile) => profile.enabled).map((profile) => profile.id)
          : [],
      esperando: this.paused ? null : esperaDeDemonstracao(),
    };
  }
}

const copiaEmCurso: ProgressoDaCopia = {
  id: 1,
  origem: { conta: "pessoal", caminho: "Projetos" },
  destino: { conta: "trabalho", caminho: "Documentos/Clientes" },
  nome: "Projetos",
  fase: "enviando",
  feitos: 0,
  total: 128,
  bytes: 212 * MB,
  totalBytes: 640 * MB,
  pastas: ["demo-3"],
  cancelando: false,
  resultado: null,
};

const copiaTerminada: ProgressoDaCopia = {
  ...copiaEmCurso,
  fase: "terminada",
  pastas: [],
  resultado: {
    copiados: 121,
    iguais: 14,
    iguaisSoNoTamanho: false,
    diferentes: 2,
    semComoSaber: 1,
    ocupados: 1,
    falhas: 1,
    nomesDiferentes: ["briefing.md", "BrisaSync/notas.txt"],
    nomesSemComoSaber: ["Ata da reunião.docx"],
    nomesOcupados: ["Contratos/2026/Contrato de prestação de serviços - versão assinada.pdf"],
    detalhesDasFalhas: [{ nome: "gravação.mp4", motivo: "mudou na origem durante a cópia" }],
    conferencia: { conferem: 118, divergem: 0, semComoSaber: 3, soTamanho: true, nomes: [] },
    conferenciaPulada: false,
    cancelada: false,
    erro: null,
    sobrou: true,
  },
};

/// `?estado=copiando` e `copiado`: a cópia entre nuvens parada numa fase.
function cenarioDaCopia(): "copiando" | "copiado" | null {
  if (typeof window === "undefined") return null;
  const estado = new URLSearchParams(window.location.search).get("estado");
  return estado === "copiando" || estado === "copiado" ? estado : null;
}

function copiaDeDemonstracao(): ProgressoDaCopia | null {
  const cenario = cenarioDaCopia();
  if (cenario === null) return null;
  return cenario === "copiando" ? copiaEmCurso : copiaTerminada;
}

function avancarCopia(copia: ProgressoDaCopia): ProgressoDaCopia {
  if (copia.fase === "terminada") return copia;
  if (copia.cancelando) {
    const nada = { copiados: 0, iguais: 0, diferentes: 0, semComoSaber: 0, ocupados: 0, falhas: 0 };
    const cancelada = { ...nada, conferencia: null, cancelada: true };
    return {
      ...copia,
      fase: "terminada",
      pastas: [],
      resultado: { ...copiaTerminada.resultado!, ...cancelada },
    };
  }
  const total = copia.totalBytes ?? 0;
  const bytes = Math.min(total, copia.bytes + 160 * MB);
  if (bytes < total) return { ...copia, fase: "enviando", bytes };
  return { ...copiaTerminada, origem: copia.origem, destino: copia.destino, nome: copia.nome };
}

const TREE: Record<string, RemoteEntry[]> = {
  "pessoal:": [
    { name: "Projetos", path: "Projetos", size: 0, isDir: true, modified: "2026-10-28T09:12:00Z" },
    { name: "Fotos", path: "Fotos", size: 0, isDir: true, modified: "2026-10-27T18:03:00Z" },
    { name: "Documentos", path: "Documentos", size: 0, isDir: true, modified: "2026-10-20T11:45:00Z" },
    { name: "planilha-orçamento.xlsx", path: "planilha-orçamento.xlsx", size: 84 * 1024, isDir: false, modified: "2026-10-28T08:40:00Z" },
  ],
  "pessoal:Projetos": [
    { name: "BrisaSync", path: "Projetos/BrisaSync", size: 0, isDir: true, modified: "2026-10-28T09:12:00Z" },
    { name: "Relatório anual 2026.pdf", path: "Projetos/Relatório anual 2026.pdf", size: 4.8 * MB, isDir: false, modified: "2026-10-28T09:12:00Z" },
    { name: "briefing.md", path: "Projetos/briefing.md", size: 18 * 1024, isDir: false, modified: "2026-10-24T14:20:00Z" },
  ],
  "pessoal:Projetos/BrisaSync": [
    { name: "design-spec.fig", path: "Projetos/BrisaSync/design-spec.fig", size: 22 * MB, isDir: false, modified: "2026-10-28T07:58:00Z" },
    { name: "notas.txt", path: "Projetos/BrisaSync/notas.txt", size: 2 * 1024, isDir: false, modified: "2026-10-27T22:10:00Z" },
  ],
  "trabalho:": [
    { name: "Documentos", path: "Documentos", size: 0, isDir: true, modified: "2026-10-27T16:30:00Z" },
    { name: "Backup antigo", path: "Backup antigo", size: 0, isDir: true, modified: "2025-12-01T10:00:00Z" },
  ],
};

export const demoBackend = new DemoBackend();

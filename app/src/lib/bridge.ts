import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Account,
  ActivityEntry,
  AccountUsage,
  DiaDeVolume,
  Conflict,
  EngineStatus,
  EscolhasDaImportacao,
  EsvaziamentoDaNuvem,
  FolderSize,
  Local,
  NewProfile,
  OAuthInfo,
  Previa,
  Profile,
  ProgressoDaCopia,
  RemoteEntry,
  ResultadoDaImportacao,
  ResumoDaImportacao,
  Settings,
  Snapshot,
  UpdateInfo,
  Versao,
} from "./types";
import { demoBackend } from "./demo";
import { t } from "./i18n";

export const isDesktop =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export type Backend = {
  engineStatus(): Promise<EngineStatus>;
  listAccounts(): Promise<Account[]>;
  connectAccount(
    provider: string,
    name: string,
    extra?: { url?: string; user?: string; pass?: string; clientId?: string; clientSecret?: string },
  ): Promise<Account>;
  listProfiles(): Promise<Profile[]>;
  createProfile(input: NewProfile): Promise<Profile>;
  updateProfile(profile: Profile): Promise<Profile>;
  deleteProfile(id: string): Promise<void>;
  deleteAccount(account: string): Promise<void>;
  /** `force` confirma exclusões que a trava de segurança do bisync barrou. */
  startSync(id: string, resync?: boolean, force?: boolean): Promise<Snapshot>;
  /**
   * O que a próxima sincronização da pasta faria, sem alterar nada. `pedido` é um
   * número que não se repete, para `cancelPreview` achar esta prévia.
   */
  previewSync(id: string, pedido: number): Promise<Previa>;
  /**
   * Cancela esse pedido de prévia, mesmo que ainda não tenha chegado ao motor;
   * responde com a pasta já livre.
   */
  cancelPreview(id: string, pedido: number): Promise<void>;
  /** `retomarPastas: false` = quem retoma vai pedir as pastas ele mesmo. */
  setPaused(paused: boolean, durationMin?: number, retomarPastas?: boolean): Promise<Snapshot>;
  stopAll(): Promise<Snapshot>;
  syncStatus(): Promise<Snapshot>;
  recentActivity(): Promise<ActivityEntry[]>;
  clearActivity(): Promise<void>;
  setTrayTheme(dark: boolean): Promise<void>;
  getSettings(): Promise<Settings>;
  saveSettings(settings: Settings): Promise<Settings>;
  /** Regras de ignorar gravadas que podem parar todas as pastas. */
  brokenRules(): Promise<string[]>;
  /** O sistema sabe dizer se a rede é limitada? */
  meteredSupported(): Promise<boolean>;
  setAutostart(enabled: boolean): Promise<boolean>;
  autostartEnabled(): Promise<boolean>;
  listRemote(account: string, path: string): Promise<RemoteEntry[]>;
  /** Subpastas da pasta do computador, um nível: `path` é relativo a ela. */
  listLocalSubfolders(id: string, path: string): Promise<RemoteEntry[]>;
  folderSize(account: string, path: string): Promise<FolderSize>;
  uploadFile(account: string, remoteDir: string, localPath: string, overwrite?: boolean): Promise<string>;
  downloadFile(account: string, remotePath: string, localDir: string): Promise<string>;
  /** Copia um item para dentro da pasta `destino` e devolve o número da cópia. */
  copyBetweenClouds(origem: Local, destino: Local): Promise<number>;
  cloudCopyStatus(): Promise<ProgressoDaCopia | null>;
  cancelCloudCopy(): Promise<void>;
  skipCloudCopyCheck(): Promise<void>;
  dismissCloudCopy(): Promise<void>;
  scanConflicts(): Promise<Conflict[]>;
  resolveConflict(
    action: "remote" | "local" | "both",
    conflict: Conflict,
  ): Promise<Conflict[]>;
  listTrash(): Promise<import("./types").TrashItem[]>;
  restoreTrashItem(id: string, destinationDir: string): Promise<string>;
  emptyTrash(): Promise<void>;
  /**
   * Versões de um arquivo na lixeira deste computador. `formas`: o caminho dele dentro
   * da pasta, nos jeitos de escrevê-lo (ver `formasDoCaminho`).
   */
  listVersions(profileId: string, formas: string[]): Promise<Versao[]>;
  /** As da lixeira na nuvem: consulta a conta, e pode falhar ou demorar. */
  listCloudVersions(profileId: string, formas: string[]): Promise<Versao[]>;
  /** Copia a versão para um arquivo novo ao lado do original e devolve o caminho. */
  restoreVersion(id: string): Promise<string>;
  /** Copia a versão para uma pasta escolhida do computador. Ela continua guardada. */
  restoreVersionTo(id: string, destinationDir: string): Promise<string>;
  /** Quanto a `.brisasync-lixeira` (lixeira na nuvem) ocupa na conta. */
  cloudTrashUsage(account: string): Promise<FolderSize>;
  /** Para as medidas da lixeira na nuvem em curso (a tela saiu). */
  cancelCloudTrashUsage(): Promise<void>;
  /** Contas com a lixeira na nuvem sendo esvaziada agora. */
  cloudTrashEmptying(): Promise<string[]>;
  /** Esvazia a lixeira na nuvem da conta (apaga de vez no Drive e no OneDrive). */
  emptyCloudTrash(account: string): Promise<EsvaziamentoDaNuvem>;
  accountUsage(forcar?: boolean): Promise<AccountUsage[]>;
  /** Dados copiados por dia e por conta, até 90 dias. */
  volumeHistory(): Promise<DiaDeVolume[]>;
  // E-mail de cada conta (só as que dão para descobrir): a janela mostra o
  // endereço embaixo do nome, para não confundir "Google Drive 1" com "2".
  accountEmails(): Promise<Record<string, string>>;
  // Botão Cancelar da janela "aguardando autorização": o app desiste na hora.
  cancelAuthorization(): Promise<void>;
  revealPath(path: string): Promise<void>;
  openConfigFolder(): Promise<string>;
  saveDiagnostics(): Promise<string>;
  /** Grava ajustes, regras e pastas em `destino`, sem senhas nem contas. */
  exportConfig(destino: string): Promise<void>;
  /** Confere um arquivo exportado e diz o que a importação faria, sem mudar nada. */
  inspectConfig(origem: string): Promise<ResumoDaImportacao>;
  /** Importa o que foi marcado; recusa se algo mudou desde o resumo. */
  importConfig(origem: string, escolhas: EscolhasDaImportacao): Promise<ResultadoDaImportacao>;
  checkUpdate(): Promise<UpdateInfo | null>;
  /** Versão nova que a procura automática do Rust já achou (ou null). */
  pendingUpdate(): Promise<UpdateInfo | null>;
  installUpdate(url: string, fileName: string, interromper?: boolean): Promise<string>;
  openUrl(url: string): Promise<void>;
  oauthInfo(): Promise<OAuthInfo>;
  // "Sair" com a pergunta feita pelo Rust: com sincronização em andamento a
  // janela volta à frente com as opções, em vez de matar o processo.
  requestQuit(): Promise<void>;
  // Encerra na hora, sem perguntar (a opção "Sair e interromper").
  quitApp(): Promise<void>;
  // Leva a janela para a bandeja ("Continuar em segundo plano").
  hideWindow(): Promise<void>;
};

const desktop: Backend = {
  engineStatus: () => invoke("engine_status"),
  listAccounts: () => invoke("list_accounts"),
  connectAccount: (provider, name, extra) =>
    invoke("connect_account", {
      provider,
      name,
      url: extra?.url,
      user: extra?.user,
      pass: extra?.pass,
      clientId: extra?.clientId,
      clientSecret: extra?.clientSecret,
    }),
  listProfiles: () => invoke("list_profiles"),
  createProfile: (input) => invoke("create_profile", { input }),
  updateProfile: (profile) => invoke("update_profile", { profile }),
  deleteProfile: (id) => invoke("delete_profile", { id }),
  deleteAccount: (account) => invoke("delete_account", { account }),
  startSync: (id, resync, force) => invoke("start_sync", { id, resync, force }),
  previewSync: (id, pedido) => invoke("preview_sync", { id, pedido }),
  cancelPreview: (id, pedido) => invoke("cancel_preview", { id, pedido }),
  setPaused: (paused, durationMin, retomarPastas) =>
    invoke("set_paused", { paused, durationMin, retomarPastas }),
  stopAll: () => invoke("stop_all"),
  syncStatus: () => invoke("sync_status"),
  recentActivity: () => invoke("recent_activity"),
  clearActivity: () => invoke("clear_activity"),
  setTrayTheme: (dark) => invoke("set_tray_theme", { dark }),
  getSettings: () => invoke("get_settings"),
  saveSettings: (settings) => invoke("save_settings", { settings }),
  brokenRules: () => invoke("broken_rules"),
  meteredSupported: () => invoke("metered_supported"),
  setAutostart: (enabled) => invoke("set_autostart", { enabled }),
  autostartEnabled: () => invoke("autostart_enabled"),
  listRemote: (account, path) => invoke("list_remote", { account, path }),
  listLocalSubfolders: (id, path) => invoke("list_local_subfolders", { id, path }),
  folderSize: (account, path) => invoke("folder_size", { account, path }),
  uploadFile: (account, remoteDir, localPath, overwrite) =>
    invoke("upload_file", { account, remoteDir, localPath, overwrite: overwrite ?? false }),
  downloadFile: (account, remotePath, localDir) =>
    invoke("download_file", { account, remotePath, localDir }),
  copyBetweenClouds: (origem, destino) => invoke("copy_between_clouds", { origem, destino }),
  cloudCopyStatus: () => invoke("cloud_copy_status"),
  cancelCloudCopy: () => invoke("cancel_cloud_copy"),
  skipCloudCopyCheck: () => invoke("skip_cloud_copy_check"),
  dismissCloudCopy: () => invoke("dismiss_cloud_copy"),
  scanConflicts: () => invoke("scan_conflicts"),
  resolveConflict: (action, conflict) =>
    invoke("resolve_conflict", {
      action,
      localFolder: conflict.localFolder,
      baseName: conflict.baseName,
      path1: conflict.path1,
      path2: conflict.path2,
    }),
  listTrash: () => invoke("list_trash"),
  restoreTrashItem: (id, destinationDir) => invoke("restore_trash_item", { id, destinationDir }),
  emptyTrash: () => invoke("empty_trash"),
  listVersions: (profileId, formas) => invoke("list_versions", { profileId, formas }),
  listCloudVersions: (profileId, formas) => invoke("list_cloud_versions", { profileId, formas }),
  restoreVersion: (id) => invoke("restore_version", { id }),
  restoreVersionTo: (id, destinationDir) => invoke("restore_version_to", { id, destinationDir }),
  cloudTrashUsage: (account) => invoke("cloud_trash_usage", { account }),
  cancelCloudTrashUsage: () => invoke("cancel_cloud_trash_usage"),
  cloudTrashEmptying: () => invoke("cloud_trash_emptying"),
  emptyCloudTrash: (account) => invoke("empty_cloud_trash", { account }),
  accountUsage: (forcar) => invoke("account_usage", { forcar }),
  volumeHistory: () => invoke("volume_history"),
  accountEmails: () => invoke("account_emails"),
  cancelAuthorization: () => invoke("cancel_authorization"),
  revealPath: (path) => invoke("reveal_path", { path }),
  openConfigFolder: () => invoke("open_config_folder"),
  saveDiagnostics: () => invoke("save_diagnostics"),
  exportConfig: (destino) => invoke("export_config", { destino }),
  inspectConfig: (origem) => invoke("inspect_config", { origem }),
  importConfig: (origem, escolhas) => invoke("import_config", { origem, escolhas }),
  checkUpdate: () => invoke("check_update"),
  pendingUpdate: () => invoke("pending_update"),
  installUpdate: (url, fileName, interromper) =>
    invoke("install_update", { url, fileName, interromper }),
  openUrl: (url) => invoke("open_url", { url }),
  oauthInfo: () => invoke("oauth_info"),
  requestQuit: () => invoke("request_quit"),
  quitApp: () => invoke("quit_app"),
  hideWindow: () => invoke("hide_window"),
};

const demo: Backend = {
  engineStatus: () => demoBackend.engineStatus(),
  listAccounts: () => demoBackend.listAccounts(),
  connectAccount: (provider, name, extra) => demoBackend.connectAccount(provider, name, extra),
  listProfiles: () => demoBackend.listProfiles(),
  createProfile: (input) => demoBackend.createProfile(input),
  updateProfile: (profile) => demoBackend.updateProfile(profile),
  deleteProfile: (id) => demoBackend.deleteProfile(id),
  deleteAccount: (account) => demoBackend.deleteAccount(account),
  startSync: (id, resync, force) => demoBackend.startSync(id, resync, force),
  previewSync: (id, pedido) => demoBackend.previewSync(id, pedido),
  cancelPreview: (_id, pedido) => demoBackend.cancelPreview(pedido),
  setPaused: (paused, durationMin) => demoBackend.setPaused(paused, durationMin),
  stopAll: () => demoBackend.stopAll(),
  syncStatus: () => demoBackend.syncStatus(),
  recentActivity: () => demoBackend.recentActivity(),
  clearActivity: () => demoBackend.clearActivity(),
  setTrayTheme: async () => {},
  getSettings: () => demoBackend.getSettings(),
  saveSettings: (settings) => demoBackend.saveSettings(settings),
  brokenRules: () => demoBackend.brokenRules(),
  meteredSupported: () => demoBackend.meteredSupported(),
  setAutostart: (enabled) => demoBackend.setAutostart(enabled),
  autostartEnabled: () => demoBackend.autostartEnabled(),
  listRemote: (account, path) => demoBackend.listRemote(account, path),
  listLocalSubfolders: (_id, path) => demoBackend.listLocalSubfolders(path),
  folderSize: (account, path) => demoBackend.folderSize(account, path),
  uploadFile: (account, remoteDir, localPath, overwrite) =>
    demoBackend.uploadFile(account, remoteDir, localPath, overwrite),
  downloadFile: (account, remotePath, localDir) =>
    demoBackend.downloadFile(account, remotePath, localDir),
  copyBetweenClouds: (origem, destino) => demoBackend.copyBetweenClouds(origem, destino),
  cloudCopyStatus: () => demoBackend.cloudCopyStatus(),
  cancelCloudCopy: () => demoBackend.cancelCloudCopy(),
  skipCloudCopyCheck: () => demoBackend.skipCloudCopyCheck(),
  dismissCloudCopy: () => demoBackend.dismissCloudCopy(),
  scanConflicts: () => demoBackend.scanConflicts(),
  resolveConflict: (action, conflict) => demoBackend.resolveConflict(action, conflict),
  listTrash: () => demoBackend.listTrash(),
  restoreTrashItem: (id, destinationDir) => demoBackend.restoreTrashItem(id, destinationDir),
  emptyTrash: () => demoBackend.emptyTrash(),
  listVersions: (profileId, formas) => demoBackend.listVersions(profileId, formas),
  listCloudVersions: (profileId, formas) => demoBackend.listCloudVersions(profileId, formas),
  restoreVersion: (id) => demoBackend.restoreVersion(id),
  restoreVersionTo: (id, destinationDir) => demoBackend.restoreVersionTo(id, destinationDir),
  cloudTrashUsage: (account) => demoBackend.cloudTrashUsage(account),
  cancelCloudTrashUsage: async () => {},
  cloudTrashEmptying: () => demoBackend.cloudTrashEmptying(),
  emptyCloudTrash: (account) => demoBackend.emptyCloudTrash(account),
  accountUsage: (forcar) => demoBackend.accountUsage(forcar),
  volumeHistory: () => demoBackend.volumeHistory(),
  accountEmails: () => demoBackend.accountEmails(),
  cancelAuthorization: async () => {},
  revealPath: () => demoBackend.revealPath(),
  openConfigFolder: () => demoBackend.openConfigFolder(),
  saveDiagnostics: () => demoBackend.saveDiagnostics(),
  exportConfig: () => demoBackend.exportConfig(),
  inspectConfig: () => demoBackend.inspectConfig(),
  importConfig: (_origem, escolhas) => demoBackend.importConfig(escolhas),
  checkUpdate: () => demoBackend.checkUpdate(),
  pendingUpdate: () => demoBackend.pendingUpdate(),
  installUpdate: () => demoBackend.installUpdate(),
  openUrl: (url) => demoBackend.openUrl(url),
  oauthInfo: () => demoBackend.oauthInfo(),
  requestQuit: () => demoBackend.quitApp(),
  quitApp: () => demoBackend.quitApp(),
  hideWindow: async () => {},
};

export const api: Backend = isDesktop ? desktop : demo;

/** Escuta eventos do backend nativo; no modo demo não há eventos. */
export function subscribe(
  event: string,
  handler: (payload: unknown) => void,
): () => void {
  if (!isDesktop) return () => {};
  let dispose: (() => void) | undefined;
  let cancelled = false;
  listen(event, (message) => handler(message.payload))
    .then((unlisten) => {
      if (cancelled) unlisten();
      else dispose = unlisten;
    })
    .catch(() => {});
  return () => {
    cancelled = true;
    dispose?.();
  };
}

export function errorMessage(error: unknown): string {
  // `rclone operations/list: …`: a chamada do motor não diz nada a quem lê.
  const semChamada = (texto: string) => texto.replace(/^rclone [a-z-]+\/[a-z-]+: /, "");
  if (typeof error === "string") return semChamada(error);
  if (error && typeof error === "object" && "message" in error) {
    return semChamada(String((error as { message: unknown }).message));
  }
  return t("Algo deu errado.");
}

/// Código de erro legível por máquina enviado pelo backend (`AppError.code`),
/// quando houver — por exemplo `"arquivo_existe"` numa colisão de upload.
export function errorCode(error: unknown): string | undefined {
  if (error && typeof error === "object" && "code" in error) {
    const code = (error as { code: unknown }).code;
    return typeof code === "string" ? code : undefined;
  }
  return undefined;
}

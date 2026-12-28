import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
import { openUrl as openerOpenUrl } from '@tauri-apps/plugin-opener';
import type {
  AccountSkinProfile,
  AppConfig,
  AppUpdateInfo,
  CleanStorageResult,
  ContentKind,
  ContentUpdateCandidate,
  CrashAnalysis,
  DeviceCodePrompt,
  DownloadProgress,
  GameExitEvent,
  GameLogEvent,
  HostMemoryInfo,
  InstallContentResult,
  InstanceOverride,
  JavaAutoDownloadEvent,
  JavaInstallation,
  JavaMatchResult,
  LaunchResponse,
  LoaderSelection,
  LoaderVersionOption,
  LocalContentItem,
  LocalVersionSummary,
  ModpackExportResult,
  ModpackImportResult,
  ModpackPreview,
  MultiplayerStatus,
  RemoteContentHit,
  RemoteContentSource,
  RemoteContentVersion,
  RemoteSortBy,
  RunningInstanceInfo,
  SaveBackupEntry,
  SavedServer,
  ScreenshotEntry,
  ServerPingResult,
  SourceLatencyResult,
  StartupLaunchRequest,
  StorageOverview,
  SystemProxyStatus,
  VersionManifest,
  WorldSaveSummary,
  YggdrasilAuthResult,
  YggdrasilDiscovery,
  YggdrasilProfile,
  ZhDictStatus,
} from '../types/launcher';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function formatError(err: unknown): string {
  if (typeof err === 'string') return err;
  if (err && typeof err === 'object') {
    const rec = err as Record<string, unknown>;
    if (typeof rec.message === 'string') return rec.message;
  }
  return '发生未知错误';
}

export function wallpaperAssetUrl(filePath?: string | null): string | null {
  if (!filePath) return null;
  if (!isTauriRuntime()) return filePath;
  try {
    return convertFileSrc(filePath);
  } catch {
    return null;
  }
}

export const api = {
  getConfig: () => invoke<AppConfig>('get_config'),
  saveConfig: (config: AppConfig) => invoke<AppConfig>('save_config', { config }),
  setSelectedVersion: (versionId: string | null) =>
    invoke<AppConfig>('set_selected_version', { versionId }),
  getHostMemory: () => invoke<HostMemoryInfo>('get_host_memory'),
  openPathInExplorer: (path: string) => invoke<void>('open_path_in_explorer', { path }),
  setCurseforgeApiKey: (apiKey: string) => invoke<boolean>('set_curseforge_api_key', { apiKey }),
  hasCurseforgeApiKey: () => invoke<boolean>('has_curseforge_api_key'),

  addOfflineAccount: (username: string) => invoke<AppConfig>('add_offline_account', { username }),
  discoverYggdrasil: (url: string) => invoke<YggdrasilDiscovery>('discover_yggdrasil', { url }),
  authenticateYggdrasil: (apiRoot: string, username: string, password: string) =>
    invoke<YggdrasilAuthResult>('authenticate_yggdrasil', { apiRoot, username, password }),
  saveYggdrasilAccount: (params: {
    apiRoot: string;
    serverName: string;
    prefetchedBase64?: string | null;
    profile: YggdrasilProfile;
    accessToken: string;
    clientToken: string;
    needsProfileBind?: boolean;
  }) => invoke<AppConfig>('save_yggdrasil_account', params),
  startMicrosoftDeviceCode: () => invoke<DeviceCodePrompt>('start_microsoft_device_code'),
  completeMicrosoftDeviceCode: (prompt: DeviceCodePrompt) =>
    invoke<AppConfig>('complete_microsoft_device_code', { prompt }),
  loginMicrosoftAuthCode: () => invoke<AppConfig>('login_microsoft_auth_code'),
  setActiveAccount: (accountId: string) => invoke<AppConfig>('set_active_account', { accountId }),
  deleteAccount: (accountId: string) => invoke<AppConfig>('delete_account', { accountId }),
  fetchAccountSkin: (accountId: string, forceRefresh?: boolean) =>
    invoke<AccountSkinProfile>('fetch_account_skin', { accountId, forceRefresh }),

  scanJavas: () => invoke<JavaInstallation[]>('scan_javas'),
  probeJavaPath: (path: string) => invoke<JavaInstallation>('probe_java_path', { path }),
  matchJavaForVersion: (versionId: string) =>
    invoke<JavaMatchResult>('match_java_for_version', { versionId }),
  downloadJavaRuntime: (taskId: string, majorVersion: number) =>
    invoke<JavaInstallation>('download_java_runtime', { taskId, majorVersion }),

  listLocalVersions: () => invoke<LocalVersionSummary[]>('list_local_versions'),
  fetchRemoteVersions: () => invoke<VersionManifest>('fetch_remote_versions'),
  listLoaderVersions: (mcVersion: string, loader: 'fabric' | 'forge' | 'neoforge') =>
    invoke<LoaderVersionOption[]>('list_loader_versions', { mcVersion, loader }),
  installGameVersion: (params: {
    taskId: string;
    mcVersion: string;
    customVersionId: string;
    loader: LoaderSelection;
  }) => invoke<string>('install_game_version', params),
  cancelDownloadTask: (taskId: string) => invoke<void>('cancel_download_task', { taskId }),
  deleteLocalVersion: (versionId: string) => invoke<void>('delete_local_version', { versionId }),
  saveInstanceOverride: (versionId: string, overrideCfg: InstanceOverride) =>
    invoke<AppConfig>('save_instance_override', { versionId, overrideCfg }),
  createInstanceShortcut: (versionId: string, serverAddress?: string | null) =>
    invoke<string>('create_instance_shortcut', { versionId, serverAddress }),

  launchGame: (versionId: string, overrideServerAddress?: string | null) =>
    invoke<LaunchResponse>('launch_game', {
      versionId,
      overrideServerAddress: overrideServerAddress ?? null,
    }),
  killGameInstance: (instanceId: string) => invoke<void>('kill_game_instance', { instanceId }),
  listRunningGames: () => invoke<RunningInstanceInfo[]>('list_running_games'),
  takePendingStartupLaunch: () =>
    invoke<StartupLaunchRequest | null>('take_pending_startup_launch'),
  analyzeLatestCrash: (versionId: string) =>
    invoke<CrashAnalysis | null>('analyze_latest_crash', { versionId }),

  listLocalContent: (versionId: string, kind: ContentKind) =>
    invoke<LocalContentItem[]>('list_local_content', { versionId, kind }),
  toggleLocalContent: (versionId: string, kind: ContentKind, fileName: string, enabled: boolean) =>
    invoke<LocalContentItem>('toggle_local_content', { versionId, kind, fileName, enabled }),
  deleteLocalContent: (versionId: string, kind: ContentKind, fileName: string) =>
    invoke<void>('delete_local_content', { versionId, kind, fileName }),
  importLocalContentFiles: (versionId: string, kind: ContentKind, sourcePaths: string[]) =>
    invoke<number>('import_local_content_files', { versionId, kind, sourcePaths }),
  searchRemoteContent: (params: {
    source: RemoteContentSource;
    query: string;
    kind: ContentKind;
    mcVersion: string;
    loader?: string | null;
    sortBy?: RemoteSortBy;
    offset?: number;
    limit?: number;
  }) => invoke<RemoteContentHit[]>('search_remote_content', params),
  listRemoteContentVersions: (params: {
    source: RemoteContentSource;
    projectId: string;
    kind: ContentKind;
    mcVersion: string;
    loader?: string | null;
  }) => invoke<RemoteContentVersion[]>('list_remote_content_versions', params),
  installRemoteContent: (params: {
    versionId: string;
    kind: ContentKind;
    mcVersion: string;
    loader?: string | null;
    remoteVersion: RemoteContentVersion;
  }) => invoke<InstallContentResult>('install_remote_content', params),
  checkContentUpdates: (params: {
    versionId: string;
    kind: ContentKind;
    mcVersion: string;
    loader?: string | null;
  }) => invoke<ContentUpdateCandidate[]>('check_content_updates', params),
  applyContentUpdate: (params: {
    versionId: string;
    kind: ContentKind;
    candidate: ContentUpdateCandidate;
  }) => invoke<string>('apply_content_update', params),
  getZhDictStatus: () => invoke<ZhDictStatus>('get_zh_dict_status'),
  refreshZhDict: () => invoke<ZhDictStatus>('refresh_zh_dict'),

  inspectModpack: (archivePath: string) =>
    invoke<ModpackPreview>('inspect_modpack', { archivePath }),
  importModpack: (params: {
    taskId: string;
    archivePath: string;
    customVersionId: string;
  }) => invoke<ModpackImportResult>('import_modpack', params),
  installRemoteModpack: (params: {
    taskId: string;
    customVersionId: string;
    downloadUrl: string;
    fileName: string;
    sha512?: string | null;
    sha1?: string | null;
    fileSize?: number | null;
  }) => invoke<ModpackImportResult>('install_remote_modpack', params),
  exportModpack: (params: {
    versionId: string;
    outputPath: string;
    packName: string;
    packVersion: string;
    summary: string;
    includeEntries: string[];
  }) => invoke<ModpackExportResult>('export_modpack', params),

  getMultiplayerStatus: () => invoke<MultiplayerStatus>('get_multiplayer_status'),
  downloadMultiplayerCore: () => invoke<MultiplayerStatus>('download_multiplayer_core'),
  importMultiplayerCore: (archivePath: string) =>
    invoke<MultiplayerStatus>('import_multiplayer_core', { archivePath }),
  startMultiplayerHost: () => invoke<MultiplayerStatus>('start_multiplayer_host'),
  joinMultiplayerRoom: (roomCode: string) =>
    invoke<MultiplayerStatus>('join_multiplayer_room', { roomCode }),
  stopMultiplayerSession: () => invoke<MultiplayerStatus>('stop_multiplayer_session'),
  getMultiplayerLogs: () => invoke<string>('get_multiplayer_logs'),
  shutdownMultiplayerCore: () => invoke<void>('shutdown_multiplayer_core'),

  pingMinecraftServer: (address: string) =>
    invoke<ServerPingResult>('ping_minecraft_server', { address }),
  saveServer: (server: SavedServer) => invoke<AppConfig>('save_server', { server }),
  deleteServer: (serverId: string) => invoke<AppConfig>('delete_server', { serverId }),

  checkAppUpdate: () => invoke<AppUpdateInfo>('check_app_update'),
  downloadAndRunInstaller: (params: {
    taskId: string;
    downloadUrl: string;
    fileName: string;
    fileSize?: number | null;
  }) => invoke<string>('download_and_run_installer', params),
  benchmarkDownloadSources: () => invoke<SourceLatencyResult[]>('benchmark_download_sources'),
  getSystemProxyStatus: () => invoke<SystemProxyStatus>('get_system_proxy_status'),

  cloneLocalVersion: (sourceVersionId: string, newVersionId: string) =>
    invoke<AppConfig>('clone_local_version', { sourceVersionId, newVersionId }),
  renameLocalVersion: (oldVersionId: string, newVersionId: string) =>
    invoke<AppConfig>('rename_local_version', { oldVersionId, newVersionId }),
  getStorageOverview: () => invoke<StorageOverview>('get_storage_overview'),
  cleanLauncherStorage: (targets: string[]) =>
    invoke<CleanStorageResult>('clean_launcher_storage', { targets }),

  listWorldSaves: (versionId: string) => invoke<WorldSaveSummary[]>('list_world_saves', { versionId }),
  listSaveBackups: (versionId: string, worldFolder: string) =>
    invoke<SaveBackupEntry[]>('list_save_backups', { versionId, worldFolder }),
  backupWorldSave: (versionId: string, worldFolder: string) =>
    invoke<SaveBackupEntry>('backup_world_save', { versionId, worldFolder }),
  restoreWorldSaveBackup: (versionId: string, worldFolder: string, backupFileName: string) =>
    invoke<void>('restore_world_save_backup', { versionId, worldFolder, backupFileName }),
  exportWorldSave: (versionId: string, worldFolder: string, destPath: string) =>
    invoke<string>('export_world_save', { versionId, worldFolder, destPath }),
  deleteWorldSave: (versionId: string, worldFolder: string) =>
    invoke<void>('delete_world_save', { versionId, worldFolder }),
  deleteSaveBackup: (versionId: string, worldFolder: string, backupFileName: string) =>
    invoke<void>('delete_save_backup', { versionId, worldFolder, backupFileName }),

  listInstanceScreenshots: (versionId: string) =>
    invoke<ScreenshotEntry[]>('list_instance_screenshots', { versionId }),
  readInstanceScreenshot: (versionId: string, fileName: string) =>
    invoke<string>('read_instance_screenshot', { versionId, fileName }),
  deleteInstanceScreenshot: (versionId: string, fileName: string) =>
    invoke<void>('delete_instance_screenshot', { versionId, fileName }),

  setOfflineAccountSkinFile: (accountId: string, filePath: string, slim?: boolean) =>
    invoke<AppConfig>('set_offline_account_skin_file', { accountId, filePath, slim }),
  importOfflineSkinFromUsername: (accountId: string, mojangUsername: string) =>
    invoke<AppConfig>('import_offline_skin_from_username', { accountId, mojangUsername }),
  setOfflineAccountSkinModel: (accountId: string, slim: boolean) =>
    invoke<AppConfig>('set_offline_account_skin_model', { accountId, slim }),
  clearOfflineAccountSkin: (accountId: string) =>
    invoke<AppConfig>('clear_offline_account_skin', { accountId }),

  importThemeWallpaper: (sourcePath: string) =>
    invoke<AppConfig>('import_theme_wallpaper', { sourcePath }),
  clearThemeWallpaper: () => invoke<AppConfig>('clear_theme_wallpaper'),

  pickDirectory: async (title: string): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const res = await openDialog({ directory: true, multiple: false, title });
    return typeof res === 'string' ? res : null;
  },
  pickJavaExecutable: async (): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const res = await openDialog({
      multiple: false,
      title: '选择 Java 可执行文件 (javaw.exe / java.exe)',
      filters: [{ name: 'Java 可执行文件', extensions: ['exe'] }],
    });
    return typeof res === 'string' ? res : null;
  },
  pickWallpaperImage: async (): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const res = await openDialog({
      multiple: false,
      title: '选择自定义背景图片',
      filters: [{ name: '图片文件', extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp'] }],
    });
    return typeof res === 'string' ? res : null;
  },
  pickModpackArchive: async (): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const res = await openDialog({
      multiple: false,
      title: '选择整合包文件 (.mrpack / CurseForge .zip)',
      filters: [{ name: 'Minecraft 整合包', extensions: ['mrpack', 'zip'] }],
    });
    return typeof res === 'string' ? res : null;
  },
  pickTerracottaArchive: async (): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const res = await openDialog({
      multiple: false,
      title: '选择 Terracotta 联机内核离线包 (.tar.gz)',
      filters: [{ name: 'Terracotta 压缩包', extensions: ['gz', 'tgz'] }],
    });
    return typeof res === 'string' ? res : null;
  },
  pickSaveMrpackPath: async (defaultName: string): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const res = await saveDialog({
      title: '导出 Modrinth 整合包 (.mrpack)',
      defaultPath: `${defaultName}.mrpack`,
      filters: [{ name: 'Modrinth 整合包', extensions: ['mrpack'] }],
    });
    return typeof res === 'string' ? res : null;
  },
  pickSaveZipPath: async (defaultName: string): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const res = await saveDialog({
      title: '导出世界存档 (.zip)',
      defaultPath: `${defaultName}.zip`,
      filters: [{ name: 'ZIP 存档压缩包', extensions: ['zip'] }],
    });
    return typeof res === 'string' ? res : null;
  },
  pickSkinPngFile: async (): Promise<string | null> => {
    if (!isTauriRuntime()) return null;
    const res = await openDialog({
      multiple: false,
      title: '选择 Minecraft 皮肤文件 (.png)',
      filters: [{ name: 'Minecraft 皮肤 PNG', extensions: ['png'] }],
    });
    return typeof res === 'string' ? res : null;
  },
  pickContentFiles: async (kind: ContentKind): Promise<string[]> => {
    if (!isTauriRuntime()) return [];
    const ext = kind === 'mod' ? ['jar'] : ['zip'];
    const label =
      kind === 'mod' ? 'Mod 文件 (.jar)' : kind === 'shader' ? '光影包 (.zip)' : '资源包 (.zip)';
    const res = await openDialog({
      multiple: true,
      title: `导入本地${label}`,
      filters: [{ name: label, extensions: ext }],
    });
    if (Array.isArray(res)) return res;
    return typeof res === 'string' ? [res] : [];
  },
  openExternalUrl: async (url: string): Promise<void> => {
    if (isTauriRuntime()) {
      await openerOpenUrl(url);
    } else {
      window.open(url, '_blank', 'noopener,noreferrer');
    }
  },

  onDownloadProgress: (cb: (p: DownloadProgress) => void): Promise<UnlistenFn> =>
    listen<DownloadProgress>('download://progress', (e) => cb(e.payload)),
  onJavaAutoDownload: (cb: (ev: JavaAutoDownloadEvent) => void): Promise<UnlistenFn> =>
    listen<JavaAutoDownloadEvent>('java://auto-download', (e) => cb(e.payload)),
  onGameLog: (cb: (ev: GameLogEvent) => void): Promise<UnlistenFn> =>
    listen<GameLogEvent>('game://log', (e) => cb(e.payload)),
  onGameExit: (cb: (ev: GameExitEvent) => void): Promise<UnlistenFn> =>
    listen<GameExitEvent>('game://exit', (e) => cb(e.payload)),
  onTrayOpenConsole: (cb: () => void): Promise<UnlistenFn> =>
    listen('tray://open-console', () => cb()),
};

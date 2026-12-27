import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { openUrl as openerOpenUrl } from '@tauri-apps/plugin-opener';
import type {
  AppConfig,
  DeviceCodePrompt,
  DownloadProgress,
  GameExitEvent,
  GameLogEvent,
  HostMemoryInfo,
  InstanceOverride,
  JavaInstallation,
  JavaMatchResult,
  LaunchResponse,
  LoaderSelection,
  LoaderVersionOption,
  LocalVersionSummary,
  RunningInstanceInfo,
  VersionManifest,
  YggdrasilAuthResult,
  YggdrasilDiscovery,
  YggdrasilProfile,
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

  scanJavas: () => invoke<JavaInstallation[]>('scan_javas'),
  probeJavaPath: (path: string) => invoke<JavaInstallation>('probe_java_path', { path }),
  matchJavaForVersion: (versionId: string) =>
    invoke<JavaMatchResult>('match_java_for_version', { versionId }),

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

  launchGame: (versionId: string) => invoke<LaunchResponse>('launch_game', { versionId }),
  killGameInstance: (instanceId: string) => invoke<void>('kill_game_instance', { instanceId }),
  listRunningGames: () => invoke<RunningInstanceInfo[]>('list_running_games'),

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
  openExternalUrl: async (url: string): Promise<void> => {
    if (isTauriRuntime()) {
      await openerOpenUrl(url);
    } else {
      window.open(url, '_blank', 'noopener,noreferrer');
    }
  },

  onDownloadProgress: (cb: (p: DownloadProgress) => void): Promise<UnlistenFn> =>
    listen<DownloadProgress>('download://progress', (e) => cb(e.payload)),
  onGameLog: (cb: (ev: GameLogEvent) => void): Promise<UnlistenFn> =>
    listen<GameLogEvent>('game://log', (e) => cb(e.payload)),
  onGameExit: (cb: (ev: GameExitEvent) => void): Promise<UnlistenFn> =>
    listen<GameExitEvent>('game://exit', (e) => cb(e.payload)),
};

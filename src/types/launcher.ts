export type AccountKind = 'official' | 'offline' | 'yggdrasil';

export interface AccountMeta {
  id: string;
  kind: AccountKind;
  username: string;
  uuid: string;
  avatarUrl?: string | null;
  yggdrasilApiUrl?: string | null;
  yggdrasilServerName?: string | null;
}

export type MicrosoftOAuthMode = 'deviceCode' | 'authCodePkce';

export interface MicrosoftSettings {
  clientId: string;
  oauthMode: MicrosoftOAuthMode;
  redirectUri: string;
}

export type DownloadSource = 'bmclapi' | 'official';

export interface DownloadSettings {
  source: DownloadSource;
  concurrency: number;
  maxRetries: number;
}

export interface JavaSettings {
  autoSelect: boolean;
  customJavaPath?: string | null;
  extraJavaPaths: string[];
}

export interface MemorySettings {
  autoAllocate: boolean;
  minMb: number;
  maxMb: number;
  extraJvmArgs: string;
}

export type IsolationMode = 'inherit' | 'isolated' | 'shared';

export interface InstanceOverride {
  isolation: IsolationMode;
  javaPath?: string | null;
  minMemoryMb?: number | null;
  maxMemoryMb?: number | null;
  extraJvmArgs?: string | null;
}

export type PostLaunchAction = 'keepOpen' | 'minimize' | 'hideUntilExit';

export type ThemeMode = 'dark' | 'light' | 'system';

export interface ThemeConfig {
  presetId: string;
  mode: ThemeMode;
  accentColor: string;
  backgroundImage?: string | null;
  backgroundBlur: number;
  backgroundDim: number;
  surfaceAlpha: number;
}

export interface AppConfig {
  minecraftDir: string;
  versionIsolation: boolean;
  selectedVersion?: string | null;
  activeAccountId?: string | null;
  accounts: AccountMeta[];
  download: DownloadSettings;
  java: JavaSettings;
  memory: MemorySettings;
  microsoft: MicrosoftSettings;
  postLaunch: PostLaunchAction;
  theme: ThemeConfig;
  instanceOverrides: Record<string, InstanceOverride>;
}

export interface HostMemoryInfo {
  totalMb: number;
  availableMb: number;
  recommendedMaxMb: number;
}

export interface JavaInstallation {
  path: string;
  fullVersion: string;
  majorVersion: number;
  vendor: string;
  is64bit: boolean;
}

export interface JavaMatchResult {
  selected?: JavaInstallation | null;
  requiredMajor: number;
  warning?: string | null;
}

export interface LocalVersionSummary {
  id: string;
  inheritsFrom?: string | null;
  mcVersion: string;
  loaderKind: 'vanilla' | 'fabric' | 'forge' | 'neoforge' | string;
  requiredJavaMajor: number;
  hasJar: boolean;
}

export interface RemoteVersionEntry {
  id: string;
  type: string;
  url: string;
  releaseTime: string;
  sha1?: string | null;
}

export interface VersionManifest {
  latest: {
    release: string;
    snapshot: string;
  };
  versions: RemoteVersionEntry[];
}

export interface LoaderVersionOption {
  version: string;
  stable: boolean;
}

export type LoaderSelection =
  | { type: 'vanilla' }
  | { type: 'fabric'; loaderVersion: string }
  | { type: 'forge'; forgeVersion: string }
  | { type: 'neoforge'; neoforgeVersion: string };

export interface DownloadProgress {
  taskId: string;
  stage: string;
  completedFiles: number;
  totalFiles: number;
  downloadedBytes: number;
  totalBytes: number;
  speedBytesPerSec: number;
}

export interface DownloadTaskState {
  taskId: string;
  label: string;
  stage: string;
  completedFiles: number;
  totalFiles: number;
  downloadedBytes: number;
  totalBytes: number;
  speedBytesPerSec: number;
  status: 'running' | 'done' | 'error' | 'cancelled';
  errorMessage?: string;
}

export interface DeviceCodePrompt {
  userCode: string;
  verificationUri: string;
  deviceCode: string;
  intervalSecs: number;
  expiresInSecs: number;
}

export interface YggdrasilProfile {
  id: string;
  name: string;
}

export interface YggdrasilDiscovery {
  apiRoot: string;
  serverName: string;
  prefetchedBase64: string;
}

export interface YggdrasilAuthResult {
  accessToken: string;
  clientToken: string;
  availableProfiles: YggdrasilProfile[];
  selectedProfile?: YggdrasilProfile | null;
}

export interface RunningInstanceInfo {
  instanceId: string;
  versionId: string;
  accountName: string;
  pid: number;
}

export interface LaunchResponse {
  instance: RunningInstanceInfo;
  javaWarning?: string | null;
}

export interface GameLogEvent {
  instanceId: string;
  stream: 'stdout' | 'stderr' | string;
  line: string;
  timestamp: string;
}

export interface GameExitEvent {
  instanceId: string;
  exitCode?: number | null;
  crashed: boolean;
}

export type NavTab = 'home' | 'instances' | 'download' | 'accounts' | 'theme' | 'settings';

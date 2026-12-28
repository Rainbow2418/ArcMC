export type AccountKind = 'official' | 'offline' | 'yggdrasil';

export interface AccountMeta {
  id: string;
  kind: AccountKind;
  username: string;
  uuid: string;
  avatarUrl?: string | null;
  yggdrasilApiUrl?: string | null;
  yggdrasilServerName?: string | null;
  customSkinPath?: string | null;
  customSkinSlim?: boolean | null;
}

export interface AccountSkinProfile {
  accountId: string;
  skinDataUrl?: string | null;
  capeDataUrl?: string | null;
  slim: boolean;
  source: 'official' | 'yggdrasil' | 'custom' | 'default' | string;
  fetchedAt: number;
}

export type MicrosoftOAuthMode = 'deviceCode' | 'authCodePkce';

export interface MicrosoftSettings {
  clientId: string;
  oauthMode: MicrosoftOAuthMode;
  redirectUri: string;
}

export type DownloadSource = 'bmclapi' | 'official';
export type ProxyMode = 'system' | 'manual' | 'direct';

export interface DownloadSettings {
  source: DownloadSource;
  concurrency: number;
  maxRetries: number;
  useUpdateMirror?: boolean;
  updateMirrorUrl?: string;
  proxyMode?: ProxyMode;
  customProxyUrl?: string;
}

export interface SystemProxyStatus {
  enabled: boolean;
  server?: string | null;
  overrideList?: string | null;
}

export interface SourceLatencyResult {
  id: string;
  label: string;
  ok: boolean;
  latencyMs?: number | null;
  error?: string | null;
}

export interface JavaSettings {
  autoSelect: boolean;
  autoDownload?: boolean;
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

export interface LaunchOptions {
  windowWidth?: number | null;
  windowHeight?: number | null;
  fullscreen: boolean;
  serverAddress?: string | null;
  customWindowTitle?: string | null;
  preferDedicatedGpu: boolean;
  customEnv: Record<string, string>;
}

export interface LaunchOptionsOverride {
  windowWidth?: number | null;
  windowHeight?: number | null;
  fullscreen?: boolean | null;
  serverAddress?: string | null;
  customWindowTitle?: string | null;
  preferDedicatedGpu?: boolean | null;
  customEnv: Record<string, string>;
}

export interface InstanceOverride {
  isolation: IsolationMode;
  javaPath?: string | null;
  minMemoryMb?: number | null;
  maxMemoryMb?: number | null;
  extraJvmArgs?: string | null;
  launch?: LaunchOptionsOverride | null;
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

export interface InstanceStats {
  totalPlaySeconds: number;
  lastPlayedAt?: number | null;
  launchCount: number;
}

export interface SavedServer {
  id: string;
  name: string;
  address: string;
  preferredVersionId?: string | null;
}

export interface ServerPingResult {
  address: string;
  online: boolean;
  latencyMs?: number | null;
  playersOnline?: number | null;
  playersMax?: number | null;
  versionName?: string | null;
  motd: string;
  favicon?: string | null;
  error?: string | null;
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
  minimizeToTray?: boolean;
  theme: ThemeConfig;
  launch: LaunchOptions;
  multiplayerCustomNodes?: string[];
  instanceOverrides: Record<string, InstanceOverride>;
  instanceStats?: Record<string, InstanceStats>;
  savedServers?: SavedServer[];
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

export interface JavaAutoDownloadEvent {
  taskId: string;
  majorVersion: number;
  status: 'running' | 'done' | 'error' | 'cancelled';
  errorMessage?: string | null;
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

export interface StartupLaunchRequest {
  versionId: string;
  serverAddress?: string | null;
}

export interface AppUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseName: string;
  releaseNotes: string;
  publishedAt?: string | null;
  releaseUrl: string;
  assetName?: string | null;
  downloadUrl?: string | null;
  assetSize?: number | null;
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

export interface CrashAnalysis {
  category: string;
  title: string;
  summary: string;
  suggestions: string[];
  evidence: string[];
  reportPath?: string | null;
  quickAction?: 'open_settings_java' | 'open_settings_memory' | 'open_mods' | string | null;
}

export interface GameExitEvent {
  instanceId: string;
  exitCode?: number | null;
  crashed: boolean;
  crashReport?: CrashAnalysis | null;
}

export type ContentKind = 'mod' | 'shader' | 'resourcePack' | 'modpack';

export interface LocalContentItem {
  fileName: string;
  displayName: string;
  zhTitle?: string | null;
  version?: string | null;
  modId?: string | null;
  description?: string | null;
  enabled: boolean;
  sizeBytes: number;
  sha1: string;
  sha512: string;
  modifiedAt: number;
}

export type RemoteContentSource = 'modrinth' | 'curseforge';

export type RemoteSortBy = 'relevance' | 'downloads' | 'follows' | 'newest' | 'updated';

export interface RemoteContentHit {
  source: RemoteContentSource;
  projectId: string;
  slug: string;
  title: string;
  zhTitle?: string | null;
  description: string;
  iconUrl?: string | null;
  author: string;
  downloads: number;
  categories: string[];
}

export interface RemoteContentVersion {
  source: RemoteContentSource;
  projectId: string;
  versionId: string;
  versionNumber: string;
  name: string;
  fileName: string;
  downloadUrl?: string | null;
  manualUrl?: string | null;
  sha512?: string | null;
  sha1?: string | null;
  fileSize?: number | null;
  requiredDepProjectIds: string[];
  gameVersions?: string[];
  loaders?: string[];
}

export interface ContentUpdateCandidate {
  localFileName: string;
  projectId: string;
  latestVersionId: string;
  latestVersionNumber: string;
  latestFileName: string;
  downloadUrl: string;
  sha512?: string | null;
  sha1?: string | null;
  fileSize?: number | null;
}

export interface InstallContentResult {
  installedFileName: string;
  installedDependencies: string[];
  replacedFiles: string[];
}

export interface ZhDictStatus {
  entryCount: number;
  source: 'community' | 'builtin' | string;
  updatedAt?: number | null;
  syncing: boolean;
}

export type ModpackFormat = 'mrpack' | 'curseforgeZip';

export interface ModpackPreview {
  format: ModpackFormat;
  name: string;
  suggestedVersionId: string;
  version: string;
  summary: string;
  mcVersion: string;
  loader: LoaderSelection;
  fileCount: number;
  requiresCurseforgeKey: boolean;
}

export interface FailedDownloadItem {
  displayName: string;
  url: string;
  reason: string;
}

export interface ManualModpackFile {
  projectId: number;
  fileId: number;
  fileName?: string | null;
  url: string;
  reason: string;
}

export interface ModpackImportResult {
  versionId: string;
  installedFiles: number;
  failedFiles: FailedDownloadItem[];
  manualFiles: ManualModpackFile[];
}

export interface ModpackExportResult {
  outputPath: string;
  indexedCount: number;
  overrideCount: number;
}

export type MultiplayerPhase =
  | 'not_installed'
  | 'downloading'
  | 'starting'
  | 'waiting'
  | 'host_scanning'
  | 'host_starting'
  | 'host_ok'
  | 'guest_connecting'
  | 'guest_starting'
  | 'guest_ok'
  | 'exception';

export interface MultiplayerProfile {
  name: string;
  kind: string;
  vendor?: string | null;
  machineId?: string | null;
}

export interface MultiplayerStatus {
  phase: MultiplayerPhase | string;
  installed: boolean;
  version: string;
  roomCode?: string | null;
  localUrl?: string | null;
  difficulty?: string | null;
  profiles: MultiplayerProfile[];
  errorMessage?: string | null;
  downloadProgress?: number | null;
  publicNodeCount: number;
}

export type NavTab =
  | 'home'
  | 'instances'
  | 'download'
  | 'multiplayer'
  | 'accounts'
  | 'theme'
  | 'settings';

export type SettingsTab = 'general' | 'java' | 'launch' | 'network';

export interface WorldSaveSummary {
  folderName: string;
  worldName: string;
  sizeBytes: number;
  lastModified: number;
  backupCount: number;
  iconDataUrl?: string | null;
}

export interface SaveBackupEntry {
  fileName: string;
  filePath: string;
  worldFolder: string;
  sizeBytes: number;
  createdAt: number;
}

export interface ScreenshotEntry {
  fileName: string;
  filePath: string;
  sizeBytes: number;
  createdAt: number;
}

export interface InstanceStorageEntry {
  versionId: string;
  sizeBytes: number;
}

export interface StorageOverview {
  instances: InstanceStorageEntry[];
  updatesCacheBytes: number;
  skinsCacheBytes: number;
  logsAndCrashesBytes: number;
  runtimesBytes: number;
}

export interface CleanStorageResult {
  freedBytes: number;
  removedFiles: number;
}

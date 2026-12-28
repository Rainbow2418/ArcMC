import {
  Cpu,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  FolderOpen,
  Gauge,
  Globe,
  HardDrive,
  KeyRound,
  Monitor,
  RefreshCw,
  ShieldCheck,
  Trash2,
} from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import pkg from '../../package.json';
import { api, formatError, isTauriRuntime } from '../api/tauri';
import { MemoryRangeSlider } from '../components/MemoryRangeSlider';
import { useAppStore } from '../store/appStore';
import type {
  DownloadSource,
  MicrosoftOAuthMode,
  PostLaunchAction,
  ProxyMode,
  SettingsTab,
  SourceLatencyResult,
  StorageOverview,
  SystemProxyStatus,
} from '../types/launcher';

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function formatEnvLines(env: Record<string, string>): string {
  return Object.entries(env)
    .map(([k, v]) => `${k}=${v}`)
    .join('\n');
}

function parseEnvLines(text: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || !line.includes('=')) continue;
    const idx = line.indexOf('=');
    const key = line.slice(0, idx).trim();
    const val = line.slice(idx + 1).trim();
    if (key) out[key] = val;
  }
  return out;
}

const SETTINGS_TABS: { id: SettingsTab; label: string; icon: typeof HardDrive }[] = [
  { id: 'general', label: '常规与目录', icon: HardDrive },
  { id: 'java', label: 'Java 与内存', icon: Cpu },
  { id: 'launch', label: '窗口与启动', icon: Monitor },
  { id: 'network', label: '网络与密钥', icon: Globe },
];

export function SettingsPage() {
  const {
    config,
    updateConfig,
    hostMemory,
    javas,
    scanningJava,
    refreshJavas,
    refreshLocalVersions,
    startDownloadJava,
    settingsTab,
    setSettingsTab,
    appUpdate,
    checkingUpdate,
    setUpdateModalOpen,
    checkAppUpdate,
    pushToast,
  } = useAppStore();

  const [localTab, setLocalTab] = useState<SettingsTab>('general');
  const activeSettingsTab = settingsTab ?? localTab;
  const switchSettingsTab = (next: SettingsTab) => {
    setLocalTab(next);
    setSettingsTab?.(next);
  };

  const [hasCfKey, setHasCfKey] = useState(false);
  const [cfKeyInput, setCfKeyInput] = useState('');
  const [showClientId, setShowClientId] = useState(false);
  const [storage, setStorage] = useState<StorageOverview | null>(null);
  const [loadingStorage, setLoadingStorage] = useState(false);
  const [cleaningTarget, setCleaningTarget] = useState<string | null>(null);
  const [benchmarks, setBenchmarks] = useState<SourceLatencyResult[] | null>(null);
  const [benchmarking, setBenchmarking] = useState(false);
  const [sysProxy, setSysProxy] = useState<SystemProxyStatus | null>(null);
  const [envText, setEnvText] = useState(() => formatEnvLines(config.launch?.customEnv ?? {}));
  const envFocusedRef = useRef(false);

  const loadStorage = useCallback(async () => {
    if (!isTauriRuntime() || typeof api.getStorageOverview !== 'function') return;
    setLoadingStorage(true);
    try {
      const res = await api.getStorageOverview();
      setStorage(res);
    } catch {
      // ignore storage probe error
    } finally {
      setLoadingStorage(false);
    }
  }, []);

  const refreshSysProxy = useCallback(() => {
    if (!isTauriRuntime() || typeof api.getSystemProxyStatus !== 'function') return;
    api
      .getSystemProxyStatus()
      .then(setSysProxy)
      .catch(() => {});
  }, []);

  useEffect(() => {
    loadStorage();
    refreshSysProxy();
  }, [loadStorage, refreshSysProxy]);

  const handleCleanStorage = async (target: string, label: string) => {
    setCleaningTarget(target);
    try {
      const res = await api.cleanLauncherStorage([target]);
      pushToast('success', `已清理${label}：释放 ${formatBytes(res.freedBytes)}（${res.removedFiles} 项）`);
      await loadStorage();
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setCleaningTarget(null);
    }
  };

  const handleBenchmark = async () => {
    setBenchmarking(true);
    try {
      const res = await api.benchmarkDownloadSources();
      setBenchmarks(res);
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setBenchmarking(false);
    }
  };

  useEffect(() => {
    if (!envFocusedRef.current) {
      setEnvText(formatEnvLines(config.launch?.customEnv ?? {}));
    }
  }, [config.launch?.customEnv]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    api
      .hasCurseforgeApiKey()
      .then(setHasCfKey)
      .catch(() => {});
  }, []);

  const handleSaveCfKey = async () => {
    try {
      const configured = await api.setCurseforgeApiKey(cfKeyInput);
      setHasCfKey(configured);
      setCfKeyInput('');
      pushToast(
        configured ? 'success' : 'info',
        configured ? '已加密保存 CurseForge API Key' : '已清除 CurseForge API Key',
      );
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const handleClearCfKey = async () => {
    try {
      await api.setCurseforgeApiKey('');
      setHasCfKey(false);
      setCfKeyInput('');
      pushToast('info', '已清除 CurseForge API Key');
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const launchOpts = config.launch ?? {
    windowWidth: null,
    windowHeight: null,
    fullscreen: false,
    serverAddress: null,
    customWindowTitle: null,
    preferDedicatedGpu: false,
    customEnv: {},
  };

  const handleBrowseMcDir = async () => {
    const picked = await api.pickDirectory('选择 .minecraft 游戏根目录');
    if (!picked) return;
    await updateConfig({ ...config, minecraftDir: picked });
    await refreshLocalVersions();
    pushToast('success', '已切换 .minecraft 目录并重新扫描版本');
  };

  const handleAddManualJava = async () => {
    const picked = await api.pickJavaExecutable();
    if (!picked) return;
    try {
      const info = await api.probeJavaPath(picked);
      const nextExtras = Array.from(new Set([...config.java.extraJavaPaths, info.path]));
      await updateConfig({
        ...config,
        java: {
          ...config.java,
          customJavaPath: info.path,
          extraJavaPaths: nextExtras,
        },
      });
      await refreshJavas();
      pushToast('success', `已添加 Java ${info.majorVersion} (${info.fullVersion})`);
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const maxSelectableRam = Math.max(2048, Math.floor((hostMemory.totalMb * 0.85) / 512) * 512);

  return (
    <div className="flex flex-col gap-5 pb-10">
      <div>
        <h1 className="text-2xl font-bold tracking-tight">全局设置</h1>
        <p className="mt-1 text-sm text-[var(--text-secondary)]">
          按类别配置游戏目录、Java 与内存、窗口快捷启动及网络镜像密钥。
        </p>
      </div>

      {/* 4-Category Sub-Tab Bar */}
      <div className="flex flex-wrap items-center gap-2">
        {SETTINGS_TABS.map(({ id, label, icon: Icon }) => {
          const active = activeSettingsTab === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => switchSettingsTab(id)}
              className={`flex items-center gap-2 rounded-xl px-4 py-2 text-xs font-semibold transition ${
                active
                  ? 'btn-accent'
                  : 'glass-card glass-interactive text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
              }`}
            >
              <Icon className="h-3.5 w-3.5" />
              <span>{label}</span>
            </button>
          );
        })}
      </div>

      {/* Tab 1: General & Directory */}
      {activeSettingsTab === 'general' && (
        <div className="tab-panel-enter flex flex-col gap-5">
          <section className="glass-card flex flex-col gap-4 rounded-2xl p-5">
            <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
              <HardDrive className="h-4 w-4" />
              游戏目录与版本隔离
            </h2>

            <div className="flex flex-wrap items-center gap-2">
              <input
                type="text"
                value={config.minecraftDir}
                onChange={(e) => updateConfig({ ...config, minecraftDir: e.target.value })}
                className="selectable flex-1 rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 text-sm outline-none focus:border-[var(--accent)]"
              />
              <button
                type="button"
                onClick={handleBrowseMcDir}
                className="rounded-xl border border-[var(--border-subtle)] px-3.5 py-2 text-xs font-medium transition hover:border-[var(--accent)]"
              >
                选择目录
              </button>
              <button
                type="button"
                onClick={() => api.openPathInExplorer(config.minecraftDir)}
                className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3.5 py-2 text-xs font-medium transition hover:border-[var(--accent)]"
              >
                <FolderOpen className="h-3.5 w-3.5" />
                打开目录
              </button>
            </div>

            <label className="flex cursor-pointer items-center justify-between rounded-xl border border-[var(--border-subtle)] p-3.5">
              <div>
                <div className="text-sm font-medium">全局开启版本隔离</div>
                <div className="text-xs text-[var(--text-secondary)]">
                  开启后每个版本的存档、Mod、配置独立存放在 versions/&lt;版本名&gt;/ 下（单版本可单独覆盖）
                </div>
              </div>
              <input
                type="checkbox"
                checked={config.versionIsolation}
                onChange={(e) => updateConfig({ ...config, versionIsolation: e.target.checked })}
                className="h-4 w-4 cursor-pointer"
              />
            </label>
          </section>

          <section className="glass-card flex flex-col gap-4 rounded-2xl p-5">
            <h2 className="text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
              启动后启动器行为
            </h2>
            <div className="grid grid-cols-1 gap-2.5 md:grid-cols-3">
              {(
                [
                  ['keepOpen', '保持窗口打开（便于查看日志）'],
                  ['minimize', '启动游戏后最小化启动器'],
                  ['hideUntilExit', '隐藏窗口直到游戏退出后恢复'],
                ] as [PostLaunchAction, string][]
              ).map(([val, label]) => (
                <label
                  key={val}
                  className={`flex cursor-pointer items-center gap-3 rounded-xl border px-3.5 py-3 text-xs transition ${
                    config.postLaunch === val
                      ? 'border-[var(--accent)] bg-[var(--accent-soft)]'
                      : 'border-[var(--border-subtle)] hover:bg-white/5'
                  }`}
                >
                  <input
                    type="radio"
                    name="postLaunch"
                    checked={config.postLaunch === val}
                    onChange={() => updateConfig({ ...config, postLaunch: val })}
                  />
                  <span>{label}</span>
                </label>
              ))}
            </div>

            <label className="flex cursor-pointer items-center justify-between rounded-xl border border-[var(--border-subtle)] p-3.5">
              <div>
                <div className="text-sm font-medium">关闭窗口时最小化到系统托盘</div>
                <div className="text-xs text-[var(--text-secondary)]">
                  开启后点击右上角关闭按钮将隐藏到 Windows 系统托盘，可在托盘右键菜单中选择退出 ArcMC
                </div>
              </div>
              <input
                type="checkbox"
                checked={Boolean(config.minimizeToTray)}
                onChange={(e) => updateConfig({ ...config, minimizeToTray: e.target.checked })}
                className="h-4 w-4 cursor-pointer"
              />
            </label>
          </section>

          <section className="glass-card flex flex-col gap-3 rounded-2xl p-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
                <Trash2 className="h-4 w-4" />
                存储空间与缓存清理
              </h2>
              <button
                type="button"
                disabled={loadingStorage}
                onClick={loadStorage}
                className="flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] px-3 py-1.5 text-xs font-medium hover:border-[var(--accent)] disabled:opacity-50"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${loadingStorage ? 'animate-spin' : ''}`} />
                <span>统计空间</span>
              </button>
            </div>

            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              <div className="rounded-xl border border-[var(--border-subtle)] p-3 text-xs">
                <div className="text-[var(--text-secondary)]">已安装版本总占用（{storage?.instances.length ?? 0} 个）</div>
                <div className="mt-1 font-mono text-sm font-bold">
                  {storage
                    ? formatBytes(storage.instances.reduce((acc, i) => acc + i.sizeBytes, 0))
                    : '—'}
                </div>
              </div>
              <div className="rounded-xl border border-[var(--border-subtle)] p-3 text-xs">
                <div className="text-[var(--text-secondary)]">自动下载 Java 运行时</div>
                <div className="mt-1 font-mono text-sm font-bold">
                  {storage ? formatBytes(storage.runtimesBytes) : '—'}
                </div>
              </div>
            </div>

            <div className="flex flex-col gap-2">
              {(
                [
                  [
                    'updates_cache',
                    '更新安装包缓存',
                    '已下载的历史升级安装程序（cache/updates）',
                    storage?.updatesCacheBytes ?? 0,
                  ],
                  [
                    'logs_and_crashes',
                    '游戏日志与崩溃报告',
                    '全局与各版本 logs/、crash-reports/ 目录',
                    storage?.logsAndCrashesBytes ?? 0,
                  ],
                  [
                    'skins_cache',
                    '在线皮肤缓存',
                    '正版与外置皮肤临时缓存（保留离线自定义皮肤）',
                    storage?.skinsCacheBytes ?? 0,
                  ],
                ] as const
              ).map(([target, title, desc, bytes]) => (
                <div
                  key={target}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] px-3.5 py-2.5 text-xs"
                >
                  <div>
                    <div className="font-medium">
                      {title}{' '}
                      <span className="ml-1 font-mono text-[11px] text-[var(--accent)]">
                        {storage ? formatBytes(bytes) : '—'}
                      </span>
                    </div>
                    <div className="text-[11px] text-[var(--text-secondary)]">{desc}</div>
                  </div>
                  <button
                    type="button"
                    disabled={cleaningTarget === target}
                    onClick={() => handleCleanStorage(target, title)}
                    className="rounded-lg border border-[var(--border-subtle)] px-3 py-1.5 text-xs font-medium hover:border-[var(--accent)] disabled:opacity-50"
                  >
                    {cleaningTarget === target ? '清理中...' : '一键清理'}
                  </button>
                </div>
              ))}
            </div>
          </section>

          <section className="glass-card flex flex-col gap-3 rounded-2xl p-5">
            <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
              <ShieldCheck className="h-4 w-4" />
              关于与软件更新
            </h2>
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--border-subtle)] p-3.5">
              <div>
                <div className="flex items-center gap-2 text-sm font-semibold">
                  <span>ArcMC</span>
                  <span className="rounded bg-white/10 px-1.5 py-0.5 font-mono text-[11px]">
                    {appUpdate ? `v${appUpdate.currentVersion}` : `v${pkg.version}`}
                  </span>
                </div>
                <div className="mt-1 text-xs text-[var(--text-secondary)]">
                  {appUpdate?.hasUpdate
                    ? `发现新版本 v${appUpdate.latestVersion}，可立即下载覆盖安装。`
                    : '检查 GitHub Releases 获取最新桌面安装包与更新日志。'}
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                {appUpdate?.hasUpdate && (
                  <button
                    type="button"
                    onClick={() => setUpdateModalOpen?.(true)}
                    className="btn-accent rounded-xl px-3.5 py-2 text-xs font-semibold"
                  >
                    查看更新
                  </button>
                )}
                <button
                  type="button"
                  disabled={checkingUpdate}
                  onClick={() => checkAppUpdate?.(true)}
                  className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3.5 py-2 text-xs font-medium hover:border-[var(--accent)] disabled:opacity-50"
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${checkingUpdate ? 'animate-spin' : ''}`} />
                  <span>{checkingUpdate ? '检查中...' : '检查更新'}</span>
                </button>
                <button
                  type="button"
                  onClick={() =>
                    api.openExternalUrl('https://github.com/Rainbow2418/ArcMC/releases')
                  }
                  className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3.5 py-2 text-xs font-medium hover:border-[var(--accent)]"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  <span>查看 Releases</span>
                </button>
              </div>
            </div>
          </section>
        </div>
      )}

      {/* Tab 2: Java & Memory */}
      {activeSettingsTab === 'java' && (
        <div className="tab-panel-enter flex flex-col gap-5">
          <section className="glass-card flex flex-col gap-4 rounded-2xl p-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
                <Cpu className="h-4 w-4" />
                本机 Java 环境（已发现 {javas.length} 个）
              </h2>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={handleAddManualJava}
                  className="rounded-xl border border-[var(--border-subtle)] px-3 py-1.5 text-xs font-medium transition hover:border-[var(--accent)]"
                >
                  手动添加 Java
                </button>
                <button
                  type="button"
                  onClick={refreshJavas}
                  disabled={scanningJava}
                  className="btn-accent flex items-center gap-1.5 rounded-xl px-3.5 py-1.5 text-xs font-semibold"
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${scanningJava ? 'animate-spin' : ''}`} />
                  <span>{scanningJava ? '扫描中...' : '重新扫描本机 Java'}</span>
                </button>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
              <label className="flex cursor-pointer items-center justify-between rounded-xl border border-[var(--border-subtle)] p-3">
                <div>
                  <div className="text-sm font-medium">按 Minecraft 版本自动匹配最佳 Java</div>
                  <div className="text-xs text-[var(--text-secondary)]">
                    自动为 1.20.5+ 选 Java 21、1.17–1.20.4 选 Java 17、旧版选 Java 8
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={config.java.autoSelect}
                  onChange={(e) =>
                    updateConfig({
                      ...config,
                      java: { ...config.java, autoSelect: e.target.checked },
                    })
                  }
                  className="h-4 w-4 cursor-pointer"
                />
              </label>

              <label className="flex cursor-pointer items-center justify-between rounded-xl border border-[var(--border-subtle)] p-3">
                <div>
                  <div className="text-sm font-medium">缺少兼容 Java 时启动自动下载</div>
                  <div className="text-xs text-[var(--text-secondary)]">
                    启动或安装整合包缺 Java 时自动从 Mojang / BMCLAPI 镜像拉取
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={config.java.autoDownload ?? true}
                  onChange={(e) =>
                    updateConfig({
                      ...config,
                      java: { ...config.java, autoDownload: e.target.checked },
                    })
                  }
                  className="h-4 w-4 cursor-pointer"
                />
              </label>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-black/10 p-3 text-xs">
              <span className="font-medium text-[var(--text-secondary)]">
                一键下载常用 Java 运行时（Mojang 官方 / BMCLAPI 加速）
              </span>
              <div className="flex flex-wrap items-center gap-2">
                {[8, 17, 21].map((ver) => {
                  const hasVer = javas.some((j) => j.majorVersion === ver);
                  return (
                    <button
                      key={ver}
                      type="button"
                      onClick={() => startDownloadJava(ver)}
                      title={hasVer ? `本机已有 Java ${ver}，点击可重新下载修复` : `下载 Java ${ver}`}
                      className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                        hasVer
                          ? 'border border-emerald-500/35 bg-emerald-500/10 text-emerald-300 hover:bg-emerald-500/20'
                          : 'border border-[var(--accent)]/50 bg-[var(--accent-soft)] text-[var(--accent)] hover:brightness-110'
                      }`}
                    >
                      <Download className="h-3.5 w-3.5" />
                      <span>{hasVer ? `Java ${ver} 已安装` : `下载 Java ${ver}`}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
              {javas.length === 0 ? (
                <div className="col-span-full rounded-xl border border-dashed border-[var(--border-subtle)] p-4 text-center text-xs text-[var(--text-secondary)]">
                  未检测到本机 Java，可点击上方按钮一键下载或「重新扫描」。
                </div>
              ) : (
                javas.map((j) => {
                  const selected = !config.java.autoSelect && config.java.customJavaPath === j.path;
                  return (
                    <button
                      key={j.path}
                      type="button"
                      onClick={() =>
                        updateConfig({
                          ...config,
                          java: { ...config.java, autoSelect: false, customJavaPath: j.path },
                        })
                      }
                      className={`flex items-center justify-between rounded-xl border p-3 text-left transition ${
                        selected
                          ? 'border-[var(--accent)] bg-[var(--accent-soft)]'
                          : 'border-[var(--border-subtle)] hover:border-[var(--accent)]/60'
                      }`}
                    >
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2 text-sm font-semibold">
                          <span>Java {j.majorVersion}</span>
                          <span className="rounded bg-white/10 px-1.5 py-0.5 font-mono text-[11px] font-normal">
                            {j.fullVersion}
                          </span>
                          <span className="text-xs font-normal text-[var(--text-secondary)]">
                            {j.vendor} · {j.is64bit ? '64-bit' : '32-bit'}
                          </span>
                        </div>
                        <div className="mt-0.5 truncate font-mono text-[11px] text-[var(--text-secondary)]">
                          {j.path}
                        </div>
                      </div>
                      {selected && (
                        <span className="ml-3 shrink-0 text-xs font-semibold text-[var(--accent)]">
                          已手动指定
                        </span>
                      )}
                    </button>
                  );
                })
              )}
            </div>
          </section>

          <section className="glass-card flex flex-col gap-4 rounded-2xl p-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
                自定义内存与 JVM 参数
              </h2>
              <span className="text-xs text-[var(--text-secondary)]">
                本机总内存 {(hostMemory.totalMb / 1024).toFixed(1)} GB · 当前可用{' '}
                {(hostMemory.availableMb / 1024).toFixed(1)} GB · 推荐最大 {hostMemory.recommendedMaxMb}{' '}
                MB
              </span>
            </div>

            <label className="flex cursor-pointer items-center justify-between rounded-xl border border-[var(--border-subtle)] p-3">
              <div>
                <div className="text-sm font-medium">自动分配内存</div>
                <div className="text-xs text-[var(--text-secondary)]">
                  启动时自动按系统可用内存安全分配（当前推荐最大 {hostMemory.recommendedMaxMb} MB）
                </div>
              </div>
              <input
                type="checkbox"
                checked={config.memory.autoAllocate}
                onChange={(e) =>
                  updateConfig({
                    ...config,
                    memory: { ...config.memory, autoAllocate: e.target.checked },
                  })
                }
                className="h-4 w-4 cursor-pointer"
              />
            </label>

            {!config.memory.autoAllocate && (
              <MemoryRangeSlider
                minLimit={512}
                minMaxLimit={1024}
                maxLimit={maxSelectableRam}
                step={256}
                minMb={config.memory.minMb}
                maxMb={config.memory.maxMb}
                recommendedMaxMb={hostMemory.recommendedMaxMb}
                onChange={(minMb, maxMb) =>
                  updateConfig({
                    ...config,
                    memory: {
                      ...config.memory,
                      minMb,
                      maxMb,
                    },
                  })
                }
              />
            )}

            <label className="flex flex-col gap-1.5 text-xs">
              <span className="font-medium text-[var(--text-secondary)]">
                额外 JVM 参数（空格分隔，可选）
              </span>
              <input
                type="text"
                placeholder="例如：-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions"
                value={config.memory.extraJvmArgs}
                onChange={(e) =>
                  updateConfig({
                    ...config,
                    memory: { ...config.memory, extraJvmArgs: e.target.value },
                  })
                }
                className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 font-mono text-xs outline-none focus:border-[var(--accent)]"
              />
            </label>
          </section>
        </div>
      )}

      {/* Tab 3: Window & Quick Launch */}
      {activeSettingsTab === 'launch' && (
        <section className="glass-card tab-panel-enter flex flex-col gap-4 rounded-2xl p-5">
          <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
            <Monitor className="h-4 w-4" />
            窗口参数与游戏快捷启动（全局默认）
          </h2>

          <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
            <label className="flex flex-col gap-1.5 text-xs">
              <span className="font-medium">初始窗口宽度（留空默认）</span>
              <input
                type="number"
                min={320}
                placeholder="如 1280"
                value={launchOpts.windowWidth ?? ''}
                onChange={(e) =>
                  updateConfig({
                    ...config,
                    launch: {
                      ...launchOpts,
                      windowWidth: e.target.value ? Number(e.target.value) : null,
                    },
                  })
                }
                className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3 py-2 outline-none focus:border-[var(--accent)]"
              />
            </label>
            <label className="flex flex-col gap-1.5 text-xs">
              <span className="font-medium">初始窗口高度（留空默认）</span>
              <input
                type="number"
                min={200}
                placeholder="如 720"
                value={launchOpts.windowHeight ?? ''}
                onChange={(e) =>
                  updateConfig({
                    ...config,
                    launch: {
                      ...launchOpts,
                      windowHeight: e.target.value ? Number(e.target.value) : null,
                    },
                  })
                }
                className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3 py-2 outline-none focus:border-[var(--accent)]"
              />
            </label>
            <label className="flex flex-col gap-1.5 text-xs">
              <span className="font-medium">自定义游戏窗口标题（可选）</span>
              <input
                type="text"
                placeholder="如 My Minecraft"
                value={launchOpts.customWindowTitle ?? ''}
                onChange={(e) =>
                  updateConfig({
                    ...config,
                    launch: {
                      ...launchOpts,
                      customWindowTitle: e.target.value || null,
                    },
                  })
                }
                className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3 py-2 outline-none focus:border-[var(--accent)]"
              />
            </label>
          </div>

          <label className="flex flex-col gap-1.5 text-xs">
            <span className="font-medium">启动后自动直连服务器（可选，支持 1.20+ QuickPlay 与旧版）</span>
            <input
              type="text"
              placeholder="例如：play.example.com 或 play.example.com:25565"
              value={launchOpts.serverAddress ?? ''}
              onChange={(e) =>
                updateConfig({
                  ...config,
                  launch: {
                    ...launchOpts,
                    serverAddress: e.target.value || null,
                  },
                })
              }
              className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 font-mono text-xs outline-none focus:border-[var(--accent)]"
            />
          </label>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <label className="flex cursor-pointer items-center justify-between rounded-xl border border-[var(--border-subtle)] p-3">
              <div>
                <div className="text-xs font-medium">全屏启动（--fullscreen）</div>
                <div className="text-[11px] text-[var(--text-secondary)]">
                  开启后将忽略自定义窗口宽高
                </div>
              </div>
              <input
                type="checkbox"
                checked={launchOpts.fullscreen}
                onChange={(e) =>
                  updateConfig({
                    ...config,
                    launch: { ...launchOpts, fullscreen: e.target.checked },
                  })
                }
                className="h-4 w-4 cursor-pointer"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between rounded-xl border border-[var(--border-subtle)] p-3">
              <div>
                <div className="text-xs font-medium">优先使用独立显卡（双显卡笔记本）</div>
                <div className="text-[11px] text-[var(--text-secondary)]">
                  注入独显渲染提示环境变量
                </div>
              </div>
              <input
                type="checkbox"
                checked={launchOpts.preferDedicatedGpu}
                onChange={(e) =>
                  updateConfig({
                    ...config,
                    launch: { ...launchOpts, preferDedicatedGpu: e.target.checked },
                  })
                }
                className="h-4 w-4 cursor-pointer"
              />
            </label>
          </div>

          <label className="flex flex-col gap-1.5 text-xs">
            <span className="font-medium text-[var(--text-secondary)]">
              自定义进程环境变量（每行 KEY=VALUE，可选）
            </span>
            <textarea
              rows={3}
              placeholder="例如：MESA_GL_VERSION_OVERRIDE=4.6"
              value={envText}
              onFocus={() => {
                envFocusedRef.current = true;
              }}
              onChange={(e) => {
                setEnvText(e.target.value);
              }}
              onBlur={(e) => {
                envFocusedRef.current = false;
                const parsed = parseEnvLines(e.target.value);
                setEnvText(formatEnvLines(parsed));
                updateConfig({
                  ...config,
                  launch: { ...launchOpts, customEnv: parsed },
                });
              }}
              className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 font-mono text-xs outline-none focus:border-[var(--accent)]"
            />
          </label>
        </section>
      )}

      {/* Tab 4: Network, OAuth & API Keys */}
      {activeSettingsTab === 'network' && (
        <div className="tab-panel-enter flex flex-col gap-5">
          <section className="glass-card flex flex-col gap-4 rounded-2xl p-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
                <Globe className="h-4 w-4" />
                下载源与并发
              </h2>
              <button
                type="button"
                disabled={benchmarking}
                onClick={handleBenchmark}
                className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-1.5 text-xs font-medium hover:border-[var(--accent)] disabled:opacity-50"
              >
                <Gauge className={`h-3.5 w-3.5 ${benchmarking ? 'animate-spin' : ''}`} />
                <span>{benchmarking ? '测速中...' : '测试下载源延迟'}</span>
              </button>
            </div>

            {benchmarks && (
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                {benchmarks.map((b) => (
                  <div
                    key={b.id}
                    className="flex items-center justify-between rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3 py-2 text-xs"
                  >
                    <span className="truncate font-medium">{b.label}</span>
                    {b.ok && b.latencyMs !== null && b.latencyMs !== undefined ? (
                      <span
                        className={`font-mono font-bold ${
                          b.latencyMs < 300
                            ? 'text-emerald-400'
                            : b.latencyMs < 1000
                              ? 'text-amber-300'
                              : 'text-rose-300'
                        }`}
                      >
                        {b.latencyMs} ms
                      </span>
                    ) : (
                      <span className="text-[11px] text-rose-400" title={b.error ?? ''}>
                        超时/不可达
                      </span>
                    )}
                  </div>
                ))}
              </div>
            )}

            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              {(
                [
                  ['bmclapi', 'BMCLAPI 镜像（推荐）', '国内高速下载，失败自动回退官方源'],
                  ['official', 'Mojang 官方源', '直连官方及 Maven 源'],
                ] as [DownloadSource, string, string][]
              ).map(([val, title, desc]) => (
                <button
                  key={val}
                  type="button"
                  onClick={() =>
                    updateConfig({
                      ...config,
                      download: { ...config.download, source: val },
                    })
                  }
                  className={`rounded-xl border p-3 text-left transition ${
                    config.download.source === val
                      ? 'border-[var(--accent)] bg-[var(--accent-soft)]'
                      : 'border-[var(--border-subtle)] hover:bg-white/5'
                  }`}
                >
                  <div className="text-xs font-semibold">{title}</div>
                  <div className="mt-1 text-[11px] text-[var(--text-secondary)]">{desc}</div>
                </button>
              ))}
            </div>

            <label className="flex flex-col gap-2 text-xs">
              <div className="flex justify-between">
                <span className="font-medium">最大并发下载线程</span>
                <span className="font-mono">{config.download.concurrency}</span>
              </div>
              <input
                type="range"
                min={8}
                max={64}
                step={4}
                value={config.download.concurrency}
                onChange={(e) =>
                  updateConfig({
                    ...config,
                    download: { ...config.download, concurrency: Number(e.target.value) },
                  })
                }
              />
            </label>

            <div className="flex flex-col gap-2.5 rounded-xl border border-[var(--border-subtle)] p-3.5">
              <label className="flex cursor-pointer items-center justify-between gap-3">
                <div>
                  <div className="text-xs font-semibold">应用更新国内加速代理（GitHub Releases）</div>
                  <div className="text-[11px] text-[var(--text-secondary)]">
                    开启后，软件更新下载安装包会优先走加速镜像，失败时自动回退 GitHub 官方直连。
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={Boolean(config.download.useUpdateMirror)}
                  onChange={(e) =>
                    updateConfig({
                      ...config,
                      download: {
                        ...config.download,
                        useUpdateMirror: e.target.checked,
                        updateMirrorUrl: config.download.updateMirrorUrl || 'https://gh-proxy.com/',
                      },
                    })
                  }
                  className="h-4 w-4 cursor-pointer"
                />
              </label>
              {config.download.useUpdateMirror && (
                <label className="flex flex-col gap-1 text-xs">
                  <span className="text-[11px] text-[var(--text-secondary)]">
                    镜像前缀 URL（必须为 https://）
                  </span>
                  <input
                    type="text"
                    value={config.download.updateMirrorUrl ?? 'https://gh-proxy.com/'}
                    onChange={(e) =>
                      updateConfig({
                        ...config,
                        download: { ...config.download, updateMirrorUrl: e.target.value },
                      })
                    }
                    className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3 py-1.5 font-mono text-xs outline-none focus:border-[var(--accent)]"
                  />
                </label>
              )}
            </div>
          </section>

          <section className="glass-card flex flex-col gap-3 rounded-2xl p-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
                <Globe className="h-4 w-4" />
                网络代理（VPN 系统代理）
              </h2>
              <button
                type="button"
                onClick={refreshSysProxy}
                className="flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] px-2.5 py-1 text-xs font-medium hover:border-[var(--accent)]"
              >
                <RefreshCw className="h-3 w-3" />
                <span>检测代理</span>
              </button>
            </div>

            {sysProxy && (
              <div
                className={`rounded-xl border px-3.5 py-2 text-xs ${
                  sysProxy.enabled && sysProxy.server
                    ? 'border-emerald-500/30 bg-emerald-500/10 text-emerald-200'
                    : 'border-[var(--border-subtle)] bg-black/15 text-[var(--text-secondary)]'
                }`}
              >
                {sysProxy.enabled && sysProxy.server
                  ? `已检测到 Windows 系统代理：${sysProxy.server}（无需开启 TUN 模式，已自动走代理）`
                  : '当前未检测到开启的 Windows 系统代理（将直连网络）'}
              </div>
            )}

            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
              {(
                [
                  ['system', '跟随系统代理（推荐）', '自动读取 Clash / v2rayN 等系统代理'],
                  ['manual', '手动指定代理', '填写自定义 HTTP 代理端口'],
                  ['direct', '不使用代理直连', '强制绕过系统与环境变量代理'],
                ] as [ProxyMode, string, string][]
              ).map(([mode, title, desc]) => {
                const currentMode = config.download.proxyMode ?? 'system';
                return (
                  <button
                    key={mode}
                    type="button"
                    onClick={() =>
                      updateConfig({
                        ...config,
                        download: { ...config.download, proxyMode: mode },
                      })
                    }
                    className={`rounded-xl border p-3 text-left transition ${
                      currentMode === mode
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)]'
                        : 'border-[var(--border-subtle)] hover:bg-white/5'
                    }`}
                  >
                    <div className="text-xs font-semibold">{title}</div>
                    <div className="mt-1 text-[11px] text-[var(--text-secondary)]">{desc}</div>
                  </button>
                );
              })}
            </div>

            {(config.download.proxyMode ?? 'system') === 'manual' && (
              <label className="flex flex-col gap-1 text-xs">
                <span className="text-[11px] text-[var(--text-secondary)]">
                  HTTP 代理地址（例如 http://127.0.0.1:7897）
                </span>
                <input
                  type="text"
                  placeholder="http://127.0.0.1:7897"
                  value={config.download.customProxyUrl ?? ''}
                  onChange={(e) =>
                    updateConfig({
                      ...config,
                      download: { ...config.download, customProxyUrl: e.target.value },
                    })
                  }
                  className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3 py-1.5 font-mono text-xs outline-none focus:border-[var(--accent)]"
                />
              </label>
            )}
          </section>

          <section className="glass-card flex flex-col gap-4 rounded-2xl p-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
                <ShieldCheck className="h-4 w-4" />
                微软正版登录 OAuth 配置
              </h2>
              <button
                type="button"
                onClick={() => api.openExternalUrl('https://aka.ms/mce-reviewappid')}
                className="flex items-center gap-1 text-xs font-medium text-[var(--accent)] hover:underline"
              >
                <span>Mojang 白名单审核入口 (aka.ms/mce-reviewappid)</span>
                <ExternalLink className="h-3 w-3" />
              </button>
            </div>

            <div className="rounded-xl border border-amber-500/30 bg-amber-500/10 px-3.5 py-2.5 text-xs leading-relaxed text-amber-200">
              提示：Mojang 要求用于正版登录的 Azure Entra 应用 Client ID 必须通过官方白名单审核，否则换取 MC 令牌时会返回 403。离线与第三方外置登录无需此项配置。
            </div>

            <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
              <label className="flex flex-col gap-1.5 text-xs">
                <span className="font-medium">Azure 应用 Client ID</span>
                <div className="relative flex items-center">
                  <input
                    type={showClientId ? 'text' : 'password'}
                    placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
                    value={config.microsoft.clientId}
                    onChange={(e) =>
                      updateConfig({
                        ...config,
                        microsoft: { ...config.microsoft, clientId: e.target.value.trim() },
                      })
                    }
                    className="selectable w-full rounded-xl border border-[var(--border-subtle)] bg-black/15 py-2 pl-3.5 pr-9 font-mono text-xs outline-none focus:border-[var(--accent)]"
                  />
                  <button
                    type="button"
                    onClick={() => setShowClientId((v) => !v)}
                    aria-label={showClientId ? '隐藏 Client ID' : '显示 Client ID'}
                    className="absolute right-2 rounded-md p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  >
                    {showClientId ? (
                      <EyeOff className="h-3.5 w-3.5" />
                    ) : (
                      <Eye className="h-3.5 w-3.5" />
                    )}
                  </button>
                </div>
              </label>

              <label className="flex flex-col gap-1.5 text-xs">
                <span className="font-medium">OAuth 登录流程</span>
                <select
                  value={config.microsoft.oauthMode}
                  onChange={(e) =>
                    updateConfig({
                      ...config,
                      microsoft: {
                        ...config.microsoft,
                        oauthMode: e.target.value as MicrosoftOAuthMode,
                      },
                    })
                  }
                  className="rounded-xl border border-[var(--border-subtle)] bg-[rgb(var(--surface-elevated-rgb))] px-3.5 py-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                >
                  <option value="deviceCode">Device Code Flow（设备码登录，无需回调端口）</option>
                  <option value="authCodePkce">Authorization Code + PKCE（浏览器本地回调）</option>
                </select>
              </label>
            </div>

            {config.microsoft.oauthMode === 'authCodePkce' && (
              <label className="flex flex-col gap-1.5 text-xs">
                <span className="font-medium">Redirect URI（需与 Azure 后台登记完全一致）</span>
                <input
                  type="text"
                  value={config.microsoft.redirectUri}
                  onChange={(e) =>
                    updateConfig({
                      ...config,
                      microsoft: { ...config.microsoft, redirectUri: e.target.value.trim() },
                    })
                  }
                  className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 font-mono text-xs outline-none focus:border-[var(--accent)]"
                />
              </label>
            )}
          </section>

          <section className="glass-card flex flex-col gap-3 rounded-2xl p-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
                <KeyRound className="h-4 w-4" />
                CurseForge API Key（可选，Windows DPAPI 加密存储）
              </h2>
              <span
                className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                  hasCfKey
                    ? 'bg-emerald-500/20 text-emerald-300'
                    : 'bg-white/10 text-[var(--text-secondary)]'
                }`}
              >
                {hasCfKey ? '已安全配置' : '未配置（Modrinth 仍可免 Key 使用）'}
              </span>
            </div>

            <p className="text-xs text-[var(--text-secondary)]">
              仅在你需要直接在线搜索 CurseForge 资源或自动拉取 CurseForge .zip 整合包 Mod 时需要填写，保存后不会以明文显示。
            </p>

            <div className="flex flex-wrap items-center gap-2">
              <input
                type="password"
                placeholder={hasCfKey ? '输入新 Key 以覆盖保存...' : '粘贴 CurseForge API Key...'}
                value={cfKeyInput}
                onChange={(e) => setCfKeyInput(e.target.value)}
                className="selectable flex-1 rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 font-mono text-xs outline-none focus:border-[var(--accent)]"
              />
              <button
                type="button"
                onClick={handleSaveCfKey}
                disabled={!cfKeyInput.trim()}
                className="btn-accent rounded-xl px-4 py-2 text-xs font-semibold disabled:opacity-50"
              >
                加密保存
              </button>
              {hasCfKey && (
                <button
                  type="button"
                  onClick={handleClearCfKey}
                  className="rounded-xl border border-rose-500/40 px-3.5 py-2 text-xs font-medium text-rose-300 hover:bg-rose-500/15"
                >
                  清除 Key
                </button>
              )}
            </div>
          </section>
        </div>
      )}
    </div>
  );
}

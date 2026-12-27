import { getCurrentWindow } from '@tauri-apps/api/window';
import React, { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react';
import { api, formatError, isTauriRuntime } from '../api/tauri';
import { applyThemeToDocument } from '../styles/themeEngine';
import type {
  AppConfig,
  AppUpdateInfo,
  DownloadTaskState,
  GameExitEvent,
  GameLogEvent,
  HostMemoryInfo,
  JavaInstallation,
  LoaderSelection,
  LocalVersionSummary,
  ModpackImportResult,
  MultiplayerStatus,
  NavTab,
  RunningInstanceInfo,
  SettingsTab,
  ThemeConfig,
} from '../types/launcher';

const ACTIVE_MP_PHASES = new Set([
  'host_scanning',
  'host_starting',
  'host_ok',
  'guest_connecting',
  'guest_starting',
  'guest_ok',
]);

export interface ToastItem {
  id: string;
  kind: 'info' | 'success' | 'error';
  message: string;
}

const FALLBACK_CONFIG: AppConfig = {
  minecraftDir: 'C:\\Users\\Player\\AppData\\Roaming\\.minecraft',
  versionIsolation: true,
  selectedVersion: null,
  activeAccountId: null,
  accounts: [],
  download: { source: 'bmclapi', concurrency: 32, maxRetries: 3 },
  java: { autoSelect: true, autoDownload: true, customJavaPath: null, extraJavaPaths: [] },
  memory: { autoAllocate: true, minMb: 1024, maxMb: 4096, extraJvmArgs: '' },
  microsoft: {
    clientId: '',
    oauthMode: 'deviceCode',
    redirectUri: 'http://127.0.0.1:25566/callback',
  },
  postLaunch: 'keepOpen',
  minimizeToTray: false,
  theme: {
    presetId: 'midnight',
    mode: 'dark',
    accentColor: '#38bdf8',
    backgroundImage: null,
    backgroundBlur: 12,
    backgroundDim: 0.55,
    surfaceAlpha: 0.78,
  },
  launch: {
    windowWidth: null,
    windowHeight: null,
    fullscreen: false,
    serverAddress: null,
    customWindowTitle: null,
    preferDedicatedGpu: false,
    customEnv: {},
  },
  multiplayerCustomNodes: [],
  instanceOverrides: {},
  instanceStats: {},
  savedServers: [],
};

interface AppStoreValue {
  config: AppConfig;
  loading: boolean;
  activeTab: NavTab;
  setActiveTab: (tab: NavTab) => void;
  settingsTab: SettingsTab;
  setSettingsTab: (tab: SettingsTab) => void;
  hostMemory: HostMemoryInfo;
  javas: JavaInstallation[];
  scanningJava: boolean;
  localVersions: LocalVersionSummary[];
  downloadTasks: DownloadTaskState[];
  downloadDrawerOpen: boolean;
  setDownloadDrawerOpen: (v: boolean) => void;
  consoleDrawerOpen: boolean;
  setConsoleDrawerOpen: (v: boolean) => void;
  runningGames: RunningInstanceInfo[];
  gameLogs: GameLogEvent[];
  lastExit: GameExitEvent | null;
  clearGameLogs: () => void;
  contentManagerVersionId: string | null;
  openContentManager: (versionId: string | null) => void;
  analyzeLatestCrash: (versionId: string) => Promise<void>;
  startImportModpack: (params: {
    archivePath: string;
    customVersionId: string;
  }) => Promise<ModpackImportResult | null>;
  startInstallRemoteModpack: (params: {
    customVersionId: string;
    downloadUrl: string;
    fileName: string;
    sha512?: string | null;
    sha1?: string | null;
    fileSize?: number | null;
  }) => Promise<ModpackImportResult | null>;
  toasts: ToastItem[];
  pushToast: (kind: ToastItem['kind'], message: string) => void;
  updateConfig: (next: AppConfig) => Promise<void>;
  replaceConfigLocal: (next: AppConfig) => void;
  updateTheme: (patch: Partial<ThemeConfig>) => Promise<void>;
  pickWallpaper: () => Promise<void>;
  clearWallpaper: () => Promise<void>;
  refreshJavas: () => Promise<void>;
  refreshLocalVersions: () => Promise<void>;
  startInstallVersion: (params: {
    mcVersion: string;
    customVersionId: string;
    loader: LoaderSelection;
  }) => Promise<void>;
  cancelDownload: (taskId: string) => Promise<void>;
  startDownloadJava: (majorVersion: number) => Promise<void>;
  launchVersion: (versionId: string, overrideServerAddress?: string | null) => Promise<void>;
  killRunningGame: (instanceId: string) => Promise<void>;
  multiplayerStatus: MultiplayerStatus | null;
  setMultiplayerStatus: (st: MultiplayerStatus | null) => void;
  refreshMultiplayerStatus: () => Promise<void>;
  isMultiplayerActive: boolean;
  closeConfirmOpen: boolean;
  setCloseConfirmOpen: (open: boolean) => void;
  confirmForceCloseApp: () => Promise<void>;
  appUpdate: AppUpdateInfo | null;
  checkingUpdate: boolean;
  updateModalOpen: boolean;
  setUpdateModalOpen: (open: boolean) => void;
  checkAppUpdate: (manual?: boolean) => Promise<void>;
  installAppUpdate: () => Promise<void>;
}

const AppStoreContext = createContext<AppStoreValue | null>(null);

export function AppProvider({ children }: { children: React.ReactNode }) {
  const [config, setConfig] = useState<AppConfig>(FALLBACK_CONFIG);
  const [loading, setLoading] = useState(true);
  const [activeTab, setActiveTab] = useState<NavTab>('home');
  const [settingsTab, setSettingsTab] = useState<SettingsTab>('general');
  const [hostMemory, setHostMemory] = useState<HostMemoryInfo>({
    totalMb: 16384,
    availableMb: 10240,
    recommendedMaxMb: 4096,
  });
  const [javas, setJavas] = useState<JavaInstallation[]>([]);
  const [scanningJava, setScanningJava] = useState(false);
  const [localVersions, setLocalVersions] = useState<LocalVersionSummary[]>([]);
  const [downloadTasks, setDownloadTasks] = useState<DownloadTaskState[]>([]);
  const [downloadDrawerOpen, setDownloadDrawerOpen] = useState(false);
  const [consoleDrawerOpen, setConsoleDrawerOpen] = useState(false);
  const [runningGames, setRunningGames] = useState<RunningInstanceInfo[]>([]);
  const [gameLogs, setGameLogs] = useState<GameLogEvent[]>([]);
  const [lastExit, setLastExit] = useState<GameExitEvent | null>(null);
  const [contentManagerVersionId, setContentManagerVersionId] = useState<string | null>(null);
  const [multiplayerStatus, setMultiplayerStatus] = useState<MultiplayerStatus | null>(null);
  const [closeConfirmOpen, setCloseConfirmOpen] = useState(false);
  const [appUpdate, setAppUpdate] = useState<AppUpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const configRef = useRef<AppConfig>(FALLBACK_CONFIG);
  const allowCloseRef = useRef(false);
  const isMultiplayerActive = multiplayerStatus
    ? ACTIVE_MP_PHASES.has(multiplayerStatus.phase)
    : false;
  const mpActiveRef = useRef(false);
  mpActiveRef.current = isMultiplayerActive;
  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const saveChainRef = useRef<Promise<void>>(Promise.resolve());

  useEffect(() => {
    configRef.current = config;
  }, [config]);

  const pushToast = useCallback((kind: ToastItem['kind'], message: string) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    setToasts((prev) => [...prev.slice(-3), { id, kind, message }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4200);
  }, []);

  // Apply theme CSS vars immediately whenever config.theme changes + watch system theme changes
  useEffect(() => {
    applyThemeToDocument(config.theme);
    if (config.theme.mode === 'system' && typeof window.matchMedia === 'function') {
      const mq = window.matchMedia('(prefers-color-scheme: dark)');
      const handler = () => applyThemeToDocument(config.theme);
      mq.addEventListener('change', handler);
      return () => mq.removeEventListener('change', handler);
    }
  }, [config.theme]);

  const refreshLocalVersions = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const list = await api.listLocalVersions();
      setLocalVersions(list);
    } catch (e) {
      pushToast('error', formatError(e));
    }
  }, [pushToast]);

  const refreshJavas = useCallback(async () => {
    if (!isTauriRuntime()) return;
    setScanningJava(true);
    try {
      const found = await api.scanJavas();
      setJavas(found);
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setScanningJava(false);
    }
  }, [pushToast]);

  const checkAppUpdate = useCallback(
    async (manual = false) => {
      if (!isTauriRuntime() || typeof api.checkAppUpdate !== 'function') return;
      setCheckingUpdate(true);
      try {
        const info = await api.checkAppUpdate();
        setAppUpdate(info);
        if (info.hasUpdate) {
          if (manual) {
            setUpdateModalOpen(true);
          }
        } else if (manual) {
          pushToast('info', `当前已是最新版本 (v${info.currentVersion})`);
        }
      } catch (e) {
        if (manual) {
          pushToast('error', formatError(e));
        }
      } finally {
        setCheckingUpdate(false);
      }
    },
    [pushToast],
  );

  const installAppUpdate = useCallback(async () => {
    if (!appUpdate?.downloadUrl || !appUpdate.assetName) return;
    const taskId = `app-update-${Date.now()}`;
    setUpdateModalOpen(false);
    setDownloadTasks((prev) => [
      {
        taskId,
        label: `更新至 ArcMC v${appUpdate.latestVersion}`,
        stage: '准备下载新版安装包...',
        completedFiles: 0,
        totalFiles: 1,
        downloadedBytes: 0,
        totalBytes: appUpdate.assetSize ?? 0,
        speedBytesPerSec: 0,
        status: 'running',
      },
      ...prev,
    ]);
    setDownloadDrawerOpen(true);
    try {
      await api.downloadAndRunInstaller({
        taskId,
        downloadUrl: appUpdate.downloadUrl,
        fileName: appUpdate.assetName,
        fileSize: appUpdate.assetSize ?? null,
      });
      setDownloadTasks((prev) =>
        prev.map((t) =>
          t.taskId === taskId ? { ...t, status: 'done', stage: '安装包已启动' } : t,
        ),
      );
      pushToast('success', '新版安装包已启动，请按向导完成覆盖安装');
    } catch (e) {
      const msg = formatError(e);
      const cancelled = msg.includes('取消');
      setDownloadTasks((prev) =>
        prev.map((t) =>
          t.taskId === taskId
            ? {
                ...t,
                status: cancelled ? 'cancelled' : 'error',
                stage: cancelled ? '已取消' : '下载失败',
                errorMessage: msg,
              }
            : t,
        ),
      );
      pushToast(cancelled ? 'info' : 'error', msg);
    }
  }, [appUpdate, pushToast]);

  const syncInstanceStatsFromBackend = useCallback(() => {
    if (!isTauriRuntime() || typeof api.getConfig !== 'function') return;
    api
      .getConfig()
      .then((fresh) => {
        setConfig((prev) => ({
          ...prev,
          instanceStats: fresh.instanceStats ?? {},
        }));
      })
      .catch(() => {});
  }, []);

  // Initial bootstrap + Tauri event subscriptions
  useEffect(() => {
    if (!isTauriRuntime()) {
      setLoading(false);
      return;
    }

    let disposed = false;
    let unsubProgress: (() => void) | undefined;
    let unsubJavaAuto: (() => void) | undefined;
    let unsubLog: (() => void) | undefined;
    let unsubExit: (() => void) | undefined;
    let unsubTrayConsole: (() => void) | undefined;

    (async () => {
      try {
        const [cfg, mem, versions, running] = await Promise.all([
          api.getConfig(),
          api.getHostMemory(),
          api.listLocalVersions(),
          api.listRunningGames(),
        ]);
        if (disposed) return;
        setConfig(cfg);
        setHostMemory(mem);
        setLocalVersions(versions);
        setRunningGames(running);
        if (typeof api.takePendingStartupLaunch === 'function') {
          api
            .takePendingStartupLaunch()
            .then((req) => {
              if (!disposed && req?.versionId) {
                launchVersion(req.versionId, req.serverAddress);
              }
            })
            .catch(() => {});
        }
      } catch (e) {
        if (!disposed) {
          pushToast('error', `初始化加载失败: ${formatError(e)}`);
        }
      } finally {
        if (!disposed) {
          setLoading(false);
        }
      }

      if (disposed) return;
      refreshJavas();
      checkAppUpdate(false);

      const u1 = await api.onDownloadProgress((p) => {
        setDownloadTasks((prev) =>
          prev.map((t) =>
            t.taskId === p.taskId
              ? {
                  ...t,
                  stage: p.stage,
                  completedFiles: p.completedFiles,
                  totalFiles: p.totalFiles,
                  downloadedBytes: p.downloadedBytes,
                  totalBytes: p.totalBytes,
                  speedBytesPerSec: p.speedBytesPerSec,
                }
              : t,
          ),
        );
      });
      if (disposed) {
        u1();
        return;
      }
      unsubProgress = u1;

      const u2 = await api.onGameLog((ev) => {
        setGameLogs((prev) => {
          const next = prev.length >= 1500 ? prev.slice(prev.length - 1200) : prev;
          return [...next, ev];
        });
      });
      if (disposed) {
        u2();
        return;
      }
      unsubLog = u2;

      const u3 = await api.onGameExit((ev) => {
        setRunningGames((prev) => prev.filter((r) => r.instanceId !== ev.instanceId));
        setLastExit(ev);
        syncInstanceStatsFromBackend();
        if (ev.crashed) {
          pushToast(
            'error',
            ev.crashReport
              ? `游戏崩溃：${ev.crashReport.title}`
              : `游戏异常退出 (退出码 ${ev.exitCode ?? '未知'})，请查看实时日志`,
          );
          setConsoleDrawerOpen(true);
        } else {
          pushToast('info', '游戏已正常退出');
        }
      });
      if (disposed) {
        u3();
        return;
      }
      unsubExit = u3;

      if (typeof api.onJavaAutoDownload === 'function') {
        const u4 = await api.onJavaAutoDownload((ev) => {
          if (ev.status === 'running') {
            setDownloadTasks((prev) => [
              {
                taskId: ev.taskId,
                label: `自动下载 Java ${ev.majorVersion}`,
                stage: `正在获取 Java ${ev.majorVersion} 运行时...`,
                completedFiles: 0,
                totalFiles: 0,
                downloadedBytes: 0,
                totalBytes: 0,
                speedBytesPerSec: 0,
                status: 'running',
              },
              ...prev.filter((t) => t.taskId !== ev.taskId),
            ]);
            setDownloadDrawerOpen(true);
            pushToast('info', `缺少兼容的 Java ${ev.majorVersion}，正在自动下载...`);
          } else if (ev.status === 'done') {
            setDownloadTasks((prev) =>
              prev.map((t) =>
                t.taskId === ev.taskId
                  ? { ...t, status: 'done', stage: `Java ${ev.majorVersion} 下载完成` }
                  : t,
              ),
            );
            refreshJavas();
            pushToast('success', `Java ${ev.majorVersion} 下载完成，正在启动游戏...`);
          } else {
            const cancelled = ev.status === 'cancelled';
            setDownloadTasks((prev) =>
              prev.map((t) =>
                t.taskId === ev.taskId
                  ? {
                      ...t,
                      status: cancelled ? 'cancelled' : 'error',
                      stage: cancelled ? '已取消' : '下载失败',
                      errorMessage: ev.errorMessage ?? undefined,
                    }
                  : t,
              ),
            );
          }
        });
        if (disposed) {
          u4();
          return;
        }
        unsubJavaAuto = u4;
      }

      if (typeof api.onTrayOpenConsole === 'function') {
        const u5 = await api.onTrayOpenConsole(() => {
          setConsoleDrawerOpen(true);
        });
        if (disposed) {
          u5();
          return;
        }
        unsubTrayConsole = u5;
      }
    })();

    return () => {
      disposed = true;
      unsubProgress?.();
      unsubJavaAuto?.();
      unsubLog?.();
      unsubExit?.();
      unsubTrayConsole?.();
    };
  }, [pushToast, refreshJavas, syncInstanceStatsFromBackend]);

  const updateConfig = useCallback(
    async (next: AppConfig) => {
      configRef.current = next;
      setConfig(next);
      if (!isTauriRuntime()) return;
      if (saveTimerRef.current) {
        clearTimeout(saveTimerRef.current);
      }
      saveTimerRef.current = setTimeout(() => {
        const snapshot = configRef.current;
        saveChainRef.current = saveChainRef.current.then(async () => {
          try {
            await api.saveConfig(snapshot);
          } catch (e) {
            pushToast('error', `保存设置失败: ${formatError(e)}`);
          }
        });
      }, 150);
    },
    [pushToast],
  );

  const replaceConfigLocal = useCallback((next: AppConfig) => {
    configRef.current = next;
    setConfig(next);
  }, []);

  const updateTheme = useCallback(
    async (patch: Partial<ThemeConfig>) => {
      const latest = configRef.current;
      const next: AppConfig = {
        ...latest,
        theme: { ...latest.theme, ...patch },
      };
      await updateConfig(next);
    },
    [updateConfig],
  );

  const pickWallpaper = useCallback(async () => {
    try {
      const file = await api.pickWallpaperImage();
      if (!file) return;
      const updated = await api.importThemeWallpaper(file);
      setConfig(updated);
      pushToast('success', '已更新自定义背景壁纸');
    } catch (e) {
      pushToast('error', formatError(e));
    }
  }, [pushToast]);

  const clearWallpaper = useCallback(async () => {
    try {
      const updated = await api.clearThemeWallpaper();
      setConfig(updated);
      pushToast('info', '已清除自定义壁纸');
    } catch (e) {
      pushToast('error', formatError(e));
    }
  }, [pushToast]);

  const startInstallVersion = useCallback(
    async (params: {
      mcVersion: string;
      customVersionId: string;
      loader: LoaderSelection;
    }) => {
      const taskId = `dl-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
      setDownloadTasks((prev) => [
        {
          taskId,
          label: params.customVersionId,
          stage: '准备安装清单...',
          completedFiles: 0,
          totalFiles: 0,
          downloadedBytes: 0,
          totalBytes: 0,
          speedBytesPerSec: 0,
          status: 'running',
        },
        ...prev,
      ]);
      setDownloadDrawerOpen(true);

      try {
        const installedId = await api.installGameVersion({ taskId, ...params });
        setDownloadTasks((prev) =>
          prev.map((t) =>
            t.taskId === taskId ? { ...t, status: 'done', stage: '安装完成' } : t,
          ),
        );
        pushToast('success', `版本 ${installedId} 安装完成！`);
        await refreshLocalVersions();
        if (isTauriRuntime()) {
          const updatedCfg = await api.setSelectedVersion(installedId);
          replaceConfigLocal(updatedCfg);
        }
      } catch (e) {
        const msg = formatError(e);
        const cancelled = msg.includes('取消');
        setDownloadTasks((prev) =>
          prev.map((t) =>
            t.taskId === taskId
              ? {
                  ...t,
                  status: cancelled ? 'cancelled' : 'error',
                  stage: cancelled ? '已取消' : '安装失败',
                  errorMessage: msg,
                }
              : t,
          ),
        );
        pushToast(cancelled ? 'info' : 'error', msg);
      }
    },
    [pushToast, refreshLocalVersions, replaceConfigLocal],
  );

  const cancelDownload = useCallback(async (taskId: string) => {
    if (!isTauriRuntime()) return;
    await api.cancelDownloadTask(taskId);
  }, []);

  const startDownloadJava = useCallback(
    async (majorVersion: number) => {
      const taskId = `java-${majorVersion}-${Date.now()}`;
      setDownloadTasks((prev) => [
        {
          taskId,
          label: `Java ${majorVersion} 运行时`,
          stage: `准备下载 Java ${majorVersion}...`,
          completedFiles: 0,
          totalFiles: 0,
          downloadedBytes: 0,
          totalBytes: 0,
          speedBytesPerSec: 0,
          status: 'running',
        },
        ...prev,
      ]);
      setDownloadDrawerOpen(true);
      try {
        const installed = await api.downloadJavaRuntime(taskId, majorVersion);
        setDownloadTasks((prev) =>
          prev.map((t) =>
            t.taskId === taskId
              ? { ...t, status: 'done', stage: `Java ${installed.majorVersion} 安装完成` }
              : t,
          ),
        );
        pushToast('success', `Java ${installed.majorVersion} (${installed.fullVersion}) 已就绪`);
        await refreshJavas();
      } catch (e) {
        const msg = formatError(e);
        const cancelled = msg.includes('取消');
        setDownloadTasks((prev) =>
          prev.map((t) =>
            t.taskId === taskId
              ? {
                  ...t,
                  status: cancelled ? 'cancelled' : 'error',
                  stage: cancelled ? '已取消' : '下载失败',
                  errorMessage: msg,
                }
              : t,
          ),
        );
        pushToast(cancelled ? 'info' : 'error', msg);
      }
    },
    [pushToast, refreshJavas],
  );

  const refreshMultiplayerStatus = useCallback(async () => {
    if (!isTauriRuntime() || typeof api.getMultiplayerStatus !== 'function') return;
    try {
      const st = await api.getMultiplayerStatus();
      setMultiplayerStatus(st);
    } catch {
      // Non-fatal background poll error
    }
  }, []);

  // Poll multiplayer status while on the multiplayer page or while in an active session/downloading
  useEffect(() => {
    if (!isTauriRuntime()) return;
    const shouldPoll =
      activeTab === 'multiplayer' ||
      isMultiplayerActive ||
      multiplayerStatus?.phase === 'downloading';
    if (!shouldPoll) return;

    refreshMultiplayerStatus();
    const timer = setInterval(() => {
      refreshMultiplayerStatus();
    }, 1500);
    return () => clearInterval(timer);
  }, [activeTab, isMultiplayerActive, multiplayerStatus?.phase, refreshMultiplayerStatus]);

  // Intercept window close when an active multiplayer room is running
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;

    getCurrentWindow()
      .onCloseRequested((event) => {
        if (mpActiveRef.current && !allowCloseRef.current) {
          event.preventDefault();
          setCloseConfirmOpen(true);
        } else if (configRef.current.minimizeToTray && !allowCloseRef.current) {
          event.preventDefault();
          getCurrentWindow().hide().catch(() => {});
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const confirmForceCloseApp = useCallback(async () => {
    allowCloseRef.current = true;
    setCloseConfirmOpen(false);
    try {
      await api.shutdownMultiplayerCore();
    } catch {
      // Best-effort cleanup before exit
    }
    if (isTauriRuntime()) {
      await getCurrentWindow().destroy();
    }
  }, []);

  const launchVersion = useCallback(
    async (versionId: string, overrideServerAddress?: string | null) => {
      setLastExit(null);
      setGameLogs([]);
      try {
        const res = await api.launchGame(versionId, overrideServerAddress);
        setRunningGames((prev) => [...prev, res.instance]);
        syncInstanceStatsFromBackend();
        if (res.javaWarning) {
          pushToast('info', `Java 兼容提示：${res.javaWarning}`);
        }
        const suffix = overrideServerAddress ? `（直连 ${overrideServerAddress}）` : '';
        pushToast('success', `正在启动 ${versionId}${suffix} (PID ${res.instance.pid})`);
      } catch (e) {
        pushToast('error', formatError(e));
      }
    },
    [pushToast, syncInstanceStatsFromBackend],
  );

  const killRunningGame = useCallback(
    async (instanceId: string) => {
      try {
        await api.killGameInstance(instanceId);
        setRunningGames((prev) => prev.filter((r) => r.instanceId !== instanceId));
        pushToast('info', '已结束游戏进程');
      } catch (e) {
        pushToast('error', formatError(e));
      }
    },
    [pushToast],
  );

  const clearGameLogs = useCallback(() => {
    setGameLogs([]);
    setLastExit(null);
  }, []);

  const openContentManager = useCallback((versionId: string | null) => {
    setContentManagerVersionId(versionId);
    if (versionId) {
      setActiveTab('instances');
    }
  }, []);

  const analyzeLatestCrash = useCallback(
    async (versionId: string) => {
      try {
        const analysis = await api.analyzeLatestCrash(versionId);
        if (!analysis) {
          pushToast('info', `版本 ${versionId} 暂无可分析的崩溃报告或日志`);
          return;
        }
        setLastExit({
          instanceId: 'manual-check',
          exitCode: null,
          crashed: true,
          crashReport: analysis,
        });
        pushToast('info', `已完成崩溃分析：${analysis.title}`);
      } catch (e) {
        pushToast('error', formatError(e));
      }
    },
    [pushToast],
  );

  const startImportModpack = useCallback(
    async (params: {
      archivePath: string;
      customVersionId: string;
    }): Promise<ModpackImportResult | null> => {
      const taskId = `mp-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
      setDownloadTasks((prev) => [
        {
          taskId,
          label: `整合包: ${params.customVersionId}`,
          stage: '准备导入整合包...',
          completedFiles: 0,
          totalFiles: 0,
          downloadedBytes: 0,
          totalBytes: 0,
          speedBytesPerSec: 0,
          status: 'running',
        },
        ...prev,
      ]);
      setDownloadDrawerOpen(true);
      try {
        const res = await api.importModpack({ taskId, ...params });
        setDownloadTasks((prev) =>
          prev.map((t) =>
            t.taskId === taskId ? { ...t, status: 'done', stage: '整合包导入完成' } : t,
          ),
        );
        pushToast('success', `整合包 ${res.versionId} 导入完成（共 ${res.installedFiles} 个文件）`);
        await refreshLocalVersions();
        if (isTauriRuntime()) {
          const updatedCfg = await api.setSelectedVersion(res.versionId);
          replaceConfigLocal(updatedCfg);
        }
        return res;
      } catch (e) {
        const msg = formatError(e);
        const cancelled = msg.includes('取消');
        setDownloadTasks((prev) =>
          prev.map((t) =>
            t.taskId === taskId
              ? {
                  ...t,
                  status: cancelled ? 'cancelled' : 'error',
                  stage: cancelled ? '已取消并回滚' : '导入失败',
                  errorMessage: msg,
                }
              : t,
          ),
        );
        pushToast(cancelled ? 'info' : 'error', msg);
        return null;
      }
    },
    [pushToast, refreshLocalVersions, replaceConfigLocal],
  );

  const startInstallRemoteModpack = useCallback(
    async (params: {
      customVersionId: string;
      downloadUrl: string;
      fileName: string;
      sha512?: string | null;
      sha1?: string | null;
      fileSize?: number | null;
    }): Promise<ModpackImportResult | null> => {
      const taskId = `modpack-remote-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
      setDownloadTasks((prev) => [
        {
          taskId,
          label: `安装整合包 ${params.customVersionId}`,
          stage: '准备下载整合包...',
          completedFiles: 0,
          totalFiles: 0,
          downloadedBytes: 0,
          totalBytes: 0,
          speedBytesPerSec: 0,
          status: 'running',
        },
        ...prev,
      ]);
      setDownloadDrawerOpen(true);

      try {
        const res = await api.installRemoteModpack({ taskId, ...params });
        setDownloadTasks((prev) =>
          prev.map((t) =>
            t.taskId === taskId
              ? { ...t, status: 'done', stage: `已安装 ${res.installedFiles} 个文件` }
              : t,
          ),
        );
        pushToast('success', `整合包 ${res.versionId} 安装完成`);
        await refreshLocalVersions();
        if (isTauriRuntime()) {
          const updatedCfg = await api.setSelectedVersion(res.versionId);
          replaceConfigLocal(updatedCfg);
        }
        return res;
      } catch (e) {
        const msg = formatError(e);
        const cancelled = msg.includes('取消');
        setDownloadTasks((prev) =>
          prev.map((t) =>
            t.taskId === taskId
              ? {
                  ...t,
                  status: cancelled ? 'cancelled' : 'error',
                  stage: cancelled ? '已取消' : '安装失败',
                  errorMessage: msg,
                }
              : t,
          ),
        );
        pushToast(cancelled ? 'info' : 'error', msg);
        return null;
      }
    },
    [pushToast, refreshLocalVersions, replaceConfigLocal],
  );

  return (
    <AppStoreContext.Provider
      value={{
        config,
        loading,
        activeTab,
        setActiveTab,
        settingsTab,
        setSettingsTab,
        hostMemory,
        javas,
        scanningJava,
        localVersions,
        downloadTasks,
        downloadDrawerOpen,
        setDownloadDrawerOpen,
        consoleDrawerOpen,
        setConsoleDrawerOpen,
        runningGames,
        gameLogs,
        lastExit,
        clearGameLogs,
        contentManagerVersionId,
        openContentManager,
        analyzeLatestCrash,
        startImportModpack,
        startInstallRemoteModpack,
        toasts,
        pushToast,
        updateConfig,
        replaceConfigLocal,
        updateTheme,
        pickWallpaper,
        clearWallpaper,
        refreshJavas,
        refreshLocalVersions,
        startInstallVersion,
        cancelDownload,
        startDownloadJava,
        launchVersion,
        killRunningGame,
        multiplayerStatus,
        setMultiplayerStatus,
        refreshMultiplayerStatus,
        isMultiplayerActive,
        closeConfirmOpen,
        setCloseConfirmOpen,
        confirmForceCloseApp,
        appUpdate,
        checkingUpdate,
        updateModalOpen,
        setUpdateModalOpen,
        checkAppUpdate,
        installAppUpdate,
      }}
    >
      {children}
    </AppStoreContext.Provider>
  );
}

export function useAppStore(): AppStoreValue {
  const ctx = useContext(AppStoreContext);
  if (!ctx) throw new Error('useAppStore must be used inside AppProvider');
  return ctx;
}

import {
  AlertTriangle,
  Clock,
  Cpu,
  Download,
  DownloadCloud,
  FolderOpen,
  HardDrive,
  Layers,
  Package,
  Play,
  Radio,
  Square,
  Terminal,
  UserCircle2,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import { api, isTauriRuntime } from '../api/tauri';
import { SavedServersCard } from '../components/SavedServersCard';
import { SkinViewer3D } from '../components/SkinViewer3D';
import { useAppStore } from '../store/appStore';
import type { JavaMatchResult } from '../types/launcher';
import { formatLastPlayed, formatPlaytime } from '../utils/playtime';

export function HomePage() {
  const {
    config,
    updateConfig,
    localVersions,
    javas,
    hostMemory,
    runningGames,
    launchVersion,
    killRunningGame,
    startDownloadJava,
    openContentManager,
    isMultiplayerActive,
    setActiveTab,
    setSettingsTab,
    setConsoleDrawerOpen,
  } = useAppStore();

  const activeAccount = config.accounts.find((a) => a.id === config.activeAccountId);
  const selectedVersionId =
    config.selectedVersion && localVersions.some((v) => v.id === config.selectedVersion)
      ? config.selectedVersion
      : localVersions[0]?.id ?? '';
  const selectedVersion = localVersions.find((v) => v.id === selectedVersionId);
  const selectedStats = selectedVersion ? config.instanceStats?.[selectedVersion.id] : undefined;
  const [javaMatch, setJavaMatch] = useState<JavaMatchResult | null>(null);

  useEffect(() => {
    if (!selectedVersionId || !isTauriRuntime()) {
      setJavaMatch(null);
      return;
    }
    let cancelled = false;
    api
      .matchJavaForVersion(selectedVersionId)
      .then((res) => {
        if (!cancelled) setJavaMatch(res);
      })
      .catch(() => {
        if (!cancelled) setJavaMatch(null);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedVersionId, javas, config.java, config.instanceOverrides]);

  const effectiveMaxMem = config.memory.autoAllocate
    ? hostMemory.recommendedMaxMb
    : config.memory.maxMb;

  const effectiveIsolation = (() => {
    if (!selectedVersion) return config.versionIsolation;
    const mode = config.instanceOverrides[selectedVersion.id]?.isolation ?? 'inherit';
    if (mode === 'isolated') return true;
    if (mode === 'shared') return false;
    return config.versionIsolation;
  })();

  const effectiveGameDir =
    selectedVersion && effectiveIsolation
      ? `${config.minecraftDir}\\versions\\${selectedVersion.id}`
      : config.minecraftDir;

  const canLaunch = Boolean(activeAccount && selectedVersionId);

  return (
    <div className="stagger-children flex min-h-full flex-col gap-5 pb-4">
      {/* Hero Instance Card + Quick Actions */}
      <section className="glass-card relative overflow-hidden rounded-3xl p-7">
        <div
          className="pointer-events-none absolute -right-16 -top-16 h-56 w-56 rounded-full opacity-25 blur-3xl"
          style={{ background: 'var(--accent)' }}
        />
        <div className="relative z-10 flex flex-col gap-5">
          <div className="flex items-center justify-between gap-5">
            <div className="flex min-w-0 flex-1 flex-col gap-2">
              <div className="flex flex-wrap items-center gap-2.5">
                <h1 className="text-3xl font-extrabold tracking-tight">
                  {selectedVersion ? selectedVersion.id : 'Minecraft 启动台'}
                </h1>
                {selectedVersion && (
                  <span className="rounded-lg bg-[var(--accent-soft)] px-2.5 py-0.5 text-xs font-semibold uppercase text-[var(--accent)]">
                    {selectedVersion.loaderKind}
                  </span>
                )}
              </div>
              <p className="text-sm text-[var(--text-secondary)]">
                {selectedVersion
                  ? `MC ${selectedVersion.mcVersion} · 需 Java ${selectedVersion.requiredJavaMajor} · ${
                      effectiveIsolation ? '独立隔离目录' : '共享游戏目录'
                    }`
                  : '尚未安装本地版本，可在「版本下载」获取或前往「版本管理」导入整合包。'}
              </p>
              {selectedStats && (selectedStats.launchCount > 0 || selectedStats.totalPlaySeconds > 0) && (
                <div className="mt-0.5 flex flex-wrap items-center gap-2 text-xs text-[var(--text-secondary)]">
                  <span className="inline-flex items-center gap-1 rounded-md bg-white/5 px-2 py-0.5">
                    <Clock className="h-3 w-3 text-[var(--accent)]" />
                    累计游玩 {formatPlaytime(selectedStats.totalPlaySeconds)}
                  </span>
                  <span>最近游玩 {formatLastPlayed(selectedStats.lastPlayedAt)}</span>
                  <span>· 启动 {selectedStats.launchCount} 次</span>
                </div>
              )}
            </div>

            {activeAccount && (
              <div className="hidden shrink-0 items-center justify-center md:flex">
                <SkinViewer3D account={activeAccount} width={128} height={164} compact />
              </div>
            )}
          </div>

          {/* 4-Item Quick Actions */}
          <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
            <button
              type="button"
              disabled={!selectedVersion}
              onClick={() => selectedVersion && openContentManager(selectedVersion.id)}
              className="glass-elevated glass-interactive group flex items-center gap-2.5 rounded-2xl px-3.5 py-2.5 text-left text-xs font-semibold disabled:cursor-not-allowed disabled:opacity-45"
            >
              <Package className="h-4 w-4 shrink-0 text-[var(--accent)] transition-transform duration-200 group-hover:scale-110" />
              <span className="truncate">Mod 与光影</span>
            </button>

            <button
              type="button"
              onClick={() => api.openPathInExplorer(effectiveGameDir)}
              className="glass-elevated glass-interactive group flex items-center gap-2.5 rounded-2xl px-3.5 py-2.5 text-left text-xs font-semibold"
            >
              <FolderOpen className="h-4 w-4 shrink-0 text-[var(--accent)] transition-transform duration-200 group-hover:scale-110" />
              <span className="truncate">打开游戏目录</span>
            </button>

            <button
              type="button"
              onClick={() => setActiveTab('multiplayer')}
              className="glass-elevated glass-interactive group flex items-center gap-2.5 rounded-2xl px-3.5 py-2.5 text-left text-xs font-semibold"
            >
              <Radio className="h-4 w-4 shrink-0 text-[var(--accent)] transition-transform duration-200 group-hover:scale-110" />
              <span className="flex-1 truncate">多人联机</span>
              {isMultiplayerActive && (
                <span className="h-2 w-2 shrink-0 animate-pulse rounded-full bg-emerald-400" />
              )}
            </button>

            <button
              type="button"
              onClick={() => setActiveTab('download')}
              className="glass-elevated glass-interactive group flex items-center gap-2.5 rounded-2xl px-3.5 py-2.5 text-left text-xs font-semibold"
            >
              <DownloadCloud className="h-4 w-4 shrink-0 text-[var(--accent)] transition-transform duration-200 group-hover:scale-110" />
              <span className="truncate">版本下载</span>
            </button>
          </div>
        </div>
      </section>

      {/* Interactive Environment Summary Strip */}
      <section className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <button
          type="button"
          onClick={() => {
            setSettingsTab?.('java');
            setActiveTab('settings');
          }}
          className="glass-card glass-interactive group flex items-center gap-3 rounded-2xl p-4 text-left"
        >
          <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)] transition-transform duration-200 group-hover:scale-110">
            <Cpu className="h-4 w-4" />
          </div>
          <div className="min-w-0">
            <div className="text-[11px] text-[var(--text-secondary)]">本机 Java 环境</div>
            <div className="truncate text-xs font-semibold">
              {javas.length > 0 ? `已检测到 ${javas.length} 个运行时` : '未检测到（点此配置）'}
            </div>
          </div>
        </button>

        <button
          type="button"
          onClick={() => {
            setSettingsTab?.('java');
            setActiveTab('settings');
          }}
          className="glass-card glass-interactive group flex items-center gap-3 rounded-2xl p-4 text-left"
        >
          <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)] transition-transform duration-200 group-hover:scale-110">
            <HardDrive className="h-4 w-4" />
          </div>
          <div className="min-w-0">
            <div className="text-[11px] text-[var(--text-secondary)]">最大分配内存</div>
            <div className="truncate text-xs font-semibold">
              {config.memory.autoAllocate ? '自动安全分配' : '手动上限'} · {effectiveMaxMem} MB
            </div>
          </div>
        </button>

        <button
          type="button"
          onClick={() => setActiveTab('instances')}
          className="glass-card glass-interactive group flex items-center gap-3 rounded-2xl p-4 text-left"
        >
          <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)] transition-transform duration-200 group-hover:scale-110">
            <Layers className="h-4 w-4" />
          </div>
          <div className="min-w-0">
            <div className="text-[11px] text-[var(--text-secondary)]">版本隔离策略</div>
            <div className="truncate text-xs font-semibold">
              {effectiveIsolation ? '独立隔离（推荐）' : '共享 .minecraft 目录'}
            </div>
          </div>
        </button>
      </section>

      {/* Saved Servers Card */}
      <SavedServersCard selectedVersionId={selectedVersionId} />

      {/* Java Compatibility Warning */}
      {javaMatch?.warning && (
        <section className="glass-card flex flex-wrap items-center justify-between gap-3 rounded-2xl border-amber-500/40 bg-amber-500/10 px-5 py-3 text-xs text-amber-200">
          <div className="flex items-center gap-2.5">
            <AlertTriangle className="h-4 w-4 shrink-0 text-amber-400" />
            <span>{javaMatch.warning}</span>
          </div>
          {javaMatch.requiredMajor > 0 && (
            <button
              type="button"
              onClick={() => startDownloadJava(javaMatch.requiredMajor)}
              className="btn-accent flex shrink-0 items-center gap-1.5 rounded-xl px-3.5 py-1.5 text-xs font-semibold"
            >
              <Download className="h-3.5 w-3.5" />
              <span>一键下载 Java {javaMatch.requiredMajor}</span>
            </button>
          )}
        </section>
      )}

      {/* Running Instances Bar */}
      {runningGames.length > 0 && (
        <section className="glass-card flex flex-wrap items-center justify-between gap-3 rounded-2xl border-emerald-500/40 bg-emerald-500/10 px-5 py-3.5">
          <div className="flex items-center gap-3 text-sm">
            <span className="h-2.5 w-2.5 animate-pulse rounded-full bg-emerald-400" />
            <span className="font-semibold">
              正在运行：{runningGames.map((r) => `${r.versionId} (PID ${r.pid})`).join('、')}
            </span>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setConsoleDrawerOpen(true)}
              className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-1.5 text-xs font-medium hover:bg-white/10"
            >
              <Terminal className="h-3.5 w-3.5" />
              查看实时日志
            </button>
            <button
              type="button"
              onClick={() => killRunningGame(runningGames[0].instanceId)}
              className="flex items-center gap-1.5 rounded-xl bg-rose-500/20 px-3 py-1.5 text-xs font-semibold text-rose-300 hover:bg-rose-500/30"
            >
              <Square className="h-3 w-3 fill-current" />
              结束进程
            </button>
          </div>
        </section>
      )}

      {/* Focused Bottom Launch Dock */}
      <section className="glass-card mt-auto flex flex-col gap-4 rounded-3xl p-5 md:flex-row md:items-center md:justify-between">
        <div className="flex min-w-0 flex-1 flex-col gap-2.5 sm:flex-row sm:items-center">
          <div className="glass-elevated flex min-w-0 flex-1 flex-col justify-center rounded-2xl px-4 py-2.5">
            <span className="text-[11px] text-[var(--text-secondary)]">当前启动版本</span>
            {localVersions.length === 0 ? (
              <button
                type="button"
                onClick={() => setActiveTab('download')}
                className="mt-0.5 flex items-center gap-1 text-left text-sm font-bold text-[var(--accent)] hover:underline"
              >
                <DownloadCloud className="h-4 w-4" />
                暂无版本，点击下载
              </button>
            ) : (
              <select
                aria-label="选择启动版本"
                value={selectedVersionId}
                onChange={(e) => updateConfig({ ...config, selectedVersion: e.target.value })}
                className="mt-0.5 bg-transparent text-sm font-bold outline-none"
              >
                {localVersions.map((v) => (
                  <option
                    key={v.id}
                    value={v.id}
                    className="bg-[rgb(var(--surface-elevated-rgb))] text-[var(--text-primary)]"
                  >
                    {v.id} ({v.loaderKind})
                  </option>
                ))}
              </select>
            )}
          </div>

          <button
            type="button"
            onClick={() => setActiveTab('accounts')}
            className={`flex shrink-0 items-center gap-2 rounded-2xl border px-3.5 py-2.5 text-xs font-medium transition ${
              activeAccount
                ? 'border-[var(--border-subtle)] bg-black/10 text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]'
                : 'border-amber-500/40 bg-amber-500/10 text-amber-200 hover:bg-amber-500/20'
            }`}
          >
            <UserCircle2 className="h-4 w-4 text-[var(--accent)]" />
            <span>{activeAccount ? `账号：${activeAccount.username}` : '未登录账号，点此添加'}</span>
          </button>
        </div>

        <button
          type="button"
          disabled={!canLaunch}
          onClick={() => selectedVersion && launchVersion(selectedVersion.id)}
          className="btn-accent btn-launch flex h-14 min-w-[200px] items-center justify-center gap-2.5 rounded-2xl px-8 text-base font-bold tracking-wide"
        >
          <Play className="h-5 w-5 fill-current" />
          <span>启动 Minecraft</span>
        </button>
      </section>
    </div>
  );
}

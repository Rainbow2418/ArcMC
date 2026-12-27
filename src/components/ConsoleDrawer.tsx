import {
  AlertTriangle,
  Copy,
  FileSearch,
  FolderOpen,
  Square,
  Stethoscope,
  Terminal,
  Trash2,
  X,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../api/tauri';
import { useAppStore } from '../store/appStore';

export function ConsoleDrawer() {
  const {
    config,
    consoleDrawerOpen,
    setConsoleDrawerOpen,
    setActiveTab,
    setSettingsTab,
    openContentManager,
    analyzeLatestCrash,
    gameLogs,
    runningGames,
    lastExit,
    clearGameLogs,
    killRunningGame,
    pushToast,
  } = useAppStore();

  const [filterText, setFilterText] = useState('');
  const [autoScroll, setAutoScroll] = useState(true);
  const endRef = useRef<HTMLDivElement>(null);

  const visibleLogs = useMemo(() => {
    const q = filterText.trim().toLowerCase();
    if (!q) return gameLogs;
    return gameLogs.filter((l) => l.line.toLowerCase().includes(q));
  }, [gameLogs, filterText]);

  useEffect(() => {
    if (autoScroll && consoleDrawerOpen) {
      endRef.current?.scrollIntoView?.({ behavior: 'auto' });
    }
  }, [visibleLogs.length, autoScroll, consoleDrawerOpen]);

  useEffect(() => {
    if (!consoleDrawerOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setConsoleDrawerOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [consoleDrawerOpen, setConsoleDrawerOpen]);

  const lineColor = (stream: string, line: string) => {
    const upper = line.toUpperCase();
    if (stream === 'stderr' || upper.includes('ERROR') || upper.includes('EXCEPTION')) {
      return 'text-rose-400';
    }
    if (upper.includes('WARN')) {
      return 'text-amber-300';
    }
    return 'text-slate-200';
  };

  const handleCopyAll = () => {
    const text = gameLogs.map((l) => `[${l.timestamp}] [${l.stream}] ${l.line}`).join('\n');
    navigator.clipboard?.writeText(text);
    pushToast('info', '已复制全部日志到剪贴板');
  };

  const handleQuickAction = (action: string) => {
    if (action === 'open_settings_java' || action === 'open_settings_memory') {
      setSettingsTab?.('java');
      setActiveTab('settings');
      setConsoleDrawerOpen(false);
    } else if (action === 'open_mods') {
      if (config.selectedVersion) {
        openContentManager(config.selectedVersion);
      } else {
        setActiveTab('instances');
      }
      setConsoleDrawerOpen(false);
    }
  };

  const quickActionLabel = (action?: string | null) => {
    if (action === 'open_settings_java') return '前往切换 Java';
    if (action === 'open_settings_memory') return '前往调整内存';
    if (action === 'open_mods') return '管理该版本 Mod';
    return null;
  };

  const crashReport = lastExit?.crashReport;

  return (
    <div
      hidden={!consoleDrawerOpen}
      onClick={(e) => {
        if (e.target === e.currentTarget) setConsoleDrawerOpen(false);
      }}
      className="drawer-backdrop fixed inset-0 z-40 bg-black/45 backdrop-blur-xs"
    >
      <div className="glass-panel drawer-panel flex h-full w-full max-w-2xl flex-col border-y-0 border-r-0 p-5 shadow-2xl">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-3">
          <div className="flex items-center gap-2 text-sm font-bold">
            <Terminal className="h-4 w-4 text-[var(--accent)]" />
            <span>实时游戏日志控制台</span>
          </div>
          <div className="flex items-center gap-1.5">
            {config.selectedVersion && (
              <button
                type="button"
                onClick={() => analyzeLatestCrash(config.selectedVersion!)}
                className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-xs hover:border-[var(--accent)]"
              >
                <FileSearch className="h-3 w-3" />
                分析最近崩溃
              </button>
            )}
            {runningGames.length > 0 && (
              <button
                type="button"
                onClick={() => killRunningGame(runningGames[0].instanceId)}
                className="flex items-center gap-1 rounded-lg bg-rose-500/20 px-2.5 py-1 text-xs font-semibold text-rose-300 hover:bg-rose-500/30"
              >
                <Square className="h-3 w-3 fill-current" />
                强杀进程
              </button>
            )}
            <button
              type="button"
              onClick={handleCopyAll}
              className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-xs hover:bg-white/10"
            >
              <Copy className="h-3 w-3" />
              复制
            </button>
            <button
              type="button"
              onClick={clearGameLogs}
              className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-xs hover:bg-white/10"
            >
              <Trash2 className="h-3 w-3" />
              清空
            </button>
            <button
              type="button"
              aria-label="关闭日志面板"
              onClick={() => setConsoleDrawerOpen(false)}
              className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {lastExit?.crashed && !crashReport && (
          <div className="mt-3 flex items-center gap-2 rounded-xl border border-rose-500/40 bg-rose-500/15 px-3.5 py-2.5 text-xs text-rose-200">
            <AlertTriangle className="h-4 w-4 shrink-0 text-rose-400" />
            <span>
              检测到游戏崩溃退出（退出码 {lastExit.exitCode ?? '未知'}），请检查下方红色错误堆栈或检查 Java 版本与 Mod 兼容性。
            </span>
          </div>
        )}

        {crashReport && (
          <div className="mt-3 flex flex-col gap-2.5 rounded-xl border border-rose-500/40 bg-rose-500/12 p-3.5 text-xs">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 font-bold text-rose-300">
                <Stethoscope className="h-4 w-4 shrink-0" />
                <span>智能崩溃诊断：{crashReport.title}</span>
              </div>
              <div className="flex items-center gap-1.5">
                {crashReport.quickAction && quickActionLabel(crashReport.quickAction) && (
                  <button
                    type="button"
                    onClick={() => handleQuickAction(crashReport.quickAction!)}
                    className="btn-accent rounded-lg px-2.5 py-1 text-[11px] font-semibold"
                  >
                    {quickActionLabel(crashReport.quickAction)}
                  </button>
                )}
                {crashReport.reportPath && (
                  <button
                    type="button"
                    onClick={() => api.openPathInExplorer(crashReport.reportPath!)}
                    className="flex items-center gap-1 rounded-lg border border-rose-400/40 px-2.5 py-1 text-[11px] text-rose-200 hover:bg-rose-500/20"
                  >
                    <FolderOpen className="h-3 w-3" />
                    打开崩溃报告
                  </button>
                )}
              </div>
            </div>

            <p className="leading-relaxed text-[var(--text-primary)]">{crashReport.summary}</p>

            {crashReport.suggestions.length > 0 && (
              <ul className="list-disc space-y-1 pl-4 text-[11px] text-[var(--text-secondary)]">
                {crashReport.suggestions.map((s, i) => (
                  <li key={i}>{s}</li>
                ))}
              </ul>
            )}

            {crashReport.evidence.length > 0 && (
              <div className="selectable max-h-24 overflow-y-auto rounded-lg bg-black/40 p-2 font-mono text-[10px] text-rose-300">
                {crashReport.evidence.map((line, i) => (
                  <div key={i} className="truncate">
                    {line}
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        <div className="mt-3 flex items-center gap-3">
          <input
            type="search"
            placeholder="过滤日志关键词（如 ERROR / Exception / Mod名）..."
            value={filterText}
            onChange={(e) => setFilterText(e.target.value)}
            className="selectable flex-1 rounded-xl border border-[var(--border-subtle)] bg-black/25 px-3 py-1.5 text-xs outline-none focus:border-[var(--accent)]"
          />
          <label className="flex cursor-pointer items-center gap-1.5 text-xs text-[var(--text-secondary)]">
            <input
              type="checkbox"
              checked={autoScroll}
              onChange={(e) => setAutoScroll(e.target.checked)}
            />
            自动滚动
          </label>
        </div>

        <div className="selectable scroller mt-3 flex-1 overflow-y-auto rounded-xl bg-[#070b12] p-3 font-mono text-[11px] leading-relaxed">
          {visibleLogs.length === 0 ? (
            <div className="flex h-full items-center justify-center text-slate-500">
              启动 Minecraft 后将在此实时显示 stdout / stderr 日志
            </div>
          ) : (
            visibleLogs.map((l, idx) => (
              <div key={idx} className={`break-all ${lineColor(l.stream, l.line)}`}>
                <span className="mr-2 text-slate-500">[{l.timestamp}]</span>
                {l.line}
              </div>
            ))
          )}
          <div ref={endRef} />
        </div>
      </div>
    </div>
  );
}

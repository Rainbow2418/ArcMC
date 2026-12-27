import { AlertTriangle, Copy, Square, Terminal, Trash2, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useAppStore } from '../store/appStore';

export function ConsoleDrawer() {
  const {
    consoleDrawerOpen,
    setConsoleDrawerOpen,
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
      endRef.current?.scrollIntoView({ behavior: 'auto' });
    }
  }, [visibleLogs.length, autoScroll, consoleDrawerOpen]);

  if (!consoleDrawerOpen) return null;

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

  return (
    <div className="fixed inset-0 z-40 flex justify-end bg-black/45 backdrop-blur-xs">
      <div className="glass-panel flex h-full w-full max-w-2xl flex-col border-y-0 border-r-0 p-5 shadow-2xl">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-3">
          <div className="flex items-center gap-2 text-sm font-bold">
            <Terminal className="h-4 w-4 text-[var(--accent)]" />
            <span>实时游戏日志控制台</span>
          </div>
          <div className="flex items-center gap-1.5">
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

        {lastExit?.crashed && (
          <div className="mt-3 flex items-center gap-2 rounded-xl border border-rose-500/40 bg-rose-500/15 px-3.5 py-2.5 text-xs text-rose-200">
            <AlertTriangle className="h-4 w-4 shrink-0 text-rose-400" />
            <span>
              检测到游戏崩溃退出（退出码 {lastExit.exitCode ?? '未知'}），请检查下方红色错误堆栈或检查 Java 版本与 Mod 兼容性。
            </span>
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

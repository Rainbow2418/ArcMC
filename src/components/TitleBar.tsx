import { getCurrentWindow } from '@tauri-apps/api/window';
import { ArrowUpCircle, Download, Minus, Square, Terminal, X } from 'lucide-react';
import { isTauriRuntime } from '../api/tauri';
import { useAppStore } from '../store/appStore';

export function TitleBar() {
  const {
    downloadTasks,
    setDownloadDrawerOpen,
    runningGames,
    setConsoleDrawerOpen,
    lastExit,
    isMultiplayerActive,
    setCloseConfirmOpen,
    appUpdate,
    setUpdateModalOpen,
  } = useAppStore();

  const activeDownloads = downloadTasks.filter((t) => t.status === 'running').length;

  const handleMinimize = async () => {
    if (isTauriRuntime()) await getCurrentWindow().minimize();
  };
  const handleToggleMaximize = async () => {
    if (isTauriRuntime()) await getCurrentWindow().toggleMaximize();
  };
  const handleClose = async () => {
    if (isMultiplayerActive) {
      setCloseConfirmOpen(true);
      return;
    }
    if (isTauriRuntime()) await getCurrentWindow().close();
  };

  return (
    <header
      data-tauri-drag-region
      className="glass-panel relative z-20 flex h-11 shrink-0 items-center justify-between border-x-0 border-t-0 px-4"
    >
      <div data-tauri-drag-region className="flex items-center gap-2.5">
        <div
          className="flex h-6 w-6 items-center justify-center rounded-md text-white shadow-sm"
          style={{ background: 'var(--accent)' }}
        >
          <svg
            aria-hidden="true"
            viewBox="0 0 24 24"
            fill="none"
            className="h-3.5 w-3.5"
            stroke="currentColor"
            strokeWidth="2.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <path d="M4 17a8 8 0 0 1 16 0" />
            <path d="M8.5 17a3.5 3.5 0 0 1 7 0" opacity="0.7" />
          </svg>
        </div>
        <span className="text-sm font-semibold tracking-wide">ArcMC</span>
      </div>

      <div className="flex items-center gap-1.5">
        {appUpdate?.hasUpdate && (
          <button
            type="button"
            onClick={() => setUpdateModalOpen(true)}
            className="flex items-center gap-1 rounded-lg bg-[var(--accent-soft)] px-2.5 py-1 text-xs font-semibold text-[var(--accent)] transition hover:opacity-90"
            title={`发现新版本 v${appUpdate.latestVersion}`}
          >
            <ArrowUpCircle className="h-3.5 w-3.5" />
            <span>新版 v{appUpdate.latestVersion}</span>
          </button>
        )}

        <button
          type="button"
          onClick={() => setDownloadDrawerOpen(true)}
          className="relative flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs font-medium text-[var(--text-secondary)] transition hover:bg-white/10 hover:text-[var(--text-primary)]"
          title="下载任务队列"
        >
          <Download className="h-3.5 w-3.5" />
          <span>下载队列</span>
          {activeDownloads > 0 && (
            <span
              className="flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[10px] font-bold text-white"
              style={{ background: 'var(--accent)' }}
            >
              {activeDownloads}
            </span>
          )}
        </button>

        <button
          type="button"
          onClick={() => setConsoleDrawerOpen(true)}
          className="relative flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs font-medium text-[var(--text-secondary)] transition hover:bg-white/10 hover:text-[var(--text-primary)]"
          title="实时游戏日志"
        >
          <Terminal className="h-3.5 w-3.5" />
          <span>日志</span>
          {runningGames.length > 0 && (
            <span className="h-2 w-2 rounded-full bg-emerald-400" />
          )}
          {lastExit?.crashed && runningGames.length === 0 && (
            <span className="h-2 w-2 rounded-full bg-rose-500" />
          )}
        </button>

        <div className="mx-1 h-4 w-px bg-[var(--border-subtle)]" />

        <button
          type="button"
          onClick={handleMinimize}
          aria-label="最小化"
          className="flex h-7 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] transition hover:bg-white/10 hover:text-[var(--text-primary)]"
        >
          <Minus className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={handleToggleMaximize}
          aria-label="最大化"
          className="flex h-7 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] transition hover:bg-white/10 hover:text-[var(--text-primary)]"
        >
          <Square className="h-3 w-3" />
        </button>
        <button
          type="button"
          onClick={handleClose}
          aria-label="关闭"
          className="flex h-7 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] transition hover:bg-rose-500 hover:text-white"
        >
          <X className="h-4 w-4" />
        </button>
      </div>
    </header>
  );
}

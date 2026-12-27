import { CheckCircle2, Download, Loader2, X, XCircle } from 'lucide-react';
import { useEffect } from 'react';
import { useAppStore } from '../store/appStore';

function formatSpeed(bps: number): string {
  if (bps <= 0) return '0 KB/s';
  if (bps < 1024 * 1024) return `${(bps / 1024).toFixed(0)} KB/s`;
  return `${(bps / (1024 * 1024)).toFixed(2)} MB/s`;
}

export function DownloadDrawer() {
  const { downloadDrawerOpen, setDownloadDrawerOpen, downloadTasks, cancelDownload } =
    useAppStore();

  useEffect(() => {
    if (!downloadDrawerOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setDownloadDrawerOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [downloadDrawerOpen, setDownloadDrawerOpen]);

  return (
    <div
      hidden={!downloadDrawerOpen}
      onClick={(e) => {
        if (e.target === e.currentTarget) setDownloadDrawerOpen(false);
      }}
      className="drawer-backdrop fixed inset-0 z-40 bg-black/40 backdrop-blur-xs"
    >
      <div className="glass-panel drawer-panel flex h-full w-full max-w-md flex-col border-y-0 border-r-0 p-5 shadow-2xl">
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] pb-3">
          <div className="flex items-center gap-2 text-sm font-bold">
            <Download className="h-4 w-4 text-[var(--accent)]" />
            <span>下载与安装队列</span>
          </div>
          <button
            type="button"
            aria-label="关闭下载队列"
            onClick={() => setDownloadDrawerOpen(false)}
            className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="scroller mt-4 flex flex-1 flex-col gap-3 overflow-y-auto">
          {downloadTasks.length === 0 ? (
            <div className="flex flex-1 items-center justify-center text-xs text-[var(--text-secondary)]">
              当前没有下载任务
            </div>
          ) : (
            downloadTasks.map((t) => {
              const pct =
                t.totalFiles > 0
                  ? Math.min(100, Math.round((t.completedFiles / t.totalFiles) * 100))
                  : t.status === 'done'
                    ? 100
                    : 0;

              return (
                <div
                  key={t.taskId}
                  className="glass-elevated flex flex-col gap-2 rounded-xl p-3.5 text-xs"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="truncate font-semibold">{t.label}</span>
                    {t.status === 'running' && (
                      <button
                        type="button"
                        onClick={() => cancelDownload(t.taskId)}
                        className="rounded-md px-2 py-0.5 text-[11px] text-rose-400 hover:bg-rose-500/20"
                      >
                        取消
                      </button>
                    )}
                    {t.status === 'done' && (
                      <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" />
                    )}
                    {(t.status === 'error' || t.status === 'cancelled') && (
                      <XCircle className="h-4 w-4 shrink-0 text-rose-400" />
                    )}
                  </div>

                  <div className="flex items-center justify-between text-[11px] text-[var(--text-secondary)]">
                    <span className="flex items-center gap-1.5">
                      {t.status === 'running' && (
                        <Loader2 className="h-3 w-3 animate-spin text-[var(--accent)]" />
                      )}
                      {t.stage}
                    </span>
                    <span className="font-mono">
                      {t.totalFiles > 0 ? `${t.completedFiles}/${t.totalFiles}` : ''}{' '}
                      {t.status === 'running' ? `· ${formatSpeed(t.speedBytesPerSec)}` : ''}
                    </span>
                  </div>

                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                    <div
                      className={`relative h-full overflow-hidden rounded-full transition-[width] duration-300 ease-out ${
                        t.status === 'running' ? 'progress-bar-running' : ''
                      }`}
                      style={{
                        width: `${pct}%`,
                        background:
                          t.status === 'error'
                            ? '#f43f5e'
                            : t.status === 'done'
                              ? '#10b981'
                              : 'var(--accent)',
                      }}
                    />
                  </div>

                  {t.errorMessage && (
                    <div className="selectable rounded-lg bg-rose-500/10 p-2 text-[11px] text-rose-300">
                      {t.errorMessage}
                    </div>
                  )}
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}

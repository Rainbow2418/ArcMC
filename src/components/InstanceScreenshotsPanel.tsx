import { Copy, FolderOpen, Image as ImageIcon, Loader2, RefreshCw, Trash2, X } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api, formatError } from '../api/tauri';
import { useAppStore } from '../store/appStore';
import type { ScreenshotEntry } from '../types/launcher';

interface Props {
  versionId: string;
  gameDir: string;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function InstanceScreenshotsPanel({ versionId, gameDir }: Props) {
  const { pushToast } = useAppStore();
  const [items, setItems] = useState<ScreenshotEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [thumbs, setThumbs] = useState<Record<string, string>>({});
  const [previewItem, setPreviewItem] = useState<ScreenshotEntry | null>(null);
  const dialogRef = useRef<HTMLDialogElement>(null);

  const loadList = useCallback(async () => {
    setLoading(true);
    try {
      const list = await api.listInstanceScreenshots(versionId);
      setItems(list);
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setLoading(false);
    }
  }, [versionId, pushToast]);

  useEffect(() => {
    loadList();
  }, [loadList]);

  useEffect(() => {
    let cancelled = false;
    const missing = items.filter((item) => !thumbs[item.fileName]).slice(0, 36);
    if (missing.length === 0) return;

    (async () => {
      for (const entry of missing) {
        if (cancelled) break;
        try {
          const dataUrl = await api.readInstanceScreenshot(versionId, entry.fileName);
          if (!cancelled) {
            setThumbs((prev) => ({ ...prev, [entry.fileName]: dataUrl }));
          }
        } catch {
          // ignore unreadable thumbnail
        }
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [items, thumbs, versionId]);

  const openPreview = async (entry: ScreenshotEntry) => {
    setPreviewItem(entry);
    if (!thumbs[entry.fileName]) {
      try {
        const dataUrl = await api.readInstanceScreenshot(versionId, entry.fileName);
        setThumbs((prev) => ({ ...prev, [entry.fileName]: dataUrl }));
      } catch (e) {
        pushToast('error', formatError(e));
      }
    }
    const dlg = dialogRef.current;
    if (dlg) {
      if (typeof dlg.showModal === 'function' && !dlg.open) dlg.showModal();
      else dlg.setAttribute('open', '');
    }
  };

  const closePreview = () => {
    const dlg = dialogRef.current;
    if (dlg) {
      if (typeof dlg.close === 'function' && dlg.open) dlg.close();
      else dlg.removeAttribute('open');
    }
    setPreviewItem(null);
  };

  const handleCopyImage = async (fileName: string) => {
    const dataUrl = thumbs[fileName];
    if (!dataUrl) {
      pushToast('info', '图片仍在加载中，请稍候');
      return;
    }
    try {
      const res = await fetch(dataUrl);
      const blob = await res.blob();
      if (typeof ClipboardItem !== 'undefined' && navigator.clipboard?.write) {
        await navigator.clipboard.write([new ClipboardItem({ [blob.type || 'image/png']: blob })]);
        pushToast('success', '已复制截图到剪贴板，可直接 Ctrl+V 发送');
      } else {
        pushToast('info', '当前环境不支持写入图片剪贴板，请点「打开目录」发送文件');
      }
    } catch {
      pushToast('info', '无法写入图片剪贴板，请点「打开目录」直接拖动文件发送');
    }
  };

  const handleDelete = async (fileName: string) => {
    try {
      await api.deleteInstanceScreenshot(versionId, fileName);
      setItems((prev) => prev.filter((x) => x.fileName !== fileName));
      if (previewItem?.fileName === fileName) closePreview();
      pushToast('info', `已删除截图 ${fileName}`);
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="glass-card flex flex-wrap items-center justify-between gap-2 rounded-2xl p-3.5">
        <div className="text-xs text-[var(--text-secondary)]">
          共 {items.length} 张游戏截图（游戏内按 F2 保存至 <span className="font-mono">screenshots/</span>）。
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => api.openPathInExplorer(`${gameDir}\\screenshots`)}
            className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-1.5 text-xs font-medium hover:border-[var(--accent)]"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            <span>打开截图目录</span>
          </button>
          <button
            type="button"
            disabled={loading}
            onClick={loadList}
            className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-1.5 text-xs font-medium hover:border-[var(--accent)] disabled:opacity-50"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
            <span>刷新</span>
          </button>
        </div>
      </div>

      <div className="glass-card scroller flex-1 overflow-y-auto rounded-2xl p-3">
        {loading && items.length === 0 ? (
          <div className="flex h-44 items-center justify-center gap-2 text-sm text-[var(--text-secondary)]">
            <Loader2 className="h-5 w-5 animate-spin text-[var(--accent)]" />
            <span>正在加载截图画廊...</span>
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-44 flex-col items-center justify-center gap-2 text-xs text-[var(--text-secondary)]">
            <ImageIcon className="h-7 w-7 opacity-40" />
            <span>该版本暂无游戏截图</span>
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">
            {items.map((item) => (
              <div
                key={item.fileName}
                className="glass-elevated group flex flex-col overflow-hidden rounded-2xl border border-[var(--border-subtle)]"
              >
                <button
                  type="button"
                  onClick={() => openPreview(item)}
                  className="relative aspect-video w-full overflow-hidden bg-black/30"
                >
                  {thumbs[item.fileName] ? (
                    <img
                      src={thumbs[item.fileName]}
                      alt={item.fileName}
                      className="h-full w-full object-cover transition duration-300 group-hover:scale-105"
                    />
                  ) : (
                    <div className="flex h-full w-full items-center justify-center text-[var(--text-secondary)]">
                      <Loader2 className="h-4 w-4 animate-spin" />
                    </div>
                  )}
                </button>
                <div className="flex items-center justify-between gap-2 px-2.5 py-2">
                  <div className="min-w-0">
                    <div className="truncate font-mono text-[11px] font-medium">{item.fileName}</div>
                    <div className="text-[10px] text-[var(--text-secondary)]">
                      {formatBytes(item.sizeBytes)}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      onClick={() => handleCopyImage(item.fileName)}
                      title="复制图片"
                      className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10 hover:text-[var(--text-primary)]"
                    >
                      <Copy className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => handleDelete(item.fileName)}
                      title="删除截图"
                      className="rounded-lg p-1 text-rose-300 hover:bg-rose-500/15"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      <dialog
        ref={dialogRef}
        onCancel={(e) => {
          e.preventDefault();
          closePreview();
        }}
        className="w-[min(860px,92vw)]"
      >
        {previewItem && (
          <div className="glass-panel flex flex-col gap-3 rounded-2xl p-4 shadow-2xl">
            <div className="flex items-center justify-between gap-3">
              <div className="min-w-0">
                <div className="truncate font-mono text-sm font-bold">{previewItem.fileName}</div>
                <div className="text-xs text-[var(--text-secondary)]">
                  {formatBytes(previewItem.sizeBytes)}
                </div>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => handleCopyImage(previewItem.fileName)}
                  className="btn-accent flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-semibold"
                >
                  <Copy className="h-3.5 w-3.5" />
                  <span>复制图片</span>
                </button>
                <button
                  type="button"
                  onClick={closePreview}
                  aria-label="关闭大图预览"
                  className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-white/10"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
            </div>
            {thumbs[previewItem.fileName] && (
              <img
                src={thumbs[previewItem.fileName]}
                alt={previewItem.fileName}
                className="max-h-[72vh] w-full rounded-xl bg-black/40 object-contain"
              />
            )}
          </div>
        )}
      </dialog>
    </div>
  );
}

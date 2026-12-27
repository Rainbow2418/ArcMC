import {
  AlertTriangle,
  Archive,
  Clock,
  Download,
  ExternalLink,
  Flame,
  Loader2,
  Search,
  Sparkles,
  TrendingUp,
  X,
} from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api, formatError, isTauriRuntime } from '../api/tauri';
import { validateVersionName } from '../pages/DownloadPage';
import { useAppStore } from '../store/appStore';
import type {
  ModpackImportResult,
  RemoteContentHit,
  RemoteContentSource,
  RemoteContentVersion,
  RemoteSortBy,
} from '../types/launcher';

const MC_VERSION_OPTIONS = [
  '',
  '1.21.4',
  '1.21.1',
  '1.20.4',
  '1.20.1',
  '1.19.4',
  '1.19.2',
  '1.18.2',
  '1.16.5',
  '1.12.2',
];

const LOADER_OPTIONS = [
  { id: '', label: '全部加载器' },
  { id: 'fabric', label: 'Fabric' },
  { id: 'forge', label: 'Forge' },
  { id: 'neoforge', label: 'NeoForge' },
];

const SORT_OPTIONS: { id: RemoteSortBy; label: string; icon: typeof Flame }[] = [
  { id: 'downloads', label: '下载量排行', icon: TrendingUp },
  { id: 'follows', label: '热度排行', icon: Flame },
  { id: 'newest', label: '最新整合包', icon: Sparkles },
  { id: 'updated', label: '最近更新', icon: Clock },
  { id: 'relevance', label: '相关度', icon: Search },
];

function formatBytes(bytes?: number | null): string {
  if (!bytes || bytes <= 0) return '';
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function showNativeDialog(dlg: HTMLDialogElement | null) {
  if (!dlg) return;
  if (typeof dlg.showModal === 'function') {
    if (!dlg.open) dlg.showModal();
  } else {
    dlg.setAttribute('open', '');
  }
}

function closeNativeDialog(dlg: HTMLDialogElement | null) {
  if (!dlg) return;
  if (typeof dlg.close === 'function' && dlg.open) dlg.close();
  else dlg.removeAttribute('open');
}

export function ModpackMarketPanel() {
  const { pushToast, setActiveTab, setSettingsTab, startInstallRemoteModpack } = useAppStore();

  const [source, setSource] = useState<RemoteContentSource>('modrinth');
  const [sortBy, setSortBy] = useState<RemoteSortBy>('downloads');
  const [mcVersion, setMcVersion] = useState('');
  const [loader, setLoader] = useState('');
  const [query, setQuery] = useState('');
  const [hasCfKey, setHasCfKey] = useState(false);

  const [hits, setHits] = useState<RemoteContentHit[]>([]);
  const [searching, setSearching] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hasMore, setHasMore] = useState(false);
  const searchSeqRef = useRef(0);
  const PAGE_SIZE = 20;

  // Install modal state
  const [selectedHit, setSelectedHit] = useState<RemoteContentHit | null>(null);
  const [versions, setVersions] = useState<RemoteContentVersion[]>([]);
  const [loadingVersions, setLoadingVersions] = useState(false);
  const [selectedVerId, setSelectedVerId] = useState('');
  const [customVersionId, setCustomVersionId] = useState('');
  const [nameError, setNameError] = useState<string | null>(null);
  const [installResult, setInstallResult] = useState<ModpackImportResult | null>(null);

  const modalRef = useRef<HTMLDialogElement>(null);
  const resultDialogRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    api
      .hasCurseforgeApiKey()
      .then(setHasCfKey)
      .catch(() => {});
  }, []);

  const runSearch = useCallback(
    async (opts: { offset?: number; append?: boolean }) => {
      if (source === 'curseforge' && !hasCfKey) {
        setHits([]);
        setHasMore(false);
        return;
      }
      const offset = opts.offset ?? 0;
      const seq = ++searchSeqRef.current;
      if (opts.append) setLoadingMore(true);
      else setSearching(true);
      try {
        const res = await api.searchRemoteContent({
          source,
          query,
          kind: 'modpack',
          mcVersion,
          loader: loader || null,
          sortBy,
          offset,
          limit: PAGE_SIZE,
        });
        if (seq !== searchSeqRef.current) return;
        setHasMore(res.length >= PAGE_SIZE);
        setHits((prev) => (opts.append ? [...prev, ...res] : res));
      } catch (e) {
        if (seq === searchSeqRef.current) {
          pushToast('error', formatError(e));
        }
      } finally {
        if (seq === searchSeqRef.current) {
          setSearching(false);
          setLoadingMore(false);
        }
      }
    },
    [source, hasCfKey, query, mcVersion, loader, sortBy, pushToast],
  );

  useEffect(() => {
    runSearch({ offset: 0, append: false });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [source, sortBy, mcVersion, loader, hasCfKey]);

  const openInstallModal = async (hit: RemoteContentHit) => {
    setSelectedHit(hit);
    setVersions([]);
    setSelectedVerId('');
    setNameError(null);
    const baseName = (hit.zhTitle || hit.title || hit.slug)
      .replace(/[\\/:*?"<>|]/g, '-')
      .trim()
      .slice(0, 64);
    setCustomVersionId(baseName || hit.slug);
    showNativeDialog(modalRef.current);

    setLoadingVersions(true);
    try {
      const list = await api.listRemoteContentVersions({
        source: hit.source,
        projectId: hit.projectId,
        kind: 'modpack',
        mcVersion,
        loader: loader || null,
      });
      setVersions(list);
      if (list.length > 0) {
        setSelectedVerId(list[0].versionId);
      }
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setLoadingVersions(false);
    }
  };

  const closeInstallModal = () => {
    closeNativeDialog(modalRef.current);
    setSelectedHit(null);
  };

  const pickedVersion = versions.find((v) => v.versionId === selectedVerId) ?? null;

  const handleConfirmInstall = async () => {
    if (!pickedVersion) return;
    if (!pickedVersion.downloadUrl) {
      if (pickedVersion.manualUrl) {
        await api.openExternalUrl(pickedVersion.manualUrl);
        pushToast('info', '该文件禁止第三方直接下载，已打开官网页面');
      }
      return;
    }
    const err = validateVersionName(customVersionId);
    if (err) {
      setNameError(err);
      return;
    }
    closeInstallModal();
    const res = await startInstallRemoteModpack({
      customVersionId: customVersionId.trim(),
      downloadUrl: pickedVersion.downloadUrl,
      fileName: pickedVersion.fileName,
      sha512: pickedVersion.sha512,
      sha1: pickedVersion.sha1,
      fileSize: pickedVersion.fileSize,
    });
    if (res && (res.failedFiles.length > 0 || res.manualFiles.length > 0)) {
      setInstallResult(res);
      showNativeDialog(resultDialogRef.current);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-4">
      {/* Controls Card */}
      <div className="glass-card flex flex-col gap-3 rounded-2xl p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] p-0.5 text-xs">
            <button
              type="button"
              onClick={() => setSource('modrinth')}
              className={`rounded-lg px-3 py-1.5 font-semibold transition ${
                source === 'modrinth'
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'text-[var(--text-secondary)]'
              }`}
            >
              Modrinth
            </button>
            <button
              type="button"
              onClick={() => setSource('curseforge')}
              className={`rounded-lg px-3 py-1.5 font-semibold transition ${
                source === 'curseforge'
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'text-[var(--text-secondary)]'
              }`}
            >
              CurseForge
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="筛选 Minecraft 版本"
              value={mcVersion}
              onChange={(e) => setMcVersion(e.target.value)}
              className="rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-1.5 text-xs outline-none focus:border-[var(--accent)]"
            >
              <option value="">全部 MC 版本</option>
              {MC_VERSION_OPTIONS.filter(Boolean).map((v) => (
                <option key={v} value={v}>
                  MC {v}
                </option>
              ))}
            </select>
            <select
              aria-label="筛选加载器"
              value={loader}
              onChange={(e) => setLoader(e.target.value)}
              className="rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-1.5 text-xs outline-none focus:border-[var(--accent)]"
            >
              {LOADER_OPTIONS.map((opt) => (
                <option key={opt.id || 'all'} value={opt.id}>
                  {opt.label}
                </option>
              ))}
            </select>
          </div>
        </div>

        {source === 'curseforge' && !hasCfKey && (
          <div className="flex items-center justify-between gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-xs text-amber-200">
            <span>搜索 CurseForge 整合包需先在「全局设置」填写可选 API Key（Modrinth 免 Key）。</span>
            <button
              type="button"
              onClick={() => {
                setSettingsTab?.('network');
                setActiveTab('settings');
              }}
              className="shrink-0 font-semibold text-[var(--accent)] hover:underline"
            >
              去设置
            </button>
          </div>
        )}

        <div className="flex items-center gap-2">
          <div className="relative flex-1">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-secondary)]" />
            <input
              type="search"
              placeholder="搜索热门整合包（如 Fabulously Optimized、All the Mods、DawnCraft）..."
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') runSearch({ offset: 0, append: false });
              }}
              className="selectable w-full rounded-xl border border-[var(--border-subtle)] bg-black/15 py-2 pl-9 pr-3 text-xs outline-none focus:border-[var(--accent)]"
            />
          </div>
          <button
            type="button"
            onClick={() => runSearch({ offset: 0, append: false })}
            disabled={searching}
            className="btn-accent flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold"
          >
            {searching ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <Search className="h-3.5 w-3.5" />
            )}
            搜索
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {SORT_OPTIONS.map(({ id, label, icon: Icon }) => {
            const active = sortBy === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setSortBy(id)}
                className={`flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-medium transition ${
                  active
                    ? 'bg-[var(--accent-soft)] text-[var(--accent)] ring-1 ring-[var(--accent)]/40'
                    : 'border border-[var(--border-subtle)] text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]'
                }`}
              >
                <Icon className="h-3 w-3" />
                <span>{label}</span>
              </button>
            );
          })}
        </div>
      </div>

      {/* Results List */}
      <div className="glass-card scroller flex-1 overflow-y-auto rounded-2xl p-4">
        {searching && hits.length === 0 ? (
          <div className="flex h-48 items-center justify-center gap-2 text-xs text-[var(--text-secondary)]">
            <Loader2 className="h-5 w-5 animate-spin text-[var(--accent)]" />
            <span>正在加载整合包列表...</span>
          </div>
        ) : hits.length === 0 ? (
          <div className="flex h-48 flex-col items-center justify-center gap-2 text-xs text-[var(--text-secondary)]">
            <Archive className="h-7 w-7 opacity-40" />
            <span>暂无匹配的整合包，可调整搜索词或筛选条件。</span>
          </div>
        ) : (
          <div className="flex flex-col gap-3">
            <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
              {hits.map((hit, idx) => {
                const showRankBadge = !query.trim() && sortBy !== 'relevance';
                return (
                  <div
                    key={`${hit.source}:${hit.projectId}-${idx}`}
                    className="flex flex-col justify-between gap-3 rounded-2xl border border-[var(--border-subtle)] bg-white/[0.02] p-4 transition hover:border-[var(--accent)]"
                  >
                    <div className="flex items-start gap-3">
                      {hit.iconUrl ? (
                        <img
                          src={hit.iconUrl}
                          alt={hit.title}
                          className="h-12 w-12 shrink-0 rounded-xl bg-black/20 object-cover"
                        />
                      ) : (
                        <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-xl bg-white/10 text-sm font-bold">
                          {hit.title.slice(0, 1).toUpperCase()}
                        </div>
                      )}
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-1.5">
                          {showRankBadge && (
                            <span
                              className={`rounded px-1.5 py-0.5 font-mono text-[10px] font-bold ${
                                idx < 3
                                  ? 'bg-amber-500/20 text-amber-300'
                                  : 'bg-white/10 text-[var(--text-secondary)]'
                              }`}
                            >
                              #{idx + 1}
                            </span>
                          )}
                          <span className="truncate text-sm font-bold">
                            {hit.zhTitle || hit.title}
                          </span>
                          {hit.zhTitle && (
                            <span className="truncate text-[11px] text-[var(--text-secondary)]">
                              {hit.title}
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 text-[11px] text-[var(--text-secondary)]">
                          {hit.author ? `by ${hit.author} · ` : ''}
                          {hit.downloads.toLocaleString()} 次下载
                        </div>
                        <p className="mt-1.5 line-clamp-2 text-xs text-[var(--text-secondary)]">
                          {hit.description}
                        </p>
                        {hit.categories.length > 0 && (
                          <div className="mt-2 flex flex-wrap gap-1">
                            {hit.categories.slice(0, 4).map((cat) => (
                              <span
                                key={cat}
                                className="rounded-md bg-white/10 px-2 py-0.5 text-[10px] text-[var(--text-secondary)]"
                              >
                                {cat}
                              </span>
                            ))}
                          </div>
                        )}
                      </div>
                    </div>

                    <div className="flex justify-end border-t border-[var(--border-subtle)]/60 pt-2.5">
                      <button
                        type="button"
                        onClick={() => openInstallModal(hit)}
                        className="btn-accent flex items-center gap-1.5 rounded-xl px-3.5 py-1.5 text-xs font-semibold"
                      >
                        <Download className="h-3.5 w-3.5" />
                        <span>选择版本安装</span>
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>

            {hasMore && (
              <button
                type="button"
                disabled={loadingMore}
                onClick={() => runSearch({ offset: hits.length, append: true })}
                className="rounded-xl border border-[var(--border-subtle)] py-2.5 text-xs font-medium text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)] disabled:opacity-50"
              >
                {loadingMore ? '正在加载更多...' : '加载更多'}
              </button>
            )}
          </div>
        )}
      </div>

      {/* Version Picker & Instance Name Dialog */}
      <dialog ref={modalRef} aria-labelledby="modpack-install-title">
        {selectedHit && (
          <div className="glass-panel rounded-2xl p-6 shadow-2xl">
            <div className="flex items-center justify-between">
              <h2 id="modpack-install-title" className="text-lg font-bold">
                安装整合包：{selectedHit.zhTitle || selectedHit.title}
              </h2>
              <button
                type="button"
                aria-label="关闭弹窗"
                onClick={closeInstallModal}
                className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="mt-4 flex flex-col gap-3">
              <div>
                <label
                  htmlFor="modpack-version-select"
                  className="mb-1.5 block text-xs font-medium text-[var(--text-secondary)]"
                >
                  选择整合包版本
                </label>
                {loadingVersions ? (
                  <div className="flex items-center gap-2 rounded-xl border border-[var(--border-subtle)] px-3 py-2.5 text-xs text-[var(--text-secondary)]">
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    <span>正在获取可用版本...</span>
                  </div>
                ) : versions.length === 0 ? (
                  <div className="rounded-xl border border-amber-500/30 bg-amber-500/10 px-3 py-2.5 text-xs text-amber-200">
                    当前筛选条件下没有可用版本，可清空 MC 版本或加载器筛选后重试。
                  </div>
                ) : (
                  <select
                    id="modpack-version-select"
                    value={selectedVerId}
                    onChange={(e) => setSelectedVerId(e.target.value)}
                    className="w-full rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 text-xs outline-none focus:border-[var(--accent)]"
                  >
                    {versions.map((v) => {
                      const mcTag = v.gameVersions?.slice(0, 2).join('/') ?? '';
                      const loaderTag = v.loaders?.join('/') ?? '';
                      const sizeTag = formatBytes(v.fileSize);
                      const meta = [mcTag, loaderTag, sizeTag].filter(Boolean).join(' · ');
                      return (
                        <option key={v.versionId} value={v.versionId}>
                          {v.versionNumber}
                          {meta ? ` (${meta})` : ''}
                        </option>
                      );
                    })}
                  </select>
                )}
              </div>

              <div>
                <label
                  htmlFor="modpack-instance-name"
                  className="mb-1.5 block text-xs font-medium text-[var(--text-secondary)]"
                >
                  新建隔离实例名称
                </label>
                <input
                  id="modpack-instance-name"
                  type="text"
                  value={customVersionId}
                  onChange={(e) => {
                    setCustomVersionId(e.target.value);
                    setNameError(null);
                  }}
                  className="selectable w-full rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 text-xs outline-none focus:border-[var(--accent)]"
                />
                {nameError && <p className="mt-1 text-[11px] text-rose-400">{nameError}</p>}
              </div>

              {pickedVersion && !pickedVersion.downloadUrl && (
                <div className="rounded-xl border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-xs text-amber-200">
                  该文件被作者设置为禁止第三方直链下载，点击下方按钮将打开官网页面手动下载后通过「导入整合包」安装。
                </div>
              )}
            </div>

            <div className="mt-6 flex justify-end gap-2">
              <button
                type="button"
                onClick={closeInstallModal}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium hover:border-[var(--accent)]"
              >
                取消
              </button>
              <button
                type="button"
                disabled={loadingVersions || !pickedVersion}
                onClick={handleConfirmInstall}
                className="btn-accent flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold disabled:opacity-50"
              >
                {pickedVersion && !pickedVersion.downloadUrl ? (
                  <>
                    <ExternalLink className="h-3.5 w-3.5" />
                    <span>打开官网手动下载</span>
                  </>
                ) : (
                  <>
                    <Download className="h-3.5 w-3.5" />
                    <span>开始下载安装</span>
                  </>
                )}
              </button>
            </div>
          </div>
        )}
      </dialog>

      {/* Partial Failure / Manual Files Follow-up Dialog */}
      <dialog ref={resultDialogRef} aria-labelledby="modpack-result-title">
        {installResult && (
          <div className="glass-panel rounded-2xl p-6 shadow-2xl">
            <div className="flex items-center justify-between">
              <h2 id="modpack-result-title" className="flex items-center gap-2 text-base font-bold">
                <AlertTriangle className="h-4 w-4 text-amber-400" />
                <span>整合包安装完成（部分文件需注意）</span>
              </h2>
              <button
                type="button"
                aria-label="关闭弹窗"
                onClick={() => closeNativeDialog(resultDialogRef.current)}
                className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <p className="mt-2 text-xs text-[var(--text-secondary)]">
              已创建隔离实例 <span className="font-semibold">{installResult.versionId}</span>
              ，成功处理 {installResult.installedFiles} 个文件。
            </p>
            {installResult.failedFiles.length > 0 && (
              <div className="mt-3 max-h-36 overflow-y-auto rounded-xl border border-rose-500/30 bg-rose-500/10 p-3 text-xs">
                <div className="font-semibold text-rose-300">
                  以下 {installResult.failedFiles.length} 个文件下载失败：
                </div>
                <ul className="mt-1 list-disc space-y-0.5 pl-4 text-[11px] text-rose-200">
                  {installResult.failedFiles.slice(0, 10).map((f) => (
                    <li key={f.url}>
                      {f.displayName}：{f.reason}
                    </li>
                  ))}
                </ul>
              </div>
            )}
            {installResult.manualFiles.length > 0 && (
              <div className="mt-3 max-h-36 overflow-y-auto rounded-xl border border-amber-500/30 bg-amber-500/10 p-3 text-xs">
                <div className="font-semibold text-amber-300">
                  以下 {installResult.manualFiles.length} 个 CurseForge 文件需手动下载放入 mods/：
                </div>
                <ul className="mt-1 space-y-1 text-[11px]">
                  {installResult.manualFiles.slice(0, 10).map((m) => (
                    <li key={`${m.projectId}-${m.fileId}`} className="flex items-center justify-between gap-2">
                      <span className="truncate">{m.fileName || `Project #${m.projectId}`}</span>
                      <button
                        type="button"
                        onClick={() => api.openExternalUrl(m.url)}
                        className="shrink-0 text-[var(--accent)] hover:underline"
                      >
                        打开下载页
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
            )}
            <div className="mt-4 flex justify-end">
              <button
                type="button"
                onClick={() => closeNativeDialog(resultDialogRef.current)}
                className="btn-accent rounded-xl px-4 py-2 text-xs font-semibold"
              >
                知道了
              </button>
            </div>
          </div>
        )}
      </dialog>
    </div>
  );
}

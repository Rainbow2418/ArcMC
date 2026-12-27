import {
  AlignJustify,
  Download,
  LayoutGrid,
  LayoutList,
  List,
  Loader2,
  RefreshCw,
  Search,
  Sparkles,
  X,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, formatError } from '../api/tauri';
import { ModpackMarketPanel } from '../components/ModpackMarketPanel';
import {
  usePersistedViewMode,
  ViewModeMenu,
  type ViewModeOption,
} from '../components/ViewModeMenu';
import type {
  LoaderSelection,
  LoaderVersionOption,
  RemoteVersionEntry,
  VersionManifest,
} from '../types/launcher';

type VersionFilter = 'release' | 'snapshot' | 'old' | 'all';
type DownloadCenterTab = 'versions' | 'modpacks';
type LoaderTab = 'vanilla' | 'fabric' | 'forge' | 'neoforge';
type DownloadViewMode = 'compact' | 'tiles' | 'details' | 'cards';

const DOWNLOAD_VIEW_OPTIONS: readonly ViewModeOption<DownloadViewMode>[] = [
  { id: 'compact', label: '紧凑列表', hint: '高密度', icon: List },
  { id: 'tiles', label: '平铺', hint: '默认', icon: LayoutGrid },
  { id: 'details', label: '详细信息', hint: '表格', icon: AlignJustify },
  { id: 'cards', label: '大卡片', hint: '宽松', icon: LayoutList },
];

function versionTypeLabel(type: string): string {
  if (type === 'release') return '正式版';
  if (type === 'snapshot') return '快照版';
  if (type === 'old_beta') return 'Beta';
  if (type === 'old_alpha') return 'Alpha';
  return type;
}

const RESERVED_WIN = new Set([
  'CON',
  'PRN',
  'AUX',
  'NUL',
  'COM1',
  'COM2',
  'COM3',
  'COM4',
  'COM5',
  'COM6',
  'COM7',
  'COM8',
  'COM9',
  'LPT1',
  'LPT2',
  'LPT3',
  'LPT4',
  'LPT5',
  'LPT6',
  'LPT7',
  'LPT8',
  'LPT9',
]);

export function validateVersionName(name: string): string | null {
  if (!name || name.trim() !== name || name.length > 128) {
    return '版本名称不能为空、包含首尾空格或超过 128 字符';
  }
  if (name.includes('..') || name.endsWith('.')) {
    return "版本名称不能包含 '..' 或以 '.' 结尾";
  }
  if (/[\/\\:*?"<>|]/.test(name)) {
    return '版本名称包含非法文件名字符（/ \\ : * ? " < > |）';
  }
  const stem = name.toUpperCase().split('.')[0];
  if (RESERVED_WIN.has(stem)) {
    return `版本名称 '${name}' 为 Windows 系统保留名称`;
  }
  return null;
}

export interface DownloadPageProps {
  fetchManifest?: () => Promise<VersionManifest>;
  listLoaders?: (
    mcVersion: string,
    loader: 'fabric' | 'forge' | 'neoforge',
  ) => Promise<LoaderVersionOption[]>;
  onInstall: (params: {
    mcVersion: string;
    customVersionId: string;
    loader: LoaderSelection;
  }) => Promise<void>;
}

export function DownloadPage({
  fetchManifest = api.fetchRemoteVersions,
  listLoaders = api.listLoaderVersions,
  onInstall,
}: DownloadPageProps) {
  const [centerTab, setCenterTab] = useState<DownloadCenterTab>('versions');
  const [manifest, setManifest] = useState<VersionManifest | null>(null);
  const [loadingList, setLoadingList] = useState(false);
  const [listError, setListError] = useState<string | null>(null);
  const [filter, setFilter] = useState<VersionFilter>('release');
  const [query, setQuery] = useState('');
  const [viewMode, setViewMode] = usePersistedViewMode<DownloadViewMode>(
    'arcmc.view.download',
    'tiles',
    ['compact', 'tiles', 'details', 'cards'],
  );

  // Install modal state
  const [selectedVer, setSelectedVer] = useState<RemoteVersionEntry | null>(null);
  const [loaderTab, setLoaderTab] = useState<LoaderTab>('vanilla');
  const [loaderVersions, setLoaderVersions] = useState<LoaderVersionOption[]>([]);
  const [loadingLoaders, setLoadingLoaders] = useState(false);
  const [loaderError, setLoaderError] = useState<string | null>(null);
  const [selectedLoaderVer, setSelectedLoaderVer] = useState('');
  const [customName, setCustomName] = useState('');
  const [nameError, setNameError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const dialogRef = useRef<HTMLDialogElement>(null);

  const loadManifest = useCallback(async () => {
    setLoadingList(true);
    setListError(null);
    try {
      const m = await fetchManifest();
      setManifest(m);
    } catch (e) {
      setListError(formatError(e));
    } finally {
      setLoadingList(false);
    }
  }, [fetchManifest]);

  useEffect(() => {
    loadManifest();
  }, [loadManifest]);

  const filteredVersions = useMemo(() => {
    if (!manifest) return [];
    const q = query.trim().toLowerCase();
    return manifest.versions.filter((v) => {
      if (filter === 'release' && v.type !== 'release') return false;
      if (filter === 'snapshot' && v.type !== 'snapshot') return false;
      if (filter === 'old' && !v.type.startsWith('old_')) return false;
      if (q && !v.id.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [manifest, filter, query]);

  const openInstallModal = (v: RemoteVersionEntry) => {
    setSelectedVer(v);
    setLoaderTab('vanilla');
    setLoaderVersions([]);
    setSelectedLoaderVer('');
    setLoaderError(null);
    setCustomName(v.id);
    setNameError(null);
    const dlg = dialogRef.current;
    if (dlg) {
      if (typeof dlg.showModal === 'function') {
        if (!dlg.open) dlg.showModal();
      } else {
        dlg.setAttribute('open', '');
      }
    }
  };

  const closeModal = () => {
    const dlg = dialogRef.current;
    if (dlg) {
      if (typeof dlg.close === 'function' && dlg.open) dlg.close();
      else dlg.removeAttribute('open');
    }
    setSelectedVer(null);
  };

  const handleSelectLoaderTab = async (tab: LoaderTab) => {
    if (!selectedVer) return;
    setLoaderTab(tab);
    setLoaderError(null);
    setNameError(null);
    if (tab === 'vanilla') {
      setLoaderVersions([]);
      setSelectedLoaderVer('');
      setCustomName(selectedVer.id);
      return;
    }

    setLoadingLoaders(true);
    setLoaderVersions([]);
    setSelectedLoaderVer('');
    try {
      const opts = await listLoaders(selectedVer.id, tab);
      setLoaderVersions(opts);
      const first = opts.find((o) => o.stable) ?? opts[0];
      if (first) {
        setSelectedLoaderVer(first.version);
        const label = tab === 'fabric' ? 'Fabric' : tab === 'forge' ? 'Forge' : 'NeoForge';
        setCustomName(`${selectedVer.id}-${label}-${first.version}`);
      } else {
        setLoaderError(`当前 MC ${selectedVer.id} 暂无可用的 ${tab} 版本`);
      }
    } catch (e) {
      setLoaderError(formatError(e));
    } finally {
      setLoadingLoaders(false);
    }
  };

  const handleLoaderVersionChange = (ver: string) => {
    setSelectedLoaderVer(ver);
    if (!selectedVer) return;
    const label =
      loaderTab === 'fabric' ? 'Fabric' : loaderTab === 'forge' ? 'Forge' : 'NeoForge';
    setCustomName(`${selectedVer.id}-${label}-${ver}`);
  };

  const handleSubmitInstall = async () => {
    if (!selectedVer) return;
    const err = validateVersionName(customName);
    if (err) {
      setNameError(err);
      return;
    }
    if (loaderTab !== 'vanilla' && !selectedLoaderVer) {
      setLoaderError('请先选择一个可用的加载器版本');
      return;
    }

    let loader: LoaderSelection = { type: 'vanilla' };
    if (loaderTab === 'fabric') loader = { type: 'fabric', loaderVersion: selectedLoaderVer };
    if (loaderTab === 'forge') loader = { type: 'forge', forgeVersion: selectedLoaderVer };
    if (loaderTab === 'neoforge') loader = { type: 'neoforge', neoforgeVersion: selectedLoaderVer };

    setSubmitting(true);
    try {
      const targetMc = selectedVer.id;
      const targetName = customName;
      closeModal();
      await onInstall({ mcVersion: targetMc, customVersionId: targetName, loader });
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="flex h-full flex-col gap-5 pb-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">
            {centerTab === 'versions' ? '游戏版本下载' : '整合包市场'}
          </h1>
          <p className="mt-1 text-sm text-[var(--text-secondary)]">
            {centerTab === 'versions'
              ? '选择任意 Minecraft 版本，支持纯原版或一键挂载 Fabric / Forge / NeoForge。'
              : '搜索 Modrinth 与 CurseForge 热门整合包，一键创建独立隔离实例并自动安装。'}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] bg-black/15 p-1 text-xs">
            <button
              type="button"
              onClick={() => setCenterTab('versions')}
              className={`rounded-lg px-3 py-1.5 font-semibold transition ${
                centerTab === 'versions'
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
              }`}
            >
              游戏版本
            </button>
            <button
              type="button"
              onClick={() => setCenterTab('modpacks')}
              className={`rounded-lg px-3 py-1.5 font-semibold transition ${
                centerTab === 'modpacks'
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
              }`}
            >
              整合包市场
            </button>
          </div>
          {centerTab === 'versions' && (
            <button
              type="button"
              onClick={loadManifest}
              disabled={loadingList}
              className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3.5 py-2 text-xs font-medium transition hover:border-[var(--accent)]"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${loadingList ? 'animate-spin' : ''}`} />
              <span>刷新清单</span>
            </button>
          )}
        </div>
      </div>

      {centerTab === 'modpacks' ? (
        <div key="modpacks" className="tab-panel-enter flex min-h-0 flex-1 flex-col">
          <ModpackMarketPanel />
        </div>
      ) : (
        <>

      {/* Filters & Search */}
      <div className="glass-card flex flex-wrap items-center gap-3 rounded-2xl p-3.5">
        <div className="flex gap-1.5">
          {(
            [
              ['release', '正式版'],
              ['snapshot', '快照版'],
              ['old', '远古版'],
              ['all', '全部'],
            ] as [VersionFilter, string][]
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setFilter(id)}
              className={`rounded-xl px-3 py-1.5 text-xs font-medium transition ${
                filter === id
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'text-[var(--text-secondary)] hover:bg-white/5'
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="ml-auto flex flex-wrap items-center gap-2">
          <div className="relative min-w-[220px] flex-1 sm:flex-none">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-secondary)]" />
            <input
              type="search"
              placeholder="搜索版本号（如 1.21.4 / 1.20.1）..."
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              className="selectable w-full rounded-xl border border-[var(--border-subtle)] bg-black/15 py-1.5 pl-8 pr-3 text-xs outline-none focus:border-[var(--accent)]"
            />
          </div>
          <ViewModeMenu
            value={viewMode}
            options={DOWNLOAD_VIEW_OPTIONS}
            onChange={setViewMode}
          />
        </div>
      </div>

      {/* Version List */}
      <div className="glass-card scroller flex-1 overflow-y-auto rounded-2xl p-3">
        {loadingList && !manifest ? (
          <div className="flex h-48 flex-col items-center justify-center gap-2 text-sm text-[var(--text-secondary)]">
            <Loader2 className="h-6 w-6 animate-spin text-[var(--accent)]" />
            <span>正在拉取 Minecraft 版本清单...</span>
          </div>
        ) : listError ? (
          <div className="flex h-48 flex-col items-center justify-center gap-3 text-sm text-rose-400">
            <span>拉取失败：{listError}</span>
            <button
              type="button"
              onClick={loadManifest}
              className="btn-accent rounded-xl px-4 py-1.5 text-xs font-semibold"
            >
              重试
            </button>
          </div>
        ) : viewMode === 'compact' ? (
          <div
            key="compact"
            className="tab-panel-enter grid grid-cols-2 gap-1.5 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5"
          >
            {filteredVersions.slice(0, 120).map((v) => {
              const isLatestRelease = manifest?.latest.release === v.id;
              return (
                <button
                  key={v.id}
                  type="button"
                  onClick={() => openInstallModal(v)}
                  className="group flex items-center justify-between gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-white/[0.02] px-3 py-2 text-left transition hover:border-[var(--accent)] hover:bg-[var(--accent-soft)]/50"
                >
                  <span className="flex min-w-0 items-center gap-1.5">
                    <span className="truncate text-xs font-semibold">{v.id}</span>
                    {isLatestRelease && (
                      <span
                        title="最新正式版"
                        className="h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-400"
                      />
                    )}
                  </span>
                  <Download className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)] opacity-65 transition group-hover:text-[var(--accent)] group-hover:opacity-100" />
                </button>
              );
            })}
          </div>
        ) : viewMode === 'details' ? (
          <div key="details" className="tab-panel-enter flex flex-col">
            <div className="grid grid-cols-[1fr_90px_110px_72px] items-center gap-3 border-b border-[var(--border-subtle)] px-3 py-2 text-[11px] font-semibold text-[var(--text-secondary)]">
              <span>版本号</span>
              <span>类型</span>
              <span>发布日期</span>
              <span className="text-right">操作</span>
            </div>
            <div className="divide-y divide-[var(--border-subtle)]/60">
              {filteredVersions.slice(0, 120).map((v) => {
                const isLatestRelease = manifest?.latest.release === v.id;
                return (
                  <button
                    key={v.id}
                    type="button"
                    onClick={() => openInstallModal(v)}
                    className="group grid w-full grid-cols-[1fr_90px_110px_72px] items-center gap-3 rounded-lg px-3 py-2.5 text-left transition hover:bg-[var(--accent-soft)]/45"
                  >
                    <span className="flex min-w-0 items-center gap-2">
                      <span className="truncate text-xs font-semibold">{v.id}</span>
                      {isLatestRelease && (
                        <span className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-emerald-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-400">
                          <Sparkles className="h-2.5 w-2.5" />
                          最新
                        </span>
                      )}
                    </span>
                    <span className="text-[11px] text-[var(--text-secondary)]">
                      {versionTypeLabel(v.type)}
                    </span>
                    <span className="font-mono text-[11px] text-[var(--text-secondary)]">
                      {v.releaseTime.slice(0, 10)}
                    </span>
                    <span className="flex items-center justify-end gap-1 text-[11px] font-medium text-[var(--accent)]">
                      <Download className="h-3.5 w-3.5" />
                      安装
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        ) : viewMode === 'cards' ? (
          <div key="cards" className="tab-panel-enter grid grid-cols-1 gap-3 sm:grid-cols-2">
            {filteredVersions.slice(0, 120).map((v) => {
              const isLatestRelease = manifest?.latest.release === v.id;
              return (
                <button
                  key={v.id}
                  type="button"
                  onClick={() => openInstallModal(v)}
                  className="group flex items-center justify-between gap-4 rounded-2xl border border-[var(--border-subtle)] bg-white/[0.02] p-4 text-left transition hover:border-[var(--accent)] hover:bg-[var(--accent-soft)]/45"
                >
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-base font-bold">{v.id}</span>
                      <span className="rounded-md bg-white/10 px-2 py-0.5 text-[10px] font-medium text-[var(--text-secondary)]">
                        {versionTypeLabel(v.type)}
                      </span>
                      {isLatestRelease && (
                        <span className="inline-flex items-center gap-0.5 rounded-full bg-emerald-500/20 px-2 py-0.5 text-[10px] font-semibold text-emerald-400">
                          <Sparkles className="h-2.5 w-2.5" />
                          最新
                        </span>
                      )}
                    </div>
                    <div className="mt-1.5 font-mono text-[11px] text-[var(--text-secondary)]">
                      发布于 {v.releaseTime.slice(0, 16).replace('T', ' ')}
                    </div>
                  </div>
                  <span className="flex shrink-0 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-1.5 text-xs font-semibold text-[var(--text-secondary)] transition group-hover:border-[var(--accent)] group-hover:text-[var(--accent)]">
                    <Download className="h-3.5 w-3.5" />
                    选择安装
                  </span>
                </button>
              );
            })}
          </div>
        ) : (
          <div key="tiles" className="tab-panel-enter grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
            {filteredVersions.slice(0, 120).map((v) => {
              const isLatestRelease = manifest?.latest.release === v.id;
              return (
                <button
                  key={v.id}
                  type="button"
                  onClick={() => openInstallModal(v)}
                  className="group flex items-center justify-between rounded-xl border border-[var(--border-subtle)] bg-white/[0.02] px-4 py-3 text-left transition hover:border-[var(--accent)] hover:bg-[var(--accent-soft)]/50"
                >
                  <div>
                    <div className="flex items-center gap-2">
                      <span className="text-sm font-semibold">{v.id}</span>
                      {isLatestRelease && (
                        <span className="inline-flex items-center gap-0.5 rounded-full bg-emerald-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-400">
                          <Sparkles className="h-2.5 w-2.5" />
                          最新
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 text-[11px] text-[var(--text-secondary)]">
                      {v.releaseTime.slice(0, 10)} · {versionTypeLabel(v.type)}
                    </div>
                  </div>
                  <Download className="h-4 w-4 text-[var(--text-secondary)] transition group-hover:text-[var(--accent)]" />
                </button>
              );
            })}
          </div>
        )}
      </div>

      {/* Native <dialog> Install Wizard */}
      <dialog ref={dialogRef} aria-labelledby="install-dialog-title">
        {selectedVer && (
          <div className="glass-panel rounded-2xl p-6 shadow-2xl">
            <div className="flex items-center justify-between">
              <h1 id="install-dialog-title" className="text-lg font-bold">
                安装 Minecraft {selectedVer.id}
              </h1>
              <button
                type="button"
                aria-label="关闭弹窗"
                onClick={closeModal}
                className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="mt-4">
              <div className="mb-2 text-xs font-medium text-[var(--text-secondary)]">
                选择 Mod 加载器（可选）
              </div>
              <div className="grid grid-cols-4 gap-2">
                {(
                  [
                    ['vanilla', '纯原版'],
                    ['fabric', 'Fabric'],
                    ['forge', 'Forge'],
                    ['neoforge', 'NeoForge'],
                  ] as [LoaderTab, string][]
                ).map(([tab, label]) => (
                  <button
                    key={tab}
                    type="button"
                    onClick={() => handleSelectLoaderTab(tab)}
                    className={`rounded-xl border px-3 py-2 text-xs font-semibold transition ${
                      loaderTab === tab
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                        : 'border-[var(--border-subtle)] text-[var(--text-secondary)] hover:bg-white/5'
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>

            {loaderTab !== 'vanilla' && (
              <div className="mt-4">
                <label className="flex flex-col gap-1.5 text-xs">
                  <span className="font-medium text-[var(--text-secondary)]">
                    选择 {loaderTab.toUpperCase()} 版本
                  </span>
                  {loadingLoaders ? (
                    <div className="flex items-center gap-2 py-2 text-[var(--text-secondary)]">
                      <Loader2 className="h-4 w-4 animate-spin text-[var(--accent)]" />
                      <span>正在查询兼容版本...</span>
                    </div>
                  ) : loaderError ? (
                    <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 p-2.5 text-rose-300">
                      {loaderError}
                    </div>
                  ) : (
                    <select
                      aria-label="加载器版本"
                      value={selectedLoaderVer}
                      onChange={(e) => handleLoaderVersionChange(e.target.value)}
                      className="rounded-xl border border-[var(--border-subtle)] bg-[rgb(var(--surface-elevated-rgb))] px-3 py-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                    >
                      {loaderVersions.slice(0, 50).map((opt) => (
                        <option key={opt.version} value={opt.version}>
                          {opt.version} {opt.stable ? '' : '(测试版)'}
                        </option>
                      ))}
                    </select>
                  )}
                </label>
              </div>
            )}

            <div className="mt-4">
              <label className="flex flex-col gap-1.5 text-xs">
                <span className="font-medium text-[var(--text-secondary)]">版本名称</span>
                <input
                  type="text"
                  aria-label="版本名称"
                  value={customName}
                  onChange={(e) => {
                    setCustomName(e.target.value);
                    setNameError(null);
                  }}
                  className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3.5 py-2 text-sm outline-none focus:border-[var(--accent)]"
                />
              </label>
              {nameError && <p className="mt-1.5 text-xs text-rose-400">{nameError}</p>}
            </div>

            <div className="mt-6 flex justify-end gap-2">
              <button
                type="button"
                onClick={closeModal}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium text-[var(--text-secondary)] hover:bg-white/5"
              >
                取消
              </button>
              <button
                type="button"
                disabled={submitting || loadingLoaders}
                onClick={handleSubmitInstall}
                className="btn-accent flex items-center gap-1.5 rounded-xl px-5 py-2 text-xs font-semibold"
              >
                <Download className="h-3.5 w-3.5" />
                <span>开始下载安装</span>
              </button>
            </div>
          </div>
        )}
      </dialog>
        </>
      )}
    </div>
  );
}

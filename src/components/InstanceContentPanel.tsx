import {
  AlignJustify,
  ArrowLeft,
  ArrowUpCircle,
  Clock,
  Download,
  Flame,
  FolderOpen,
  FolderPlus,
  Grid2x2,
  Languages,
  LayoutGrid,
  LayoutList,
  List,
  Loader2,
  Package,
  RefreshCw,
  Search,
  Sparkles,
  Trash2,
  TrendingUp,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, formatError, isTauriRuntime } from '../api/tauri';
import { useAppStore } from '../store/appStore';
import { InstanceSavesPanel } from './InstanceSavesPanel';
import { InstanceScreenshotsPanel } from './InstanceScreenshotsPanel';
import {
  usePersistedViewMode,
  ViewModeMenu,
  type ViewModeOption,
} from './ViewModeMenu';
import type {
  ContentKind,
  ContentUpdateCandidate,
  LocalContentItem,
  LocalVersionSummary,
  RemoteContentHit,
  RemoteContentSource,
  RemoteContentVersion,
  RemoteSortBy,
  ZhDictStatus,
} from '../types/launcher';

type LocalContentViewMode = 'compact' | 'tiles' | 'details' | 'content';
type RemoteContentViewMode = 'largeIcons' | 'compact' | 'tiles' | 'details' | 'content';

const LOCAL_VIEW_OPTIONS: readonly ViewModeOption<LocalContentViewMode>[] = [
  { id: 'compact', label: '紧凑列表', hint: '高密度', icon: List },
  { id: 'tiles', label: '平铺', hint: '默认', icon: LayoutGrid },
  { id: 'details', label: '详细信息', hint: '表格', icon: AlignJustify },
  { id: 'content', label: '内容详览', hint: '完整介绍', icon: LayoutList },
];

const REMOTE_VIEW_OPTIONS: readonly ViewModeOption<RemoteContentViewMode>[] = [
  { id: 'largeIcons', label: '大图标', hint: '卡片墙', icon: Grid2x2 },
  { id: 'compact', label: '紧凑列表', hint: '高密度', icon: List },
  { id: 'tiles', label: '平铺', hint: '默认', icon: LayoutGrid },
  { id: 'details', label: '详细信息', hint: '表格', icon: AlignJustify },
  { id: 'content', label: '内容详览', hint: '完整介绍', icon: LayoutList },
];

interface Props {
  version: LocalVersionSummary;
  gameDir: string;
  onBack: () => void;
}

const KIND_TABS: { id: ContentKind; label: string; subdir: string }[] = [
  { id: 'mod', label: 'Mod 模组', subdir: 'mods' },
  { id: 'shader', label: '光影包', subdir: 'shaderpacks' },
  { id: 'resourcePack', label: '资源包', subdir: 'resourcepacks' },
];

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function InstanceContentPanel({ version, gameDir, onBack }: Props) {
  const { pushToast, setActiveTab, setSettingsTab } = useAppStore();
  const [section, setSection] = useState<'content' | 'saves' | 'screenshots'>('content');
  const [kind, setKind] = useState<ContentKind>('mod');
  const [viewMode, setViewMode] = useState<'local' | 'remote'>('local');
  const [localViewMode, setLocalViewMode] = usePersistedViewMode<LocalContentViewMode>(
    'arcmc.view.content.local',
    'tiles',
    ['compact', 'tiles', 'details', 'content'],
  );
  const [remoteViewMode, setRemoteViewMode] = usePersistedViewMode<RemoteContentViewMode>(
    'arcmc.view.content.remote',
    'tiles',
    ['largeIcons', 'compact', 'tiles', 'details', 'content'],
  );
  const [localItems, setLocalItems] = useState<LocalContentItem[]>([]);
  const [loadingLocal, setLoadingLocal] = useState(false);
  const [localFilter, setLocalFilter] = useState('');
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [updates, setUpdates] = useState<Record<string, ContentUpdateCandidate>>({});
  const [updatingFile, setUpdatingFile] = useState<string | null>(null);
  const [updatingAll, setUpdatingAll] = useState(false);
  const [updateAllProgress, setUpdateAllProgress] = useState<{ done: number; total: number } | null>(
    null,
  );

  const [source, setSource] = useState<RemoteContentSource>('modrinth');
  const [sortBy, setSortBy] = useState<RemoteSortBy>('downloads');
  const [hasCfKey, setHasCfKey] = useState(false);
  const [query, setQuery] = useState('');
  const [searching, setSearching] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hasMore, setHasMore] = useState(false);
  const [hits, setHits] = useState<RemoteContentHit[]>([]);
  const [installingId, setInstallingId] = useState<string | null>(null);
  const [expandedProject, setExpandedProject] = useState<string | null>(null);
  const [versionsMap, setVersionsMap] = useState<Record<string, RemoteContentVersion[]>>({});
  const [loadingVersionsId, setLoadingVersionsId] = useState<string | null>(null);
  const [zhDictStatus, setZhDictStatus] = useState<ZhDictStatus | null>(null);
  const [refreshingDict, setRefreshingDict] = useState(false);
  const searchSeqRef = useRef(0);
  const PAGE_SIZE = 20;

  const loaderArg =
    version.loaderKind && version.loaderKind !== 'vanilla' ? version.loaderKind : null;

  const runRemoteSearch = useCallback(
    async (opts: {
      nextSource?: RemoteContentSource;
      nextSort?: RemoteSortBy;
      nextQuery?: string;
      offset?: number;
      append?: boolean;
    }) => {
      const targetSource = opts.nextSource ?? source;
      const targetSort = opts.nextSort ?? sortBy;
      const targetQuery = opts.nextQuery ?? query;
      const targetOffset = opts.offset ?? 0;

      if (targetSource === 'curseforge' && !hasCfKey) {
        setHits([]);
        setHasMore(false);
        return;
      }

      const seq = ++searchSeqRef.current;
      if (opts.append) setLoadingMore(true);
      else setSearching(true);
      try {
        const res = await api.searchRemoteContent({
          source: targetSource,
          query: targetQuery,
          kind,
          mcVersion: version.mcVersion,
          loader: loaderArg,
          sortBy: targetSort,
          offset: targetOffset,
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
    [source, sortBy, query, hasCfKey, kind, version.mcVersion, loaderArg, pushToast],
  );

  const refreshLocal = useCallback(async () => {
    setLoadingLocal(true);
    try {
      const list = await api.listLocalContent(version.id, kind);
      setLocalItems(list);
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setLoadingLocal(false);
    }
  }, [version.id, kind, pushToast]);

  useEffect(() => {
    setUpdates({});
    setHits([]);
    setVersionsMap({});
    setExpandedProject(null);
    let cancelled = false;
    setLoadingLocal(true);
    api
      .listLocalContent(version.id, kind)
      .then((list) => {
        if (!cancelled) setLocalItems(list);
      })
      .catch((e) => {
        if (!cancelled) pushToast('error', formatError(e));
      })
      .finally(() => {
        if (!cancelled) setLoadingLocal(false);
      });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [version.id, kind]);

  // Auto-load leaderboard when entering panel, switching category, source, or ranking pill
  useEffect(() => {
    if (source === 'curseforge' && !hasCfKey) {
      setHits([]);
      setHasMore(false);
      return;
    }
    runRemoteSearch({ offset: 0, append: false });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [version.id, kind, source, sortBy, hasCfKey]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    api
      .hasCurseforgeApiKey()
      .then(setHasCfKey)
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!isTauriRuntime() || typeof api.getZhDictStatus !== 'function') return;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | null = null;
    let attempts = 0;

    const pollStatus = async (wasBuiltin: boolean) => {
      try {
        const st = await api.getZhDictStatus();
        if (cancelled) return;
        setZhDictStatus(st);
        if (wasBuiltin && st.source === 'community') {
          runRemoteSearch({ offset: 0, append: false });
          refreshLocal();
          return;
        }
        if (st.syncing && attempts < 10) {
          attempts += 1;
          timer = setTimeout(() => pollStatus(st.source !== 'community'), 2000);
        }
      } catch {
        // Ignore dictionary status errors in preview/test environments
      }
    };

    pollStatus(false);
    return () => {
      cancelled = true;
      if (timer) clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleRefreshZhDict = async () => {
    setRefreshingDict(true);
    try {
      const st = await api.refreshZhDict();
      setZhDictStatus(st);
      pushToast('success', `中文 Mod 词库已更新（共 ${st.entryCount.toLocaleString()} 条）`);
      await Promise.all([runRemoteSearch({ offset: 0, append: false }), refreshLocal()]);
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setRefreshingDict(false);
    }
  };

  const filteredLocal = useMemo(() => {
    const q = localFilter.trim().toLowerCase();
    if (!q) return localItems;
    return localItems.filter(
      (item) =>
        item.displayName.toLowerCase().includes(q) ||
        (item.zhTitle ?? '').toLowerCase().includes(q) ||
        item.fileName.toLowerCase().includes(q) ||
        (item.modId ?? '').toLowerCase().includes(q),
    );
  }, [localItems, localFilter]);

  const handleToggle = async (item: LocalContentItem) => {
    try {
      const updated = await api.toggleLocalContent(version.id, kind, item.fileName, !item.enabled);
      setLocalItems((prev) =>
        prev.map((x) => (x.fileName === item.fileName ? updated : x)),
      );
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const handleDelete = async (item: LocalContentItem) => {
    try {
      await api.deleteLocalContent(version.id, kind, item.fileName);
      setLocalItems((prev) => prev.filter((x) => x.fileName !== item.fileName));
      pushToast('info', `已删除 ${item.displayName}`);
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const handleImportLocal = async () => {
    const files = await api.pickContentFiles(kind);
    if (!files.length) return;
    try {
      const count = await api.importLocalContentFiles(version.id, kind, files);
      pushToast('success', `已导入 ${count} 个本地文件`);
      await refreshLocal();
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const handleCheckUpdates = async () => {
    setCheckingUpdates(true);
    try {
      const found = await api.checkContentUpdates({
        versionId: version.id,
        kind,
        mcVersion: version.mcVersion,
        loader: loaderArg,
      });
      const map: Record<string, ContentUpdateCandidate> = {};
      for (const c of found) {
        map[c.localFileName] = c;
      }
      setUpdates(map);
      pushToast(
        found.length > 0 ? 'success' : 'info',
        found.length > 0 ? `检测到 ${found.length} 个可更新项目` : '当前全部内容均已是最新兼容版本',
      );
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setCheckingUpdates(false);
    }
  };

  const handleApplyUpdate = async (candidate: ContentUpdateCandidate) => {
    setUpdatingFile(candidate.localFileName);
    try {
      const nextName = await api.applyContentUpdate({
        versionId: version.id,
        kind,
        candidate,
      });
      setUpdates((prev) => {
        const copy = { ...prev };
        delete copy[candidate.localFileName];
        return copy;
      });
      pushToast('success', `已更新至 ${nextName}`);
      await refreshLocal();
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setUpdatingFile(null);
    }
  };

  const handleApplyAllUpdates = async () => {
    const candidates = Object.values(updates);
    if (candidates.length === 0 || updatingAll) return;

    setUpdatingAll(true);
    setUpdateAllProgress({ done: 0, total: candidates.length });
    let succeeded = 0;
    let failed = 0;

    for (let i = 0; i < candidates.length; i += 1) {
      const candidate = candidates[i];
      setUpdatingFile(candidate.localFileName);
      try {
        await api.applyContentUpdate({
          versionId: version.id,
          kind,
          candidate,
        });
        succeeded += 1;
        setUpdates((prev) => {
          const copy = { ...prev };
          delete copy[candidate.localFileName];
          return copy;
        });
      } catch {
        failed += 1;
      } finally {
        setUpdateAllProgress({ done: i + 1, total: candidates.length });
      }
    }

    setUpdatingFile(null);
    setUpdatingAll(false);
    setUpdateAllProgress(null);

    if (succeeded > 0) {
      await refreshLocal();
    }
    if (failed === 0) {
      pushToast('success', `已批量更新 ${succeeded} 个项目`);
    } else {
      pushToast('info', `批量更新完成：成功 ${succeeded} 个，失败 ${failed} 个`);
    }
  };

  const handleSearch = async () => {
    await runRemoteSearch({ offset: 0, append: false });
  };

  const handleLoadMore = async () => {
    await runRemoteSearch({ offset: hits.length, append: true });
  };

  const sortOptions: { id: RemoteSortBy; label: string; icon: typeof Flame }[] = [
    { id: 'downloads', label: '下载量排行', icon: TrendingUp },
    { id: 'follows', label: '热度排行', icon: Flame },
    {
      id: 'newest',
      label: kind === 'mod' ? '最新模组' : kind === 'shader' ? '最新光影' : '最新资源包',
      icon: Sparkles,
    },
    { id: 'updated', label: '最近更新', icon: Clock },
    { id: 'relevance', label: '相关度', icon: Search },
  ];

  const fetchVersionsForHit = async (hit: RemoteContentHit): Promise<RemoteContentVersion[]> => {
    const key = `${hit.source}:${hit.projectId}`;
    if (versionsMap[key]) return versionsMap[key];
    setLoadingVersionsId(hit.projectId);
    try {
      const list = await api.listRemoteContentVersions({
        source: hit.source,
        projectId: hit.projectId,
        kind,
        mcVersion: version.mcVersion,
        loader: loaderArg,
      });
      setVersionsMap((prev) => ({ ...prev, [key]: list }));
      return list;
    } finally {
      setLoadingVersionsId(null);
    }
  };

  const handleInstallVersion = async (remoteVersion: RemoteContentVersion) => {
    setInstallingId(remoteVersion.projectId);
    try {
      const res = await api.installRemoteContent({
        versionId: version.id,
        kind,
        mcVersion: version.mcVersion,
        loader: loaderArg,
        remoteVersion,
      });
      const depNote =
        res.installedDependencies.length > 0
          ? `（自动安装前置：${res.installedDependencies.join(', ')}）`
          : '';
      const replaceNote =
        res.replacedFiles.length > 0 ? `（已替换旧版 ${res.replacedFiles.length} 个）` : '';
      pushToast('success', `已安装 ${res.installedFileName}${depNote}${replaceNote}`);
      await refreshLocal();
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setInstallingId(null);
    }
  };

  const handleQuickInstall = async (hit: RemoteContentHit) => {
    setInstallingId(hit.projectId);
    try {
      const list = await fetchVersionsForHit(hit);
      if (list.length === 0) {
        pushToast('info', `未找到匹配 MC ${version.mcVersion} 的兼容文件`);
        return;
      }
      await handleInstallVersion(list[0]);
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setInstallingId(null);
    }
  };

  const handleExpandVersions = async (hit: RemoteContentHit) => {
    if (expandedProject === hit.projectId) {
      setExpandedProject(null);
      return;
    }
    setExpandedProject(hit.projectId);
    try {
      await fetchVersionsForHit(hit);
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const currentTabMeta = KIND_TABS.find((t) => t.id === kind)!;

  const renderLocalActions = (
    item: LocalContentItem,
    upd?: ContentUpdateCandidate,
  ) => (
    <div className="flex shrink-0 items-center justify-end gap-1.5">
      {upd && (
        <button
          type="button"
          disabled={updatingAll || updatingFile === item.fileName}
          onClick={() => handleApplyUpdate(upd)}
          className="btn-accent whitespace-nowrap rounded-lg px-2 py-1 text-[11px] font-semibold"
        >
          {updatingFile === item.fileName
            ? '更新中...'
            : `更新至 ${upd.latestVersionNumber}`}
        </button>
      )}
      <button
        type="button"
        onClick={() => handleToggle(item)}
        className="whitespace-nowrap rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] font-medium hover:border-[var(--accent)]"
      >
        {item.enabled ? '禁用' : '启用'}
      </button>
      <button
        type="button"
        onClick={() => handleDelete(item)}
        aria-label={`删除 ${item.displayName}`}
        className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-rose-500/20 hover:text-rose-400"
      >
        <Trash2 className="h-3.5 w-3.5" />
      </button>
    </div>
  );

  const renderRemoteActions = (
    hit: RemoteContentHit,
    expanded: boolean,
    row = false,
    alignEnd = false,
  ) => (
    <div
      className={`flex shrink-0 ${
        row ? `items-center gap-1.5 ${alignEnd ? 'justify-end' : ''}` : 'flex-col gap-1'
      }`}
    >
      <button
        type="button"
        disabled={installingId === hit.projectId}
        onClick={() => handleQuickInstall(hit)}
        className="btn-accent flex shrink-0 items-center justify-center gap-1 whitespace-nowrap rounded-lg px-2.5 py-1.5 text-[11px] font-semibold"
      >
        {installingId === hit.projectId ? (
          <Loader2 className="h-3 w-3 animate-spin" />
        ) : (
          <Download className="h-3 w-3" />
        )}
        一键安装
      </button>
      <button
        type="button"
        onClick={() => handleExpandVersions(hit)}
        className="shrink-0 whitespace-nowrap rounded-lg border border-[var(--border-subtle)] px-2 py-1 text-[10px] text-[var(--text-secondary)] hover:border-[var(--accent)]"
      >
        {expanded ? '收起版本' : '选版本'}
      </button>
    </div>
  );

  const renderExpandedVersions = (
    hit: RemoteContentHit,
    vers: RemoteContentVersion[],
  ) => (
    <div className="flex flex-col gap-1 border-t border-[var(--border-subtle)] pt-2">
      {loadingVersionsId === hit.projectId ? (
        <div className="py-2 text-center text-[11px] text-[var(--text-secondary)]">
          正在加载兼容版本列表...
        </div>
      ) : vers.length === 0 ? (
        <div className="py-2 text-center text-[11px] text-[var(--text-secondary)]">
          暂无匹配 MC {version.mcVersion} 的文件
        </div>
      ) : (
        vers.slice(0, 8).map((v) => (
          <div
            key={v.versionId}
            className="flex items-center justify-between gap-2 rounded-lg bg-black/20 px-2.5 py-1.5 text-[11px]"
          >
            <div className="min-w-0 flex-1 truncate">
              <span className="font-mono font-semibold">{v.versionNumber}</span>
              <span className="ml-2 text-[10px] text-[var(--text-secondary)]">
                {v.fileName}
              </span>
            </div>
            <button
              type="button"
              disabled={installingId === hit.projectId}
              onClick={() => handleInstallVersion(v)}
              className="rounded-md bg-[var(--accent-soft)] px-2 py-0.5 text-[10px] font-semibold text-[var(--accent)] hover:opacity-90"
            >
              安装此版
            </button>
          </div>
        ))
      )}
    </div>
  );

  return (
    <div className="flex flex-col gap-5 pb-10">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={onBack}
            className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-2 text-xs font-medium hover:border-[var(--accent)]"
          >
            <ArrowLeft className="h-3.5 w-3.5" />
            返回版本列表
          </button>
          <div>
            <h1 className="text-xl font-bold tracking-tight">内容管理：{version.id}</h1>
            <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[11px]">
              <span className="rounded-md bg-[var(--accent-soft)] px-2 py-0.5 font-semibold uppercase text-[var(--accent)]">
                {version.loaderKind}
              </span>
              <span className="rounded-md bg-white/10 px-2 py-0.5 text-[var(--text-secondary)]">
                MC {version.mcVersion}
              </span>
              <span className="font-mono text-[var(--text-secondary)]">
                {gameDir}\
                {section === 'saves'
                  ? 'saves'
                  : section === 'screenshots'
                    ? 'screenshots'
                    : currentTabMeta.subdir}
              </span>
            </div>
          </div>
        </div>

        {section === 'content' && (
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => api.openPathInExplorer(`${gameDir}\\${currentTabMeta.subdir}`)}
              className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-2 text-xs font-medium hover:border-[var(--accent)]"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              打开目录
            </button>
            <button
              type="button"
              onClick={handleImportLocal}
              className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-2 text-xs font-medium hover:border-[var(--accent)]"
            >
              <FolderPlus className="h-3.5 w-3.5" />
              导入本地文件
            </button>
          </div>
        )}
      </div>

      {/* Category Tabs + View Mode Switcher */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          {KIND_TABS.map((tab) => (
            <button
              key={tab.id}
              type="button"
              onClick={() => {
                setSection('content');
                setKind(tab.id);
              }}
              className={`rounded-xl px-4 py-2 text-xs font-semibold transition ${
                section === 'content' && kind === tab.id
                  ? 'btn-accent'
                  : 'border border-[var(--border-subtle)] text-[var(--text-secondary)] hover:border-[var(--accent)]'
              }`}
            >
              {tab.label}
            </button>
          ))}
          <button
            type="button"
            onClick={() => setSection('saves')}
            className={`rounded-xl px-4 py-2 text-xs font-semibold transition ${
              section === 'saves'
                ? 'btn-accent'
                : 'border border-[var(--border-subtle)] text-[var(--text-secondary)] hover:border-[var(--accent)]'
            }`}
          >
            存档备份
          </button>
          <button
            type="button"
            onClick={() => setSection('screenshots')}
            className={`rounded-xl px-4 py-2 text-xs font-semibold transition ${
              section === 'screenshots'
                ? 'btn-accent'
                : 'border border-[var(--border-subtle)] text-[var(--text-secondary)] hover:border-[var(--accent)]'
            }`}
          >
            游戏截图
          </button>
        </div>

        {section === 'content' && (
          <div className="flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] bg-black/15 p-1 text-xs">
            <button
              type="button"
              onClick={() => setViewMode('local')}
              className={`flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 font-semibold transition ${
                viewMode === 'local'
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
              }`}
            >
              <Package className="h-3.5 w-3.5" />
              <span>已安装 ({localItems.length})</span>
            </button>
            <button
              type="button"
              onClick={() => setViewMode('remote')}
              className={`flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 font-semibold transition ${
                viewMode === 'remote'
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
              }`}
            >
              <Sparkles className="h-3.5 w-3.5" />
              <span>在线市场</span>
            </button>
          </div>
        )}
      </div>

      {section === 'saves' && (
        <div key="saves" className="tab-panel-enter flex min-h-0 flex-1 flex-col">
          <InstanceSavesPanel versionId={version.id} gameDir={gameDir} />
        </div>
      )}

      {section === 'screenshots' && (
        <div key="screenshots" className="tab-panel-enter flex min-h-0 flex-1 flex-col">
          <InstanceScreenshotsPanel versionId={version.id} gameDir={gameDir} />
        </div>
      )}

      {/* Full-width Local Installed Content */}
      {section === 'content' && viewMode === 'local' && (
        <section key="local" className="glass-card tab-panel-enter flex flex-col gap-3 rounded-2xl p-5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="flex items-center gap-2 text-sm font-bold">
              <Package className="h-4 w-4 text-[var(--accent)]" />
              已安装 {currentTabMeta.label}（{localItems.length}）
            </h2>
            <div className="flex items-center gap-1.5">
              {Object.keys(updates).length > 0 && (
                <button
                  type="button"
                  onClick={handleApplyAllUpdates}
                  disabled={updatingAll || checkingUpdates || Boolean(updatingFile)}
                  className="btn-accent flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-xs font-semibold disabled:opacity-50"
                >
                  {updatingAll ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <ArrowUpCircle className="h-3.5 w-3.5" />
                  )}
                  {updatingAll && updateAllProgress
                    ? `更新中 (${updateAllProgress.done}/${updateAllProgress.total})...`
                    : `一键更新全部 (${Object.keys(updates).length})`}
                </button>
              )}
              <button
                type="button"
                onClick={handleCheckUpdates}
                disabled={checkingUpdates || updatingAll || localItems.length === 0}
                className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs font-medium hover:border-[var(--accent)] disabled:opacity-50"
              >
                <ArrowUpCircle className={`h-3.5 w-3.5 ${checkingUpdates ? 'animate-spin' : ''}`} />
                检查更新
              </button>
              <button
                type="button"
                onClick={refreshLocal}
                className="rounded-lg border border-[var(--border-subtle)] p-1.5 hover:border-[var(--accent)]"
                aria-label="刷新列表"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${loadingLocal ? 'animate-spin' : ''}`} />
              </button>
              <ViewModeMenu
                value={localViewMode}
                options={LOCAL_VIEW_OPTIONS}
                onChange={setLocalViewMode}
              />
            </div>
          </div>

          <input
            type="search"
            placeholder="筛选本地中文名、英文名或 Mod ID..."
            value={localFilter}
            onChange={(e) => setLocalFilter(e.target.value)}
            className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 text-xs outline-none focus:border-[var(--accent)]"
          />

          {filteredLocal.length === 0 ? (
            <div className="rounded-xl border border-dashed border-[var(--border-subtle)] p-8 text-center text-xs text-[var(--text-secondary)]">
              暂无已安装的{currentTabMeta.label}，可切换至「在线市场」搜索下载或点击上方导入本地文件。
            </div>
          ) : localViewMode === 'compact' ? (
            <div
              key="local-compact"
              className="tab-panel-enter grid grid-cols-1 gap-1.5 xl:grid-cols-2"
            >
              {filteredLocal.map((item) => {
                const upd = updates[item.fileName];
                return (
                  <div
                    key={item.fileName}
                    className={`flex items-center justify-between gap-2 rounded-lg border px-3 py-2 transition ${
                      item.enabled
                        ? 'border-[var(--border-subtle)] bg-white/[0.02]'
                        : 'border-[var(--border-subtle)] bg-black/20 opacity-65'
                    }`}
                  >
                    <div className="flex min-w-0 flex-1 items-center gap-2">
                      <span
                        className={`h-2 w-2 shrink-0 rounded-full ${
                          item.enabled ? 'bg-emerald-400' : 'bg-amber-400'
                        }`}
                      />
                      <span className="truncate text-xs font-semibold">
                        {item.zhTitle || item.displayName}
                      </span>
                      {item.version && (
                        <span className="shrink-0 rounded bg-white/10 px-1.5 py-0.5 font-mono text-[10px]">
                          {item.version}
                        </span>
                      )}
                    </div>
                    {renderLocalActions(item, upd)}
                  </div>
                );
              })}
            </div>
          ) : localViewMode === 'details' ? (() => {
            const hasLocalUpdates = filteredLocal.some((item) => Boolean(updates[item.fileName]));
            const localDetailsCols = hasLocalUpdates
              ? 'grid-cols-[minmax(0,1fr)_100px_180px_210px]'
              : 'grid-cols-[minmax(0,1fr)_100px_180px_96px]';
            return (
              <div key="local-details" className="tab-panel-enter flex flex-col">
                <div
                  className={`grid ${localDetailsCols} items-center gap-3 border-b border-[var(--border-subtle)] px-3 py-2 text-[11px] font-semibold text-[var(--text-secondary)]`}
                >
                  <span>名称</span>
                  <span>版本</span>
                  <span>文件与大小</span>
                  <span className="text-right">操作</span>
                </div>
                <div className="divide-y divide-[var(--border-subtle)]/60">
                  {filteredLocal.map((item) => {
                    const upd = updates[item.fileName];
                    return (
                      <div
                        key={item.fileName}
                        className={`grid ${localDetailsCols} items-center gap-3 px-3 py-2.5 transition ${
                          item.enabled ? '' : 'opacity-65'
                        }`}
                      >
                        <div className="flex min-w-0 items-center gap-1.5">
                          <span className="truncate text-xs font-semibold">
                            {item.zhTitle || item.displayName}
                          </span>
                          {item.zhTitle && (
                            <span className="truncate text-[10px] text-[var(--text-secondary)]">
                              {item.displayName}
                            </span>
                          )}
                          {!item.enabled && (
                            <span className="shrink-0 rounded bg-amber-500/20 px-1.5 py-0.5 text-[10px] text-amber-300">
                              已禁用
                            </span>
                          )}
                        </div>
                        <span className="truncate font-mono text-[11px] text-[var(--text-secondary)]">
                          {item.version || '-'}
                        </span>
                        <span
                          title={item.fileName}
                          className="truncate font-mono text-[10px] text-[var(--text-secondary)]"
                        >
                          {item.fileName} · {formatSize(item.sizeBytes)}
                        </span>
                        {renderLocalActions(item, upd)}
                      </div>
                    );
                  })}
                </div>
              </div>
            );
          })() : localViewMode === 'content' ? (
            <div
              key="local-content"
              className="tab-panel-enter grid grid-cols-1 gap-3 lg:grid-cols-2"
            >
              {filteredLocal.map((item) => {
                const upd = updates[item.fileName];
                return (
                  <div
                    key={item.fileName}
                    className={`flex flex-col justify-between gap-3 rounded-xl border p-4 transition ${
                      item.enabled
                        ? 'border-[var(--border-subtle)] bg-white/[0.02]'
                        : 'border-[var(--border-subtle)] bg-black/20 opacity-65'
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-sm font-bold">
                          {item.zhTitle || item.displayName}
                        </span>
                        {item.zhTitle && (
                          <span className="text-xs text-[var(--text-secondary)]">
                            {item.displayName}
                          </span>
                        )}
                        {item.modId && (
                          <span className="rounded bg-white/10 px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                            {item.modId}
                          </span>
                        )}
                        {item.version && (
                          <span className="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--accent)]">
                            {item.version}
                          </span>
                        )}
                        {!item.enabled && (
                          <span className="rounded bg-amber-500/20 px-1.5 py-0.5 text-[10px] text-amber-300">
                            已禁用
                          </span>
                        )}
                      </div>
                      <div className="mt-1 truncate font-mono text-[10px] text-[var(--text-secondary)]">
                        {item.fileName} · {formatSize(item.sizeBytes)}
                      </div>
                      {item.description && (
                        <p className="mt-2 line-clamp-3 text-xs leading-relaxed text-[var(--text-secondary)]">
                          {item.description}
                        </p>
                      )}
                    </div>
                    <div className="flex justify-end border-t border-[var(--border-subtle)]/60 pt-2.5">
                      {renderLocalActions(item, upd)}
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div
              key="local-tiles"
              className="tab-panel-enter grid grid-cols-1 gap-3 lg:grid-cols-2"
            >
              {filteredLocal.map((item) => {
                const upd = updates[item.fileName];
                return (
                  <div
                    key={item.fileName}
                    className={`flex items-center justify-between gap-3 rounded-xl border p-3.5 transition ${
                      item.enabled
                        ? 'border-[var(--border-subtle)] bg-white/[0.02]'
                        : 'border-[var(--border-subtle)] bg-black/20 opacity-65'
                    }`}
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="truncate text-xs font-semibold">
                          {item.zhTitle || item.displayName}
                        </span>
                        {item.zhTitle && (
                          <span className="truncate text-[10px] text-[var(--text-secondary)]">
                            {item.displayName}
                          </span>
                        )}
                        {item.version && (
                          <span className="rounded bg-white/10 px-1.5 py-0.5 font-mono text-[10px]">
                            {item.version}
                          </span>
                        )}
                        {!item.enabled && (
                          <span className="rounded bg-amber-500/20 px-1.5 py-0.5 text-[10px] text-amber-300">
                            已禁用
                          </span>
                        )}
                      </div>
                      <div className="mt-0.5 truncate font-mono text-[10px] text-[var(--text-secondary)]">
                        {item.fileName} · {formatSize(item.sizeBytes)}
                      </div>
                      {item.description && (
                        <div className="mt-0.5 line-clamp-1 text-[11px] text-[var(--text-secondary)]">
                          {item.description}
                        </div>
                      )}
                    </div>

                    {renderLocalActions(item, upd)}
                  </div>
                );
              })}
            </div>
          )}
        </section>
      )}

      {/* Full-width Online Market (Modrinth / CurseForge) */}
      {section === 'content' && viewMode === 'remote' && (
        <section key="remote" className="glass-card tab-panel-enter flex flex-col gap-3 rounded-2xl p-5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="flex items-center gap-2 text-sm font-bold">
              <Sparkles className="h-4 w-4 text-[var(--accent)]" />
              在线获取（自动匹配 MC {version.mcVersion}
              {loaderArg ? ` · ${loaderArg}` : ''}）
            </h2>
            <div className="flex flex-wrap items-center gap-2">
              <div className="flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] p-0.5 text-[11px]">
                <button
                  type="button"
                  onClick={() => setSource('modrinth')}
                  className={`rounded-lg px-2.5 py-1 font-semibold ${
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
                  className={`rounded-lg px-2.5 py-1 font-semibold ${
                    source === 'curseforge'
                      ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                      : 'text-[var(--text-secondary)]'
                  }`}
                >
                  CurseForge
                </button>
              </div>
              <ViewModeMenu
                value={remoteViewMode}
                options={REMOTE_VIEW_OPTIONS}
                onChange={setRemoteViewMode}
              />
            </div>
          </div>

          {source === 'curseforge' && !hasCfKey && (
            <div className="flex items-center justify-between gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-xs text-amber-200">
              <span>搜索 CurseForge 需先在「全局设置」填写可选 API Key（Modrinth 免 Key）。</span>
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
            <input
              type="search"
              placeholder={
                source === 'modrinth'
                  ? `支持中文/英文搜索 Modrinth ${currentTabMeta.label}（如 机械动力、钠、小地图、光影）...`
                  : `支持中文/英文搜索 CurseForge ${currentTabMeta.label}（如 暮色森林、农夫乐事）...`
              }
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') handleSearch();
              }}
              className="selectable flex-1 rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 text-xs outline-none focus:border-[var(--accent)]"
            />
            <button
              type="button"
              onClick={handleSearch}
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

          {/* Ranking / Sort Pills + Chinese Dictionary Status */}
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              {sortOptions.map(({ id, label, icon: Icon }) => {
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

            <button
              type="button"
              onClick={handleRefreshZhDict}
              disabled={refreshingDict || zhDictStatus?.syncing}
              title="从开源社区同步最新中文 Mod 译名库"
              className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2 py-1 text-[10px] text-[var(--text-secondary)] transition hover:border-[var(--accent)] hover:text-[var(--text-primary)] disabled:opacity-60"
            >
              <Languages className="h-3 w-3 text-[var(--accent)]" />
              {refreshingDict || zhDictStatus?.syncing ? (
                <span>同步词库中...</span>
              ) : zhDictStatus ? (
                <span>
                  {zhDictStatus.source === 'community' ? '中文词库' : '内置词库'}{' '}
                  {zhDictStatus.entryCount.toLocaleString()} 条
                </span>
              ) : (
                <span>中文搜索已就绪</span>
              )}
              <RefreshCw
                className={`h-2.5 w-2.5 ${refreshingDict || zhDictStatus?.syncing ? 'animate-spin' : ''}`}
              />
            </button>
          </div>

          {searching && hits.length === 0 ? (
            <div className="flex items-center justify-center gap-2 rounded-xl border border-dashed border-[var(--border-subtle)] p-8 text-xs text-[var(--text-secondary)]">
              <Loader2 className="h-4 w-4 animate-spin" />
              <span>正在加载排行榜...</span>
            </div>
          ) : hits.length === 0 ? (
            <div className="rounded-xl border border-dashed border-[var(--border-subtle)] p-8 text-center text-xs text-[var(--text-secondary)]">
              暂无匹配结果，可切换排序榜单或调整搜索关键词。
            </div>
          ) : (
            <div className="flex flex-col gap-3">
              {remoteViewMode === 'largeIcons' ? (
                <div
                  key="remote-large"
                  className="tab-panel-enter grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4"
                >
                  {hits.map((hit, idx) => {
                    const vKey = `${hit.source}:${hit.projectId}`;
                    const expanded = expandedProject === hit.projectId;
                    const vers = versionsMap[vKey] ?? [];
                    const showRankBadge = !query.trim() && sortBy !== 'relevance';
                    return (
                      <div
                        key={`${vKey}-${idx}`}
                        className="relative flex flex-col justify-between gap-3 rounded-2xl border border-[var(--border-subtle)] bg-white/[0.02] p-4 transition hover:border-[var(--accent)]"
                      >
                        {showRankBadge && (
                          <span
                            className={`absolute right-3 top-3 rounded px-1.5 py-0.5 font-mono text-[10px] font-bold ${
                              idx < 3
                                ? 'bg-amber-500/20 text-amber-300'
                                : 'bg-white/10 text-[var(--text-secondary)]'
                            }`}
                          >
                            #{idx + 1}
                          </span>
                        )}
                        <div className="flex flex-col items-center text-center">
                          {hit.iconUrl ? (
                            <img
                              src={hit.iconUrl}
                              alt={hit.title}
                              className="h-14 w-14 rounded-xl bg-black/20 object-cover shadow-md"
                            />
                          ) : (
                            <div className="flex h-14 w-14 items-center justify-center rounded-xl bg-white/10 text-lg font-bold">
                              {hit.title.slice(0, 1).toUpperCase()}
                            </div>
                          )}
                          <div className="mt-2.5 w-full truncate text-xs font-bold">
                            {hit.zhTitle || hit.title}
                          </div>
                          {hit.zhTitle && (
                            <div className="w-full truncate text-[10px] text-[var(--text-secondary)]">
                              {hit.title}
                            </div>
                          )}
                          <div className="mt-1 text-[10px] text-[var(--text-secondary)]">
                            {hit.downloads.toLocaleString()} 次下载
                          </div>
                        </div>
                        <div className="flex flex-col gap-1.5">
                          {renderRemoteActions(hit, expanded, true)}
                          {expanded && renderExpandedVersions(hit, vers)}
                        </div>
                      </div>
                    );
                  })}
                </div>
              ) : remoteViewMode === 'compact' ? (
                <div key="remote-compact" className="tab-panel-enter flex flex-col gap-1.5">
                  {hits.map((hit, idx) => {
                    const vKey = `${hit.source}:${hit.projectId}`;
                    const expanded = expandedProject === hit.projectId;
                    const vers = versionsMap[vKey] ?? [];
                    const showRankBadge = !query.trim() && sortBy !== 'relevance';
                    return (
                      <div
                        key={`${vKey}-${idx}`}
                        className="flex flex-col gap-2 rounded-lg border border-[var(--border-subtle)] bg-white/[0.02] px-3 py-2"
                      >
                        <div className="flex items-center justify-between gap-3">
                          <div className="flex min-w-0 flex-1 items-center gap-2">
                            {hit.iconUrl ? (
                              <img
                                src={hit.iconUrl}
                                alt={hit.title}
                                className="h-7 w-7 shrink-0 rounded-md bg-black/20 object-cover"
                              />
                            ) : (
                              <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-white/10 text-[11px] font-bold">
                                {hit.title.slice(0, 1).toUpperCase()}
                              </div>
                            )}
                            {showRankBadge && (
                              <span
                                className={`shrink-0 rounded px-1.5 py-0.5 font-mono text-[10px] font-bold ${
                                  idx < 3
                                    ? 'bg-amber-500/20 text-amber-300'
                                    : 'bg-white/10 text-[var(--text-secondary)]'
                                }`}
                              >
                                #{idx + 1}
                              </span>
                            )}
                            <span className="truncate text-xs font-bold">
                              {hit.zhTitle || hit.title}
                            </span>
                            {hit.zhTitle && (
                              <span className="hidden truncate text-[10px] text-[var(--text-secondary)] sm:inline">
                                {hit.title}
                              </span>
                            )}
                            <span className="ml-auto shrink-0 font-mono text-[10px] text-[var(--text-secondary)]">
                              {hit.downloads.toLocaleString()} 次下载
                            </span>
                          </div>
                          {renderRemoteActions(hit, expanded, true)}
                        </div>
                        {expanded && renderExpandedVersions(hit, vers)}
                      </div>
                    );
                  })}
                </div>
              ) : remoteViewMode === 'details' ? (
                <div key="remote-details" className="tab-panel-enter flex flex-col">
                  <div className="grid grid-cols-[minmax(0,1fr)_110px_104px_156px] items-center gap-3 border-b border-[var(--border-subtle)] px-3 py-2 text-[11px] font-semibold text-[var(--text-secondary)]">
                    <span>名称与简介</span>
                    <span>作者</span>
                    <span className="text-right">下载量</span>
                    <span className="text-right">操作</span>
                  </div>
                  <div className="divide-y divide-[var(--border-subtle)]/60">
                    {hits.map((hit, idx) => {
                      const vKey = `${hit.source}:${hit.projectId}`;
                      const expanded = expandedProject === hit.projectId;
                      const vers = versionsMap[vKey] ?? [];
                      const showRankBadge = !query.trim() && sortBy !== 'relevance';
                      return (
                        <div key={`${vKey}-${idx}`} className="flex flex-col gap-2 px-3 py-2.5">
                          <div className="grid grid-cols-[minmax(0,1fr)_110px_104px_156px] items-center gap-3">
                            <div className="flex min-w-0 items-center gap-2.5">
                              {hit.iconUrl ? (
                                <img
                                  src={hit.iconUrl}
                                  alt={hit.title}
                                  className="h-8 w-8 shrink-0 rounded-lg bg-black/20 object-cover"
                                />
                              ) : (
                                <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-white/10 text-xs font-bold">
                                  {hit.title.slice(0, 1).toUpperCase()}
                                </div>
                              )}
                              <div className="min-w-0 flex-1">
                                <div className="flex items-center gap-1.5">
                                  {showRankBadge && (
                                    <span
                                      className={`shrink-0 rounded px-1.5 py-0.5 font-mono text-[10px] font-bold ${
                                        idx < 3
                                          ? 'bg-amber-500/20 text-amber-300'
                                          : 'bg-white/10 text-[var(--text-secondary)]'
                                      }`}
                                    >
                                      #{idx + 1}
                                    </span>
                                  )}
                                  <span className="truncate text-xs font-bold">
                                    {hit.zhTitle || hit.title}
                                  </span>
                                  {hit.zhTitle && (
                                    <span className="truncate text-[10px] text-[var(--text-secondary)]">
                                      {hit.title}
                                    </span>
                                  )}
                                </div>
                                <p className="line-clamp-1 text-[11px] text-[var(--text-secondary)]">
                                  {hit.description}
                                </p>
                              </div>
                            </div>
                            <span className="truncate text-[11px] text-[var(--text-secondary)]">
                              {hit.author || '-'}
                            </span>
                            <span className="text-right font-mono tabular-nums text-[11px] text-[var(--text-secondary)]">
                              {hit.downloads.toLocaleString()}
                            </span>
                            {renderRemoteActions(hit, expanded, true, true)}
                          </div>
                          {expanded && renderExpandedVersions(hit, vers)}
                        </div>
                      );
                    })}
                  </div>
                </div>
              ) : remoteViewMode === 'content' ? (
                <div key="remote-content" className="tab-panel-enter flex flex-col gap-3">
                  {hits.map((hit, idx) => {
                    const vKey = `${hit.source}:${hit.projectId}`;
                    const expanded = expandedProject === hit.projectId;
                    const vers = versionsMap[vKey] ?? [];
                    const showRankBadge = !query.trim() && sortBy !== 'relevance';
                    return (
                      <div
                        key={`${vKey}-${idx}`}
                        className="flex flex-col gap-3 rounded-2xl border border-[var(--border-subtle)] bg-white/[0.02] p-4"
                      >
                        <div className="flex items-start justify-between gap-4">
                          <div className="flex min-w-0 flex-1 items-start gap-3">
                            {hit.iconUrl ? (
                              <img
                                src={hit.iconUrl}
                                alt={hit.title}
                                className="h-14 w-14 shrink-0 rounded-xl bg-black/20 object-cover"
                              />
                            ) : (
                              <div className="flex h-14 w-14 shrink-0 items-center justify-center rounded-xl bg-white/10 text-base font-bold">
                                {hit.title.slice(0, 1).toUpperCase()}
                              </div>
                            )}
                            <div className="min-w-0 flex-1">
                              <div className="flex flex-wrap items-center gap-2">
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
                                <span className="text-sm font-bold">
                                  {hit.zhTitle || hit.title}
                                </span>
                                {hit.zhTitle && (
                                  <span className="text-xs text-[var(--text-secondary)]">
                                    {hit.title}
                                  </span>
                                )}
                                <span className="text-[11px] text-[var(--text-secondary)]">
                                  {hit.author ? `by ${hit.author} · ` : ''}
                                  {hit.downloads.toLocaleString()} 次下载
                                </span>
                              </div>
                              {hit.categories.length > 0 && (
                                <div className="mt-1.5 flex flex-wrap gap-1">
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
                              <p className="mt-2 line-clamp-3 text-xs leading-relaxed text-[var(--text-secondary)]">
                                {hit.description}
                              </p>
                            </div>
                          </div>
                          {renderRemoteActions(hit, expanded, false)}
                        </div>
                        {expanded && renderExpandedVersions(hit, vers)}
                      </div>
                    );
                  })}
                </div>
              ) : (
                <div
                  key="remote-tiles"
                  className="tab-panel-enter grid grid-cols-1 gap-3 lg:grid-cols-2"
                >
                  {hits.map((hit, idx) => {
                    const vKey = `${hit.source}:${hit.projectId}`;
                    const expanded = expandedProject === hit.projectId;
                    const vers = versionsMap[vKey] ?? [];
                    const showRankBadge = !query.trim() && sortBy !== 'relevance';
                    return (
                      <div
                        key={`${vKey}-${idx}`}
                        className="flex flex-col gap-2 rounded-xl border border-[var(--border-subtle)] bg-white/[0.02] p-3.5"
                      >
                        <div className="flex items-start justify-between gap-3">
                          <div className="flex min-w-0 flex-1 items-start gap-2.5">
                            {hit.iconUrl ? (
                              <img
                                src={hit.iconUrl}
                                alt={hit.title}
                                className="h-10 w-10 shrink-0 rounded-lg bg-black/20 object-cover"
                              />
                            ) : (
                              <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-white/10 text-xs font-bold">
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
                                <span className="truncate text-xs font-bold">
                                  {hit.zhTitle || hit.title}
                                </span>
                                {hit.zhTitle && (
                                  <span className="truncate text-[10px] text-[var(--text-secondary)]">
                                    {hit.title}
                                  </span>
                                )}
                                <span className="text-[10px] text-[var(--text-secondary)]">
                                  {hit.author ? `by ${hit.author} · ` : ''}
                                  {hit.downloads.toLocaleString()} 次下载
                                </span>
                              </div>
                              <p className="mt-0.5 line-clamp-2 text-[11px] text-[var(--text-secondary)]">
                                {hit.description}
                              </p>
                            </div>
                          </div>

                          {renderRemoteActions(hit, expanded, false)}
                        </div>

                        {expanded && renderExpandedVersions(hit, vers)}
                      </div>
                    );
                  })}
                </div>
              )}
              {hasMore && (
                <button
                  type="button"
                  disabled={loadingMore}
                  onClick={handleLoadMore}
                  className="rounded-xl border border-[var(--border-subtle)] py-2.5 text-xs font-medium text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)] disabled:opacity-50"
                >
                  {loadingMore ? '正在加载更多...' : '加载更多'}
                </button>
              )}
            </div>
          )}
        </section>
      )}
    </div>
  );
}

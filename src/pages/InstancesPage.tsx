import {
  AlertTriangle,
  Archive,
  Clock,
  Copy,
  ExternalLink,
  FolderOpen,
  Package,
  Pencil,
  Play,
  RefreshCw,
  SlidersHorizontal,
  Trash2,
  Upload,
  X,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { api, formatError, isTauriRuntime } from '../api/tauri';
import { ActionMenu } from '../components/ActionMenu';
import { InstanceContentPanel } from '../components/InstanceContentPanel';
import { useAppStore } from '../store/appStore';
import { formatLastPlayed, formatPlaytime } from '../utils/playtime';
import type {
  InstanceOverride,
  IsolationMode,
  LaunchOptionsOverride,
  LocalVersionSummary,
  ModpackImportResult,
  ModpackPreview,
} from '../types/launcher';

function formatEnvLines(env: Record<string, string>): string {
  return Object.entries(env)
    .map(([k, v]) => `${k}=${v}`)
    .join('\n');
}

function parseEnvLines(text: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || !line.includes('=')) continue;
    const idx = line.indexOf('=');
    const key = line.slice(0, idx).trim();
    const val = line.slice(idx + 1).trim();
    if (key) out[key] = val;
  }
  return out;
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

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

const DEFAULT_EXPORT_INCLUDES = ['mods', 'config', 'shaderpacks', 'resourcepacks', 'options.txt'];

export function InstancesPage() {
  const {
    config,
    localVersions,
    javas,
    contentManagerVersionId,
    openContentManager,
    startImportModpack,
    refreshLocalVersions,
    replaceConfigLocal,
    launchVersion,
    setActiveTab,
    pushToast,
  } = useAppStore();

  const [editingVer, setEditingVer] = useState<LocalVersionSummary | null>(null);
  const [draft, setDraft] = useState<InstanceOverride>({ isolation: 'inherit' });
  const [draftEnvText, setDraftEnvText] = useState('');
  const [deletingVer, setDeletingVer] = useState<LocalVersionSummary | null>(null);

  // Modpack import state
  const [importArchivePath, setImportArchivePath] = useState<string | null>(null);
  const [importPreview, setImportPreview] = useState<ModpackPreview | null>(null);
  const [importCustomId, setImportCustomId] = useState('');
  const [importResult, setImportResult] = useState<ModpackImportResult | null>(null);

  // Modpack export state
  const [exportVer, setExportVer] = useState<LocalVersionSummary | null>(null);
  const [exportName, setExportName] = useState('');
  const [exportVersion, setExportVersion] = useState('1.0.0');
  const [exportSummary, setExportSummary] = useState('');
  const [exportIncludes, setExportIncludes] = useState<string[]>(DEFAULT_EXPORT_INCLUDES);
  const [exporting, setExporting] = useState(false);

  // Clone / Rename & Storage state
  const [sizeMap, setSizeMap] = useState<Record<string, number>>({});
  const [verAction, setVerAction] = useState<{ mode: 'clone' | 'rename'; versionId: string } | null>(
    null,
  );
  const [verActionName, setVerActionName] = useState('');
  const [verActionBusy, setVerActionBusy] = useState(false);

  const dialogRef = useRef<HTMLDialogElement>(null);
  const deleteDialogRef = useRef<HTMLDialogElement>(null);
  const importDialogRef = useRef<HTMLDialogElement>(null);
  const importResultDialogRef = useRef<HTMLDialogElement>(null);
  const exportDialogRef = useRef<HTMLDialogElement>(null);
  const cloneRenameDialogRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    if (!isTauriRuntime() || typeof api.getStorageOverview !== 'function') return;
    let cancelled = false;
    api
      .getStorageOverview()
      .then((ov) => {
        if (cancelled) return;
        const map: Record<string, number> = {};
        for (const item of ov.instances) {
          map[item.versionId] = item.sizeBytes;
        }
        setSizeMap(map);
      })
      .catch(() => {
        // ignore background storage probe error
      });
    return () => {
      cancelled = true;
    };
  }, [localVersions]);

  const effectiveIsolation = (id: string) => {
    const mode = config.instanceOverrides[id]?.isolation ?? 'inherit';
    if (mode === 'isolated') return true;
    if (mode === 'shared') return false;
    return config.versionIsolation;
  };

  const getGameDir = (id: string) =>
    effectiveIsolation(id) ? `${config.minecraftDir}\\versions\\${id}` : config.minecraftDir;

  // If user opened Content Management for a local version, render the workbench in-page
  const activeContentVer = contentManagerVersionId
    ? localVersions.find((v) => v.id === contentManagerVersionId) ?? null
    : null;
  if (activeContentVer) {
    return (
      <InstanceContentPanel
        version={activeContentVer}
        gameDir={getGameDir(activeContentVer.id)}
        onBack={() => openContentManager(null)}
      />
    );
  }

  const openSettings = (v: LocalVersionSummary) => {
    const existing = config.instanceOverrides[v.id] ?? { isolation: 'inherit' };
    const existingLaunch: LaunchOptionsOverride = existing.launch ?? { customEnv: {} };
    setEditingVer(v);
    setDraft({ ...existing, launch: { ...existingLaunch } });
    setDraftEnvText(formatEnvLines(existingLaunch.customEnv ?? {}));
    showNativeDialog(dialogRef.current);
  };

  const closeSettings = () => {
    closeNativeDialog(dialogRef.current);
    setEditingVer(null);
  };

  const updateDraftLaunch = (patch: Partial<LaunchOptionsOverride>) => {
    const cur: LaunchOptionsOverride = draft.launch ?? { customEnv: {} };
    setDraft({ ...draft, launch: { ...cur, ...patch } });
  };

  const handleSaveOverride = async () => {
    if (!editingVer) return;
    try {
      const updated = await api.saveInstanceOverride(editingVer.id, draft);
      replaceConfigLocal(updated);
      pushToast('success', `已保存 ${editingVer.id} 的独立配置`);
      closeSettings();
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const requestDeleteVersion = (v: LocalVersionSummary) => {
    setDeletingVer(v);
    showNativeDialog(deleteDialogRef.current);
  };

  const closeDeleteDialog = () => {
    closeNativeDialog(deleteDialogRef.current);
    setDeletingVer(null);
  };

  const confirmDeleteVersion = async () => {
    if (!deletingVer) return;
    const target = deletingVer;
    closeDeleteDialog();
    try {
      await api.deleteLocalVersion(target.id);
      await refreshLocalVersions();
      pushToast('info', `已删除版本 ${target.id}`);
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const openVerAction = (mode: 'clone' | 'rename', versionId: string) => {
    setVerAction({ mode, versionId });
    setVerActionName(mode === 'clone' ? `${versionId}-copy` : versionId);
    showNativeDialog(cloneRenameDialogRef.current);
  };

  const closeVerAction = () => {
    closeNativeDialog(cloneRenameDialogRef.current);
    setVerAction(null);
  };

  const submitVerAction = async () => {
    if (!verAction) return;
    const nextName = verActionName.trim();
    if (!nextName) return;
    setVerActionBusy(true);
    try {
      const updated =
        verAction.mode === 'clone'
          ? await api.cloneLocalVersion(verAction.versionId, nextName)
          : await api.renameLocalVersion(verAction.versionId, nextName);
      replaceConfigLocal(updated);
      await refreshLocalVersions();
      pushToast(
        'success',
        verAction.mode === 'clone'
          ? `已克隆版本「${verAction.versionId}」→「${nextName}」`
          : `已将「${verAction.versionId}」重命名为「${nextName}」`,
      );
      closeVerAction();
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setVerActionBusy(false);
    }
  };

  const handlePickAndInspectModpack = async () => {
    const archive = await api.pickModpackArchive();
    if (!archive) return;
    try {
      const preview = await api.inspectModpack(archive);
      setImportArchivePath(archive);
      setImportPreview(preview);
      setImportCustomId(preview.suggestedVersionId);
      showNativeDialog(importDialogRef.current);
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const closeImportDialog = () => {
    closeNativeDialog(importDialogRef.current);
    setImportPreview(null);
    setImportArchivePath(null);
  };

  const handleConfirmImportModpack = async () => {
    if (!importArchivePath || !importCustomId.trim()) return;
    const archivePath = importArchivePath;
    const customVersionId = importCustomId.trim();
    closeImportDialog();
    const res = await startImportModpack({ archivePath, customVersionId });
    if (res && (res.failedFiles.length > 0 || res.manualFiles.length > 0)) {
      setImportResult(res);
      showNativeDialog(importResultDialogRef.current);
    }
  };

  const openExportDialog = (v: LocalVersionSummary) => {
    setExportVer(v);
    setExportName(v.id);
    setExportVersion('1.0.0');
    setExportSummary('');
    setExportIncludes(DEFAULT_EXPORT_INCLUDES);
    showNativeDialog(exportDialogRef.current);
  };

  const closeExportDialog = () => {
    closeNativeDialog(exportDialogRef.current);
    setExportVer(null);
  };

  const toggleExportInclude = (entry: string) => {
    setExportIncludes((prev) =>
      prev.includes(entry) ? prev.filter((x) => x !== entry) : [...prev, entry],
    );
  };

  const handleConfirmExport = async () => {
    if (!exportVer || !exportName.trim()) return;
    const outPath = await api.pickSaveMrpackPath(exportName.trim());
    if (!outPath) return;
    setExporting(true);
    try {
      const res = await api.exportModpack({
        versionId: exportVer.id,
        outputPath: outPath,
        packName: exportName.trim(),
        packVersion: exportVersion.trim() || '1.0.0',
        summary: exportSummary.trim(),
        includeEntries: exportIncludes,
      });
      pushToast(
        'success',
        `导出成功：索引 ${res.indexedCount} 个 Modrinth 文件，打包 ${res.overrideCount} 个覆盖文件`,
      );
      closeExportDialog();
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setExporting(false);
    }
  };

  const hasMatchedJava = (v: LocalVersionSummary) => {
    const instJava = config.instanceOverrides[v.id]?.javaPath;
    if (instJava) {
      const found = javas.find((j) => j.path === instJava);
      return found ? found.majorVersion === v.requiredJavaMajor : true;
    }
    if (!config.java.autoSelect && config.java.customJavaPath) {
      const found = javas.find((j) => j.path === config.java.customJavaPath);
      return found ? found.majorVersion === v.requiredJavaMajor : true;
    }
    return javas.some((j) => j.is64bit && j.majorVersion === v.requiredJavaMajor);
  };

  const triBoolToSelect = (val?: boolean | null) =>
    val === true ? 'on' : val === false ? 'off' : 'inherit';
  const selectToTriBool = (val: string): boolean | null =>
    val === 'on' ? true : val === 'off' ? false : null;

  const triStrMode = (val?: string | null): 'inherit' | 'disable' | 'override' => {
    if (val === null || val === undefined) return 'inherit';
    if (val === '') return 'disable';
    return 'override';
  };

  const formatLoaderLabel = (preview: ModpackPreview) => {
    const l = preview.loader;
    if (l.type === 'fabric') return `Fabric ${l.loaderVersion}`;
    if (l.type === 'forge') return `Forge ${l.forgeVersion}`;
    if (l.type === 'neoforge') return `NeoForge ${l.neoforgeVersion}`;
    return 'Vanilla';
  };

  return (
    <div className="flex flex-col gap-5 pb-10">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">本地版本管理</h1>
          <p className="mt-1 text-sm text-[var(--text-secondary)]">
            共扫描到 {localVersions.length} 个本地版本，支持单版本内容管理、整合包导入导出、独立隔离与启动覆盖。
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={handlePickAndInspectModpack}
            className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3.5 py-2 text-xs font-medium hover:border-[var(--accent)]"
          >
            <Archive className="h-3.5 w-3.5" />
            导入整合包
          </button>
          <button
            type="button"
            onClick={refreshLocalVersions}
            className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3.5 py-2 text-xs font-medium hover:border-[var(--accent)]"
          >
            <RefreshCw className="h-3.5 w-3.5" />
            重新扫描
          </button>
          <button
            type="button"
            onClick={() => setActiveTab('download')}
            className="btn-accent rounded-xl px-4 py-2 text-xs font-semibold"
          >
            下载新版本
          </button>
        </div>
      </div>

      {localVersions.length === 0 ? (
        <div className="glass-card flex flex-col items-center justify-center gap-3 rounded-2xl p-12 text-center">
          <div className="text-base font-semibold">当前目录还没有 Minecraft 版本</div>
          <p className="text-xs text-[var(--text-secondary)]">
            目录：{config.minecraftDir}\versions
          </p>
          <div className="mt-2 flex items-center gap-2">
            <button
              type="button"
              onClick={handlePickAndInspectModpack}
              className="rounded-xl border border-[var(--border-subtle)] px-4 py-2.5 text-xs font-semibold hover:border-[var(--accent)]"
            >
              导入整合包
            </button>
            <button
              type="button"
              onClick={() => setActiveTab('download')}
              className="btn-accent rounded-xl px-5 py-2.5 text-xs font-semibold"
            >
              前往下载中心
            </button>
          </div>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
          {localVersions.map((v) => {
            const isolated = effectiveIsolation(v.id);
            const javaMatch = hasMatchedJava(v);
            const gameDir = getGameDir(v.id);
            const stats = config.instanceStats?.[v.id];

            return (
              <div
                key={v.id}
                className="glass-card flex flex-col justify-between gap-4 rounded-2xl p-4"
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <h2 className="text-base font-bold">{v.id}</h2>
                      <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[11px]">
                        <span className="rounded-md bg-[var(--accent-soft)] px-2 py-0.5 font-semibold uppercase text-[var(--accent)]">
                          {v.loaderKind}
                        </span>
                        <span className="rounded-md bg-white/10 px-2 py-0.5 text-[var(--text-secondary)]">
                          MC {v.mcVersion}
                        </span>
                        <span className="rounded-md bg-white/10 px-2 py-0.5 text-[var(--text-secondary)]">
                          {isolated ? '独立隔离' : '共享目录'}
                        </span>
                        <span
                          className={`rounded-md px-2 py-0.5 ${
                            javaMatch
                              ? 'bg-emerald-500/15 text-emerald-300'
                              : 'bg-amber-500/15 text-amber-300'
                          }`}
                        >
                          需 Java {v.requiredJavaMajor}
                        </span>
                        {sizeMap[v.id] !== undefined && (
                          <span className="rounded-md bg-white/10 px-2 py-0.5 font-mono text-[var(--text-secondary)]">
                            {formatBytes(sizeMap[v.id])}
                          </span>
                        )}
                      </div>
                      {stats && (stats.launchCount > 0 || stats.totalPlaySeconds > 0) && (
                        <div className="mt-1.5 flex flex-wrap items-center gap-2 text-[11px] text-[var(--text-secondary)]">
                          <span className="inline-flex items-center gap-1">
                            <Clock className="h-3 w-3 text-[var(--accent)]" />
                            {formatPlaytime(stats.totalPlaySeconds)}
                          </span>
                          <span>· 最近 {formatLastPlayed(stats.lastPlayedAt)}</span>
                          <span>· {stats.launchCount} 次启动</span>
                        </div>
                      )}
                    </div>

                    <button
                      type="button"
                      onClick={() => launchVersion(v.id)}
                      className="btn-accent flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-semibold"
                    >
                      <Play className="h-3.5 w-3.5 fill-current" />
                      启动
                    </button>
                  </div>

                  {!javaMatch && (
                    <div className="mt-3 flex items-center gap-1.5 rounded-lg bg-amber-500/10 px-2.5 py-1.5 text-[11px] text-amber-200">
                      <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                      <span>
                        本机未找到精确匹配的 Java {v.requiredJavaMajor}，启动时将自动回退或可在独立设置中指定。
                      </span>
                    </div>
                  )}
                </div>

                <div className="flex flex-wrap items-center gap-1.5 border-t border-[var(--border-subtle)] pt-3">
                  <button
                    type="button"
                    onClick={() => openContentManager(v.id)}
                    className="flex items-center gap-1 rounded-lg border border-[var(--accent)]/50 bg-[var(--accent-soft)] px-2.5 py-1.5 text-xs font-medium text-[var(--accent)] hover:opacity-90"
                  >
                    <Package className="h-3.5 w-3.5" />
                    内容管理
                  </button>
                  <button
                    type="button"
                    onClick={() => openSettings(v)}
                    className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
                  >
                    <SlidersHorizontal className="h-3.5 w-3.5" />
                    独立设置
                  </button>
                  <button
                    type="button"
                    onClick={() => api.openPathInExplorer(gameDir)}
                    className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    游戏目录
                  </button>
                  <div className="ml-auto">
                    <ActionMenu
                      triggerLabel={`更多操作 ${v.id}`}
                      items={[
                        {
                          id: 'clone',
                          label: '克隆版本',
                          icon: Copy,
                          onSelect: () => openVerAction('clone', v.id),
                        },
                        {
                          id: 'rename',
                          label: '重命名',
                          icon: Pencil,
                          onSelect: () => openVerAction('rename', v.id),
                        },
                        {
                          id: 'export',
                          label: '导出整合包',
                          icon: Upload,
                          onSelect: () => openExportDialog(v),
                        },
                        {
                          id: 'shortcut',
                          label: '桌面快捷方式',
                          icon: ExternalLink,
                          onSelect: async () => {
                            try {
                              const path = await api.createInstanceShortcut(v.id);
                              pushToast('success', `已创建桌面快捷方式：${path}`);
                            } catch (e) {
                              pushToast('error', formatError(e));
                            }
                          },
                        },
                        {
                          id: 'delete',
                          label: '删除',
                          icon: Trash2,
                          danger: true,
                          dividerBefore: true,
                          onSelect: () => requestDeleteVersion(v),
                        },
                      ]}
                    />
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* Per-version Override Dialog */}
      <dialog ref={dialogRef} aria-labelledby="instance-settings-title">
        {editingVer && (
          <div className="glass-panel max-h-[85vh] overflow-y-auto rounded-2xl p-6 shadow-2xl">
            <div className="flex items-center justify-between">
              <h1 id="instance-settings-title" className="text-lg font-bold">
                版本独立设置：{editingVer.id}
              </h1>
              <button
                type="button"
                onClick={closeSettings}
                className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="mt-4 flex flex-col gap-4 text-xs">
              <label className="flex flex-col gap-1.5">
                <span className="font-medium text-[var(--text-secondary)]">版本隔离策略</span>
                <select
                  value={draft.isolation}
                  onChange={(e) =>
                    setDraft({ ...draft, isolation: e.target.value as IsolationMode })
                  }
                  className="rounded-xl border border-[var(--border-subtle)] bg-[rgb(var(--surface-elevated-rgb))] px-3 py-2 text-[var(--text-primary)] outline-none"
                >
                  <option value="inherit">
                    跟随全局设置（当前全局：{config.versionIsolation ? '开启隔离' : '共享目录'}）
                  </option>
                  <option value="isolated">强制开启独立隔离</option>
                  <option value="shared">强制共享 .minecraft 目录</option>
                </select>
              </label>

              <label className="flex flex-col gap-1.5">
                <span className="font-medium text-[var(--text-secondary)]">
                  指定本版本专用 Java（留空则跟随全局自动匹配）
                </span>
                <select
                  value={draft.javaPath ?? ''}
                  onChange={(e) => setDraft({ ...draft, javaPath: e.target.value || null })}
                  className="rounded-xl border border-[var(--border-subtle)] bg-[rgb(var(--surface-elevated-rgb))] px-3 py-2 text-[var(--text-primary)] outline-none"
                >
                  <option value="">跟随全局设置</option>
                  {javas.map((j) => (
                    <option key={j.path} value={j.path}>
                      Java {j.majorVersion} ({j.fullVersion}) - {j.path}
                    </option>
                  ))}
                </select>
              </label>

              <div className="grid grid-cols-2 gap-3">
                <label className="flex flex-col gap-1.5">
                  <span className="font-medium text-[var(--text-secondary)]">
                    最小内存 MB（留空跟随全局）
                  </span>
                  <input
                    type="number"
                    min={256}
                    step={256}
                    placeholder="跟随全局"
                    value={draft.minMemoryMb ?? ''}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        minMemoryMb: e.target.value ? Number(e.target.value) : null,
                      })
                    }
                    className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 outline-none"
                  />
                </label>
                <label className="flex flex-col gap-1.5">
                  <span className="font-medium text-[var(--text-secondary)]">
                    最大内存 MB（留空跟随全局）
                  </span>
                  <input
                    type="number"
                    min={512}
                    step={256}
                    placeholder="跟随全局"
                    value={draft.maxMemoryMb ?? ''}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        maxMemoryMb: e.target.value ? Number(e.target.value) : null,
                      })
                    }
                    className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 outline-none"
                  />
                </label>
              </div>

              <label className="flex flex-col gap-1.5">
                <span className="font-medium text-[var(--text-secondary)]">
                  独立额外 JVM 参数（留空跟随全局）
                </span>
                <input
                  type="text"
                  placeholder="跟随全局"
                  value={draft.extraJvmArgs ?? ''}
                  onChange={(e) => setDraft({ ...draft, extraJvmArgs: e.target.value || null })}
                  className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 font-mono outline-none"
                />
              </label>

              {/* Tri-state Window & Quick Launch Overrides */}
              <div className="border-t border-[var(--border-subtle)] pt-3">
                <div className="mb-3 font-semibold text-[var(--text-primary)]">
                  窗口与启动快捷覆盖
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <label className="flex flex-col gap-1.5">
                    <span className="text-[var(--text-secondary)]">窗口宽度（留空跟随全局）</span>
                    <input
                      type="number"
                      min={320}
                      placeholder="跟随全局"
                      value={draft.launch?.windowWidth ?? ''}
                      onChange={(e) =>
                        updateDraftLaunch({
                          windowWidth: e.target.value ? Number(e.target.value) : null,
                        })
                      }
                      className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 outline-none"
                    />
                  </label>
                  <label className="flex flex-col gap-1.5">
                    <span className="text-[var(--text-secondary)]">窗口高度（留空跟随全局）</span>
                    <input
                      type="number"
                      min={200}
                      placeholder="跟随全局"
                      value={draft.launch?.windowHeight ?? ''}
                      onChange={(e) =>
                        updateDraftLaunch({
                          windowHeight: e.target.value ? Number(e.target.value) : null,
                        })
                      }
                      className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 outline-none"
                    />
                  </label>
                  <label className="flex flex-col gap-1.5">
                    <span className="text-[var(--text-secondary)]">全屏启动</span>
                    <select
                      value={triBoolToSelect(draft.launch?.fullscreen)}
                      onChange={(e) =>
                        updateDraftLaunch({ fullscreen: selectToTriBool(e.target.value) })
                      }
                      className="rounded-xl border border-[var(--border-subtle)] bg-[rgb(var(--surface-elevated-rgb))] px-3 py-2 text-[var(--text-primary)] outline-none"
                    >
                      <option value="inherit">跟随全局</option>
                      <option value="on">强制开启全屏</option>
                      <option value="off">强制窗口模式</option>
                    </select>
                  </label>
                  <label className="flex flex-col gap-1.5">
                    <span className="text-[var(--text-secondary)]">优先使用独立显卡</span>
                    <select
                      value={triBoolToSelect(draft.launch?.preferDedicatedGpu)}
                      onChange={(e) =>
                        updateDraftLaunch({
                          preferDedicatedGpu: selectToTriBool(e.target.value),
                        })
                      }
                      className="rounded-xl border border-[var(--border-subtle)] bg-[rgb(var(--surface-elevated-rgb))] px-3 py-2 text-[var(--text-primary)] outline-none"
                    >
                      <option value="inherit">跟随全局</option>
                      <option value="on">强制开启独显</option>
                      <option value="off">强制关闭独显提示</option>
                    </select>
                  </label>
                </div>

                <div className="mt-3 grid grid-cols-1 gap-3">
                  <div className="flex flex-col gap-1.5">
                    <label className="flex flex-col gap-1.5">
                      <span className="text-[var(--text-secondary)]">自动直连服务器策略</span>
                      <select
                        value={triStrMode(draft.launch?.serverAddress)}
                        onChange={(e) => {
                          const mode = e.target.value;
                          if (mode === 'inherit') updateDraftLaunch({ serverAddress: null });
                          else if (mode === 'disable') updateDraftLaunch({ serverAddress: '' });
                          else
                            updateDraftLaunch({
                              serverAddress:
                                draft.launch?.serverAddress && draft.launch.serverAddress.length > 0
                                  ? draft.launch.serverAddress
                                  : ' ',
                            });
                        }}
                        className="rounded-xl border border-[var(--border-subtle)] bg-[rgb(var(--surface-elevated-rgb))] px-3 py-2 text-[var(--text-primary)] outline-none"
                      >
                        <option value="inherit">跟随全局设置</option>
                        <option value="disable">本版本禁用直连（覆盖全局）</option>
                        <option value="override">指定独立服务器地址</option>
                      </select>
                    </label>
                    {triStrMode(draft.launch?.serverAddress) === 'override' && (
                      <input
                        type="text"
                        placeholder="如 play.example.com:25565"
                        value={draft.launch?.serverAddress?.trim() ?? ''}
                        onChange={(e) =>
                          updateDraftLaunch({
                            serverAddress: e.target.value || ' ',
                          })
                        }
                        className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 font-mono outline-none"
                      />
                    )}
                  </div>

                  <div className="flex flex-col gap-1.5">
                    <label className="flex flex-col gap-1.5">
                      <span className="text-[var(--text-secondary)]">游戏窗口标题策略</span>
                      <select
                        value={triStrMode(draft.launch?.customWindowTitle)}
                        onChange={(e) => {
                          const mode = e.target.value;
                          if (mode === 'inherit') updateDraftLaunch({ customWindowTitle: null });
                          else if (mode === 'disable') updateDraftLaunch({ customWindowTitle: '' });
                          else
                            updateDraftLaunch({
                              customWindowTitle:
                                draft.launch?.customWindowTitle &&
                                draft.launch.customWindowTitle.length > 0
                                  ? draft.launch.customWindowTitle
                                  : ' ',
                            });
                        }}
                        className="rounded-xl border border-[var(--border-subtle)] bg-[rgb(var(--surface-elevated-rgb))] px-3 py-2 text-[var(--text-primary)] outline-none"
                      >
                        <option value="inherit">跟随全局设置</option>
                        <option value="disable">使用 MC 默认标题（覆盖全局）</option>
                        <option value="override">指定独立窗口标题</option>
                      </select>
                    </label>
                    {triStrMode(draft.launch?.customWindowTitle) === 'override' && (
                      <input
                        type="text"
                        placeholder="输入本版本专用窗口标题"
                        value={draft.launch?.customWindowTitle?.trim() ?? ''}
                        onChange={(e) =>
                          updateDraftLaunch({
                            customWindowTitle: e.target.value || ' ',
                          })
                        }
                        className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 outline-none"
                      />
                    )}
                  </div>

                  <label className="flex flex-col gap-1.5">
                    <span className="text-[var(--text-secondary)]">
                      单版本额外环境变量（每行 KEY=VALUE，同名键覆盖全局）
                    </span>
                    <textarea
                      rows={2}
                      placeholder="KEY=VALUE"
                      value={draftEnvText}
                      onChange={(e) => {
                        setDraftEnvText(e.target.value);
                        updateDraftLaunch({ customEnv: parseEnvLines(e.target.value) });
                      }}
                      className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 font-mono outline-none"
                    />
                  </label>
                </div>
              </div>
            </div>

            <div className="mt-6 flex justify-end gap-2">
              <button
                type="button"
                onClick={closeSettings}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium text-[var(--text-secondary)]"
              >
                取消
              </button>
              <button
                type="button"
                onClick={handleSaveOverride}
                className="btn-accent rounded-xl px-5 py-2 text-xs font-semibold"
              >
                保存设置
              </button>
            </div>
          </div>
        )}
      </dialog>

      {/* Modpack Import Preview Dialog */}
      <dialog ref={importDialogRef} aria-labelledby="import-modpack-title">
        {importPreview && (
          <div className="glass-panel rounded-2xl p-6 shadow-2xl">
            <div className="flex items-center justify-between">
              <h1 id="import-modpack-title" className="text-lg font-bold">
                导入整合包预览
              </h1>
              <button
                type="button"
                onClick={closeImportDialog}
                className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="mt-4 flex flex-col gap-3 text-xs">
              <div className="rounded-xl border border-[var(--border-subtle)] bg-black/20 p-3.5">
                <div className="text-sm font-bold">{importPreview.name}</div>
                {importPreview.summary && (
                  <p className="mt-1 text-[var(--text-secondary)]">{importPreview.summary}</p>
                )}
                <div className="mt-2 flex flex-wrap gap-1.5 text-[11px]">
                  <span className="rounded bg-[var(--accent-soft)] px-2 py-0.5 font-semibold text-[var(--accent)]">
                    {importPreview.format === 'mrpack' ? 'Modrinth .mrpack' : 'CurseForge .zip'}
                  </span>
                  <span className="rounded bg-white/10 px-2 py-0.5">
                    MC {importPreview.mcVersion}
                  </span>
                  <span className="rounded bg-white/10 px-2 py-0.5">
                    {formatLoaderLabel(importPreview)}
                  </span>
                  <span className="rounded bg-white/10 px-2 py-0.5">
                    {importPreview.fileCount} 个整合包文件
                  </span>
                </div>
              </div>

              {importPreview.requiresCurseforgeKey && (
                <div className="rounded-xl border border-amber-500/30 bg-amber-500/10 p-3 text-amber-200">
                  未检测到 CurseForge API Key：导入仍会为你自动安装游戏核心、加载器与配置文件（overrides），并在结束后列出所有需手动下载的 Mod 链接。若想自动拉取全部 Mod，请先去「全局设置」填写 CurseForge API Key。
                </div>
              )}

              <label className="flex flex-col gap-1.5">
                <span className="font-medium text-[var(--text-secondary)]">
                  新建独立隔离实例名称
                </span>
                <input
                  type="text"
                  value={importCustomId}
                  onChange={(e) => setImportCustomId(e.target.value)}
                  className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 outline-none focus:border-[var(--accent)]"
                />
              </label>
            </div>

            <div className="mt-6 flex justify-end gap-2">
              <button
                type="button"
                onClick={closeImportDialog}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium text-[var(--text-secondary)]"
              >
                取消
              </button>
              <button
                type="button"
                disabled={!importCustomId.trim()}
                onClick={handleConfirmImportModpack}
                className="btn-accent rounded-xl px-5 py-2 text-xs font-semibold disabled:opacity-50"
              >
                开始导入
              </button>
            </div>
          </div>
        )}
      </dialog>

      {/* Modpack Post-Import Failed / Manual Files Dialog */}
      <dialog ref={importResultDialogRef} aria-labelledby="import-result-title">
        {importResult && (
          <div className="glass-panel max-h-[80vh] overflow-y-auto rounded-2xl p-6 shadow-2xl">
            <div className="flex items-center justify-between">
              <h1 id="import-result-title" className="text-lg font-bold">
                整合包导入提示：{importResult.versionId}
              </h1>
              <button
                type="button"
                onClick={() => closeNativeDialog(importResultDialogRef.current)}
                className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="mt-3 flex flex-col gap-3 text-xs">
              <p className="text-[var(--text-secondary)]">
                核心版本与 {importResult.installedFiles} 个文件已就绪，以下条目需要你留意或手动放入 mods 目录：
              </p>

              {importResult.manualFiles.length > 0 && (
                <div className="flex flex-col gap-1.5">
                  <div className="font-semibold text-amber-300">
                    需手动下载的 Mod（{importResult.manualFiles.length}）
                  </div>
                  <div className="scroller max-h-48 overflow-y-auto rounded-xl bg-black/25 p-2.5">
                    {importResult.manualFiles.map((f, i) => (
                      <div
                        key={i}
                        className="flex items-center justify-between gap-2 border-b border-white/5 py-1.5 last:border-0"
                      >
                        <span className="truncate font-mono text-[11px]">
                          {f.fileName || `Project #${f.projectId} / File #${f.fileId}`}
                        </span>
                        <button
                          type="button"
                          onClick={() => api.openExternalUrl(f.url)}
                          className="flex shrink-0 items-center gap-1 text-[11px] text-[var(--accent)] hover:underline"
                        >
                          打开下载页
                          <ExternalLink className="h-3 w-3" />
                        </button>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {importResult.failedFiles.length > 0 && (
                <div className="flex flex-col gap-1.5">
                  <div className="font-semibold text-rose-300">
                    下载失败的文件（{importResult.failedFiles.length}）
                  </div>
                  <div className="scroller max-h-40 overflow-y-auto rounded-xl bg-black/25 p-2.5">
                    {importResult.failedFiles.map((f, i) => (
                      <div key={i} className="border-b border-white/5 py-1.5 last:border-0">
                        <div className="font-mono text-[11px]">{f.displayName}</div>
                        <div className="text-[10px] text-rose-300">{f.reason}</div>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>

            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => {
                  const targetDir = `${getGameDir(importResult.versionId)}\\mods`;
                  api.openPathInExplorer(targetDir);
                }}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium"
              >
                打开 Mods 目录
              </button>
              <button
                type="button"
                onClick={() => closeNativeDialog(importResultDialogRef.current)}
                className="btn-accent rounded-xl px-5 py-2 text-xs font-semibold"
              >
                知道了
              </button>
            </div>
          </div>
        )}
      </dialog>

      {/* Modpack Export Dialog */}
      <dialog ref={exportDialogRef} aria-labelledby="export-modpack-title">
        {exportVer && (
          <div className="glass-panel rounded-2xl p-6 shadow-2xl">
            <div className="flex items-center justify-between">
              <h1 id="export-modpack-title" className="text-lg font-bold">
                导出为 .mrpack 整合包：{exportVer.id}
              </h1>
              <button
                type="button"
                onClick={closeExportDialog}
                className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="mt-4 flex flex-col gap-3 text-xs">
              <div className="grid grid-cols-2 gap-3">
                <label className="flex flex-col gap-1.5">
                  <span className="font-medium text-[var(--text-secondary)]">整合包名称</span>
                  <input
                    type="text"
                    value={exportName}
                    onChange={(e) => setExportName(e.target.value)}
                    className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 outline-none"
                  />
                </label>
                <label className="flex flex-col gap-1.5">
                  <span className="font-medium text-[var(--text-secondary)]">整合包版本号</span>
                  <input
                    type="text"
                    value={exportVersion}
                    onChange={(e) => setExportVersion(e.target.value)}
                    className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 outline-none"
                  />
                </label>
              </div>
              <label className="flex flex-col gap-1.5">
                <span className="font-medium text-[var(--text-secondary)]">简介（可选）</span>
                <input
                  type="text"
                  placeholder="发给朋友的整合包说明..."
                  value={exportSummary}
                  onChange={(e) => setExportSummary(e.target.value)}
                  className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 outline-none"
                />
              </label>

              <div>
                <div className="mb-2 font-medium text-[var(--text-secondary)]">
                  勾选打包内容（已自动排除存档 saves 与日志 logs）
                </div>
                <div className="flex flex-wrap gap-2">
                  {DEFAULT_EXPORT_INCLUDES.map((entry) => (
                    <label
                      key={entry}
                      className="flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1.5"
                    >
                      <input
                        type="checkbox"
                        checked={exportIncludes.includes(entry)}
                        onChange={() => toggleExportInclude(entry)}
                      />
                      <span className="font-mono">{entry}</span>
                    </label>
                  ))}
                </div>
              </div>
            </div>

            <div className="mt-6 flex justify-end gap-2">
              <button
                type="button"
                onClick={closeExportDialog}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium text-[var(--text-secondary)]"
              >
                取消
              </button>
              <button
                type="button"
                disabled={exporting || !exportName.trim()}
                onClick={handleConfirmExport}
                className="btn-accent rounded-xl px-5 py-2 text-xs font-semibold disabled:opacity-50"
              >
                {exporting ? '正在导出...' : '选择位置并导出'}
              </button>
            </div>
          </div>
        )}
      </dialog>

      {/* Clone / Rename Dialog */}
      <dialog ref={cloneRenameDialogRef} aria-labelledby="clone-rename-title">
        {verAction && (
          <div className="glass-panel rounded-2xl p-6 shadow-2xl">
            <h1 id="clone-rename-title" className="text-lg font-bold">
              {verAction.mode === 'clone' ? '克隆版本' : '重命名版本'}：{verAction.versionId}
            </h1>
            <p className="mt-1 text-xs text-[var(--text-secondary)]">
              {verAction.mode === 'clone'
                ? '将完整复制版本目录（含独立隔离的 Mod 与存档）与独立配置到新版本，适合安全实验新模组。'
                : '将重命名版本文件夹及核心 JSON/JAR 标识，并自动迁移独立配置与游玩统计。'}
            </p>
            <label className="mt-4 flex flex-col gap-1.5 text-xs">
              <span className="font-medium">新版本名称</span>
              <input
                type="text"
                value={verActionName}
                onChange={(e) => setVerActionName(e.target.value)}
                className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 font-mono text-xs outline-none focus:border-[var(--accent)]"
              />
            </label>
            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                onClick={closeVerAction}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium text-[var(--text-secondary)]"
              >
                取消
              </button>
              <button
                type="button"
                disabled={verActionBusy || !verActionName.trim()}
                onClick={submitVerAction}
                className="btn-accent rounded-xl px-5 py-2 text-xs font-semibold disabled:opacity-50"
              >
                {verActionBusy ? '处理中...' : verAction.mode === 'clone' ? '确认克隆' : '确认重命名'}
              </button>
            </div>
          </div>
        )}
      </dialog>

      {/* Confirm Delete Dialog */}
      <dialog ref={deleteDialogRef} aria-labelledby="delete-version-title">
        {deletingVer && (
          <div className="glass-panel rounded-2xl p-6 shadow-2xl">
            <h1 id="delete-version-title" className="text-lg font-bold text-rose-400">
              确认删除版本 {deletingVer.id}？
            </h1>
            <p className="mt-2 text-xs leading-relaxed text-[var(--text-secondary)]">
              此操作将永久删除目录{' '}
              <span className="font-mono text-[var(--text-primary)]">
                {config.minecraftDir}\versions\{deletingVer.id}
              </span>
              {effectiveIsolation(deletingVer.id)
                ? '，包括该版本独立隔离的存档（saves）、Mod（mods）与配置文件，无法撤销。'
                : ' 下的版本核心文件，无法撤销。'}
            </p>
            <div className="mt-6 flex justify-end gap-2">
              <button
                type="button"
                autoFocus
                onClick={closeDeleteDialog}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium text-[var(--text-secondary)]"
              >
                取消
              </button>
              <button
                type="button"
                onClick={confirmDeleteVersion}
                className="rounded-xl bg-rose-500 px-5 py-2 text-xs font-semibold text-white hover:bg-rose-600"
              >
                确认永久删除
              </button>
            </div>
          </div>
        )}
      </dialog>
    </div>
  );
}

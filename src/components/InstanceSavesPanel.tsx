import {
  Archive,
  ChevronDown,
  ChevronRight,
  Download,
  FolderOpen,
  History,
  Loader2,
  RefreshCw,
  RotateCcw,
  Trash2,
} from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { api, formatError } from '../api/tauri';
import { useAppStore } from '../store/appStore';
import type { SaveBackupEntry, WorldSaveSummary } from '../types/launcher';

interface Props {
  versionId: string;
  gameDir: string;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function formatTimestamp(ts: number): string {
  if (!ts) return '未知时间';
  return new Date(ts * 1000).toLocaleString();
}

export function InstanceSavesPanel({ versionId, gameDir }: Props) {
  const { pushToast } = useAppStore();
  const [saves, setSaves] = useState<WorldSaveSummary[]>([]);
  const [loading, setLoading] = useState(false);
  const [expandedWorld, setExpandedWorld] = useState<string | null>(null);
  const [backupsMap, setBackupsMap] = useState<Record<string, SaveBackupEntry[]>>({});
  const [loadingBackups, setLoadingBackups] = useState<string | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [confirmRestore, setConfirmRestore] = useState<{ world: string; file: string } | null>(null);
  const [confirmDeleteWorld, setConfirmDeleteWorld] = useState<string | null>(null);

  const loadSaves = useCallback(async () => {
    setLoading(true);
    try {
      const list = await api.listWorldSaves(versionId);
      setSaves(list);
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setLoading(false);
    }
  }, [versionId, pushToast]);

  useEffect(() => {
    loadSaves();
  }, [loadSaves]);

  const loadBackups = async (worldFolder: string) => {
    setLoadingBackups(worldFolder);
    try {
      const list = await api.listSaveBackups(versionId, worldFolder);
      setBackupsMap((prev) => ({ ...prev, [worldFolder]: list }));
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setLoadingBackups(null);
    }
  };

  const toggleExpand = async (worldFolder: string) => {
    if (expandedWorld === worldFolder) {
      setExpandedWorld(null);
      return;
    }
    setExpandedWorld(worldFolder);
    await loadBackups(worldFolder);
  };

  const handleBackup = async (worldFolder: string) => {
    setBusyKey(`backup:${worldFolder}`);
    try {
      const created = await api.backupWorldSave(versionId, worldFolder);
      pushToast('success', `已备份存档「${worldFolder}」→ ${created.fileName}`);
      await loadSaves();
      if (expandedWorld === worldFolder) {
        await loadBackups(worldFolder);
      }
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setBusyKey(null);
    }
  };

  const handleExport = async (worldFolder: string) => {
    const dest = await api.pickSaveZipPath(worldFolder);
    if (!dest) return;
    setBusyKey(`export:${worldFolder}`);
    try {
      await api.exportWorldSave(versionId, worldFolder, dest);
      pushToast('success', `已导出存档至 ${dest}`);
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setBusyKey(null);
    }
  };

  const handleRestore = async (worldFolder: string, fileName: string) => {
    setConfirmRestore(null);
    setBusyKey(`restore:${fileName}`);
    try {
      await api.restoreWorldSaveBackup(versionId, worldFolder, fileName);
      pushToast('success', `已将「${worldFolder}」还原至备份 ${fileName}`);
      await loadSaves();
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setBusyKey(null);
    }
  };

  const handleDeleteBackup = async (worldFolder: string, fileName: string) => {
    setBusyKey(`delbak:${fileName}`);
    try {
      await api.deleteSaveBackup(versionId, worldFolder, fileName);
      pushToast('info', `已删除备份 ${fileName}`);
      await loadSaves();
      await loadBackups(worldFolder);
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setBusyKey(null);
    }
  };

  const handleDeleteWorld = async (worldFolder: string) => {
    setConfirmDeleteWorld(null);
    setBusyKey(`delworld:${worldFolder}`);
    try {
      await api.deleteWorldSave(versionId, worldFolder);
      pushToast('info', `已删除存档「${worldFolder}」`);
      await loadSaves();
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setBusyKey(null);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="glass-card flex flex-wrap items-center justify-between gap-2 rounded-2xl p-3.5">
        <div className="text-xs text-[var(--text-secondary)]">
          备份文件保存在版本目录下的 <span className="font-mono">arcmc-backups/</span>，备份与导出会自动跳过 <span className="font-mono">session.lock</span>。
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => api.openPathInExplorer(`${gameDir}\\saves`)}
            className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-1.5 text-xs font-medium hover:border-[var(--accent)]"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            <span>打开 saves 目录</span>
          </button>
          <button
            type="button"
            disabled={loading}
            onClick={loadSaves}
            className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-1.5 text-xs font-medium hover:border-[var(--accent)] disabled:opacity-50"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
            <span>刷新</span>
          </button>
        </div>
      </div>

      <div className="glass-card scroller flex-1 overflow-y-auto rounded-2xl p-3">
        {loading && saves.length === 0 ? (
          <div className="flex h-44 items-center justify-center gap-2 text-sm text-[var(--text-secondary)]">
            <Loader2 className="h-5 w-5 animate-spin text-[var(--accent)]" />
            <span>正在扫描世界存档...</span>
          </div>
        ) : saves.length === 0 ? (
          <div className="flex h-44 flex-col items-center justify-center gap-2 text-xs text-[var(--text-secondary)]">
            <Archive className="h-7 w-7 opacity-40" />
            <span>该版本目录下暂无单人世界存档</span>
          </div>
        ) : (
          <div className="flex flex-col gap-2.5">
            {saves.map((s) => {
              const isExpanded = expandedWorld === s.folderName;
              const backups = backupsMap[s.folderName] ?? [];
              return (
                <div
                  key={s.folderName}
                  className="glass-elevated flex flex-col gap-2.5 rounded-2xl p-3.5"
                >
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex min-w-0 items-center gap-3">
                      {s.iconDataUrl ? (
                        <img
                          src={s.iconDataUrl}
                          alt={s.worldName}
                          className="h-12 w-12 shrink-0 rounded-xl border border-[var(--border-subtle)] object-cover"
                        />
                      ) : (
                        <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]">
                          <Archive className="h-5 w-5" />
                        </div>
                      )}
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="truncate text-sm font-bold">{s.worldName}</span>
                          <span className="rounded bg-white/10 px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                            {formatBytes(s.sizeBytes)}
                          </span>
                          <span className="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--accent)]">
                            {s.backupCount} 份备份
                          </span>
                        </div>
                        <div className="mt-1 text-[11px] text-[var(--text-secondary)]">
                          最近修改：{formatTimestamp(s.lastModified)}
                        </div>
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5">
                      <button
                        type="button"
                        disabled={busyKey === `backup:${s.folderName}`}
                        onClick={() => handleBackup(s.folderName)}
                        className="btn-accent flex items-center gap-1 rounded-xl px-3 py-1.5 text-xs font-semibold disabled:opacity-50"
                      >
                        <Archive className="h-3.5 w-3.5" />
                        <span>{busyKey === `backup:${s.folderName}` ? '备份中...' : '一键备份'}</span>
                      </button>

                      <button
                        type="button"
                        onClick={() => toggleExpand(s.folderName)}
                        className="flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs font-medium hover:border-[var(--accent)]"
                      >
                        <History className="h-3.5 w-3.5" />
                        <span>历史备份</span>
                        {isExpanded ? (
                          <ChevronDown className="h-3.5 w-3.5" />
                        ) : (
                          <ChevronRight className="h-3.5 w-3.5" />
                        )}
                      </button>

                      <button
                        type="button"
                        disabled={busyKey === `export:${s.folderName}`}
                        onClick={() => handleExport(s.folderName)}
                        className="flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs font-medium hover:border-[var(--accent)] disabled:opacity-50"
                      >
                        <Download className="h-3.5 w-3.5" />
                        <span>导出 .zip</span>
                      </button>

                      {confirmDeleteWorld === s.folderName ? (
                        <button
                          type="button"
                          onClick={() => handleDeleteWorld(s.folderName)}
                          className="rounded-xl bg-rose-500 px-2.5 py-1.5 text-xs font-semibold text-white"
                        >
                          确认删除存档
                        </button>
                      ) : (
                        <button
                          type="button"
                          onClick={() => setConfirmDeleteWorld(s.folderName)}
                          className="rounded-xl border border-rose-500/30 p-1.5 text-rose-300 hover:bg-rose-500/15"
                          title="删除此存档"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      )}
                    </div>
                  </div>

                  {isExpanded && (
                    <div className="border-t border-[var(--border-subtle)]/70 pt-2.5">
                      {loadingBackups === s.folderName ? (
                        <div className="py-2 text-xs text-[var(--text-secondary)]">正在加载备份历史...</div>
                      ) : backups.length === 0 ? (
                        <div className="py-2 text-xs text-[var(--text-secondary)]">
                          暂无历史备份，点击上方「一键备份」即可创建快照。
                        </div>
                      ) : (
                        <div className="flex flex-col gap-1.5">
                          {backups.map((b) => {
                            const isConfirming =
                              confirmRestore?.world === s.folderName &&
                              confirmRestore?.file === b.fileName;
                            return (
                              <div
                                key={b.fileName}
                                className="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-black/20 px-3 py-2 text-xs"
                              >
                                <div className="min-w-0">
                                  <div className="truncate font-mono font-medium">{b.fileName}</div>
                                  <div className="text-[11px] text-[var(--text-secondary)]">
                                    {formatBytes(b.sizeBytes)} · {formatTimestamp(b.createdAt)}
                                  </div>
                                </div>
                                <div className="flex items-center gap-1.5">
                                  {isConfirming ? (
                                    <button
                                      type="button"
                                      disabled={busyKey === `restore:${b.fileName}`}
                                      onClick={() => handleRestore(s.folderName, b.fileName)}
                                      className="rounded-lg bg-amber-500 px-2.5 py-1 text-[11px] font-semibold text-black"
                                    >
                                      确认覆盖还原
                                    </button>
                                  ) : (
                                    <button
                                      type="button"
                                      onClick={() =>
                                        setConfirmRestore({ world: s.folderName, file: b.fileName })
                                      }
                                      className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] font-medium hover:border-[var(--accent)]"
                                    >
                                      <RotateCcw className="h-3 w-3" />
                                      <span>还原</span>
                                    </button>
                                  )}
                                  <button
                                    type="button"
                                    disabled={busyKey === `delbak:${b.fileName}`}
                                    onClick={() => handleDeleteBackup(s.folderName, b.fileName)}
                                    className="rounded-lg border border-rose-500/30 p-1 text-rose-300 hover:bg-rose-500/15"
                                    title="删除此备份"
                                  >
                                    <Trash2 className="h-3 w-3" />
                                  </button>
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}

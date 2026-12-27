import {
  AlertTriangle,
  FolderOpen,
  Play,
  RefreshCw,
  SlidersHorizontal,
  Trash2,
  X,
} from 'lucide-react';
import { useRef, useState } from 'react';
import { api, formatError } from '../api/tauri';
import { useAppStore } from '../store/appStore';
import type { InstanceOverride, IsolationMode, LocalVersionSummary } from '../types/launcher';

export function InstancesPage() {
  const {
    config,
    localVersions,
    javas,
    refreshLocalVersions,
    replaceConfigLocal,
    launchVersion,
    setActiveTab,
    pushToast,
  } = useAppStore();

  const [editingVer, setEditingVer] = useState<LocalVersionSummary | null>(null);
  const [draft, setDraft] = useState<InstanceOverride>({ isolation: 'inherit' });
  const [deletingVer, setDeletingVer] = useState<LocalVersionSummary | null>(null);
  const dialogRef = useRef<HTMLDialogElement>(null);
  const deleteDialogRef = useRef<HTMLDialogElement>(null);

  const openSettings = (v: LocalVersionSummary) => {
    const existing = config.instanceOverrides[v.id] ?? { isolation: 'inherit' };
    setEditingVer(v);
    setDraft({ ...existing });
    const dlg = dialogRef.current;
    if (dlg) {
      if (typeof dlg.showModal === 'function') {
        if (!dlg.open) dlg.showModal();
      } else {
        dlg.setAttribute('open', '');
      }
    }
  };

  const closeSettings = () => {
    const dlg = dialogRef.current;
    if (dlg) {
      if (typeof dlg.close === 'function' && dlg.open) dlg.close();
      else dlg.removeAttribute('open');
    }
    setEditingVer(null);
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
    const dlg = deleteDialogRef.current;
    if (dlg) {
      if (typeof dlg.showModal === 'function') {
        if (!dlg.open) dlg.showModal();
      } else {
        dlg.setAttribute('open', '');
      }
    }
  };

  const closeDeleteDialog = () => {
    const dlg = deleteDialogRef.current;
    if (dlg) {
      if (typeof dlg.close === 'function' && dlg.open) dlg.close();
      else dlg.removeAttribute('open');
    }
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

  const effectiveIsolation = (id: string) => {
    const mode = config.instanceOverrides[id]?.isolation ?? 'inherit';
    if (mode === 'isolated') return true;
    if (mode === 'shared') return false;
    return config.versionIsolation;
  };

  const getGameDir = (id: string) =>
    effectiveIsolation(id)
      ? `${config.minecraftDir}\\versions\\${id}`
      : config.minecraftDir;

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

  return (
    <div className="flex flex-col gap-5 pb-10">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">本地版本管理</h1>
          <p className="mt-1 text-sm text-[var(--text-secondary)]">
            共扫描到 {localVersions.length} 个本地版本，支持单版本独立隔离、Java 与内存覆盖。
          </p>
        </div>
        <div className="flex items-center gap-2">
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
          <button
            type="button"
            onClick={() => setActiveTab('download')}
            className="btn-accent mt-2 rounded-xl px-5 py-2.5 text-xs font-semibold"
          >
            前往版本下载中心
          </button>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
          {localVersions.map((v) => {
            const isolated = effectiveIsolation(v.id);
            const javaMatch = hasMatchedJava(v);
            const gameDir = getGameDir(v.id);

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
                      </div>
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
                      <span>本机未找到精确匹配的 Java {v.requiredJavaMajor}，启动时将自动回退或可在独立设置中指定。</span>
                    </div>
                  )}
                </div>

                <div className="flex flex-wrap items-center gap-2 border-t border-[var(--border-subtle)] pt-3">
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
                  <button
                    type="button"
                    onClick={() => api.openPathInExplorer(`${gameDir}\\mods`)}
                    className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    Mods 目录
                  </button>
                  <button
                    type="button"
                    onClick={() => requestDeleteVersion(v)}
                    className="ml-auto flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-xs text-[var(--text-secondary)] hover:bg-rose-500/20 hover:text-rose-400"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    删除
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* Per-version Override Dialog */}
      <dialog ref={dialogRef} aria-labelledby="instance-settings-title">
        {editingVer && (
          <div className="glass-panel rounded-2xl p-6 shadow-2xl">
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
                  onChange={(e) =>
                    setDraft({ ...draft, javaPath: e.target.value || null })
                  }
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
                  onChange={(e) =>
                    setDraft({ ...draft, extraJvmArgs: e.target.value || null })
                  }
                  className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 font-mono outline-none"
                />
              </label>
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

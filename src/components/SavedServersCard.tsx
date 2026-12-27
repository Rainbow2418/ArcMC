import {
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Server,
  Trash2,
  Wifi,
  WifiOff,
  X,
} from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api, formatError, isTauriRuntime } from '../api/tauri';
import { useAppStore } from '../store/appStore';
import type { SavedServer, ServerPingResult } from '../types/launcher';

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

export function SavedServersCard({ selectedVersionId }: { selectedVersionId: string }) {
  const { config, localVersions, replaceConfigLocal, launchVersion, pushToast } = useAppStore();
  const savedServers = config.savedServers ?? [];
  const hasActiveAccount = Boolean(
    config.activeAccountId && config.accounts.some((a) => a.id === config.activeAccountId),
  );

  const [pingMap, setPingMap] = useState<Record<string, ServerPingResult>>({});
  const [pingingIds, setPingingIds] = useState<Record<string, boolean>>({});
  const [refreshingAll, setRefreshingAll] = useState(false);

  // Modal state
  const [editingId, setEditingId] = useState<string>('');
  const [draftName, setDraftName] = useState('');
  const [draftAddress, setDraftAddress] = useState('');
  const [draftPreferredVer, setDraftPreferredVer] = useState('');
  const [saving, setSaving] = useState(false);
  const dialogRef = useRef<HTMLDialogElement>(null);

  const pingOne = useCallback(async (srv: SavedServer) => {
    setPingingIds((prev) => ({ ...prev, [srv.id]: true }));
    try {
      const res = await api.pingMinecraftServer(srv.address);
      setPingMap((prev) => ({ ...prev, [srv.id]: res }));
    } catch (e) {
      setPingMap((prev) => ({
        ...prev,
        [srv.id]: {
          address: srv.address,
          online: false,
          motd: '',
          error: formatError(e),
        },
      }));
    } finally {
      setPingingIds((prev) => ({ ...prev, [srv.id]: false }));
    }
  }, []);

  const refreshAll = useCallback(async () => {
    if (!isTauriRuntime() || savedServers.length === 0) return;
    setRefreshingAll(true);
    try {
      await Promise.all(savedServers.map((s) => pingOne(s)));
    } finally {
      setRefreshingAll(false);
    }
  }, [savedServers, pingOne]);

  const serversKey = savedServers.map((s) => `${s.id}:${s.address}`).join('|');
  useEffect(() => {
    if (!isTauriRuntime() || savedServers.length === 0) return;
    refreshAll();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [serversKey]);

  const openAddModal = () => {
    setEditingId('');
    setDraftName('');
    setDraftAddress('');
    setDraftPreferredVer('');
    showNativeDialog(dialogRef.current);
  };

  const openEditModal = (srv: SavedServer) => {
    setEditingId(srv.id);
    setDraftName(srv.name);
    setDraftAddress(srv.address);
    setDraftPreferredVer(srv.preferredVersionId ?? '');
    showNativeDialog(dialogRef.current);
  };

  const closeModal = () => {
    closeNativeDialog(dialogRef.current);
  };

  const handleSave = async () => {
    if (!draftName.trim() || !draftAddress.trim()) {
      pushToast('error', '请填写服务器名称和地址');
      return;
    }
    setSaving(true);
    try {
      const updated = await api.saveServer({
        id: editingId,
        name: draftName.trim(),
        address: draftAddress.trim(),
        preferredVersionId: draftPreferredVer || null,
      });
      replaceConfigLocal(updated);
      closeModal();
      pushToast('success', editingId ? '已更新服务器配置' : '已添加常用服务器');
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async (srv: SavedServer) => {
    try {
      const updated = await api.deleteServer(srv.id);
      replaceConfigLocal(updated);
      pushToast('info', `已移除服务器 ${srv.name}`);
    } catch (e) {
      pushToast('error', formatError(e));
    }
  };

  const resolveLaunchVersion = (srv: SavedServer): string => {
    if (
      srv.preferredVersionId &&
      localVersions.some((v) => v.id === srv.preferredVersionId)
    ) {
      return srv.preferredVersionId;
    }
    return selectedVersionId;
  };

  return (
    <section className="glass-card flex flex-col gap-3 rounded-2xl p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Server className="h-4 w-4 text-[var(--accent)]" />
          <h2 className="text-sm font-bold">常用服务器</h2>
          {savedServers.length > 0 && (
            <span className="rounded-md bg-white/10 px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
              {savedServers.length}
            </span>
          )}
        </div>
        <div className="flex items-center gap-1.5">
          {savedServers.length > 0 && (
            <button
              type="button"
              onClick={refreshAll}
              disabled={refreshingAll}
              className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] font-medium hover:border-[var(--accent)] disabled:opacity-50"
            >
              <RefreshCw className={`h-3 w-3 ${refreshingAll ? 'animate-spin' : ''}`} />
              <span>刷新状态</span>
            </button>
          )}
          <button
            type="button"
            onClick={openAddModal}
            className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] font-medium hover:border-[var(--accent)]"
          >
            <Plus className="h-3 w-3" />
            <span>添加服务器</span>
          </button>
        </div>
      </div>

      {savedServers.length === 0 ? (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-dashed border-[var(--border-subtle)] px-4 py-3 text-xs text-[var(--text-secondary)]">
          <span>保存常玩的联机服务器，实时查看在线人数与延迟并一键直连进服。</span>
          <button
            type="button"
            onClick={openAddModal}
            className="font-semibold text-[var(--accent)] hover:underline"
          >
            添加常用服务器
          </button>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-2.5 lg:grid-cols-2">
          {savedServers.map((srv) => {
            const ping = pingMap[srv.id];
            const isPinging = Boolean(pingingIds[srv.id]);
            const targetVer = resolveLaunchVersion(srv);
            const canJoin = hasActiveAccount && Boolean(targetVer);

            return (
              <div
                key={srv.id}
                className="group flex flex-col gap-2 rounded-xl border border-[var(--border-subtle)] bg-white/[0.02] p-3.5 transition hover:border-[var(--accent)]/60"
              >
                {/* Top row: Icon + Name + Live Status + Join CTA */}
                <div className="flex items-center justify-between gap-2.5">
                  <div className="flex min-w-0 flex-1 items-center gap-2.5">
                    {ping?.favicon?.startsWith('data:image/') ? (
                      <img
                        src={ping.favicon}
                        alt={srv.name}
                        className="h-9 w-9 shrink-0 rounded-lg bg-black/20 object-cover"
                      />
                    ) : (
                      <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/10 text-[var(--text-secondary)]">
                        <Server className="h-4 w-4" />
                      </div>
                    )}
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-xs font-bold">{srv.name}</div>
                      <div className="mt-0.5 flex items-center gap-1.5 text-[11px]">
                        {isPinging && !ping ? (
                          <span className="text-[var(--text-secondary)]">正在检测...</span>
                        ) : ping?.online ? (
                          <span className="inline-flex items-center gap-1 text-emerald-400">
                            <Wifi className="h-3 w-3" />
                            <span>
                              在线
                              {ping.playersOnline !== null &&
                              ping.playersOnline !== undefined &&
                              ping.playersMax !== null &&
                              ping.playersMax !== undefined
                                ? ` · ${ping.playersOnline}/${ping.playersMax}`
                                : ''}
                              {ping.latencyMs !== null && ping.latencyMs !== undefined
                                ? ` · ${ping.latencyMs} ms`
                                : ''}
                            </span>
                          </span>
                        ) : ping ? (
                          <span
                            title={ping.error ?? undefined}
                            className="inline-flex items-center gap-1 text-rose-400"
                          >
                            <WifiOff className="h-3 w-3" />
                            <span>离线</span>
                          </span>
                        ) : (
                          <span className="text-[var(--text-secondary)]">未检测</span>
                        )}
                      </div>
                    </div>
                  </div>

                  <button
                    type="button"
                    disabled={!canJoin}
                    title={
                      !hasActiveAccount
                        ? '请先选择游戏账号'
                        : !targetVer
                          ? '请先安装本地游戏版本'
                          : `使用 ${targetVer} 直连 ${srv.address}`
                    }
                    onClick={() => canJoin && launchVersion(targetVer, srv.address)}
                    className="btn-accent flex shrink-0 items-center gap-1 rounded-lg px-2.5 py-1.5 text-[11px] font-semibold disabled:opacity-45"
                  >
                    <Play className="h-3 w-3 fill-current" />
                    <span>一键进服</span>
                  </button>
                </div>

                {/* Bottom row: Address + Version + MOTD + Edit/Delete */}
                <div className="flex items-center justify-between gap-2 border-t border-[var(--border-subtle)]/50 pt-2 text-[11px]">
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    <span className="shrink-0 font-mono text-[10px] text-[var(--text-secondary)]">
                      {srv.address}
                    </span>
                    {srv.preferredVersionId && (
                      <span className="shrink-0 rounded bg-white/10 px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]">
                        {srv.preferredVersionId}
                      </span>
                    )}
                    {ping?.motd && (
                      <span className="truncate text-[var(--text-secondary)]">{ping.motd}</span>
                    )}
                  </div>

                  <div className="flex shrink-0 items-center gap-0.5 opacity-70 transition group-hover:opacity-100 focus-within:opacity-100">
                    <button
                      type="button"
                      aria-label={`编辑 ${srv.name}`}
                      onClick={() => openEditModal(srv)}
                      className="rounded-md p-1 text-[var(--text-secondary)] hover:bg-white/10 hover:text-[var(--text-primary)]"
                    >
                      <Pencil className="h-3 w-3" />
                    </button>
                    <button
                      type="button"
                      aria-label={`删除 ${srv.name}`}
                      onClick={() => handleDelete(srv)}
                      className="rounded-md p-1 text-[var(--text-secondary)] hover:bg-rose-500/20 hover:text-rose-400"
                    >
                      <Trash2 className="h-3 w-3" />
                    </button>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* Add / Edit Server Dialog */}
      <dialog ref={dialogRef} aria-labelledby="server-dialog-title">
        <div className="glass-panel rounded-2xl p-6 shadow-2xl">
          <div className="flex items-center justify-between">
            <h2 id="server-dialog-title" className="text-base font-bold">
              {editingId ? '编辑常用服务器' : '添加常用服务器'}
            </h2>
            <button
              type="button"
              aria-label="关闭弹窗"
              onClick={closeModal}
              className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
            >
              <X className="h-4 w-4" />
            </button>
          </div>

          <div className="mt-4 flex flex-col gap-3">
            <div>
              <label
                htmlFor="srv-name-input"
                className="mb-1 block text-xs font-medium text-[var(--text-secondary)]"
              >
                服务器名称
              </label>
              <input
                id="srv-name-input"
                type="text"
                placeholder="例如：好友生存服"
                value={draftName}
                onChange={(e) => setDraftName(e.target.value)}
                className="selectable w-full rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 text-xs outline-none focus:border-[var(--accent)]"
              />
            </div>

            <div>
              <label
                htmlFor="srv-addr-input"
                className="mb-1 block text-xs font-medium text-[var(--text-secondary)]"
              >
                服务器地址
              </label>
              <input
                id="srv-addr-input"
                type="text"
                placeholder="例如：play.example.com 或 127.0.0.1:25565"
                value={draftAddress}
                onChange={(e) => setDraftAddress(e.target.value)}
                className="selectable w-full rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 font-mono text-xs outline-none focus:border-[var(--accent)]"
              />
            </div>

            <div>
              <label
                htmlFor="srv-ver-select"
                className="mb-1 block text-xs font-medium text-[var(--text-secondary)]"
              >
                绑定启动版本（可选，留空则使用当前选中版本）
              </label>
              <select
                id="srv-ver-select"
                value={draftPreferredVer}
                onChange={(e) => setDraftPreferredVer(e.target.value)}
                className="w-full rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3 py-2 text-xs outline-none focus:border-[var(--accent)]"
              >
                <option value="">跟随首页当前选中版本</option>
                {localVersions.map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.id} ({v.mcVersion})
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="mt-5 flex justify-end gap-2">
            <button
              type="button"
              onClick={closeModal}
              className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium hover:border-[var(--accent)]"
            >
              取消
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={handleSave}
              className="btn-accent rounded-xl px-4 py-2 text-xs font-semibold disabled:opacity-50"
            >
              {saving ? '保存中...' : '保存'}
            </button>
          </div>
        </div>
      </dialog>
    </section>
  );
}

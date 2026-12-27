import {
  AlertTriangle,
  Check,
  ChevronDown,
  Copy,
  Download,
  FileArchive,
  FileText,
  Info,
  Loader2,
  Play,
  PowerOff,
  Radio,
  RefreshCw,
  Server,
  ShieldCheck,
  UserPlus,
  Users,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { api, formatError } from '../api/tauri';
import { useAppStore } from '../store/appStore';

export function MultiplayerPage() {
  const {
    config,
    updateConfig,
    localVersions,
    launchVersion,
    pushToast,
    multiplayerStatus,
    setMultiplayerStatus,
    refreshMultiplayerStatus,
  } = useAppStore();

  const [roomCodeInput, setRoomCodeInput] = useState('');
  const [busy, setBusy] = useState(false);
  const [copiedKey, setCopiedKey] = useState<'code' | 'url' | 'logs' | null>(null);
  const [launchVerId, setLaunchVerId] = useState<string>(
    config.selectedVersion ?? localVersions[0]?.id ?? '',
  );
  const [nodesText, setNodesText] = useState(() =>
    (config.multiplayerCustomNodes ?? []).join('\n'),
  );
  const nodesFocusedRef = useRef(false);
  const [logsText, setLogsText] = useState<string | null>(null);
  const [loadingLogs, setLoadingLogs] = useState(false);

  useEffect(() => {
    refreshMultiplayerStatus();
  }, [refreshMultiplayerStatus]);

  useEffect(() => {
    if (!launchVerId && (config.selectedVersion || localVersions[0]?.id)) {
      setLaunchVerId(config.selectedVersion ?? localVersions[0]?.id ?? '');
    }
  }, [config.selectedVersion, localVersions, launchVerId]);

  useEffect(() => {
    if (!nodesFocusedRef.current) {
      setNodesText((config.multiplayerCustomNodes ?? []).join('\n'));
    }
  }, [config.multiplayerCustomNodes]);

  const activeAccount = config.accounts.find((a) => a.id === config.activeAccountId);
  const playerName = activeAccount?.username ?? 'Player';

  const status = multiplayerStatus ?? {
    phase: 'not_installed',
    installed: false,
    version: '0.4.2',
    roomCode: null,
    localUrl: null,
    difficulty: null,
    profiles: [],
    errorMessage: null,
    downloadProgress: null,
    publicNodeCount: 0,
  };

  const copyText = (text: string, key: 'code' | 'url' | 'logs', label: string) => {
    navigator.clipboard?.writeText(text);
    setCopiedKey(key);
    pushToast('success', `已复制${label}`);
    setTimeout(() => setCopiedKey((cur) => (cur === key ? null : cur)), 2000);
  };

  const handleDownloadCore = async () => {
    setBusy(true);
    try {
      const next = await api.downloadMultiplayerCore();
      setMultiplayerStatus(next);
      pushToast('success', `Terracotta v${next.version} 联机内核安装完成`);
    } catch (e) {
      pushToast('error', formatError(e));
      await refreshMultiplayerStatus();
    } finally {
      setBusy(false);
    }
  };

  const handleImportCore = async () => {
    const picked = await api.pickTerracottaArchive();
    if (!picked) return;
    setBusy(true);
    try {
      const next = await api.importMultiplayerCore(picked);
      setMultiplayerStatus(next);
      pushToast('success', '离线包校验通过并安装成功');
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setBusy(false);
    }
  };

  const handleStartHost = async () => {
    setBusy(true);
    try {
      const next = await api.startMultiplayerHost();
      setMultiplayerStatus(next);
      pushToast('info', '已进入房主扫描模式，请在游戏内点击「对局域网开放」');
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setBusy(false);
    }
  };

  const handleJoinRoom = async () => {
    const code = roomCodeInput.trim();
    if (!code) {
      pushToast('error', '请先粘贴或输入房主分享的联机码');
      return;
    }
    setBusy(true);
    try {
      const next = await api.joinMultiplayerRoom(code);
      setMultiplayerStatus(next);
      pushToast('info', '正在连接房间，请稍候...');
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setBusy(false);
    }
  };

  const handleStopSession = async () => {
    setBusy(true);
    try {
      const next = await api.stopMultiplayerSession();
      setMultiplayerStatus(next);
      pushToast('info', '已断开联机房间');
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setBusy(false);
    }
  };

  const handleSaveCustomNodes = async () => {
    const parsed = nodesText
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean);
    await updateConfig({
      ...config,
      multiplayerCustomNodes: parsed,
    });
    pushToast(
      'success',
      parsed.length > 0
        ? `已保存 ${parsed.length} 条自定义中继节点（下次建房/加入时生效）`
        : '已清空自定义中继节点，将仅使用免费公共节点',
    );
  };

  const handleFetchLogs = async () => {
    setLoadingLogs(true);
    try {
      const text = await api.getMultiplayerLogs();
      setLogsText(text || '暂无日志内容。');
    } catch (e) {
      pushToast('error', formatError(e));
    } finally {
      setLoadingLogs(false);
    }
  };

  const handleDirectLaunch = async () => {
    if (!launchVerId) {
      pushToast('error', '请先在「版本下载」安装一个游戏版本');
      return;
    }
    await launchVersion(launchVerId, status.localUrl ?? null);
  };

  const handleQuickLaunchForHost = async () => {
    if (!launchVerId) {
      pushToast('error', '请先安装并选择一个游戏版本');
      return;
    }
    await launchVersion(launchVerId);
  };

  const isHostPhase =
    status.phase === 'host_scanning' ||
    status.phase === 'host_starting' ||
    status.phase === 'host_ok';
  const isGuestPhase =
    status.phase === 'guest_connecting' ||
    status.phase === 'guest_starting' ||
    status.phase === 'guest_ok';

  return (
    <div className="flex flex-col gap-6 pb-10">
      {/* Header */}
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2.5 text-2xl font-bold tracking-tight">
            <Radio className="h-6 w-6 text-[var(--accent)]" />
            <span>多人联机</span>
            <span className="rounded-full bg-[var(--accent-soft)] px-2.5 py-0.5 text-xs font-semibold text-[var(--accent)]">
              Terracotta v{status.version}
            </span>
          </h1>
          <p className="mt-1 text-sm text-[var(--text-secondary)]">
            零服务器成本点对点（P2P）异地联机，免管理员权限与虚拟网卡，联机码与 HMCL / PCL CE / FCL 互通。
          </p>
        </div>

        <div className="flex items-center gap-2 text-xs">
          {status.installed && (
            <span className="flex items-center gap-1.5 rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-3 py-1.5 font-medium text-emerald-300">
              <ShieldCheck className="h-3.5 w-3.5" />
              内核就绪
              {status.publicNodeCount > 0 ? ` · ${status.publicNodeCount} 个可用节点` : ''}
            </span>
          )}
          <button
            type="button"
            onClick={() => refreshMultiplayerStatus()}
            className="rounded-xl border border-[var(--border-subtle)] p-2 text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
            aria-label="刷新联机状态"
          >
            <RefreshCw className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Phase 1: Core Not Installed / Downloading */}
      {(!status.installed || status.phase === 'downloading') && (
        <section className="glass-card flex flex-col gap-4 rounded-2xl p-6">
          <div className="flex items-start gap-3">
            <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]">
              <Download className="h-5 w-5" />
            </div>
            <div className="min-w-0 flex-1">
              <h2 className="text-base font-bold">首次使用需下载 Terracotta 联机内核</h2>
              <p className="mt-1 text-xs leading-relaxed text-[var(--text-secondary)]">
                将自动从国内镜像（Gitee / CNB，失败回退 GitHub Release）拉取开源联机组件（约 15 MB），并通过 SHA-512 完整性校验后缓存至本机。
              </p>
            </div>
          </div>

          {status.phase === 'downloading' && (
            <div className="flex flex-col gap-1.5">
              <div className="flex justify-between text-xs">
                <span className="text-[var(--text-secondary)]">正在下载并校验联机内核...</span>
                <span className="font-mono font-semibold text-[var(--accent)]">
                  {Math.round((status.downloadProgress ?? 0) * 100)}%
                </span>
              </div>
              <div className="h-2 overflow-hidden rounded-full bg-slate-400/20">
                <div
                  className="h-full rounded-full bg-[var(--accent)] transition-all duration-200"
                  style={{ width: `${Math.max(5, Math.round((status.downloadProgress ?? 0) * 100))}%` }}
                />
              </div>
            </div>
          )}

          <div className="flex flex-wrap items-center gap-3">
            <button
              type="button"
              disabled={busy || status.phase === 'downloading'}
              onClick={handleDownloadCore}
              className="btn-accent flex items-center gap-2 rounded-xl px-5 py-2.5 text-xs font-semibold"
            >
              {busy || status.phase === 'downloading' ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <Download className="h-4 w-4" />
              )}
              <span>{status.phase === 'downloading' ? '下载安装中...' : '一键下载并安装内核'}</span>
            </button>

            <button
              type="button"
              disabled={busy || status.phase === 'downloading'}
              onClick={handleImportCore}
              className="flex items-center gap-2 rounded-xl border border-[var(--border-subtle)] px-4 py-2.5 text-xs font-medium hover:border-[var(--accent)] disabled:opacity-50"
            >
              <FileArchive className="h-4 w-4" />
              <span>导入本地离线包 (.tar.gz)</span>
            </button>
          </div>
        </section>
      )}

      {/* Exception Banner */}
      {status.phase === 'exception' && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-rose-500/40 bg-rose-500/10 p-4 text-xs text-rose-200">
          <div className="flex items-start gap-2.5">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-rose-400" />
            <div>
              <div className="font-semibold">联机遇到异常</div>
              <div className="mt-0.5 opacity-90">
                {status.errorMessage ?? '连接已断开，请尝试重新建房或重新输入联机码。'}
              </div>
            </div>
          </div>
          <button
            type="button"
            disabled={busy}
            onClick={handleStopSession}
            className="rounded-xl border border-rose-400/40 px-3.5 py-1.5 font-semibold hover:bg-rose-500/20"
          >
            重置状态
          </button>
        </div>
      )}

      {/* Phase 2: Ready & Idle (Host / Guest cards) */}
      {status.installed && (status.phase === 'waiting' || status.phase === 'exception') && (
        <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
          {/* Host Card */}
          <section className="glass-card flex flex-col justify-between gap-4 rounded-2xl p-5">
            <div className="flex flex-col gap-3">
              <div className="flex items-center justify-between">
                <h2 className="flex items-center gap-2 text-base font-bold">
                  <Server className="h-5 w-5 text-[var(--accent)]" />
                  我要当房主（创建房间）
                </h2>
                <span className="rounded-lg bg-white/10 px-2 py-0.5 font-mono text-[11px] text-[var(--text-secondary)]">
                  昵称：{playerName}
                </span>
              </div>
              <ol className="flex flex-col gap-1.5 pl-4 text-xs leading-relaxed text-[var(--text-secondary)] list-decimal">
                <li>点击下方「开启房主模式」，启动器将自动监听本机局域网端口</li>
                <li>启动 Minecraft 进入单人存档，按 <kbd className="rounded bg-white/10 px-1 py-0.5 font-mono text-[10px]">Esc</kbd> 点击「对局域网开放」</li>
                <li>房间会自动生成专属联机码，复制发给朋友即可一键加入</li>
              </ol>

              <div className="flex items-start gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-[11px] leading-relaxed text-amber-200">
                <Info className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-400" />
                <span>
                  提示：如果与朋友一方用正版、一方用离线账号，原版局域网可能提示「无效会话」，建议双方保持同类型登录（或安装关闭正版验证的局域网 Mod）。
                </span>
              </div>
            </div>

            <button
              type="button"
              disabled={busy}
              onClick={handleStartHost}
              className="btn-accent flex items-center justify-center gap-2 rounded-xl py-2.5 text-sm font-semibold"
            >
              {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <Radio className="h-4 w-4" />}
              <span>开启房主模式</span>
            </button>
          </section>

          {/* Guest Card */}
          <section className="glass-card flex flex-col justify-between gap-4 rounded-2xl p-5">
            <div className="flex flex-col gap-3">
              <div className="flex items-center justify-between">
                <h2 className="flex items-center gap-2 text-base font-bold">
                  <UserPlus className="h-5 w-5 text-[var(--accent)]" />
                  我要加入房间（输入联机码）
                </h2>
                <span className="rounded-lg bg-white/10 px-2 py-0.5 font-mono text-[11px] text-[var(--text-secondary)]">
                  昵称：{playerName}
                </span>
              </div>
              <p className="text-xs leading-relaxed text-[var(--text-secondary)]">
                粘贴房主发来的联机码（支持本启动器、HMCL、PCL CE、FCL 生成的联机码）。连接成功后可直接一键启动游戏直连进服，或在游戏「多人游戏」列表自动发现房间。
              </p>

              <label className="flex flex-col gap-1.5 text-xs">
                <span className="font-medium text-[var(--text-secondary)]">房间联机码</span>
                <input
                  type="text"
                  placeholder="例如：U/XXXX-XXXX-XXXX-XXXX"
                  value={roomCodeInput}
                  onChange={(e) => setRoomCodeInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') handleJoinRoom();
                  }}
                  className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 px-3.5 py-2.5 font-mono text-sm outline-none focus:border-[var(--accent)]"
                />
              </label>
            </div>

            <button
              type="button"
              disabled={busy || !roomCodeInput.trim()}
              onClick={handleJoinRoom}
              className="btn-accent flex items-center justify-center gap-2 rounded-xl py-2.5 text-sm font-semibold"
            >
              {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <UserPlus className="h-4 w-4" />}
              <span>加入联机房间</span>
            </button>
          </section>
        </div>
      )}

      {/* Phase 3: Active Host View */}
      {isHostPhase && (
        <section className="glass-card flex flex-col gap-5 rounded-2xl p-6">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2.5">
              <span className="flex h-3 w-3 rounded-full bg-emerald-400 shadow-[0_0_10px_rgba(52,211,153,0.8)]" />
              <h2 className="text-lg font-bold">
                {status.phase === 'host_ok'
                  ? '房间已创建 · 等待好友加入'
                  : status.phase === 'host_starting'
                    ? '已检测到局域网世界，正在建立 P2P 房间...'
                    : '正在监听局域网开放端口...'}
              </h2>
            </div>

            <button
              type="button"
              disabled={busy}
              onClick={handleStopSession}
              className="flex items-center gap-1.5 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2 text-xs font-semibold text-rose-300 hover:bg-rose-500/20"
            >
              <PowerOff className="h-3.5 w-3.5" />
              <span>关闭房间</span>
            </button>
          </div>

          {status.phase === 'host_scanning' ? (
            <div className="flex flex-col gap-4 rounded-xl border border-dashed border-[var(--accent)]/40 bg-[var(--accent-soft)]/30 p-5">
              <div className="flex items-center gap-3">
                <Loader2 className="h-5 w-5 animate-spin text-[var(--accent)]" />
                <div className="text-xs leading-relaxed">
                  <div className="font-semibold text-[var(--text-primary)]">
                    请在 Minecraft 单人存档中按 Esc → 点击「对局域网开放」
                  </div>
                  <div className="mt-0.5 text-[var(--text-secondary)]">
                    启动器会自动捕获你的局域网端口并生成联机码，无需手动输入端口号。若超过 10 秒仍未捕获，请确认 Windows 防火墙已放行，或展开下方「查看实时日志」排查。
                  </div>
                </div>
              </div>

              {localVersions.length > 0 && (
                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <select
                    aria-label="选择快速启动的游戏版本"
                    value={launchVerId}
                    onChange={(e) => setLaunchVerId(e.target.value)}
                    className="rounded-xl border border-[var(--border-subtle)] bg-[rgb(var(--surface-elevated-rgb))] px-3 py-1.5 text-xs outline-none"
                  >
                    {localVersions.map((v) => (
                      <option key={v.id} value={v.id}>
                        {v.id} (MC {v.mcVersion})
                      </option>
                    ))}
                  </select>
                  <button
                    type="button"
                    onClick={handleQuickLaunchForHost}
                    className="btn-accent flex items-center gap-1.5 rounded-xl px-4 py-1.5 text-xs font-semibold"
                  >
                    <Play className="h-3.5 w-3.5" />
                    <span>还没开游戏？启动此版本</span>
                  </button>
                </div>
              )}
            </div>
          ) : (
            <div className="flex flex-col gap-4">
              {status.phase === 'host_starting' && (
                <div className="flex items-center gap-2 rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2.5 text-xs text-[var(--text-secondary)]">
                  <Loader2 className="h-4 w-4 animate-spin text-[var(--accent)]" />
                  <span>已捕获局域网端口，正在初始化 P2P 隧道并连接公共节点，几秒后即可供好友加入...</span>
                </div>
              )}

              {/* Big Room Code Banner */}
              <div className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-[var(--accent)]/50 bg-[var(--accent-soft)] p-5">
                <div className="min-w-0">
                  <div className="text-xs font-medium text-[var(--text-secondary)]">
                    房间联机码（复制发送给好友）
                  </div>
                  <div className="selectable mt-1 break-all font-mono text-2xl font-bold tracking-wider text-[var(--accent)]">
                    {status.roomCode || '生成中...'}
                  </div>
                </div>
                {status.roomCode && (
                  <button
                    type="button"
                    onClick={() => copyText(status.roomCode!, 'code', '联机码')}
                    className="btn-accent flex items-center gap-2 rounded-xl px-5 py-2.5 text-xs font-semibold"
                  >
                    {copiedKey === 'code' ? (
                      <Check className="h-4 w-4" />
                    ) : (
                      <Copy className="h-4 w-4" />
                    )}
                    <span>{copiedKey === 'code' ? '已复制' : '一键复制联机码'}</span>
                  </button>
                )}
              </div>

              {/* Profiles List */}
              {status.phase === 'host_ok' && <RoomMemberList profiles={status.profiles} />}
            </div>
          )}
        </section>
      )}

      {/* Phase 4: Active Guest View */}
      {isGuestPhase && (
        <section className="glass-card flex flex-col gap-5 rounded-2xl p-6">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2.5">
              <span
                className={`flex h-3 w-3 rounded-full ${
                  status.phase === 'guest_ok'
                    ? 'bg-emerald-400 shadow-[0_0_10px_rgba(52,211,153,0.8)]'
                    : 'animate-pulse bg-amber-400'
                }`}
              />
              <h2 className="text-lg font-bold">
                {status.phase === 'guest_ok'
                  ? '已成功连接到房间'
                  : status.phase === 'guest_starting'
                    ? '正在打洞并映射本地端口...'
                    : '正在连接房间...'}
              </h2>
              {status.difficulty && (
                <span className="rounded-lg bg-white/10 px-2.5 py-0.5 text-xs text-[var(--text-secondary)]">
                  网络穿透：{status.difficulty}
                </span>
              )}
            </div>

            <button
              type="button"
              disabled={busy}
              onClick={handleStopSession}
              className="flex items-center gap-1.5 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2 text-xs font-semibold text-rose-300 hover:bg-rose-500/20"
            >
              <PowerOff className="h-3.5 w-3.5" />
              <span>断开连接</span>
            </button>
          </div>

          {status.phase !== 'guest_ok' ? (
            <div className="flex items-center gap-3 rounded-xl border border-dashed border-[var(--border-subtle)] p-5 text-xs text-[var(--text-secondary)]">
              <Loader2 className="h-5 w-5 animate-spin text-[var(--accent)]" />
              <span>正在与房主建立加密 P2P 隧道，首次握手通常需要 3–10 秒...</span>
            </div>
          ) : (
            <div className="flex flex-col gap-4">
              {/* Direct Launch + Local Address Card */}
              <div className="flex flex-col gap-3 rounded-2xl border border-emerald-500/35 bg-emerald-500/10 p-5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div>
                    <div className="text-sm font-bold text-emerald-300">
                      已映射到本机局域网，可直接进服游玩
                    </div>
                    <div className="mt-1 text-xs text-[var(--text-secondary)]">
                      若游戏已打开，直接进「多人游戏」最底部即可发现房间；若未打开，可直接点下方一键启动并直连。
                    </div>
                  </div>
                  {status.localUrl && (
                    <button
                      type="button"
                      onClick={() => copyText(status.localUrl!, 'url', '本地直连地址')}
                      className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-black/25 px-3.5 py-2 font-mono text-xs hover:border-[var(--accent)]"
                    >
                      {copiedKey === 'url' ? (
                        <Check className="h-3.5 w-3.5 text-emerald-400" />
                      ) : (
                        <Copy className="h-3.5 w-3.5" />
                      )}
                      <span>{status.localUrl}</span>
                    </button>
                  )}
                </div>

                <div className="flex flex-wrap items-center gap-2.5 border-t border-white/10 pt-3">
                  <select
                    aria-label="选择要直连启动的游戏版本"
                    value={launchVerId}
                    onChange={(e) => setLaunchVerId(e.target.value)}
                    className="min-w-[200px] flex-1 rounded-xl border border-[var(--border-subtle)] bg-[rgb(var(--surface-elevated-rgb))] px-3.5 py-2 text-xs outline-none"
                  >
                    {localVersions.length === 0 ? (
                      <option value="">暂无已安装的游戏版本</option>
                    ) : (
                      localVersions.map((v) => (
                        <option key={v.id} value={v.id}>
                          {v.id} (MC {v.mcVersion} · {v.loaderKind})
                        </option>
                      ))
                    )}
                  </select>
                  <button
                    type="button"
                    disabled={!launchVerId || !status.localUrl}
                    onClick={handleDirectLaunch}
                    className="btn-accent flex items-center gap-2 rounded-xl px-5 py-2 text-xs font-semibold"
                  >
                    <Play className="h-4 w-4" />
                    <span>一键启动并直连此房间</span>
                  </button>
                </div>
              </div>

              <RoomMemberList profiles={status.profiles} />
            </div>
          )}
        </section>
      )}

      {/* Collapsible Advanced Panel */}
      <details className="glass-card group rounded-2xl p-5">
        <summary className="flex cursor-pointer list-none items-center justify-between text-sm font-semibold text-[var(--text-secondary)] hover:text-[var(--text-primary)]">
          <span>高级设置与联机排障日志（自定义中继节点 / 导出日志）</span>
          <ChevronDown className="h-4 w-4 transition-transform group-open:rotate-180" />
        </summary>

        <div className="mt-4 flex flex-col gap-5 border-t border-[var(--border-subtle)] pt-4">
          <div className="flex flex-col gap-2 text-xs">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-medium">
                自定义中继节点（可选，每行一条 EasyTier URL，留空则默认使用免费社区公共节点）
              </span>
              <button
                type="button"
                onClick={handleSaveCustomNodes}
                className="rounded-lg border border-[var(--border-subtle)] px-3 py-1 font-semibold hover:border-[var(--accent)]"
              >
                保存节点
              </button>
            </div>
            <textarea
              rows={3}
              placeholder={'例如：\ntcp://public.easytier.top:11010\nudp://your-server.example.com:11010'}
              value={nodesText}
              onFocus={() => {
                nodesFocusedRef.current = true;
              }}
              onChange={(e) => setNodesText(e.target.value)}
              onBlur={() => {
                nodesFocusedRef.current = false;
              }}
              className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/20 p-3 font-mono text-xs outline-none focus:border-[var(--accent)]"
            />
          </div>

          <div className="flex flex-col gap-2 text-xs">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-medium">Terracotta 联机内核日志</span>
              <div className="flex items-center gap-2">
                {logsText && (
                  <button
                    type="button"
                    onClick={() => copyText(logsText, 'logs', '联机日志')}
                    className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-3 py-1 hover:border-[var(--accent)]"
                  >
                    <Copy className="h-3 w-3" />
                    <span>复制日志</span>
                  </button>
                )}
                <button
                  type="button"
                  disabled={loadingLogs}
                  onClick={handleFetchLogs}
                  className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-3 py-1 font-semibold hover:border-[var(--accent)]"
                >
                  {loadingLogs ? (
                    <Loader2 className="h-3 w-3 animate-spin" />
                  ) : (
                    <FileText className="h-3 w-3" />
                  )}
                  <span>查看实时日志</span>
                </button>
              </div>
            </div>
            {logsText !== null && (
              <pre className="scroller selectable max-h-56 overflow-auto rounded-xl border border-[var(--border-subtle)] bg-black/35 p-3 font-mono text-[11px] leading-relaxed text-[var(--text-secondary)]">
                {logsText}
              </pre>
            )}
          </div>
        </div>
      </details>
    </div>
  );
}

function RoomMemberList({ profiles }: { profiles: { name: string; kind: string; vendor?: string | null }[] }) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center gap-2 text-xs font-semibold text-[var(--text-secondary)]">
        <Users className="h-3.5 w-3.5" />
        <span>当前房间成员（{profiles.length}）</span>
      </div>
      {profiles.length === 0 ? (
        <div className="rounded-xl border border-dashed border-[var(--border-subtle)] p-4 text-center text-xs text-[var(--text-secondary)]">
          暂无其他成员信息，等待玩家同步...
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          {profiles.map((p, idx) => (
            <div
              key={`${p.name}-${idx}`}
              className="flex items-center justify-between rounded-xl border border-[var(--border-subtle)] bg-white/[0.03] px-3.5 py-2.5 text-xs"
            >
              <div className="flex items-center gap-2">
                <span className="flex h-7 w-7 items-center justify-center rounded-lg bg-[var(--accent-soft)] font-bold text-[var(--accent)]">
                  {p.name.slice(0, 1).toUpperCase()}
                </span>
                <div>
                  <div className="font-semibold">{p.name}</div>
                  {p.vendor && (
                    <div className="text-[10px] text-[var(--text-secondary)]">{p.vendor}</div>
                  )}
                </div>
              </div>
              <span
                className={`rounded-md px-2 py-0.5 text-[10px] font-semibold ${
                  p.kind === 'host'
                    ? 'bg-amber-500/20 text-amber-300'
                    : 'bg-emerald-500/20 text-emerald-300'
                }`}
              >
                {p.kind === 'host' ? '房主' : '访客'}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

import {
  Check,
  Copy,
  ExternalLink,
  Globe,
  KeyRound,
  Loader2,
  Shield,
  Trash2,
  UserPlus,
} from 'lucide-react';
import { useState } from 'react';
import { api, formatError } from '../api/tauri';
import { SkinViewer3D } from '../components/SkinViewer3D';
import { useAppStore } from '../store/appStore';
import type {
  DeviceCodePrompt,
  YggdrasilAuthResult,
  YggdrasilDiscovery,
  YggdrasilProfile,
} from '../types/launcher';

type AuthTab = 'official' | 'offline' | 'yggdrasil';

export function AccountsPage() {
  const {
    config,
    replaceConfigLocal,
    setActiveTab,
    setSettingsTab,
    pushToast,
  } = useAppStore();
  const [authTab, setAuthTab] = useState<AuthTab>('offline');

  // Offline state
  const [offlineName, setOfflineName] = useState('');
  const [busy, setBusy] = useState(false);

  // Microsoft Device Code state
  const [devicePrompt, setDevicePrompt] = useState<DeviceCodePrompt | null>(null);
  const [pollingMs, setPollingMs] = useState(false);

  // Yggdrasil state
  const [yggUrl, setYggUrl] = useState('https://littleskin.cn/api/yggdrasil');
  const [yggDiscovery, setYggDiscovery] = useState<YggdrasilDiscovery | null>(null);
  const [yggEmail, setYggEmail] = useState('');
  const [yggPass, setYggPass] = useState('');
  const [yggPendingAuth, setYggPendingAuth] = useState<YggdrasilAuthResult | null>(null);
  const [skinLookupName, setSkinLookupName] = useState('');
  const [skinBusy, setSkinBusy] = useState(false);
  const activeAccount = config.accounts.find((a) => a.id === config.activeAccountId) ?? null;

  const handleAddOffline = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    try {
      const updated = await api.addOfflineAccount(offlineName);
      replaceConfigLocal(updated);
      setOfflineName('');
      pushToast('success', '已添加并切换至离线账号');
    } catch (err) {
      pushToast('error', formatError(err));
    } finally {
      setBusy(false);
    }
  };

  const handleMicrosoftLogin = async () => {
    if (!config.microsoft.clientId.trim()) {
      pushToast('error', '请先在「全局设置」中填入通过 Mojang 白名单审核的微软 Client ID');
      return;
    }
    setBusy(true);
    try {
      if (config.microsoft.oauthMode === 'authCodePkce') {
        pushToast('info', '正在打开浏览器完成微软授权...');
        const updated = await api.loginMicrosoftAuthCode();
        replaceConfigLocal(updated);
        pushToast('success', '微软正版账号登录成功！');
      } else {
        const prompt = await api.startMicrosoftDeviceCode();
        setDevicePrompt(prompt);
        setPollingMs(true);
        try {
          const updated = await api.completeMicrosoftDeviceCode(prompt);
          replaceConfigLocal(updated);
          setDevicePrompt(null);
          pushToast('success', '微软正版账号登录成功！');
        } finally {
          setPollingMs(false);
        }
      }
    } catch (err) {
      pushToast('error', formatError(err));
      setDevicePrompt(null);
    } finally {
      setBusy(false);
    }
  };

  const handleDiscoverYgg = async () => {
    setBusy(true);
    setYggPendingAuth(null);
    try {
      const disc = await api.discoverYggdrasil(yggUrl);
      setYggDiscovery(disc);
      pushToast('success', `已识别外置认证服务器：${disc.serverName}`);
    } catch (err) {
      pushToast('error', formatError(err));
    } finally {
      setBusy(false);
    }
  };

  const handleYggLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    try {
      let disc = yggDiscovery;
      if (!disc) {
        disc = await api.discoverYggdrasil(yggUrl);
        setYggDiscovery(disc);
      }
      const res = await api.authenticateYggdrasil(disc.apiRoot, yggEmail, yggPass);
      if (res.selectedProfile) {
        await finalizeYggProfile(disc, res, res.selectedProfile);
      } else if (res.availableProfiles.length === 1) {
        await finalizeYggProfile(disc, res, res.availableProfiles[0]);
      } else if (res.availableProfiles.length > 1) {
        setYggPendingAuth(res);
        pushToast('info', '检测到多个角色，请选择要登录的角色');
      } else {
        pushToast('error', '该外置账号下没有可用的游戏角色，请先在皮肤站创建角色');
      }
    } catch (err) {
      pushToast('error', formatError(err));
    } finally {
      setBusy(false);
    }
  };

  const finalizeYggProfile = async (
    disc: YggdrasilDiscovery,
    authRes: YggdrasilAuthResult,
    profile: YggdrasilProfile,
  ) => {
    const updated = await api.saveYggdrasilAccount({
      apiRoot: disc.apiRoot,
      serverName: disc.serverName,
      prefetchedBase64: disc.prefetchedBase64,
      profile,
      accessToken: authRes.accessToken,
      clientToken: authRes.clientToken,
      needsProfileBind: !authRes.selectedProfile,
    });
    replaceConfigLocal(updated);
    setYggPass('');
    setYggPendingAuth(null);
    pushToast('success', `已登录外置账号 ${profile.name} (${disc.serverName})`);
  };

  const handleSwitch = async (id: string) => {
    try {
      const updated = await api.setActiveAccount(id);
      replaceConfigLocal(updated);
    } catch (err) {
      pushToast('error', formatError(err));
    }
  };

  const handleDelete = async (id: string) => {
    try {
      const updated = await api.deleteAccount(id);
      replaceConfigLocal(updated);
      pushToast('info', '已移除账号');
    } catch (err) {
      pushToast('error', formatError(err));
    }
  };

  const handleUploadOfflineSkin = async () => {
    if (!activeAccount || activeAccount.kind !== 'offline') return;
    const filePath = await api.pickSkinPngFile();
    if (!filePath) return;
    setSkinBusy(true);
    try {
      const updated = await api.setOfflineAccountSkinFile(
        activeAccount.id,
        filePath,
        activeAccount.customSkinSlim ?? undefined,
      );
      replaceConfigLocal(updated);
      pushToast('success', '已更新离线角色皮肤');
    } catch (err) {
      pushToast('error', formatError(err));
    } finally {
      setSkinBusy(false);
    }
  };

  const handleImportMojangSkin = async () => {
    if (!activeAccount || activeAccount.kind !== 'offline' || !skinLookupName.trim()) return;
    setSkinBusy(true);
    try {
      const updated = await api.importOfflineSkinFromUsername(
        activeAccount.id,
        skinLookupName.trim(),
      );
      replaceConfigLocal(updated);
      setSkinLookupName('');
      pushToast('success', '已从正版皮肤站导入外观');
    } catch (err) {
      pushToast('error', formatError(err));
    } finally {
      setSkinBusy(false);
    }
  };

  const handleSetOfflineModel = async (slim: boolean) => {
    if (!activeAccount || activeAccount.kind !== 'offline') return;
    setSkinBusy(true);
    try {
      const updated = await api.setOfflineAccountSkinModel(activeAccount.id, slim);
      replaceConfigLocal(updated);
    } catch (err) {
      pushToast('error', formatError(err));
    } finally {
      setSkinBusy(false);
    }
  };

  const handleClearOfflineSkin = async () => {
    if (!activeAccount || activeAccount.kind !== 'offline') return;
    setSkinBusy(true);
    try {
      const updated = await api.clearOfflineAccountSkin(activeAccount.id);
      replaceConfigLocal(updated);
      pushToast('info', '已恢复默认皮肤');
    } catch (err) {
      pushToast('error', formatError(err));
    } finally {
      setSkinBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-6 pb-10">
      <div>
        <h1 className="text-2xl font-bold tracking-tight">账号管理</h1>
        <p className="mt-1 text-sm text-[var(--text-secondary)]">
          支持正版微软 OAuth、离线账号与第三方外置登录（authlib-injector），敏感令牌使用 Windows DPAPI 加密存储。
        </p>
      </div>

      {/* Two-Column Stage + Switcher/Add Layout */}
      <div className="grid grid-cols-1 items-start gap-5 lg:grid-cols-[260px_minmax(0,1fr)]">
        {/* Left: 3D Character Stage */}
        <section className="glass-card flex flex-col items-center gap-3 rounded-2xl p-5 text-center lg:sticky lg:top-0">
          <div className="text-xs font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
            当前角色预览
          </div>
          <SkinViewer3D account={activeAccount} width={200} height={260} showControls />
          {activeAccount ? (
            <div className="w-full space-y-1 border-t border-[var(--border-subtle)]/60 pt-3">
              <div className="flex flex-wrap items-center justify-center gap-1.5">
                <span className="truncate text-base font-bold">{activeAccount.username}</span>
                <span className="rounded-md bg-[var(--accent-soft)] px-2 py-0.5 text-[10px] font-semibold text-[var(--accent)]">
                  {activeAccount.kind === 'official'
                    ? '微软正版'
                    : activeAccount.kind === 'yggdrasil'
                      ? activeAccount.yggdrasilServerName || '外置登录'
                      : '离线账号'}
                </span>
              </div>
              <div className="truncate font-mono text-[10px] text-[var(--text-secondary)]">
                {activeAccount.uuid}
              </div>
              <p className="text-[11px] text-[var(--text-secondary)]">
                拖拽角色可 360° 旋转查看皮肤与披风
              </p>

              {activeAccount.kind === 'offline' && (
                <div className="mt-3 flex w-full flex-col gap-2 border-t border-[var(--border-subtle)]/60 pt-3 text-left">
                  <div className="text-[11px] font-semibold text-[var(--text-secondary)]">
                    离线角色外观
                  </div>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      disabled={skinBusy}
                      onClick={handleUploadOfflineSkin}
                      className="btn-accent flex-1 rounded-lg px-2.5 py-1.5 text-[11px] font-semibold disabled:opacity-50"
                    >
                      上传本地皮肤 (.png)
                    </button>
                    {activeAccount.customSkinPath && (
                      <button
                        type="button"
                        disabled={skinBusy}
                        onClick={handleClearOfflineSkin}
                        className="rounded-lg border border-[var(--border-subtle)] px-2.5 py-1.5 text-[11px] text-[var(--text-secondary)] hover:border-rose-400 hover:text-rose-300"
                      >
                        恢复默认
                      </button>
                    )}
                  </div>
                  <div className="flex items-center gap-1">
                    <input
                      type="text"
                      placeholder="按正版 ID 拉取..."
                      value={skinLookupName}
                      onChange={(e) => setSkinLookupName(e.target.value)}
                      className="selectable min-w-0 flex-1 rounded-lg border border-[var(--border-subtle)] bg-black/15 px-2.5 py-1 text-[11px] outline-none focus:border-[var(--accent)]"
                    />
                    <button
                      type="button"
                      disabled={skinBusy || !skinLookupName.trim()}
                      onClick={handleImportMojangSkin}
                      className="shrink-0 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] font-medium hover:border-[var(--accent)] disabled:opacity-50"
                    >
                      拉取
                    </button>
                  </div>
                  <div className="grid grid-cols-2 gap-1 rounded-lg border border-[var(--border-subtle)] bg-black/15 p-0.5 text-[11px]">
                    <button
                      type="button"
                      disabled={skinBusy}
                      onClick={() => handleSetOfflineModel(false)}
                      className={`rounded-md py-1 font-medium transition ${
                        !activeAccount.customSkinSlim
                          ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                          : 'text-[var(--text-secondary)]'
                      }`}
                    >
                      Steve 经典
                    </button>
                    <button
                      type="button"
                      disabled={skinBusy}
                      onClick={() => handleSetOfflineModel(true)}
                      className={`rounded-md py-1 font-medium transition ${
                        activeAccount.customSkinSlim
                          ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                          : 'text-[var(--text-secondary)]'
                      }`}
                    >
                      Alex 纤细
                    </button>
                  </div>
                  <div className="text-[10px] leading-relaxed text-[var(--text-secondary)]">
                    用于启动器内 3D 预览展示（离线进服显示需配合 CustomSkinLoader 等皮肤模组）。
                  </div>
                </div>
              )}
            </div>
          ) : (
            <p className="text-xs text-[var(--text-secondary)]">
              添加并选中账号后可实时预览 3D 皮肤
            </p>
          )}
        </section>

        {/* Right: Saved Accounts Switcher + Add Account */}
        <div className="flex min-w-0 flex-col gap-5">
          {/* Saved Accounts List (Top for quick switching) */}
          <section className="glass-card rounded-2xl p-5">
            <h2 className="mb-3 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
              已保存的账号（{config.accounts.length}）
            </h2>
            {config.accounts.length === 0 ? (
              <div className="rounded-xl border border-dashed border-[var(--border-subtle)] p-6 text-center text-xs text-[var(--text-secondary)]">
                还没有账号，请在下方添加微软正版、离线或外置登录账号。
              </div>
            ) : (
              <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
                {config.accounts.map((acc) => {
                  const active = acc.id === config.activeAccountId;
                  const badge =
                    acc.kind === 'official'
                      ? '微软正版'
                      : acc.kind === 'yggdrasil'
                        ? acc.yggdrasilServerName || '外置登录'
                        : '离线账号';
                  return (
                    <div
                      key={acc.id}
                      className={`flex items-center justify-between rounded-xl border p-3.5 transition ${
                        active
                          ? 'border-[var(--accent)] bg-[var(--accent-soft)]'
                          : 'border-[var(--border-subtle)] hover:border-[var(--accent)]/60'
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() => handleSwitch(acc.id)}
                        className="flex min-w-0 flex-1 items-center gap-3 text-left"
                      >
                        <div
                          className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl text-sm font-bold text-white"
                          style={{ background: 'var(--accent)' }}
                        >
                          {acc.username.slice(0, 1).toUpperCase()}
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-semibold">{acc.username}</span>
                            <span className="rounded bg-white/10 px-1.5 py-0.5 text-[10px]">
                              {badge}
                            </span>
                          </div>
                          <div className="mt-0.5 truncate font-mono text-[11px] text-[var(--text-secondary)]">
                            {acc.uuid}
                          </div>
                        </div>
                      </button>

                      <div className="ml-2 flex items-center gap-1.5">
                        {active && (
                          <span className="flex items-center gap-1 rounded-lg bg-[var(--accent)]/20 px-2 py-1 text-[11px] font-semibold text-[var(--accent)]">
                            <Check className="h-3 w-3" />
                            当前
                          </span>
                        )}
                        <button
                          type="button"
                          aria-label={`删除账号 ${acc.username}`}
                          onClick={() => handleDelete(acc.id)}
                          className="rounded-lg p-2 text-[var(--text-secondary)] transition hover:bg-rose-500/20 hover:text-rose-400"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>

          {/* Add Account Panel */}
          <section className="glass-card rounded-2xl p-5">
            <h2 className="mb-3 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
              添加新账号
            </h2>
            <div className="mb-4 flex flex-wrap gap-2">
          {(
            [
              ['official', '微软正版', Shield],
              ['offline', '离线登录', UserPlus],
              ['yggdrasil', '第三方外置登录', Globe],
            ] as [AuthTab, string, typeof Shield][]
          ).map(([id, label, Icon]) => (
            <button
              key={id}
              type="button"
              onClick={() => setAuthTab(id)}
              className={`flex items-center gap-2 rounded-xl border px-4 py-2 text-xs font-semibold transition ${
                authTab === id
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'border-[var(--border-subtle)] text-[var(--text-secondary)] hover:bg-white/5'
              }`}
            >
              <Icon className="h-3.5 w-3.5" />
              <span>{label}</span>
            </button>
          ))}
        </div>

        {/* Official Microsoft */}
        {authTab === 'official' && (
          <div className="flex flex-col gap-4">
            {!config.microsoft.clientId.trim() ? (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/35 bg-amber-500/10 p-4 text-xs text-amber-200">
                <div>
                  <div className="font-semibold">尚未配置微软应用 Client ID</div>
                  <div className="mt-1 opacity-90">
                    正版登录需要填入通过 Mojang 白名单审核（aka.ms/mce-reviewappid）的 Azure Client ID。
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => {
                    setSettingsTab?.('network');
                    setActiveTab('settings');
                  }}
                  className="btn-accent rounded-xl px-4 py-2 text-xs font-semibold"
                >
                  前往全局设置填写
                </button>
              </div>
            ) : (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--border-subtle)] p-4">
                <div className="text-xs">
                  <div className="font-semibold">
                    当前流程：
                    {config.microsoft.oauthMode === 'deviceCode'
                      ? 'Device Code（设备码登录）'
                      : 'Authorization Code + PKCE（浏览器本地回调）'}
                  </div>
                  <div className="mt-1 text-[11px] text-[var(--text-secondary)]">
                    点击右侧按钮在浏览器中安全登录你的微软正版账号
                  </div>
                </div>
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleMicrosoftLogin}
                  className="btn-accent flex items-center gap-2 rounded-xl px-5 py-2.5 text-xs font-semibold"
                >
                  {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <KeyRound className="h-4 w-4" />}
                  <span>开始微软正版登录</span>
                </button>
              </div>
            )}

            {devicePrompt && (
              <div className="rounded-xl border border-[var(--accent)] bg-[var(--accent-soft)] p-4">
                <div className="text-sm font-semibold">请在浏览器中输入下方设备码完成授权</div>
                <div className="mt-3 flex flex-wrap items-center gap-3">
                  <span className="selectable rounded-xl bg-black/30 px-4 py-2 font-mono text-2xl font-bold tracking-widest text-[var(--accent)]">
                    {devicePrompt.userCode}
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      navigator.clipboard?.writeText(devicePrompt.userCode);
                      pushToast('info', '已复制设备码');
                    }}
                    className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-2 text-xs font-medium hover:bg-white/10"
                  >
                    <Copy className="h-3.5 w-3.5" />
                    复制验证码
                  </button>
                  <button
                    type="button"
                    onClick={() => api.openExternalUrl(devicePrompt.verificationUri)}
                    className="btn-accent flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    打开微软验证页面
                  </button>
                </div>
                {pollingMs && (
                  <div className="mt-3 flex items-center gap-2 text-xs text-[var(--text-secondary)]">
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    <span>正在等待你在浏览器中点击确认...</span>
                  </div>
                )}
              </div>
            )}
          </div>
        )}

        {/* Offline */}
        {authTab === 'offline' && (
          <form onSubmit={handleAddOffline} className="flex flex-wrap items-end gap-3">
            <label className="flex min-w-[240px] flex-1 flex-col gap-1.5 text-xs">
              <span className="font-medium text-[var(--text-secondary)]">
                游戏昵称（将按标准算法生成固定离线 UUID）
              </span>
              <input
                type="text"
                required
                maxLength={32}
                placeholder="输入你的玩家名，如 Steve"
                value={offlineName}
                onChange={(e) => setOfflineName(e.target.value)}
                className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2.5 text-sm outline-none focus:border-[var(--accent)]"
              />
            </label>
            <button
              type="submit"
              disabled={busy || !offlineName.trim()}
              className="btn-accent rounded-xl px-5 py-2.5 text-xs font-semibold"
            >
              添加离线账号
            </button>
          </form>
        )}

        {/* Yggdrasil / authlib-injector */}
        {authTab === 'yggdrasil' && (
          <div className="flex flex-col gap-4">
            <div className="flex flex-wrap items-end gap-2">
              <label className="flex min-w-[260px] flex-1 flex-col gap-1.5 text-xs">
                <span className="font-medium text-[var(--text-secondary)]">
                  认证服务器地址（支持 ALI 自动发现，如 LittleSkin / Blessing Skin）
                </span>
                <input
                  type="text"
                  value={yggUrl}
                  onChange={(e) => {
                    setYggUrl(e.target.value);
                    setYggDiscovery(null);
                  }}
                  className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 text-xs outline-none focus:border-[var(--accent)]"
                />
              </label>
              <button
                type="button"
                disabled={busy}
                onClick={handleDiscoverYgg}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium transition hover:border-[var(--accent)]"
              >
                检测服务器
              </button>
            </div>

            {yggDiscovery && (
              <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-3.5 py-2 text-xs text-emerald-300">
                已连接：{yggDiscovery.serverName}（{yggDiscovery.apiRoot}）
              </div>
            )}

            <form onSubmit={handleYggLogin} className="grid grid-cols-1 gap-3 md:grid-cols-3">
              <input
                type="text"
                required
                placeholder="邮箱或用户名"
                value={yggEmail}
                onChange={(e) => setYggEmail(e.target.value)}
                className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 text-xs outline-none focus:border-[var(--accent)]"
              />
              <input
                type="password"
                required
                placeholder="密码"
                value={yggPass}
                onChange={(e) => setYggPass(e.target.value)}
                className="selectable rounded-xl border border-[var(--border-subtle)] bg-black/15 px-3.5 py-2 text-xs outline-none focus:border-[var(--accent)]"
              />
              <button
                type="submit"
                disabled={busy}
                className="btn-accent flex items-center justify-center gap-2 rounded-xl px-4 py-2 text-xs font-semibold"
              >
                {busy && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                <span>登录外置账号</span>
              </button>
            </form>

            {yggPendingAuth && yggDiscovery && (
              <div className="rounded-xl border border-[var(--accent)] bg-[var(--accent-soft)] p-3.5">
                <div className="mb-2 text-xs font-semibold">请选择要使用的游戏角色：</div>
                <div className="flex flex-wrap gap-2">
                  {yggPendingAuth.availableProfiles.map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => finalizeYggProfile(yggDiscovery, yggPendingAuth, p)}
                      className="rounded-xl border border-[var(--border-subtle)] bg-black/25 px-3.5 py-2 text-xs font-semibold hover:border-[var(--accent)]"
                    >
                      {p.name}
                    </button>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}
      </section>
        </div>
      </div>
    </div>
  );
}

import {
  DownloadCloud,
  Layers,
  Palette,
  Play,
  Radio,
  Settings,
  UserCircle2,
} from 'lucide-react';
import { useAppStore } from '../store/appStore';
import type { NavTab } from '../types/launcher';

const NAV_ITEMS: { id: NavTab; label: string; icon: typeof Play }[] = [
  { id: 'home', label: '启动游戏', icon: Play },
  { id: 'instances', label: '版本管理', icon: Layers },
  { id: 'download', label: '版本下载', icon: DownloadCloud },
  { id: 'multiplayer', label: '多人联机', icon: Radio },
  { id: 'accounts', label: '账号管理', icon: UserCircle2 },
  { id: 'theme', label: '个性主题', icon: Palette },
  { id: 'settings', label: '全局设置', icon: Settings },
];

export function Sidebar() {
  const { activeTab, setActiveTab, config, runningGames, isMultiplayerActive } = useAppStore();
  const activeAccount = config.accounts.find((a) => a.id === config.activeAccountId);

  const kindLabel = (kind?: string) => {
    if (kind === 'official') return '微软正版';
    if (kind === 'yggdrasil') return '外置登录';
    return '离线账号';
  };

  return (
    <aside className="glass-panel flex w-56 shrink-0 flex-col justify-between border-y-0 border-l-0 p-3">
      <nav className="flex flex-col gap-1.5">
        {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
          const active = activeTab === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => setActiveTab(id)}
              className={`flex items-center gap-3 rounded-xl px-3.5 py-2.5 text-left text-sm font-medium transition ${
                active
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)] shadow-sm'
                  : 'text-[var(--text-secondary)] hover:bg-white/5 hover:text-[var(--text-primary)]'
              }`}
            >
              <Icon className="h-4 w-4 shrink-0" />
              <span className="flex-1">{label}</span>
              {id === 'home' && runningGames.length > 0 && (
                <span className="rounded-full bg-emerald-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-400">
                  运行中
                </span>
              )}
              {id === 'multiplayer' && isMultiplayerActive && (
                <span className="flex items-center gap-1 rounded-full bg-emerald-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-400">
                  <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-emerald-400" />
                  联机中
                </span>
              )}
            </button>
          );
        })}
      </nav>

      <button
        type="button"
        onClick={() => setActiveTab('accounts')}
        className="glass-elevated flex items-center gap-3 rounded-xl p-3 text-left transition hover:border-[var(--accent)]"
      >
        <div
          className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg text-sm font-bold text-white"
          style={{ background: 'var(--accent)' }}
        >
          {activeAccount ? activeAccount.username.slice(0, 1).toUpperCase() : '?'}
        </div>
        <div className="min-w-0 flex-1">
          <div className="truncate text-sm font-semibold">
            {activeAccount ? activeAccount.username : '未登录账号'}
          </div>
          <div className="truncate text-xs text-[var(--text-secondary)]">
            {activeAccount
              ? activeAccount.yggdrasilServerName || kindLabel(activeAccount.kind)
              : '点击添加账号'}
          </div>
        </div>
      </button>
    </aside>
  );
}

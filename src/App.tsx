import { useEffect, useRef } from 'react';
import { api, wallpaperAssetUrl } from './api/tauri';
import { ConsoleDrawer } from './components/ConsoleDrawer';
import { DownloadDrawer } from './components/DownloadDrawer';
import { Sidebar } from './components/Sidebar';
import { TitleBar } from './components/TitleBar';
import { AccountsPage } from './pages/AccountsPage';
import { DownloadPage } from './pages/DownloadPage';
import { HomePage } from './pages/HomePage';
import { InstancesPage } from './pages/InstancesPage';
import { MultiplayerPage } from './pages/MultiplayerPage';
import { SettingsPage } from './pages/SettingsPage';
import { ThemePage } from './pages/ThemePage';
import { AppProvider, useAppStore } from './store/appStore';

function LauncherShell() {
  const {
    config,
    activeTab,
    updateTheme,
    pickWallpaper,
    clearWallpaper,
    startInstallVersion,
    toasts,
    closeConfirmOpen,
    setCloseConfirmOpen,
    confirmForceCloseApp,
    appUpdate,
    updateModalOpen,
    setUpdateModalOpen,
    installAppUpdate,
  } = useAppStore();

  const closeDialogRef = useRef<HTMLDialogElement>(null);
  const updateDialogRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const dlg = closeDialogRef.current;
    if (!dlg) return;
    if (closeConfirmOpen && !dlg.open) {
      dlg.showModal?.();
    } else if (!closeConfirmOpen && dlg.open) {
      dlg.close?.();
    }
  }, [closeConfirmOpen]);

  useEffect(() => {
    const dlg = updateDialogRef.current;
    if (!dlg) return;
    if (updateModalOpen && !dlg.open) {
      dlg.showModal?.();
    } else if (!updateModalOpen && dlg.open) {
      dlg.close?.();
    }
  }, [updateModalOpen]);

  const wallpaperUrl = wallpaperAssetUrl(config.theme.backgroundImage);

  return (
    <div className="app-bg-layer relative flex h-full w-full flex-col overflow-hidden">
      {/* Optional custom wallpaper with blur & dim overlay */}
      {wallpaperUrl && (
        <div
          className="pointer-events-none fixed inset-0 z-0 bg-cover bg-center transition-all duration-300"
          style={{
            backgroundImage: `url("${wallpaperUrl}")`,
            filter: `blur(${config.theme.backgroundBlur}px)`,
            transform: 'scale(1.06)',
          }}
        />
      )}
      {wallpaperUrl && (
        <div
          className="pointer-events-none fixed inset-0 z-0"
          style={{ backgroundColor: `rgba(0, 0, 0, ${config.theme.backgroundDim})` }}
        />
      )}

      <TitleBar />

      <div className="relative z-10 flex min-h-0 flex-1">
        <Sidebar />
        <main
          className={
            activeTab === 'home'
              ? 'flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden'
              : 'scroller min-w-0 flex-1 overflow-y-auto px-7 py-6'
          }
        >
          <div
            key={activeTab}
            className={
              activeTab === 'home'
                ? 'page-enter flex min-h-0 flex-1 flex-col'
                : 'page-enter min-h-full'
            }
          >
            {activeTab === 'home' && <HomePage />}
            {activeTab === 'instances' && <InstancesPage />}
            {activeTab === 'download' && <DownloadPage onInstall={startInstallVersion} />}
            {activeTab === 'multiplayer' && <MultiplayerPage />}
            {activeTab === 'accounts' && <AccountsPage />}
            {activeTab === 'theme' && (
              <ThemePage
                theme={config.theme}
                onUpdateTheme={updateTheme}
                onPickWallpaper={pickWallpaper}
                onClearWallpaper={clearWallpaper}
              />
            )}
            {activeTab === 'settings' && <SettingsPage />}
          </div>
        </main>
      </div>

      <DownloadDrawer />
      <ConsoleDrawer />

      {/* Active Multiplayer Close Confirmation Modal */}
      <dialog
        ref={closeDialogRef}
        onCancel={(e) => {
          e.preventDefault();
          setCloseConfirmOpen(false);
        }}
        aria-labelledby="mp-close-confirm-title"
      >
        <div className="glass-panel rounded-2xl p-6 shadow-2xl">
          <h2 id="mp-close-confirm-title" className="text-base font-bold">
            当前正在多人联机中
          </h2>
          <p className="mt-2 text-xs leading-relaxed text-[var(--text-secondary)]">
            关闭启动器将会自动断开当前 P2P 联机房间并停止后台 Terracotta 联机服务，房内所有好友的连接将中断。确定要退出吗？
          </p>
          <div className="mt-5 flex justify-end gap-2">
            <button
              type="button"
              onClick={() => setCloseConfirmOpen(false)}
              className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium hover:border-[var(--accent)]"
            >
              保持联机
            </button>
            <button
              type="button"
              onClick={confirmForceCloseApp}
              className="rounded-xl bg-rose-500 px-4 py-2 text-xs font-semibold text-white hover:bg-rose-400"
            >
              断开联机并退出
            </button>
          </div>
        </div>
      </dialog>

      {/* App Update Release Notes Modal */}
      <dialog
        ref={updateDialogRef}
        onCancel={(e) => {
          e.preventDefault();
          setUpdateModalOpen(false);
        }}
        aria-labelledby="app-update-modal-title"
      >
        {appUpdate && (
          <div className="glass-panel rounded-2xl p-6 shadow-2xl">
            <div className="flex items-start justify-between gap-3">
              <div>
                <h2 id="app-update-modal-title" className="text-base font-bold">
                  发现新版本 v{appUpdate.latestVersion}
                </h2>
                <p className="mt-1 text-xs text-[var(--text-secondary)]">
                  当前版本 v{appUpdate.currentVersion}
                  {appUpdate.releaseName ? ` · ${appUpdate.releaseName}` : ''}
                </p>
              </div>
              <button
                type="button"
                aria-label="关闭更新弹窗"
                onClick={() => setUpdateModalOpen(false)}
                className="rounded-lg p-1 text-[var(--text-secondary)] hover:bg-white/10"
              >
                ×
              </button>
            </div>

            <div className="scroller mt-4 max-h-60 overflow-y-auto whitespace-pre-wrap rounded-xl border border-[var(--border-subtle)] bg-black/20 p-3.5 text-xs leading-relaxed text-[var(--text-secondary)]">
              {appUpdate.releaseNotes.trim() || '本次发布包含功能优化与问题修复。'}
            </div>

            <div className="mt-5 flex flex-wrap justify-end gap-2">
              <button
                type="button"
                onClick={() => setUpdateModalOpen(false)}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium hover:border-[var(--accent)]"
              >
                稍后再说
              </button>
              <button
                type="button"
                onClick={() => api.openExternalUrl(appUpdate.releaseUrl)}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-medium hover:border-[var(--accent)]"
              >
                打开 Release 页面
              </button>
              {appUpdate.downloadUrl && appUpdate.assetName && (
                <button
                  type="button"
                  onClick={installAppUpdate}
                  className="btn-accent rounded-xl px-4 py-2 text-xs font-semibold"
                >
                  下载并运行安装程序
                </button>
              )}
            </div>
          </div>
        )}
      </dialog>

      {/* Toast Stack */}
      <div className="pointer-events-none fixed bottom-5 right-5 z-50 flex flex-col gap-2">
        {toasts.map((t) => (
          <div
            key={t.id}
            className={`glass-panel toast-enter rounded-xl px-4 py-2.5 text-xs font-medium shadow-xl ${
              t.kind === 'error'
                ? 'border-rose-500/50 text-rose-300'
                : t.kind === 'success'
                  ? 'border-emerald-500/50 text-emerald-300'
                  : 'border-[var(--accent)]/40 text-[var(--text-primary)]'
            }`}
          >
            {t.message}
          </div>
        ))}
      </div>
    </div>
  );
}

export default function App() {
  return (
    <AppProvider>
      <LauncherShell />
    </AppProvider>
  );
}

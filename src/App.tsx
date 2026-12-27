import { wallpaperAssetUrl } from './api/tauri';
import { ConsoleDrawer } from './components/ConsoleDrawer';
import { DownloadDrawer } from './components/DownloadDrawer';
import { Sidebar } from './components/Sidebar';
import { TitleBar } from './components/TitleBar';
import { AccountsPage } from './pages/AccountsPage';
import { DownloadPage } from './pages/DownloadPage';
import { HomePage } from './pages/HomePage';
import { InstancesPage } from './pages/InstancesPage';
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
  } = useAppStore();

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
        <main className="scroller min-w-0 flex-1 overflow-y-auto px-7 py-6">
          {activeTab === 'home' && <HomePage />}
          {activeTab === 'instances' && <InstancesPage />}
          {activeTab === 'download' && <DownloadPage onInstall={startInstallVersion} />}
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
        </main>
      </div>

      <DownloadDrawer />
      <ConsoleDrawer />

      {/* Toast Stack */}
      <div className="pointer-events-none fixed bottom-5 right-5 z-50 flex flex-col gap-2">
        {toasts.map((t) => (
          <div
            key={t.id}
            className={`glass-panel rounded-xl px-4 py-2.5 text-xs font-medium shadow-xl ${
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

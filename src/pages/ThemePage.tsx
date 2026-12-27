import { ImagePlus, Monitor, Moon, Sun, Trash2 } from 'lucide-react';
import { ACCENT_SWATCHES, THEME_PRESETS } from '../styles/themeEngine';
import type { ThemeConfig, ThemeMode } from '../types/launcher';

export interface ThemePageProps {
  theme: ThemeConfig;
  onUpdateTheme: (patch: Partial<ThemeConfig>) => void | Promise<void>;
  onPickWallpaper: () => void | Promise<void>;
  onClearWallpaper: () => void | Promise<void>;
}

const MODE_OPTIONS: { id: ThemeMode; label: string; icon: typeof Moon }[] = [
  { id: 'dark', label: '深色模式', icon: Moon },
  { id: 'light', label: '浅色模式', icon: Sun },
  { id: 'system', label: '跟随系统', icon: Monitor },
];

export function ThemePage({
  theme,
  onUpdateTheme,
  onPickWallpaper,
  onClearWallpaper,
}: ThemePageProps) {
  return (
    <div className="flex flex-col gap-6 pb-8">
      <div>
        <h1 className="text-2xl font-bold tracking-tight">个性主题工作台</h1>
        <p className="mt-1 text-sm text-[var(--text-secondary)]">
          所有外观设置均实时生效并自动持久化，支持自定义背景壁纸与毛玻璃质感调节。
        </p>
      </div>

      {/* 4 Curated Presets */}
      <section className="glass-card rounded-2xl p-5">
        <h2 className="mb-3 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
          精选主题预设
        </h2>
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
          {THEME_PRESETS.map((preset) => {
            const active = theme.presetId === preset.id;
            return (
              <button
                key={preset.id}
                type="button"
                onClick={() =>
                  onUpdateTheme({
                    presetId: preset.id,
                    mode: preset.mode,
                    accentColor: preset.accentColor,
                    surfaceAlpha: preset.surfaceAlpha,
                    backgroundDim: preset.backgroundDim,
                  })
                }
                className={`group flex flex-col overflow-hidden rounded-xl border text-left transition ${
                  active
                    ? 'border-[var(--accent)] ring-2 ring-[var(--accent-soft)]'
                    : 'border-[var(--border-subtle)] hover:border-[var(--accent)]/60'
                }`}
              >
                <div
                  className="h-16 w-full"
                  style={{ background: preset.previewGradient }}
                />
                <div className="p-3">
                  <div className="flex items-center justify-between">
                    <span className="text-sm font-semibold">{preset.name}</span>
                    <span
                      className="h-3 w-3 rounded-full"
                      style={{ background: preset.accentColor }}
                    />
                  </div>
                  <p className="mt-1 text-xs text-[var(--text-secondary)]">
                    {preset.description}
                  </p>
                </div>
              </button>
            );
          })}
        </div>
      </section>

      {/* Mode & Accent Color */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
        <section className="glass-card rounded-2xl p-5">
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
            外观模式
          </h2>
          <div className="grid grid-cols-3 gap-2">
            {MODE_OPTIONS.map(({ id, label, icon: Icon }) => {
              const active = theme.mode === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => onUpdateTheme({ mode: id, presetId: 'custom' })}
                  className={`flex flex-col items-center gap-1.5 rounded-xl border px-3 py-3 text-xs font-medium transition ${
                    active
                      ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                      : 'border-[var(--border-subtle)] text-[var(--text-secondary)] hover:bg-white/5'
                  }`}
                >
                  <Icon className="h-4 w-4" />
                  <span>{label}</span>
                </button>
              );
            })}
          </div>
        </section>

        <section className="glass-card rounded-2xl p-5">
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
            主题强调色
          </h2>
          <div className="flex flex-wrap items-center gap-2.5">
            {ACCENT_SWATCHES.map((hex) => (
              <button
                key={hex}
                type="button"
                aria-label={`选择颜色 ${hex}`}
                onClick={() => onUpdateTheme({ accentColor: hex, presetId: 'custom' })}
                className={`h-8 w-8 rounded-full border-2 transition ${
                  theme.accentColor.toLowerCase() === hex
                    ? 'scale-110 border-white shadow-md'
                    : 'border-transparent hover:scale-105'
                }`}
                style={{ background: hex }}
              />
            ))}
            <label className="ml-auto flex items-center gap-2 rounded-lg border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs">
              <span className="text-[var(--text-secondary)]">自定义</span>
              <input
                type="color"
                aria-label="自定义主题色"
                value={theme.accentColor}
                onChange={(e) =>
                  onUpdateTheme({ accentColor: e.target.value, presetId: 'custom' })
                }
                className="h-5 w-7 cursor-pointer border-0 bg-transparent p-0"
              />
              <span className="font-mono text-[11px]">{theme.accentColor}</span>
            </label>
          </div>
        </section>
      </div>

      {/* Custom Wallpaper & Glass Sliders */}
      <section className="glass-card rounded-2xl p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
              自定义背景壁纸与毛玻璃
            </h2>
            <p className="mt-1 text-xs text-[var(--text-secondary)]">
              {theme.backgroundImage
                ? `当前壁纸：${theme.backgroundImage}`
                : '未设置自定义壁纸，当前使用主题渐变背景'}
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onPickWallpaper}
              className="btn-accent flex items-center gap-2 rounded-xl px-4 py-2 text-xs font-semibold"
            >
              <ImagePlus className="h-4 w-4" />
              <span>选择本地图片</span>
            </button>
            {theme.backgroundImage && (
              <button
                type="button"
                onClick={onClearWallpaper}
                className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 py-2 text-xs font-medium text-[var(--text-secondary)] transition hover:border-rose-500/60 hover:text-rose-400"
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>清除壁纸</span>
              </button>
            )}
          </div>
        </div>

        <div className="mt-5 grid grid-cols-1 gap-5 md:grid-cols-3">
          <label className="flex flex-col gap-2 text-xs">
            <div className="flex justify-between">
              <span className="font-medium">背景模糊度</span>
              <span className="font-mono text-[var(--text-secondary)]">
                {theme.backgroundBlur} px
              </span>
            </div>
            <input
              type="range"
              aria-label="背景模糊度"
              min={0}
              max={24}
              step={1}
              value={theme.backgroundBlur}
              onChange={(e) => onUpdateTheme({ backgroundBlur: Number(e.target.value) })}
            />
          </label>

          <label className="flex flex-col gap-2 text-xs">
            <div className="flex justify-between">
              <span className="font-medium">背景暗化遮罩</span>
              <span className="font-mono text-[var(--text-secondary)]">
                {Math.round(theme.backgroundDim * 100)}%
              </span>
            </div>
            <input
              type="range"
              aria-label="背景暗化遮罩"
              min={0}
              max={85}
              step={1}
              value={Math.round(theme.backgroundDim * 100)}
              onChange={(e) =>
                onUpdateTheme({ backgroundDim: Number(e.target.value) / 100 })
              }
            />
          </label>

          <label className="flex flex-col gap-2 text-xs">
            <div className="flex justify-between">
              <span className="font-medium">卡片不透明度</span>
              <span className="font-mono text-[var(--text-secondary)]">
                {Math.round(theme.surfaceAlpha * 100)}%
              </span>
            </div>
            <input
              type="range"
              aria-label="卡片不透明度"
              min={30}
              max={98}
              step={1}
              value={Math.round(theme.surfaceAlpha * 100)}
              onChange={(e) =>
                onUpdateTheme({ surfaceAlpha: Number(e.target.value) / 100 })
              }
            />
          </label>
        </div>
      </section>
    </div>
  );
}

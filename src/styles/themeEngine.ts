import type { ThemeConfig, ThemeMode } from '../types/launcher';

export interface ThemePreset {
  id: string;
  name: string;
  description: string;
  mode: ThemeMode;
  accentColor: string;
  previewGradient: string;
  surfaceAlpha: number;
  backgroundDim: number;
}

export const THEME_PRESETS: ThemePreset[] = [
  {
    id: 'midnight',
    name: '深邃暗夜',
    description: '冷静深蓝夜空与清爽天蓝高光',
    mode: 'dark',
    accentColor: '#38bdf8',
    previewGradient: 'linear-gradient(135deg, #0b1120 0%, #1e3a5f 55%, #38bdf8 100%)',
    surfaceAlpha: 0.78,
    backgroundDim: 0.55,
  },
  {
    id: 'daylight',
    name: '晨光浅白',
    description: '通透明亮的浅色毛玻璃工作台',
    mode: 'light',
    accentColor: '#2563eb',
    previewGradient: 'linear-gradient(135deg, #f8fafc 0%, #dbeafe 55%, #2563eb 100%)',
    surfaceAlpha: 0.84,
    backgroundDim: 0.2,
  },
  {
    id: 'aurora',
    name: '极光翠绿',
    description: '经典的翡翠方块色调与深林暗影',
    mode: 'dark',
    accentColor: '#10b981',
    previewGradient: 'linear-gradient(135deg, #052e2b 0%, #065f46 55%, #10b981 100%)',
    surfaceAlpha: 0.76,
    backgroundDim: 0.58,
  },
  {
    id: 'sunset',
    name: '落日余晖',
    description: '温暖琥珀橙光与深暮紫背景',
    mode: 'dark',
    accentColor: '#f97316',
    previewGradient: 'linear-gradient(135deg, #1f1024 0%, #7c2d12 55%, #f97316 100%)',
    surfaceAlpha: 0.76,
    backgroundDim: 0.56,
  },
];

export const ACCENT_SWATCHES = [
  '#38bdf8',
  '#2563eb',
  '#10b981',
  '#22c55e',
  '#f97316',
  '#f43f5e',
  '#a855f7',
  '#eab308',
];

function hexToRgbTriplet(hex: string): string {
  const clean = hex.replace('#', '').trim();
  const full =
    clean.length === 3
      ? clean
          .split('')
          .map((c) => c + c)
          .join('')
      : clean;
  if (!/^[0-9a-fA-F]{6}$/.test(full)) {
    return '56, 189, 248';
  }
  const r = parseInt(full.slice(0, 2), 16);
  const g = parseInt(full.slice(2, 4), 16);
  const b = parseInt(full.slice(4, 6), 16);
  return `${r}, ${g}, ${b}`;
}

export function resolveEffectiveMode(mode: ThemeMode): 'dark' | 'light' {
  if (mode === 'system') {
    if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
      return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
    }
    return 'dark';
  }
  return mode;
}

export function applyThemeToDocument(theme: ThemeConfig): void {
  const root = document.documentElement;
  const effectiveMode = resolveEffectiveMode(theme.mode);
  root.setAttribute('data-theme', effectiveMode);
  root.style.colorScheme = effectiveMode;

  const rgb = hexToRgbTriplet(theme.accentColor);
  root.style.setProperty('--accent', theme.accentColor);
  root.style.setProperty('--accent-rgb', rgb);
  root.style.setProperty('--accent-soft', `rgba(${rgb}, 0.18)`);
  root.style.setProperty('--bg-blur', `${theme.backgroundBlur}px`);
  root.style.setProperty('--bg-dim', String(theme.backgroundDim));
  root.style.setProperty('--surface-alpha', String(theme.surfaceAlpha));
}

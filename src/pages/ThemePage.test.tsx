import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { applyThemeToDocument, THEME_PRESETS } from '../styles/themeEngine';
import { ThemePage } from './ThemePage';
import type { ThemeConfig } from '../types/launcher';

describe('Theme engine & ThemePage', () => {
  it('applyThemeToDocument sets CSS custom properties and data-theme mode', () => {
    const cfg: ThemeConfig = {
      presetId: 'aurora',
      mode: 'dark',
      accentColor: '#e11d48',
      backgroundImage: null,
      backgroundBlur: 14,
      backgroundDim: 0.6,
      surfaceAlpha: 0.82,
    };

    applyThemeToDocument(cfg);

    const root = document.documentElement;
    expect(root.getAttribute('data-theme')).toBe('dark');
    expect(root.style.getPropertyValue('--accent')).toBe('#e11d48');
    expect(root.style.getPropertyValue('--bg-blur')).toBe('14px');
    expect(root.style.getPropertyValue('--bg-dim')).toBe('0.6');
    expect(root.style.getPropertyValue('--surface-alpha')).toBe('0.82');
    expect(THEME_PRESETS).toHaveLength(4);
  });

  it('ThemePage applies preset and updates blur slider', () => {
    const onUpdateTheme = vi.fn();
    const onPickWallpaper = vi.fn();
    const onClearWallpaper = vi.fn();

    render(
      <ThemePage
        theme={{
          presetId: 'midnight',
          mode: 'dark',
          accentColor: '#38bdf8',
          backgroundImage: null,
          backgroundBlur: 12,
          backgroundDim: 0.55,
          surfaceAlpha: 0.78,
        }}
        onUpdateTheme={onUpdateTheme}
        onPickWallpaper={onPickWallpaper}
        onClearWallpaper={onClearWallpaper}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: /落日余晖/i }));
    expect(onUpdateTheme).toHaveBeenCalledWith(
      expect.objectContaining({
        presetId: 'sunset',
        accentColor: '#f97316',
      }),
    );

    const blurSlider = screen.getByLabelText(/背景模糊度/i);
    fireEvent.change(blurSlider, { target: { value: '18' } });
    expect(onUpdateTheme).toHaveBeenCalledWith(
      expect.objectContaining({ backgroundBlur: 18 }),
    );
  });
});

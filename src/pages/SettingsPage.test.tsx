import { fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import type { AppConfig } from '../types/launcher';
import { SettingsPage } from './SettingsPage';

vi.mock('../api/tauri', () => ({
  api: {
    hasCurseforgeApiKey: vi.fn().mockResolvedValue(false),
    setCurseforgeApiKey: vi.fn().mockResolvedValue(true),
    pickDirectory: vi.fn(),
    pickJavaExecutable: vi.fn(),
    probeJavaPath: vi.fn(),
    openPathInExplorer: vi.fn(),
    openExternalUrl: vi.fn(),
  },
  formatError: (e: unknown) => String(e),
  isTauriRuntime: () => false,
}));

const initialConfig: AppConfig = {
  minecraftDir: 'C:\\mc',
  versionIsolation: true,
  selectedVersion: null,
  activeAccountId: null,
  accounts: [],
  download: { source: 'bmclapi', concurrency: 32, maxRetries: 3 },
  java: { autoSelect: true, customJavaPath: null, extraJavaPaths: [] },
  memory: { autoAllocate: true, minMb: 1024, maxMb: 4096, extraJvmArgs: '' },
  microsoft: {
    clientId: '',
    oauthMode: 'deviceCode',
    redirectUri: 'http://127.0.0.1:25566/callback',
  },
  postLaunch: 'keepOpen',
  theme: {
    presetId: 'midnight',
    mode: 'dark',
    accentColor: '#38bdf8',
    backgroundImage: null,
    backgroundBlur: 12,
    backgroundDim: 0.55,
    surfaceAlpha: 0.78,
  },
  launch: {
    windowWidth: null,
    windowHeight: null,
    fullscreen: false,
    serverAddress: null,
    customWindowTitle: null,
    preferDedicatedGpu: false,
    customEnv: {},
  },
  instanceOverrides: {},
};

let latestConfig: AppConfig = initialConfig;

vi.mock('../store/appStore', () => ({
  useAppStore: () => {
    const [cfg, setCfg] = useState<AppConfig>(initialConfig);
    return {
      config: cfg,
      updateConfig: async (next: AppConfig) => {
        latestConfig = next;
        setCfg(next);
      },
      hostMemory: { totalMb: 16384, availableMb: 10240, recommendedMaxMb: 4096 },
      javas: [],
      scanningJava: false,
      refreshJavas: vi.fn(),
      refreshLocalVersions: vi.fn(),
      pushToast: vi.fn(),
    };
  },
}));

describe('SettingsPage customEnv textarea editing', () => {
  it('preserves partial lines and trailing newlines while typing before blur', () => {
    render(<SettingsPage />);
    const textarea = screen.getByPlaceholderText(/MESA_GL_VERSION_OVERRIDE/i) as HTMLTextAreaElement;

    fireEvent.change(textarea, { target: { value: 'FOO' } });
    expect(textarea.value).toBe('FOO');

    fireEvent.change(textarea, { target: { value: 'FOO=1\nBAR' } });
    expect(textarea.value).toBe('FOO=1\nBAR');

    fireEvent.change(textarea, { target: { value: 'FOO=1\nBAR=2' } });
    fireEvent.blur(textarea);
    expect(latestConfig.launch.customEnv).toEqual({ FOO: '1', BAR: '2' });
  });
});

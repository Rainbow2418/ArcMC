import { fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import type { AppConfig } from '../types/launcher';
import { SettingsPage } from './SettingsPage';

const mockBenchmarkSources = vi.fn().mockResolvedValue([
  { id: 'bmclapi', label: 'BMCLAPI 国内镜像', ok: true, latencyMs: 42, error: null },
  { id: 'official', label: 'Mojang 官方源', ok: true, latencyMs: 350, error: null },
  { id: 'github', label: 'GitHub Releases API', ok: false, latencyMs: null, error: 'timeout' },
]);

vi.mock('../api/tauri', () => ({
  api: {
    hasCurseforgeApiKey: vi.fn().mockResolvedValue(false),
    setCurseforgeApiKey: vi.fn().mockResolvedValue(true),
    benchmarkDownloadSources: () => mockBenchmarkSources(),
    getSystemProxyStatus: vi.fn().mockResolvedValue({ enabled: true, server: '127.0.0.1:7897' }),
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
  java: { autoSelect: true, autoDownload: true, customJavaPath: null, extraJavaPaths: [] },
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
const mockStartDownloadJava = vi.fn();
const mockCheckAppUpdate = vi.fn();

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
      startDownloadJava: mockStartDownloadJava,
      appUpdate: null,
      checkingUpdate: false,
      checkAppUpdate: mockCheckAppUpdate,
      setUpdateModalOpen: vi.fn(),
      pushToast: vi.fn(),
    };
  },
}));

describe('SettingsPage customEnv textarea editing', () => {
  it('preserves partial lines and trailing newlines while typing before blur', () => {
    render(<SettingsPage />);
    fireEvent.click(screen.getByRole('button', { name: /窗口与启动/i }));
    const textarea = screen.getByPlaceholderText(/MESA_GL_VERSION_OVERRIDE/i) as HTMLTextAreaElement;

    fireEvent.change(textarea, { target: { value: 'FOO' } });
    expect(textarea.value).toBe('FOO');

    fireEvent.change(textarea, { target: { value: 'FOO=1\nBAR' } });
    expect(textarea.value).toBe('FOO=1\nBAR');

    fireEvent.change(textarea, { target: { value: 'FOO=1\nBAR=2' } });
    fireEvent.blur(textarea);
    expect(latestConfig.launch.customEnv).toEqual({ FOO: '1', BAR: '2' });
  });

  it('adjusts min and max heap memory on a unified dual-thumb slider without crossing', () => {
    render(<SettingsPage />);
    fireEvent.click(screen.getByRole('button', { name: /Java 与内存/i }));

    // Disable autoAllocate to reveal the dual-thumb memory slider
    const autoCheckbox = screen.getByLabelText(/自动分配内存/i);
    fireEvent.click(autoCheckbox);

    const minSlider = screen.getByLabelText('最小堆内存 (-Xms)') as HTMLInputElement;
    const maxSlider = screen.getByLabelText('最大堆内存 (-Xmx)') as HTMLInputElement;

    // Dragging min beyond max (4096) clamps to max
    fireEvent.change(minSlider, { target: { value: '6144' } });
    expect(latestConfig.memory.minMb).toBe(4096);
    expect(latestConfig.memory.maxMb).toBe(4096);

    // Dragging min to 2048 works normally
    fireEvent.change(minSlider, { target: { value: '2048' } });
    expect(latestConfig.memory.minMb).toBe(2048);

    // Dragging max below min (2048) clamps to min
    fireEvent.change(maxSlider, { target: { value: '1024' } });
    expect(latestConfig.memory.maxMb).toBe(2048);

    // Dragging max up to 6144 works normally
    fireEvent.change(maxSlider, { target: { value: '6144' } });
    expect(latestConfig.memory.maxMb).toBe(6144);
    expect(latestConfig.memory.minMb).toBe(2048);
  });

  it('triggers one-click Java runtime download and toggles autoDownload setting', () => {
    render(<SettingsPage />);
    fireEvent.click(screen.getByRole('button', { name: /Java 与内存/i }));

    fireEvent.click(screen.getByRole('button', { name: /下载 Java 21/i }));
    expect(mockStartDownloadJava).toHaveBeenCalledWith(21);

    const autoDlCheckbox = screen.getByLabelText(/缺少兼容 Java 时启动自动下载/i);
    fireEvent.click(autoDlCheckbox);
    expect(latestConfig.java.autoDownload).toBe(false);
  });

  it('triggers manual GitHub update check from About section', () => {
    mockCheckAppUpdate.mockClear();
    render(<SettingsPage />);
    fireEvent.click(screen.getByRole('button', { name: /检查更新/i }));
    expect(mockCheckAppUpdate).toHaveBeenCalledWith(true);
  });

  it('benchmarks download sources and toggles update mirror in Network tab', async () => {
    mockBenchmarkSources.mockClear();
    render(<SettingsPage />);
    fireEvent.click(screen.getByRole('button', { name: /网络与密钥/i }));

    fireEvent.click(screen.getByRole('button', { name: /测试下载源延迟/i }));
    expect(await screen.findByText('42 ms')).toBeInTheDocument();
    expect(mockBenchmarkSources).toHaveBeenCalledTimes(1);

    const mirrorToggle = screen.getByLabelText(/应用更新国内加速代理/i);
    fireEvent.click(mirrorToggle);
    expect(latestConfig.download.useUpdateMirror).toBe(true);

    fireEvent.click(screen.getByRole('button', { name: /手动指定代理/i }));
    expect(latestConfig.download.proxyMode).toBe('manual');
  });
});

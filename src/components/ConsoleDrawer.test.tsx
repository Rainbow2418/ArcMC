import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { ConsoleDrawer } from './ConsoleDrawer';

const mockSetActiveTab = vi.fn();
const mockSetConsoleOpen = vi.fn();
const mockOpenPath = vi.fn();
const mockOpenContentManager = vi.fn();
const mockAnalyzeLatest = vi.fn();

vi.mock('../api/tauri', () => ({
  api: {
    openPathInExplorer: (...args: unknown[]) => mockOpenPath(...args),
  },
  formatError: (e: unknown) => String(e),
}));

vi.mock('../store/appStore', () => ({
  useAppStore: () => ({
    config: { selectedVersion: '1.21.4-Fabric' },
    consoleDrawerOpen: true,
    setConsoleDrawerOpen: mockSetConsoleOpen,
    setActiveTab: mockSetActiveTab,
    openContentManager: mockOpenContentManager,
    analyzeLatestCrash: mockAnalyzeLatest,
    gameLogs: [
      {
        instanceId: 'inst-1',
        stream: 'stderr',
        line: 'java.lang.OutOfMemoryError: Java heap space',
        timestamp: '18:00:00',
      },
    ],
    runningGames: [],
    lastExit: {
      instanceId: 'inst-1',
      exitCode: 1,
      crashed: true,
      crashReport: {
        category: 'oom',
        title: '游戏内存不足（OutOfMemoryError）',
        summary: '当前分配的最大内存为 2048 MB，已耗尽。',
        suggestions: ['在全局设置中提高最大内存至 4096 MB'],
        evidence: ['java.lang.OutOfMemoryError: Java heap space'],
        reportPath: 'C:\\mc\\crash-reports\\crash-1.txt',
        quickAction: 'open_settings_memory',
      },
    },
    clearGameLogs: vi.fn(),
    killRunningGame: vi.fn(),
    pushToast: vi.fn(),
  }),
}));

describe('ConsoleDrawer crash analysis card', () => {
  it('renders smart crash diagnosis details and triggers quick action navigation', () => {
    mockSetActiveTab.mockClear();
    mockSetConsoleOpen.mockClear();

    render(<ConsoleDrawer />);

    expect(screen.getByText(/游戏内存不足（OutOfMemoryError）/)).toBeInTheDocument();
    expect(screen.getByText(/在全局设置中提高最大内存至 4096 MB/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /打开崩溃报告/i })).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /前往调整内存/i }));
    expect(mockSetActiveTab).toHaveBeenCalledWith('settings');
    expect(mockSetConsoleOpen).toHaveBeenCalledWith(false);

    fireEvent.keyDown(window, { key: 'Escape' });
    expect(mockSetConsoleOpen).toHaveBeenCalledTimes(2);
    expect(mockSetConsoleOpen).toHaveBeenLastCalledWith(false);
  });
});

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { SavedServersCard } from './SavedServersCard';

const mockPing = vi.fn();
const mockSaveServer = vi.fn();
const mockDeleteServer = vi.fn();
const mockReplaceConfigLocal = vi.fn();
const mockLaunchVersion = vi.fn();
const mockPushToast = vi.fn();

const mockState = {
  config: {
    accounts: [{ id: 'acc-1', kind: 'offline', username: 'Steve', uuid: 'u1' }],
    activeAccountId: 'acc-1',
    savedServers: [
      {
        id: 'srv-1',
        name: '好友生存服',
        address: 'play.arcmc.test:25565',
        preferredVersionId: '1.21.4-Fabric',
      },
    ],
  },
  localVersions: [
    {
      id: '1.21.4-Fabric',
      mcVersion: '1.21.4',
      loaderKind: 'fabric',
      requiredJavaMajor: 21,
      hasJar: true,
    },
  ],
  replaceConfigLocal: mockReplaceConfigLocal,
  launchVersion: mockLaunchVersion,
  pushToast: mockPushToast,
};

vi.mock('../api/tauri', () => ({
  api: {
    pingMinecraftServer: (...args: unknown[]) => mockPing(...args),
    saveServer: (...args: unknown[]) => mockSaveServer(...args),
    deleteServer: (...args: unknown[]) => mockDeleteServer(...args),
  },
  formatError: (e: unknown) => String(e),
  isTauriRuntime: () => true,
}));

vi.mock('../store/appStore', () => ({
  useAppStore: () => mockState,
}));

describe('SavedServersCard', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('pings saved servers, shows online status, and joins with preferred version', async () => {
    mockPing.mockResolvedValue({
      address: 'play.arcmc.test:25565',
      online: true,
      latencyMs: 24,
      playersOnline: 8,
      playersMax: 50,
      versionName: 'Paper 1.21.4',
      motd: 'Welcome to ArcMC',
      favicon: null,
      error: null,
    });

    render(<SavedServersCard selectedVersionId="1.21.4-Fabric" />);

    expect(await screen.findByText(/在线 · 8\/50 · 24 ms/)).toBeInTheDocument();
    expect(screen.getByText('Welcome to ArcMC')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /一键进服/i }));
    expect(mockLaunchVersion).toHaveBeenCalledWith('1.21.4-Fabric', 'play.arcmc.test:25565');
  });

  it('adds and deletes a saved server', async () => {
    mockPing.mockResolvedValue({
      address: 'play.arcmc.test:25565',
      online: false,
      motd: '',
      error: 'timeout',
    });
    mockSaveServer.mockResolvedValue({
      ...mockState.config,
      savedServers: [
        ...mockState.config.savedServers,
        { id: 'srv-2', name: '小游戏服', address: 'mc.hypixel.net', preferredVersionId: null },
      ],
    });
    mockDeleteServer.mockResolvedValue({
      ...mockState.config,
      savedServers: [],
    });

    render(<SavedServersCard selectedVersionId="1.21.4-Fabric" />);

    fireEvent.click(screen.getByRole('button', { name: /添加服务器/i }));
    fireEvent.change(screen.getByLabelText(/服务器名称/i), { target: { value: '小游戏服' } });
    fireEvent.change(screen.getByLabelText(/服务器地址/i), {
      target: { value: 'mc.hypixel.net' },
    });
    fireEvent.click(screen.getByRole('button', { name: /^保存$/i }));

    await waitFor(() => {
      expect(mockSaveServer).toHaveBeenCalledWith({
        id: '',
        name: '小游戏服',
        address: 'mc.hypixel.net',
        preferredVersionId: null,
      });
    });

    fireEvent.click(screen.getByRole('button', { name: /删除 好友生存服/i }));
    await waitFor(() => {
      expect(mockDeleteServer).toHaveBeenCalledWith('srv-1');
    });
  });
});

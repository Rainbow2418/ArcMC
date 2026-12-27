import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import type { MultiplayerStatus } from '../types/launcher';
import { MultiplayerPage } from './MultiplayerPage';

const mockDownloadCore = vi.fn();
const mockStartHost = vi.fn();
const mockJoinRoom = vi.fn();
const mockStopSession = vi.fn();
const mockGetLogs = vi.fn();
const mockLaunchVersion = vi.fn();
const mockPushToast = vi.fn();
const mockUpdateConfig = vi.fn();

vi.mock('../api/tauri', () => ({
  api: {
    downloadMultiplayerCore: (...args: unknown[]) => mockDownloadCore(...args),
    importMultiplayerCore: vi.fn(),
    pickTerracottaArchive: vi.fn().mockResolvedValue(null),
    startMultiplayerHost: (...args: unknown[]) => mockStartHost(...args),
    joinMultiplayerRoom: (...args: unknown[]) => mockJoinRoom(...args),
    stopMultiplayerSession: (...args: unknown[]) => mockStopSession(...args),
    getMultiplayerLogs: (...args: unknown[]) => mockGetLogs(...args),
  },
  formatError: (e: unknown) => String(e),
}));

let initialMpStatus: MultiplayerStatus = {
  phase: 'not_installed',
  installed: false,
  version: '0.4.2',
  roomCode: null,
  localUrl: null,
  difficulty: null,
  profiles: [],
  errorMessage: null,
  downloadProgress: null,
  publicNodeCount: 0,
};

vi.mock('../store/appStore', () => ({
  useAppStore: () => {
    const [st, setSt] = useState<MultiplayerStatus | null>(initialMpStatus);
    return {
      config: {
        selectedVersion: '1.21.4-Fabric',
        activeAccountId: 'acc1',
        accounts: [{ id: 'acc1', kind: 'offline', username: 'Steve', uuid: 'u1' }],
        multiplayerCustomNodes: [],
      },
      updateConfig: mockUpdateConfig,
      localVersions: [
        {
          id: '1.21.4-Fabric',
          mcVersion: '1.21.4',
          loaderKind: 'fabric',
          requiredJavaMajor: 21,
          hasJar: true,
        },
      ],
      launchVersion: mockLaunchVersion,
      pushToast: mockPushToast,
      multiplayerStatus: st,
      setMultiplayerStatus: setSt,
      refreshMultiplayerStatus: vi.fn().mockResolvedValue(undefined),
    };
  },
}));

describe('MultiplayerPage', () => {
  it('downloads Terracotta core and starts hosting with room code and members', async () => {
    initialMpStatus = {
      phase: 'not_installed',
      installed: false,
      version: '0.4.2',
      profiles: [],
      publicNodeCount: 0,
    };
    mockDownloadCore.mockResolvedValue({
      phase: 'waiting',
      installed: true,
      version: '0.4.2',
      profiles: [],
      publicNodeCount: 4,
    });
    mockStartHost.mockResolvedValue({
      phase: 'host_ok',
      installed: true,
      version: '0.4.2',
      roomCode: 'U/ABCD-1234-EFGH-5678',
      profiles: [
        { name: 'Steve', kind: 'host', vendor: 'MC-Launcher' },
        { name: 'Alex', kind: 'guest', vendor: 'HMCL' },
      ],
      publicNodeCount: 4,
    });

    render(<MultiplayerPage />);
    fireEvent.click(screen.getByRole('button', { name: /一键下载并安装内核/i }));

    expect(await screen.findByRole('button', { name: /开启房主模式/i })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /开启房主模式/i }));

    expect(await screen.findByText('U/ABCD-1234-EFGH-5678')).toBeInTheDocument();
    expect(screen.getByText('Steve')).toBeInTheDocument();
    expect(screen.getByText('Alex')).toBeInTheDocument();
  });

  it('joins room as guest and triggers one-click direct launch to local mapped address', async () => {
    initialMpStatus = {
      phase: 'waiting',
      installed: true,
      version: '0.4.2',
      profiles: [],
      publicNodeCount: 6,
    };
    mockJoinRoom.mockResolvedValue({
      phase: 'guest_ok',
      installed: true,
      version: '0.4.2',
      localUrl: '127.0.0.1:45565',
      difficulty: '良好（低延迟）',
      profiles: [{ name: 'Steve', kind: 'host', vendor: 'HMCL' }],
      publicNodeCount: 6,
    });

    render(<MultiplayerPage />);
    const input = screen.getByPlaceholderText(/U\/XXXX-XXXX-XXXX-XXXX/i);
    fireEvent.change(input, { target: { value: 'U/ROOM-9999' } });
    fireEvent.click(screen.getByRole('button', { name: /加入联机房间/i }));

    expect(await screen.findByText('127.0.0.1:45565')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /一键启动并直连此房间/i }));

    await waitFor(() => {
      expect(mockLaunchVersion).toHaveBeenCalledWith('1.21.4-Fabric', '127.0.0.1:45565');
    });
  });
});

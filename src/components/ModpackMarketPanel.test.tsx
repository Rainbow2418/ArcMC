import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { ModpackMarketPanel } from './ModpackMarketPanel';

const mockSearchRemote = vi.fn();
const mockListRemoteVersions = vi.fn();
const mockStartInstallRemoteModpack = vi.fn();
const mockPushToast = vi.fn();

vi.mock('../api/tauri', () => ({
  api: {
    searchRemoteContent: (...args: unknown[]) => mockSearchRemote(...args),
    listRemoteContentVersions: (...args: unknown[]) => mockListRemoteVersions(...args),
    hasCurseforgeApiKey: vi.fn().mockResolvedValue(false),
    openExternalUrl: vi.fn(),
  },
  formatError: (e: unknown) => String(e),
  isTauriRuntime: () => true,
}));

vi.mock('../store/appStore', () => ({
  useAppStore: () => ({
    pushToast: mockPushToast,
    setActiveTab: vi.fn(),
    setSettingsTab: vi.fn(),
    startInstallRemoteModpack: (...args: unknown[]) => mockStartInstallRemoteModpack(...args),
  }),
}));

describe('ModpackMarketPanel', () => {
  it('searches Modrinth modpacks and submits one-click remote install', async () => {
    mockSearchRemote.mockResolvedValue([
      {
        source: 'modrinth',
        projectId: 'FO_ID',
        slug: 'fabulously-optimized',
        title: 'Fabulously Optimized',
        zhTitle: '极速优化整合包',
        description: 'A simple Minecraft modpack focusing on performance.',
        iconUrl: null,
        author: 'robotkoer',
        downloads: 9500000,
        categories: ['optimization'],
      },
    ]);
    mockListRemoteVersions.mockResolvedValue([
      {
        source: 'modrinth',
        projectId: 'FO_ID',
        versionId: 'fo-ver-1',
        versionNumber: '6.3.0',
        name: 'FO 6.3.0',
        fileName: 'Fabulously.Optimized-6.3.0.mrpack',
        downloadUrl: 'https://cdn.modrinth.com/Fabulously.Optimized-6.3.0.mrpack',
        manualUrl: null,
        sha512: 'hash512',
        sha1: 'hash1',
        fileSize: 2500000,
        requiredDepProjectIds: [],
        gameVersions: ['1.21.4'],
        loaders: ['fabric'],
      },
    ]);
    mockStartInstallRemoteModpack.mockResolvedValue({
      versionId: '我的优化包',
      installedFiles: 42,
      failedFiles: [],
      manualFiles: [],
    });

    render(<ModpackMarketPanel />);

    expect(await screen.findByText('极速优化整合包')).toBeInTheDocument();
    expect(mockSearchRemote).toHaveBeenCalledWith(
      expect.objectContaining({
        source: 'modrinth',
        kind: 'modpack',
      }),
    );

    fireEvent.click(screen.getByRole('button', { name: /选择版本安装/i }));

    await waitFor(() => {
      expect(mockListRemoteVersions).toHaveBeenCalledWith(
        expect.objectContaining({
          source: 'modrinth',
          projectId: 'FO_ID',
          kind: 'modpack',
        }),
      );
    });

    const nameInput = await screen.findByLabelText(/新建隔离实例名称/i);
    fireEvent.change(nameInput, { target: { value: '我的优化包' } });
    fireEvent.click(screen.getByRole('button', { name: /开始下载安装/i }));

    await waitFor(() => {
      expect(mockStartInstallRemoteModpack).toHaveBeenCalledWith({
        customVersionId: '我的优化包',
        downloadUrl: 'https://cdn.modrinth.com/Fabulously.Optimized-6.3.0.mrpack',
        fileName: 'Fabulously.Optimized-6.3.0.mrpack',
        sha512: 'hash512',
        sha1: 'hash1',
        fileSize: 2500000,
      });
    });
  });
});

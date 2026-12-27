import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { InstanceContentPanel } from './InstanceContentPanel';

const mockListLocal = vi.fn();
const mockToggle = vi.fn();
const mockSearchRemote = vi.fn();
const mockListRemoteVersions = vi.fn();
const mockInstallRemote = vi.fn();
const mockCheckUpdates = vi.fn();
const mockApplyUpdate = vi.fn();
const mockGetZhDictStatus = vi.fn();
const mockRefreshZhDict = vi.fn();

vi.mock('../api/tauri', () => ({
  api: {
    listLocalContent: (...args: unknown[]) => mockListLocal(...args),
    toggleLocalContent: (...args: unknown[]) => mockToggle(...args),
    deleteLocalContent: vi.fn().mockResolvedValue(undefined),
    importLocalContentFiles: vi.fn().mockResolvedValue(1),
    pickContentFiles: vi.fn().mockResolvedValue([]),
    searchRemoteContent: (...args: unknown[]) => mockSearchRemote(...args),
    listRemoteContentVersions: (...args: unknown[]) => mockListRemoteVersions(...args),
    installRemoteContent: (...args: unknown[]) => mockInstallRemote(...args),
    checkContentUpdates: (...args: unknown[]) => mockCheckUpdates(...args),
    applyContentUpdate: (...args: unknown[]) => mockApplyUpdate(...args),
    getZhDictStatus: (...args: unknown[]) => mockGetZhDictStatus(...args),
    refreshZhDict: (...args: unknown[]) => mockRefreshZhDict(...args),
    hasCurseforgeApiKey: vi.fn().mockResolvedValue(false),
    openPathInExplorer: vi.fn(),
  },
  formatError: (e: unknown) => String(e),
  isTauriRuntime: () => true,
}));

const mockPushToast = vi.fn();
const mockSetActiveTab = vi.fn();

vi.mock('../store/appStore', () => ({
  useAppStore: () => ({
    pushToast: mockPushToast,
    setActiveTab: mockSetActiveTab,
  }),
}));

describe('InstanceContentPanel', () => {
  it('toggles local mods, searches/installs from Modrinth, and applies updates', async () => {
    mockGetZhDictStatus.mockResolvedValue({
      entryCount: 32000,
      source: 'community',
      updatedAt: 1798360000,
      syncing: false,
    });
    mockRefreshZhDict.mockResolvedValue({
      entryCount: 32100,
      source: 'community',
      updatedAt: 1798360100,
      syncing: false,
    });
    mockListLocal.mockResolvedValue([
      {
        fileName: 'sodium-0.6.5.jar',
        displayName: 'Sodium',
        zhTitle: '钠',
        version: '0.6.5',
        modId: 'sodium',
        description: 'Fast renderer',
        enabled: true,
        sizeBytes: 102400,
        sha1: 'a',
        sha512: 'b',
        modifiedAt: 0,
      },
    ]);
    mockToggle.mockResolvedValue({
      fileName: 'sodium-0.6.5.jar.disabled',
      displayName: 'Sodium',
      zhTitle: '钠',
      version: '0.6.5',
      modId: 'sodium',
      description: 'Fast renderer',
      enabled: false,
      sizeBytes: 102400,
      sha1: 'a',
      sha512: 'b',
      modifiedAt: 0,
    });
    mockSearchRemote.mockResolvedValue([
      {
        source: 'modrinth',
        projectId: 'lithium-id',
        slug: 'lithium',
        title: 'Lithium',
        zhTitle: '锂',
        description: 'Game logic optimizer',
        iconUrl: null,
        author: 'jellysquid3',
        downloads: 1200000,
        categories: ['optimization'],
      },
    ]);
    mockListRemoteVersions.mockResolvedValue([
      {
        source: 'modrinth',
        projectId: 'lithium-id',
        versionId: 'v-lith-1',
        versionNumber: '0.14.0',
        name: 'Lithium 0.14.0',
        fileName: 'lithium-0.14.0.jar',
        downloadUrl: 'https://cdn.modrinth.com/lithium-0.14.0.jar',
        manualUrl: null,
        sha512: 'l512',
        sha1: 'l1',
        fileSize: 50000,
        requiredDepProjectIds: [],
      },
    ]);
    mockInstallRemote.mockResolvedValue({
      installedFileName: 'lithium-0.14.0.jar',
      installedDependencies: [],
      replacedFiles: [],
    });
    mockCheckUpdates.mockResolvedValue([
      {
        localFileName: 'sodium-0.6.5.jar',
        projectId: 'AANobbMI',
        latestVersionId: 'ver-new',
        latestVersionNumber: '0.6.6',
        latestFileName: 'sodium-0.6.6.jar',
        downloadUrl: 'https://cdn.modrinth.com/sodium-0.6.6.jar',
        sha512: 'new512',
        sha1: 'new1',
        fileSize: 105000,
      },
    ]);
    mockApplyUpdate.mockResolvedValue('sodium-0.6.6.jar');

    render(
      <InstanceContentPanel
        version={{
          id: '1.21.4-Fabric',
          mcVersion: '1.21.4',
          loaderKind: 'fabric',
          requiredJavaMajor: 21,
          hasJar: true,
        }}
        gameDir="C:\mc\versions\1.21.4-Fabric"
        onBack={vi.fn()}
      />,
    );

    expect(await screen.findByText('钠')).toBeInTheDocument();
    expect(screen.getByText('Sodium')).toBeInTheDocument();

    // Check updates and apply update
    fireEvent.click(screen.getByRole('button', { name: /检查更新/i }));
    const updateBtn = await screen.findByRole('button', { name: /更新至 0\.6\.6/i });
    fireEvent.click(updateBtn);
    await waitFor(() => {
      expect(mockApplyUpdate).toHaveBeenCalledTimes(1);
    });

    // Toggle local mod
    const toggleBtn = screen.getByRole('button', { name: /禁用/i });
    fireEvent.click(toggleBtn);
    await waitFor(() => {
      expect(mockToggle).toHaveBeenCalledWith('1.21.4-Fabric', 'mod', 'sodium-0.6.5.jar', false);
    });

    // Switch to Online Market full-width view
    fireEvent.click(screen.getByRole('button', { name: /在线市场/i }));
    expect(await screen.findByText(/中文词库 32,000 条/)).toBeInTheDocument();

    // Switch ranking pills (热度排行 / 最新模组)
    fireEvent.click(screen.getByRole('button', { name: /热度排行/i }));
    await waitFor(() => {
      expect(mockSearchRemote).toHaveBeenCalledWith(
        expect.objectContaining({
          sortBy: 'follows',
          offset: 0,
        }),
      );
    });

    fireEvent.click(screen.getByRole('button', { name: /最新模组/i }));
    await waitFor(() => {
      expect(mockSearchRemote).toHaveBeenCalledWith(
        expect.objectContaining({
          sortBy: 'newest',
          offset: 0,
        }),
      );
    });

    // Search & install from Modrinth (including Chinese query)
    const searchInput = screen.getByPlaceholderText(/支持中文\/英文搜索 Modrinth/i);
    fireEvent.change(searchInput, { target: { value: '锂' } });
    fireEvent.click(screen.getByRole('button', { name: /^搜索$/i }));
    expect(await screen.findByText('锂')).toBeInTheDocument();
    expect(screen.getByText('Lithium')).toBeInTheDocument();

    // Switch remote view density to 详细信息 and back to 大图标
    fireEvent.click(screen.getByRole('button', { name: /查看/i }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: /详细信息/i }));
    const remoteHeader = screen.getByText('名称与简介').closest('div');
    const remoteAuthorCell = screen.getByText('jellysquid3').closest('div');
    expect(remoteHeader?.className).toContain('grid-cols-[minmax(0,1fr)_110px_104px_156px]');
    expect(remoteAuthorCell?.className).toContain('grid-cols-[minmax(0,1fr)_110px_104px_156px]');
    expect(remoteHeader?.className).not.toContain('_auto]');

    fireEvent.click(screen.getByRole('button', { name: /查看/i }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: /大图标/i }));
    expect(screen.queryByText('名称与简介')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /一键安装/i }));
    await waitFor(() => {
      expect(mockInstallRemote).toHaveBeenCalledWith(
        expect.objectContaining({
          versionId: '1.21.4-Fabric',
          kind: 'mod',
          mcVersion: '1.21.4',
          loader: 'fabric',
        }),
      );
    });

    // Switch back to local view and test local 详细信息 mode
    fireEvent.click(screen.getByRole('button', { name: /已安装/i }));
    fireEvent.click(screen.getByRole('button', { name: /查看/i }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: /详细信息/i }));
    const localHeader = screen.getByText('文件与大小').closest('div');
    const localRow = screen.getByText(/sodium-0\.6\.5\.jar · /).closest('div');
    expect(localHeader?.className).toContain('grid-cols-[minmax(0,1fr)_100px_180px_96px]');
    expect(localRow?.className).toContain('grid-cols-[minmax(0,1fr)_100px_180px_96px]');
    expect(localHeader?.className).not.toContain('_auto]');
  });

  it('batch updates all detected mod updates sequentially', async () => {
    mockApplyUpdate.mockClear();
    mockGetZhDictStatus.mockResolvedValue({
      entryCount: 32000,
      source: 'community',
      updatedAt: 1798360000,
      syncing: false,
    });
    mockListLocal.mockResolvedValue([
      {
        fileName: 'sodium-0.6.5.jar',
        displayName: 'Sodium',
        zhTitle: '钠',
        version: '0.6.5',
        modId: 'sodium',
        description: 'Fast renderer',
        enabled: true,
        sizeBytes: 102400,
        sha1: 'a',
        sha512: 'b',
        modifiedAt: 0,
      },
      {
        fileName: 'lithium-0.13.0.jar',
        displayName: 'Lithium',
        zhTitle: '锂',
        version: '0.13.0',
        modId: 'lithium',
        description: 'Logic optimizer',
        enabled: true,
        sizeBytes: 80000,
        sha1: 'c',
        sha512: 'd',
        modifiedAt: 0,
      },
    ]);
    mockSearchRemote.mockResolvedValue([]);
    mockCheckUpdates.mockResolvedValue([
      {
        localFileName: 'sodium-0.6.5.jar',
        projectId: 'AANobbMI',
        latestVersionId: 'ver-sod-new',
        latestVersionNumber: '0.6.6',
        latestFileName: 'sodium-0.6.6.jar',
        downloadUrl: 'https://cdn.modrinth.com/sodium-0.6.6.jar',
        sha512: 'new512',
        sha1: 'new1',
        fileSize: 105000,
      },
      {
        localFileName: 'lithium-0.13.0.jar',
        projectId: 'gvQqBUqZ',
        latestVersionId: 'ver-lith-new',
        latestVersionNumber: '0.14.0',
        latestFileName: 'lithium-0.14.0.jar',
        downloadUrl: 'https://cdn.modrinth.com/lithium-0.14.0.jar',
        sha512: 'lith512',
        sha1: 'lith1',
        fileSize: 82000,
      },
    ]);
    mockApplyUpdate
      .mockResolvedValueOnce('sodium-0.6.6.jar')
      .mockResolvedValueOnce('lithium-0.14.0.jar');

    render(
      <InstanceContentPanel
        version={{
          id: '1.21.4-Fabric',
          mcVersion: '1.21.4',
          loaderKind: 'fabric',
          requiredJavaMajor: 21,
          hasJar: true,
        }}
        gameDir="C:\mc\versions\1.21.4-Fabric"
        onBack={vi.fn()}
      />,
    );

    expect(await screen.findByText('钠')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /检查更新/i }));

    const batchBtn = await screen.findByRole('button', { name: /一键更新全部 \(2\)/i });
    fireEvent.click(batchBtn);

    await waitFor(() => {
      expect(mockApplyUpdate).toHaveBeenCalledTimes(2);
    });
    expect(mockApplyUpdate).toHaveBeenNthCalledWith(
      1,
      expect.objectContaining({
        versionId: '1.21.4-Fabric',
        kind: 'mod',
        candidate: expect.objectContaining({ localFileName: 'sodium-0.6.5.jar' }),
      }),
    );
    expect(mockApplyUpdate).toHaveBeenNthCalledWith(
      2,
      expect.objectContaining({
        versionId: '1.21.4-Fabric',
        kind: 'mod',
        candidate: expect.objectContaining({ localFileName: 'lithium-0.13.0.jar' }),
      }),
    );
    await waitFor(() => {
      expect(screen.queryByRole('button', { name: /一键更新全部/i })).not.toBeInTheDocument();
    });
  });
});

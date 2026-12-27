import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { InstancesPage } from './InstancesPage';

const mockDelete = vi.fn().mockResolvedValue(undefined);
const mockSaveOverride = vi.fn().mockResolvedValue({
  minecraftDir: 'C:\\mc',
  versionIsolation: true,
  java: { autoSelect: true, customJavaPath: null, extraJavaPaths: [] },
  instanceOverrides: {},
});
const mockPickModpack = vi.fn().mockResolvedValue('C:\\packs\\demo.mrpack');
const mockInspectModpack = vi.fn().mockResolvedValue({
  format: 'mrpack',
  name: 'CoolPack',
  suggestedVersionId: 'CoolPack',
  version: '1.0.0',
  summary: 'A fun pack',
  mcVersion: '1.21.4',
  loader: { type: 'fabric', loaderVersion: '0.16.10' },
  fileCount: 42,
  requiresCurseforgeKey: false,
});
const mockStartImportModpack = vi.fn().mockResolvedValue({
  versionId: 'CoolPack',
  installedFiles: 42,
  failedFiles: [],
  manualFiles: [],
});

vi.mock('../api/tauri', () => ({
  api: {
    deleteLocalVersion: (...args: unknown[]) => mockDelete(...args),
    openPathInExplorer: vi.fn(),
    saveInstanceOverride: (...args: unknown[]) => mockSaveOverride(...args),
    pickModpackArchive: (...args: unknown[]) => mockPickModpack(...args),
    inspectModpack: (...args: unknown[]) => mockInspectModpack(...args),
    pickSaveMrpackPath: vi.fn().mockResolvedValue('C:\\out\\pack.mrpack'),
    exportModpack: vi.fn().mockResolvedValue({
      outputPath: 'C:\\out\\pack.mrpack',
      indexedCount: 5,
      overrideCount: 2,
    }),
    openExternalUrl: vi.fn(),
  },
  formatError: (e: unknown) => String(e),
}));

vi.mock('../store/appStore', () => ({
  useAppStore: () => ({
    config: {
      minecraftDir: 'C:\\mc',
      versionIsolation: true,
      java: { autoSelect: true, customJavaPath: null, extraJavaPaths: [] },
      instanceOverrides: {},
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
    javas: [],
    contentManagerVersionId: null,
    openContentManager: vi.fn(),
    startImportModpack: (...args: unknown[]) => mockStartImportModpack(...args),
    refreshLocalVersions: vi.fn(),
    replaceConfigLocal: vi.fn(),
    launchVersion: vi.fn(),
    setActiveTab: vi.fn(),
    pushToast: vi.fn(),
  }),
}));

describe('InstancesPage workflows', () => {
  it('requires explicit confirmation before deleting an isolated version', async () => {
    mockDelete.mockClear();
    render(<InstancesPage />);

    fireEvent.click(screen.getByRole('button', { name: /删除/i }));
    expect(mockDelete).not.toHaveBeenCalled();
    expect(await screen.findByText(/确认删除版本 1\.21\.4-Fabric/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /确认永久删除/i }));
    expect(mockDelete).toHaveBeenCalledWith('1.21.4-Fabric');
  });

  it('previews and imports a modpack archive', async () => {
    mockStartImportModpack.mockClear();
    render(<InstancesPage />);

    fireEvent.click(screen.getByRole('button', { name: /导入整合包/i }));
    expect(await screen.findByText(/导入整合包预览/i)).toBeInTheDocument();
    expect(screen.getByText(/CoolPack/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /开始导入/i }));
    await waitFor(() => {
      expect(mockStartImportModpack).toHaveBeenCalledWith({
        archivePath: 'C:\\packs\\demo.mrpack',
        customVersionId: 'CoolPack',
      });
    });
  });

  it('saves per-instance tri-state launch overrides', async () => {
    mockSaveOverride.mockClear();
    render(<InstancesPage />);

    fireEvent.click(screen.getByRole('button', { name: /独立设置/i }));
    const serverInput = await screen.findByPlaceholderText(/play\.example\.com/i);
    fireEvent.change(serverInput, { target: { value: 'play.example.com' } });
    fireEvent.click(screen.getByRole('button', { name: /保存设置/i }));

    await waitFor(() => {
      expect(mockSaveOverride).toHaveBeenCalledWith(
        '1.21.4-Fabric',
        expect.objectContaining({
          launch: expect.objectContaining({
            serverAddress: 'play.example.com',
          }),
        }),
      );
    });
  });
});

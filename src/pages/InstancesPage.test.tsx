import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { InstancesPage } from './InstancesPage';

const mockDelete = vi.fn().mockResolvedValue(undefined);

vi.mock('../api/tauri', () => ({
  api: {
    deleteLocalVersion: (...args: unknown[]) => mockDelete(...args),
    openPathInExplorer: vi.fn(),
    saveInstanceOverride: vi.fn(),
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
    refreshLocalVersions: vi.fn(),
    replaceConfigLocal: vi.fn(),
    launchVersion: vi.fn(),
    setActiveTab: vi.fn(),
    pushToast: vi.fn(),
  }),
}));

describe('InstancesPage delete confirmation', () => {
  it('requires explicit confirmation before deleting an isolated version', async () => {
    mockDelete.mockClear();
    render(<InstancesPage />);

    fireEvent.click(screen.getByRole('button', { name: /删除/i }));
    expect(mockDelete).not.toHaveBeenCalled();
    expect(await screen.findByText(/确认删除版本 1\.21\.4-Fabric/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /确认永久删除/i }));
    expect(mockDelete).toHaveBeenCalledWith('1.21.4-Fabric');
  });
});

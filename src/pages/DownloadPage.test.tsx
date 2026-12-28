import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { DownloadPage } from './DownloadPage';
import type { LoaderVersionOption, VersionManifest } from '../types/launcher';

vi.mock('../components/ModpackMarketPanel', () => ({
  ModpackMarketPanel: () => <div data-testid="modpack-market-stub" />,
}));

const MOCK_MANIFEST: VersionManifest = {
  latest: { release: '1.21.4', snapshot: '25w02a' },
  versions: [
    {
      id: '1.21.4',
      type: 'release',
      url: 'https://example.com/1.21.4.json',
      releaseTime: '2024-12-03T10:00:00+00:00',
    },
    {
      id: '25w02a',
      type: 'snapshot',
      url: 'https://example.com/25w02a.json',
      releaseTime: '2025-01-08T10:00:00+00:00',
    },
  ],
};

describe('DownloadPage wizard', () => {
  it('filters releases and submits Fabric install with expected payload', async () => {
    const fetchManifest = vi.fn().mockResolvedValue(MOCK_MANIFEST);
    const listLoaders = vi
      .fn()
      .mockResolvedValue([{ version: '0.16.10', stable: true }] as LoaderVersionOption[]);
    const onInstall = vi.fn().mockResolvedValue(undefined);

    render(
      <DownloadPage
        fetchManifest={fetchManifest}
        listLoaders={listLoaders}
        onInstall={onInstall}
      />,
    );

    const releaseBtn = await screen.findByText('1.21.4');
    expect(screen.queryByText('25w02a')).not.toBeInTheDocument();

    fireEvent.click(releaseBtn);
    const fabricTab = await screen.findByRole('button', { name: 'Fabric' });
    fireEvent.click(fabricTab);

    await waitFor(() => {
      expect(listLoaders).toHaveBeenCalledWith('1.21.4', 'fabric');
    });

    const nameInput = screen.getByLabelText(/版本名称/i) as HTMLInputElement;
    await waitFor(() => {
      expect(nameInput.value).toBe('1.21.4-Fabric-0.16.10');
    });

    fireEvent.click(screen.getByRole('button', { name: /开始下载安装/i }));

    await waitFor(() => {
      expect(onInstall).toHaveBeenCalledWith({
        mcVersion: '1.21.4',
        customVersionId: '1.21.4-Fabric-0.16.10',
        loader: { type: 'fabric', loaderVersion: '0.16.10' },
      });
    });
  });

  it('rejects invalid version name before invoking install callback', async () => {
    const fetchManifest = vi.fn().mockResolvedValue(MOCK_MANIFEST);
    const listLoaders = vi.fn().mockResolvedValue([]);
    const onInstall = vi.fn().mockResolvedValue(undefined);

    render(
      <DownloadPage
        fetchManifest={fetchManifest}
        listLoaders={listLoaders}
        onInstall={onInstall}
      />,
    );

    fireEvent.click(await screen.findByText('1.21.4'));
    const nameInput = await screen.findByLabelText(/版本名称/i);
    fireEvent.change(nameInput, { target: { value: '../bad:name' } });
    fireEvent.click(screen.getByRole('button', { name: /开始下载安装/i }));

    expect(await screen.findByText(/非法|不能包含/i)).toBeInTheDocument();
    expect(onInstall).not.toHaveBeenCalled();
  });

  it('switches view density via ViewModeMenu and persists selection', async () => {
    const store: Record<string, string> = {};
    Object.defineProperty(window, 'localStorage', {
      configurable: true,
      value: {
        getItem: (k: string) => (k in store ? store[k] : null),
        setItem: (k: string, v: string) => {
          store[k] = v;
        },
        removeItem: (k: string) => {
          delete store[k];
        },
      },
    });
    const fetchManifest = vi.fn().mockResolvedValue(MOCK_MANIFEST);
    const listLoaders = vi.fn().mockResolvedValue([]);
    const onInstall = vi.fn().mockResolvedValue(undefined);

    render(
      <DownloadPage
        fetchManifest={fetchManifest}
        listLoaders={listLoaders}
        onInstall={onInstall}
      />,
    );

    await screen.findByText('1.21.4');
    fireEvent.click(screen.getByRole('button', { name: /查看/i }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: /详细信息/i }));

    expect(screen.getByText('发布日期')).toBeInTheDocument();
    expect(store['arcmc.view.download']).toBe('details');
  });

  it('keeps top-right tab switcher fixed in header row across tab switches', async () => {
    const fetchManifest = vi.fn().mockResolvedValue(MOCK_MANIFEST);
    const listLoaders = vi.fn().mockResolvedValue([]);
    const onInstall = vi.fn().mockResolvedValue(undefined);

    render(
      <DownloadPage
        fetchManifest={fetchManifest}
        listLoaders={listLoaders}
        onInstall={onInstall}
      />,
    );

    await screen.findByText('1.21.4');
    const switcher = screen.getByTestId('download-center-tabs');
    const headerRow = switcher.parentElement!;
    expect(headerRow.children.length).toBe(2);
    expect(switcher.nextElementSibling).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: '刷新清单' }));
    expect(fetchManifest).toHaveBeenCalledTimes(2);

    fireEvent.click(screen.getByRole('button', { name: '整合包市场' }));
    expect(headerRow.children.length).toBe(2);
    expect(switcher.nextElementSibling).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: '游戏版本' }));
    expect(headerRow.children.length).toBe(2);
    expect(switcher.nextElementSibling).toBeNull();
  });
});

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { SkinViewer3D } from './SkinViewer3D';

const mockFetchAccountSkin = vi.fn();

vi.mock('../api/tauri', () => ({
  api: {
    fetchAccountSkin: (...args: unknown[]) => mockFetchAccountSkin(...args),
  },
  isTauriRuntime: () => true,
}));

describe('SkinViewer3D', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('fetches account skin on mount, displays slim/cape badges, and refreshes on click', async () => {
    mockFetchAccountSkin.mockResolvedValue({
      accountId: 'acc-1',
      skinDataUrl: 'data:image/png;base64,AAAA',
      capeDataUrl: 'data:image/png;base64,BBBB',
      slim: true,
      source: 'official',
      fetchedAt: 1798386000,
    });

    render(
      <SkinViewer3D
        account={{
          id: 'acc-1',
          kind: 'official',
          username: 'AlexPlayer',
          uuid: '00000000-0000-0000-0000-000000000001',
        }}
        showControls
      />,
    );

    await waitFor(() => {
      expect(mockFetchAccountSkin).toHaveBeenCalledWith('acc-1', false);
    });
    expect(await screen.findByText('Alex 纤细')).toBeInTheDocument();
    expect(screen.getByText('含披风')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /刷新皮肤/i }));
    await waitFor(() => {
      expect(mockFetchAccountSkin).toHaveBeenCalledWith('acc-1', true);
    });
  });
});

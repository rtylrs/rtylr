import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, values?: Record<string, unknown>) =>
      values ? `${key}:${Object.values(values).join('/')}` : key,
  }),
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('./useMenuBranchProfile', () => ({
  useMenuBranchProfile: () => ({
    branches: [],
    selectedLocationId: 0,
    setSelectedLocationId: vi.fn(),
  }),
}));

vi.mock('../../shared/hooks/queries/useMenuBuilder', () => ({
  useStampCards: () => ({ data: [] }),
  useUpsertStampCard: () => ({ mutate: vi.fn(), isPending: false }),
}));

const mocks = vi.hoisted(() => ({
  mutate: vi.fn(),
  mutateAsync: vi.fn(),
  banners: [] as { id: string; title: string; body: string }[],
}));

vi.mock('../../shared/hooks/queries/useMenu', () => ({
  useMenuBanners: () => ({ data: mocks.banners }),
  useCreateMenuBanner: () => ({ mutate: vi.fn(), isPending: false }),
  useDeleteMenuBanner: () => ({
    mutate: mocks.mutate,
    mutateAsync: mocks.mutateAsync,
    isPending: false,
  }),
}));

import MenuPromosPage from './MenuPromosPage';

const removeButton = (name: string) =>
  screen.getByRole('button', { name: `design.studio.deleteBanner:${name}` });
const answer = (name: 'keep' | 'confirm') =>
  within(screen.getByRole('dialog')).getByRole('button', {
    name: `design.studio.askDeleteBanner.${name}`,
  });
const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

describe('Deleting a promo banner', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    mocks.mutate.mockReset();
    mocks.mutateAsync.mockReset().mockResolvedValue(undefined);
    mocks.banners = [
      { id: '416', title: 'Free pastry', body: '' },
      { id: '409', title: 'Happy hour', body: 'Every day' },
      { id: '402', title: ' ', body: 'While stocks last' },
      { id: '397', title: '', body: '' },
    ];
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('asks first, naming the banner, and sends its id once', async () => {
    render(<MenuPromosPage />);
    fireEvent.click(removeButton('Happy hour'));
    expect(mocks.mutate).not.toHaveBeenCalled();
    expect(mocks.mutateAsync).not.toHaveBeenCalled();
    expect(within(screen.getByRole('dialog')).getByText('Happy hour')).toBeInTheDocument();

    await wait(600);
    fireEvent.click(answer('confirm'));
    fireEvent.click(answer('confirm'));
    await wait(0);

    expect(mocks.mutateAsync.mock.calls).toEqual([['409']]);
  });

  it('says which banner it is when the banner has no title', () => {
    render(<MenuPromosPage />);
    fireEvent.click(removeButton('While stocks last'));
    expect(within(screen.getByRole('dialog')).getByText('While stocks last')).toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
    act(() => vi.advanceTimersByTime(600));

    fireEvent.click(removeButton('design.studio.bannerPlace:4/4'));

    expect(
      within(screen.getByRole('dialog')).getByText('design.studio.bannerPlace:4/4')
    ).toBeInTheDocument();
  });

  it('does not ask about the next banner when a second tap follows the answer', async () => {
    render(<MenuPromosPage />);
    fireEvent.click(removeButton('Free pastry'));
    await wait(600);
    fireEvent.click(answer('confirm'));
    await wait(0);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

    fireEvent.click(removeButton('Happy hour'));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

    await wait(600);
    fireEvent.click(removeButton('Happy hour'));
    expect(within(screen.getByRole('dialog')).getByText('Happy hour')).toBeInTheDocument();
    expect(mocks.mutateAsync).toHaveBeenCalledTimes(1);
  });

  it('puts the focus back on the same button when the banner stays', async () => {
    mocks.mutateAsync.mockRejectedValue(new Error('no'));
    render(<MenuPromosPage />);
    fireEvent.click(removeButton('Happy hour'));
    await wait(600);
    fireEvent.click(answer('confirm'));
    await wait(0);
    await wait(0);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(removeButton('Happy hour')).toHaveFocus();
  });
});

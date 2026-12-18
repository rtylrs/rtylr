import React from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import QuickAccessSidebar from './QuickAccessSidebar';
import { useNavOrderCountsStore } from '../stores/navOrderCountsStore';
import { useOfflineQueueStore } from '../stores/offlineQueueStore';
import { useSettingsStore } from '../stores/settingsStore';
import { useUserStore } from '../stores/userStore';

const orderClient = vi.hoisted(() => ({ listOrders: vi.fn() }));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => orderClient,
  createApiClient: vi.fn(() => ({ defaults: {} })),
  safeFetch: vi.fn(() => ({})),
}));

vi.mock('../services/api/realtime', () => ({
  posRealtime: {
    subscribe: vi.fn(() => () => {}),
    subscribeStatus: vi.fn(() => () => {}),
  },
}));

function serveTotals(totals: Record<string, number>): void {
  orderClient.listOrders.mockImplementation(async ({ status }: { status: string }) => ({
    orders: [],
    total: totals[status] ?? 0,
  }));
}

function renderSidebar(): void {
  render(
    <MemoryRouter initialEntries={['/']}>
      <QuickAccessSidebar />
    </MemoryRouter>,
  );
}

describe('QuickAccessSidebar order counts', () => {
  beforeEach(() => {
    orderClient.listOrders.mockReset();
    useNavOrderCountsStore.setState({ businessId: null, counts: null, fetchedAt: 0 });
    useOfflineQueueStore.setState({ online: true });
    useUserStore.setState({ businessId: '42' });
    useSettingsStore.setState({
      quickAccessSidebar: true,
      features: { ...useSettingsStore.getState().features, kitchenDisplay: true },
    });
  });

  afterEach(() => {
    cleanup();
    useUserStore.setState({ businessId: null });
  });

  it('names the Orders and KDS buttons with their new and live counts', async () => {
    serveTotals({ pending: 2, confirmed: 1, preparing: 1, ready: 1 });
    renderSidebar();

    const orders = await screen.findByRole('link', { name: 'Orders, 2 new, 5 live' });
    const kds = screen.getByRole('link', { name: 'KDS, 1 new, 3 live' });

    expect(orders.querySelector('[data-nav-count="new"]')?.textContent).toBe('2');
    expect(orders.querySelector('[data-nav-count="live"]')?.textContent).toBe('5 live');
    expect(kds.querySelector('[data-nav-count="new"]')?.textContent).toBe('1');
    expect(screen.getByRole('link', { name: 'Held' }).querySelector('[data-nav-count]')).toBeNull();
  });

  it('drops the new badge but keeps the live count once everything is accepted', async () => {
    serveTotals({ pending: 0, confirmed: 0, preparing: 2, ready: 0 });
    renderSidebar();

    const orders = await screen.findByRole('link', { name: 'Orders, 0 new, 2 live' });
    expect(orders.querySelector('[data-nav-count="new"]')).toBeNull();
    expect(orders.querySelector('[data-nav-count="live"]')?.textContent).toBe('2 live');
  });

  it('caps large counts at 99+', async () => {
    serveTotals({ pending: 120, confirmed: 0, preparing: 0, ready: 0 });
    renderSidebar();

    const orders = await screen.findByRole('link', { name: 'Orders, 99+ new, 99+ live' });
    expect(orders.querySelector('[data-nav-count="new"]')?.textContent).toBe('99+');
  });

  it('shows no badge when nothing is open', async () => {
    serveTotals({});
    renderSidebar();

    await vi.waitFor(() => expect(useNavOrderCountsStore.getState().counts).not.toBeNull());
    expect(
      screen.getByRole('link', { name: 'Orders' }).querySelector('[data-nav-count]'),
    ).toBeNull();
    expect(screen.getByRole('link', { name: 'KDS' }).querySelector('[data-nav-count]')).toBeNull();
  });
});

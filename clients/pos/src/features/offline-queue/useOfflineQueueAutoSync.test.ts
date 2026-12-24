import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { drains, activeBusiness } = vi.hoisted(() => ({
  drains: {
    orders: vi.fn(async () => undefined),
    closes: vi.fn(async () => undefined),
    cash: vi.fn(async () => undefined),
    signOuts: vi.fn(async () => undefined),
    receipts: vi.fn<() => Promise<{ attached: number; failed: number; tryAgain?: boolean }>>(async () => ({
      attached: 0,
      failed: 0,
    })),
  },
  activeBusiness: { id: '101' as string | null },
}));

vi.mock('./offlineQueueSync', () => ({ syncPendingOfflineOrders: drains.orders }));
vi.mock('../close-session/sessionCloseQueueSync', () => ({ syncPendingSessionCloses: drains.closes }));
vi.mock('../cash-drop/cashMovementQueueSync', () => ({ syncPendingCashMovements: drains.cash }));
vi.mock('../register/receipt/receiptPhotoQueue', () => ({ syncPendingReceiptPhotos: drains.receipts }));
vi.mock('../../shared/services/auth/signOutQueue', () => ({
  queueSignOut: vi.fn(),
  sendSignOuts: drains.signOuts,
}));
vi.mock('./queueBusinessGuard', () => ({
  getActiveDrainBusinessId: () => activeBusiness.id,
  entryMatchesActiveBusiness: (entry: string | null, active: string | null) => entry === active,
}));
vi.mock('../../shared/services/storage/tenantHydration', () => ({
  getHydratedBusinessId: () => '101',
  onHydratedBusinessChange: () => () => undefined,
}));

import { useOfflineQueueAutoSync } from './useOfflineQueueAutoSync';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useEmployeeSessionStore, type Employee } from '../../shared/stores/employeeSessionStore';

function signedIn(operatorToken: string): Employee {
  return {
    id: '7',
    posUserId: '70',
    locationId: 4,
    name: 'Fadi',
    role: 'cashier',
    capabilities: { canVoid: false, canRefund: false, canOpenDrawer: false, canApplyDiscount: false, maxDiscountPct: 0 },
    operatorToken,
  };
}

describe('useOfflineQueueAutoSync receipt photos', () => {
  beforeEach(() => {
    activeBusiness.id = '101';
    useOfflineQueueStore.setState({ online: true });
    useEmployeeSessionStore.setState({ employee: null });
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('sends waiting receipt photos when the till comes online and again on reconnect', async () => {
    renderHook(() => useOfflineQueueAutoSync());
    await vi.waitFor(() => expect(drains.closes).toHaveBeenCalledTimes(1));
    expect(drains.receipts).toHaveBeenCalledTimes(1);

    act(() => {
      window.dispatchEvent(new Event('rtylr-offline-queue-reconnected'));
    });
    await vi.waitFor(() => expect(drains.receipts).toHaveBeenCalledTimes(2));
  });

  it('sends waiting receipt photos again at each PIN sign-in', async () => {
    renderHook(() => useOfflineQueueAutoSync());
    await vi.waitFor(() => expect(drains.closes).toHaveBeenCalledTimes(1));
    expect(drains.receipts).toHaveBeenCalledTimes(1);

    act(() => {
      useEmployeeSessionStore.setState({ employee: signedIn('first.sign.in') });
    });
    expect(drains.receipts).toHaveBeenCalledTimes(2);

    act(() => {
      useEmployeeSessionStore.setState({ employee: signedIn('second.sign.in') });
    });
    expect(drains.receipts).toHaveBeenCalledTimes(3);
    // Only the photos: a sign-in does not replay orders or cash movements.
    expect(drains.cash).toHaveBeenCalledTimes(1);
  });

  it('tries a photo again later when its connection failed', async () => {
    vi.useFakeTimers();
    drains.receipts.mockResolvedValueOnce({ attached: 0, failed: 1, tryAgain: true });
    renderHook(() => useOfflineQueueAutoSync());
    await act(async () => vi.advanceTimersByTimeAsync(60_000));
    expect(drains.receipts).toHaveBeenCalledTimes(2);
    vi.useRealTimers();
  });

  it('sends waiting sign-outs as someone signs out, and when the till comes online', async () => {
    useOfflineQueueStore.setState({ online: false });
    renderHook(() => useOfflineQueueAutoSync());
    expect(drains.signOuts).not.toHaveBeenCalled();
    act(() => useOfflineQueueStore.setState({ online: true }));
    expect(drains.signOuts).toHaveBeenCalledTimes(1);
    act(() => useEmployeeSessionStore.setState({ employee: signedIn('first.sign.in') }));
    act(() => useEmployeeSessionStore.getState().endSession());
    expect(drains.signOuts).toHaveBeenCalledTimes(3);
  });

  it('sends nothing while no business is active', async () => {
    activeBusiness.id = null;
    renderHook(() => useOfflineQueueAutoSync());
    await act(async () => Promise.resolve());
    expect(drains.receipts).not.toHaveBeenCalled();
  });
});

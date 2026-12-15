import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { drains, activeBusiness } = vi.hoisted(() => ({
  drains: {
    orders: vi.fn(async () => undefined),
    closes: vi.fn(async () => undefined),
    cash: vi.fn(async () => undefined),
    receipts: vi.fn(async () => undefined),
  },
  activeBusiness: { id: '101' as string | null },
}));

vi.mock('./offlineQueueSync', () => ({ syncPendingOfflineOrders: drains.orders }));
vi.mock('../close-session/sessionCloseQueueSync', () => ({ syncPendingSessionCloses: drains.closes }));
vi.mock('../cash-drop/cashMovementQueueSync', () => ({ syncPendingCashMovements: drains.cash }));
vi.mock('../register/receipt/receiptPhotoQueue', () => ({ syncPendingReceiptPhotos: drains.receipts }));
vi.mock('./queueBusinessGuard', () => ({ getActiveDrainBusinessId: () => activeBusiness.id }));
vi.mock('../../shared/services/storage/tenantHydration', () => ({
  getHydratedBusinessId: () => '101',
  onHydratedBusinessChange: () => () => undefined,
}));

import { useOfflineQueueAutoSync } from './useOfflineQueueAutoSync';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';

describe('useOfflineQueueAutoSync receipt photos', () => {
  beforeEach(() => {
    activeBusiness.id = '101';
    useOfflineQueueStore.setState({ online: true });
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('sends waiting receipt photos when the till comes online and again on reconnect', () => {
    renderHook(() => useOfflineQueueAutoSync());
    expect(drains.receipts).toHaveBeenCalledTimes(1);

    act(() => {
      window.dispatchEvent(new Event('rtylr-offline-queue-reconnected'));
    });
    expect(drains.receipts).toHaveBeenCalledTimes(2);
  });

  it('sends nothing while no business is active', () => {
    activeBusiness.id = null;
    renderHook(() => useOfflineQueueAutoSync());
    expect(drains.receipts).not.toHaveBeenCalled();
  });
});

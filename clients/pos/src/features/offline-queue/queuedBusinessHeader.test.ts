import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BUSINESS_ID_HEADER, resetBusinessContextForTests } from '@voxire/api';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { replayQueuedOrder, syncPendingOfflineOrders } from './offlineQueueSync';
import {
  syncCashMovementWithApi,
  syncPendingCashMovements,
} from '../cash-drop/cashMovementQueueSync';
import {
  syncCloseWithApi,
  syncPendingSessionCloses,
} from '../close-session/sessionCloseQueueSync';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';

describe('queued POS records announce their originating business id and never drain under another business', () => {
  beforeEach(() => {
    clearTestBusinessToken();
    resetBusinessContextForTests();
    useOfflineQueueStore.getState().clear();
    useCashMovementQueueStore.setState({ queue: [] });
    useSessionCloseQueueStore.getState().clear();
    vi.restoreAllMocks();
  });

  afterEach(() => {
    clearTestBusinessToken();
    resetBusinessContextForTests();
    useOfflineQueueStore.getState().clear();
    useCashMovementQueueStore.setState({ queue: [] });
    useSessionCloseQueueStore.getState().clear();
  });

  it('skips business A records during drains under business B and sends X-Business-Id: 101 on direct replay', async () => {
    // Enqueue while signed into business A.
    setTestBusinessToken(101);
    const queuedOrder = useOfflineQueueStore.getState().enqueue(
      {
        sessionId: '50',
        locationId: '10',
        type: 'takeaway',
        paymentMethod: 'cash',
        items: [{ menuItemId: '7', name: 'Espresso', quantity: 1 }],
      },
      {
        tender: { paymentMethod: 'cash', amountPaid: 5, localOrderId: 'local-1' },
        idempotencyKey: 'idem-1',
      }
    );
    expect(queuedOrder.businessId).toBe('101');

    const queuedMovement = useCashMovementQueueStore.getState().enqueue({
      action: 'drop',
      payload: {
        branch_id: 10,
        terminal_id: 2,
        session_id: 50,
        employee_id: 1,
        amount: 25,
        reason: 'safe drop',
        client_entry_id: 'drop-entry-1',
      },
    });
    expect(queuedMovement.businessId).toBe('101');

    const queuedClose = useSessionCloseQueueStore.getState().enqueue({
      sessionId: 50,
      closingFloat: 120,
      expected: 120,
      variance: 0,
    });
    expect(queuedClose.businessId).toBe('101');

    // Switch browser cookie to business B before drains run.
    setTestBusinessToken(202);

    const seenHeaders: { url: string; businessId: string | null }[] = [];
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
      const headers = new Headers(init?.headers);
      seenHeaders.push({
        url: String(input),
        businessId: headers.get(BUSINESS_ID_HEADER),
      });
      return new Response(
        JSON.stringify({ code: 'business_mismatch', message: 'Active business changed' }),
        { status: 409, headers: { 'Content-Type': 'application/json' } }
      );
    });

    // Queue drains must NOT send business A records while business B is active.
    expect(await syncPendingOfflineOrders()).toEqual({ attempted: 0, synced: 0, failed: 0 });
    expect(await syncPendingCashMovements()).toEqual({ attempted: 0, synced: 0, failed: 0 });
    expect(await syncPendingSessionCloses()).toEqual({ attempted: 0, synced: 0, failed: 0 });
    expect(seenHeaders).toHaveLength(0);

    // None of business A's records were dropped or marked failed.
    expect(useOfflineQueueStore.getState().queue).toHaveLength(1);
    expect(useCashMovementQueueStore.getState().queue).toHaveLength(1);
    expect(useSessionCloseQueueStore.getState().queue).toHaveLength(1);

    // Defence in depth: even if direct replay helpers are called with a
    // business A record under business B's token, each request carries
    // X-Business-Id: 101 so the server refuses it with 409.
    await expect(replayQueuedOrder(queuedOrder)).rejects.toThrow();
    await expect(
      syncCashMovementWithApi(queuedMovement.action, queuedMovement.payload, queuedMovement.businessId)
    ).rejects.toThrow();
    await expect(
      syncCloseWithApi(queuedClose.payload, queuedClose.businessId)
    ).rejects.toThrow();

    expect(seenHeaders).toHaveLength(2);
    expect(seenHeaders.some(({ url }) => url.includes('/sessions/'))).toBe(false);
    for (const call of seenHeaders) {
      expect(call.businessId).toBe('101');
    }
  });
});

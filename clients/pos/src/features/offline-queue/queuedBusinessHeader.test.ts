import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BUSINESS_ID_HEADER, resetBusinessContextForTests } from '@voxire/api';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { replayQueuedOrder } from './offlineQueueSync';
import { syncPendingCashMovements } from '../cash-drop/cashMovementQueueSync';
import { syncPendingSessionCloses } from '../close-session/sessionCloseQueueSync';

function makeJwt(payload: Record<string, unknown>, sig = 'sig'): string {
  const encoded = btoa(JSON.stringify(payload))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
  return `eyJhbGciOiJub25lIn0.${encoded}.${sig}`;
}

function setTokenCookie(token: string): void {
  document.cookie = `token=${token}; path=/`;
}

function clearTokenCookie(): void {
  document.cookie = 'token=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; path=/';
}

describe('queued POS records announce their originating business id', () => {
  beforeEach(() => {
    clearTokenCookie();
    resetBusinessContextForTests();
    useOfflineQueueStore.getState().clear();
    useCashMovementQueueStore.getState().clear();
    useSessionCloseQueueStore.getState().clear();
    vi.restoreAllMocks();
  });

  afterEach(() => {
    clearTokenCookie();
    resetBusinessContextForTests();
    useOfflineQueueStore.getState().clear();
    useCashMovementQueueStore.getState().clear();
    useSessionCloseQueueStore.getState().clear();
  });

  it('captures business A on enqueue and sends X-Business-Id: 101 during replay even under business B token', async () => {
    const tokenA = makeJwt({ user_id: 1, business_id: 101 }, 'a');
    const tokenB = makeJwt({ user_id: 1, business_id: 202 }, 'b');

    // Enqueue while signed into business A.
    setTokenCookie(tokenA);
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

    // Switch browser cookie to business B before replay runs.
    setTokenCookie(tokenB);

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

    await expect(replayQueuedOrder(queuedOrder)).rejects.toThrow();
    await syncPendingCashMovements();
    await syncPendingSessionCloses();

    expect(seenHeaders.length).toBe(3);
    for (const call of seenHeaders) {
      expect(call.businessId).toBe('101');
    }
    // None of the cross-business records were silently dropped.
    expect(useOfflineQueueStore.getState().queue).toHaveLength(1);
    expect(useCashMovementQueueStore.getState().queue).toHaveLength(1);
    expect(useSessionCloseQueueStore.getState().queue).toHaveLength(1);
  });
});

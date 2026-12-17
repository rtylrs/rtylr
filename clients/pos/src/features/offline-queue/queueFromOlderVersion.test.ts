import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { resetServer, server } from '../../test/fakeTillServer';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { sendWaiting } from './sendQueues';
import { syncPendingCashMovements } from '../cash-drop/cashMovementQueueSync';

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: (await import('../../test/fakeTillServer')).fakeTillClient,
}));

const { getState, persist, setState } = useCashMovementQueueStore;

/** Exactly what the version before this one stored: newest first, no new fields. */
const stored = (id: string, queuedAt: string, status: 'pending' | 'failed') => ({
  id: `cm_${id}`,
  businessId: '101',
  locationId: 4,
  sessionId: 10,
  userId: '7',
  action: 'paid_out',
  payload: { branch_id: 4, terminal_id: 2, session_id: 10, employee_id: 7, amount: 5, reason: 'Milk', client_entry_id: id },
  queuedAt,
  retries: status === 'failed' ? 1 : 0,
  status,
  ...(status === 'failed' ? { lastError: 'Failed to fetch' } : {}),
});

describe('a queue written by the version before this one', () => {
  beforeEach(() => {
    localStorage.clear();
    resetServer();
    clearTestBusinessToken();
    setTestBusinessToken(101);
  });

  afterEach(() => {
    localStorage.clear();
    setState({ queue: [] });
    useOfflineQueueStore.setState({ queue: [] });
    useSessionCloseQueueStore.setState({ queue: [] });
    clearTestBusinessToken();
  });

  it('is read, and sent oldest first', async () => {
    setState({ queue: [] });
    getState().enqueue({ action: 'drop', payload: { branch_id: 4, session_id: 10, employee_id: 7, amount: 1 } });
    const key = Object.keys(localStorage).find((name) => name.includes('pos-cash-movement-queue'));
    if (!key) throw new Error('The queue was not stored');
    localStorage.setItem(
      key,
      JSON.stringify({
        state: {
          queue: [
            stored('entry-new', '2026-12-16T10:00:00.000Z', 'pending'),
            stored('entry-failed', '2026-12-16T09:30:00.000Z', 'failed'),
            stored('entry-old', '2026-12-16T09:00:00.000Z', 'pending'),
          ],
        },
        version: 0,
      })
    );
    await persist.rehydrate();

    await syncPendingCashMovements();

    expect(server.entries.map((entry) => entry.clientEntryId)).toEqual(['entry-old', 'entry-new']);
    expect(getState().queue).toMatchObject([{ id: 'cm_entry-failed', status: 'failed' }]);
  });

  it.each([
    ['Failed to fetch', 0],
    ['Request failed with status 502', 0],
    ['Out of stock', 1],
  ])('holds a close behind a failed sale only when it failed for want of an answer: %s', async (lastError, closed) => {
    const orders = useOfflineQueueStore;
    orders.getState().enqueue({ sessionId: '10', items: [] });
    const key = Object.keys(localStorage).find((name) => name.includes('pos-offline-queue'));
    if (!key) throw new Error('The queue was not stored');
    const sale = {
      id: 'oq_old',
      businessId: '101',
      locationId: 4,
      sessionId: 10,
      userId: '7',
      order: { sessionId: '10', items: [] },
      queuedAt: '2026-12-16T09:00:00.000Z',
      retries: 1,
      status: 'failed',
      lastError,
      tender: { paymentMethod: 'cash', amountPaid: 8, localOrderId: 'local-1' },
      idempotencyKey: 'key-1',
    };
    localStorage.setItem(key, JSON.stringify({ state: { queue: [sale] }, version: 0 }));
    await orders.persist.rehydrate();
    useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 1, expected: 1, variance: 0 });

    await sendWaiting();

    expect(server.closes).toHaveLength(closed);
    expect(orders.getState().queue).toMatchObject([{ id: 'oq_old', status: 'failed' }]);
  });
});

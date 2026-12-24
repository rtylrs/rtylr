import { beforeEach, describe, expect, it } from 'vitest';
import { useCashMovementQueueStore } from './cashMovementQueueStore';

const { getState, setState } = useCashMovementQueueStore;

beforeEach(() => {
  setState({ queue: [] });
});

describe('cashMovementQueueStore', () => {
  it('enqueues cash movement payloads as pending', () => {
    const queued = getState().enqueue({
      action: 'drop',
      payload: { branch_id: 1, session_id: 0, employee_id: 1, amount: 25, reason: 'Safe deposit' },
    });

    expect(queued.id).toMatch(/^cm_/);
    expect(queued.action).toBe('drop');
    expect(queued.payload).toEqual({
      branch_id: 1,
      session_id: 0,
      employee_id: 1,
      amount: 25,
      reason: 'Safe deposit',
    });
    expect(queued.status).toBe('pending');
    expect(queued.retries).toBe(0);
    expect(getState().queue).toHaveLength(1);
  });

  it('marks a cash movement as syncing when retried', () => {
    const queued = getState().enqueue({
      action: 'paid_out',
      payload: { branch_id: 1, session_id: 0, employee_id: 1, amount: 10, reason: 'Petty cash', client_entry_id: 'entry-21' },
    });

    getState().retry(queued.id);

    expect(getState().queue[0]).toMatchObject({ retries: 1, status: 'syncing' });
  });

  it('removes synced cash movements', () => {
    const queued = getState().enqueue({
      action: 'paid_in',
      payload: { branch_id: 1, session_id: 0, employee_id: 1, amount: 10, reason: 'Cash', client_entry_id: 'entry-10' },
    });

    getState().markSynced(queued.id);

    expect(getState().queue).toEqual([]);
  });

  it('stores failure details for retry', () => {
    const queued = getState().enqueue({
      action: 'drop',
      payload: { branch_id: 1, session_id: 0, employee_id: 1, amount: 10, reason: 'Safe' },
    });

    getState().markFailed(queued.id, 'offline');

    expect(getState().queue[0]).toMatchObject({ status: 'failed', lastError: 'offline' });
  });

  it('sends an entry again after a crash only when the server would recognise it', () => {
    const payload = { branch_id: 1, session_id: 10, employee_id: 1, amount: 10 };
    const withId = getState().enqueue({
      businessId: '101',
      action: 'drop',
      payload: { ...payload, client_entry_id: 'entry-01' },
    });
    const withoutId = getState().enqueue({ businessId: '101', action: 'drop', payload });
    getState().retry(withId.id);
    getState().retry(withoutId.id);

    getState().requeueStalled('101');

    expect(getState().queue.map((item) => item.status)).toEqual(['pending', 'failed']);
  });
});

import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { db } from '../../shared/services/db';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { keepReceiptPhoto } from '../register/receipt/receiptPhotoQueue';
import { useOfflineQueue } from './useOfflineQueue';

function photo(): File {
  return new File([new Uint8Array([1, 2, 3])], 'receipt.jpg', { type: 'image/jpeg' });
}

describe('discarding the offline queue', () => {
  beforeEach(async () => {
    useCashMovementQueueStore.setState({ queue: [] });
    await db.registerReceipts.clear();
  });

  afterEach(() => cleanup());

  it('drops the receipt photo of a discarded entry and keeps one for a recorded entry', async () => {
    useCashMovementQueueStore.getState().enqueue({
      action: 'paid_out',
      payload: { branch_id: 4, session_id: 30, employee_id: 7, amount: 12, client_entry_id: 'entry-discarded' },
      businessId: '101',
    });
    await keepReceiptPhoto({ clientEntryId: 'entry-discarded', businessId: '101', branchId: 4, photo: photo() });
    await keepReceiptPhoto({ clientEntryId: 'entry-recorded', businessId: '101', branchId: 4, photo: photo() });
    await db.registerReceipts.update('entry-recorded', { entryId: '900' });

    const cash = useCashMovementQueueStore.getState();
    const payload = {
      branch_id: 4,
      session_id: 30,
      employee_id: 7,
      amount: 12,
    };
    const legacy = cash.enqueue({ action: 'drop', payload, businessId: '101' });
    const uncertain = cash.enqueue({
      action: 'paid_out',
      payload: { ...payload, client_entry_id: 'entry-uncertain' },
      businessId: '101',
    });
    cash.markFailed(uncertain.id, 'Failed to fetch');
    await keepReceiptPhoto({
      clientEntryId: 'entry-uncertain',
      businessId: '101',
      branchId: 4,
      photo: photo(),
    });
    const { result } = renderHook(() => useOfflineQueue());
    act(() => result.current.clear());

    await vi.waitFor(async () => expect(await db.registerReceipts.get('entry-discarded')).toBeUndefined());
    expect(await db.registerReceipts.get('entry-recorded')).toBeDefined();
    expect(await db.registerReceipts.get('entry-uncertain')).toBeDefined();
    expect(result.current.cashMovementQueue.map((entry) => entry.id)).toEqual([legacy.id, uncertain.id]);
  });
});

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import {
  buildRegisterEntryRequest,
  retryCashMovement,
  syncCashMovementWithApi,
  syncPendingCashMovements,
} from './cashMovementQueueSync';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';

const { getState, setState } = useCashMovementQueueStore;

beforeEach(() => {
  clearTestBusinessToken();
  setTestBusinessToken(101);
  setState({ queue: [] });
  // The server answers when the queue asks whether it is there.
  vi.spyOn(globalThis, 'fetch').mockImplementation(
    async () => new Response('{}', { status: 200, headers: { 'Content-Type': 'application/json' } })
  );
});

afterEach(() => {
  vi.restoreAllMocks();
  clearTestBusinessToken();
});

describe('cashMovementQueueSync', () => {
  it('syncs only pending cash movements during auto sync', async () => {
    const pending = getState().enqueue({
      action: 'drop',
      payload: { branch_id: 1, session_id: 10, employee_id: 1, amount: 10, reason: 'Safe', client_entry_id: 'drop-001' },
    });
    const failed = getState().enqueue({
      action: 'paid_in',
      payload: { branch_id: 1, session_id: 10, employee_id: 1, amount: 5, reason: 'Correction' },
    });
    getState().markFailed(failed.id, 'offline');
    const syncMovement = vi.fn(async () => undefined);

    const result = await syncPendingCashMovements(syncMovement);

    expect(result).toEqual({ attempted: 1, synced: 1, failed: 0 });
    expect(syncMovement).toHaveBeenCalledWith(pending.action, pending.payload, '101');
    expect(getState().queue.map((item) => item.id)).toEqual([failed.id]);
  });

  it('retries one cash movement by id', async () => {
    const queued = getState().enqueue({
      action: 'drop',
      payload: { branch_id: 1, session_id: 10, employee_id: 1, amount: 10, reason: 'Safe', client_entry_id: 'drop-001' },
    });

    const synced = await retryCashMovement(queued.id, vi.fn(async () => undefined));

    expect(synced).toBe(true);
    expect(getState().queue).toEqual([]);
  });

  it.each([null, '', '        ', 'short', 'a'.repeat(65)])(
    'withholds an unsafe key %j on manual retry and direct replay',
    async (client_entry_id) => {
      const payload = { branch_id: 1, session_id: 10, employee_id: 1, amount: 10, client_entry_id };
      const entry = getState().enqueue({ action: 'drop', payload });
      const send = vi.fn(async () => undefined);
      expect(await retryCashMovement(entry.id, send)).toBe(false);
      expect(send).not.toHaveBeenCalled();
      expect(getState().queue).toMatchObject([{ status: 'failed', retries: 0 }]);
      await expect(syncCashMovementWithApi('drop', payload)).rejects.toThrow();
      expect(fetch).not.toHaveBeenCalled();
    }
  );

  it('requires the key of the actual action and leaves foreign rows alone', async () => {
    const payload = { branch_id: 1, session_id: 10, employee_id: 1, amount: 10 };
    const swap = { swap_key: 'valid-swap', out_currency: 'USD', out_amount: 1, in_currency: 'EUR', in_amount: 1 };
    getState().enqueue({ action: 'drop', payload: { ...payload, swap } });
    getState().enqueue({ action: 'swap', payload: { ...payload, client_entry_id: 'valid-id' } });
    getState().enqueue({ action: 'drop', payload, businessId: '202' });
    const send = vi.fn(async () => undefined);
    expect(await syncPendingCashMovements(send)).toEqual({ attempted: 0, synced: 0, failed: 0 });
    expect(send).not.toHaveBeenCalled();
    expect(getState().queue.map((item) => item.status)).toEqual(['failed', 'failed', 'pending']);
  });

  it('holds only the selected legacy row when another send is underway', async () => {
    const payload = { branch_id: 1, session_id: 10, employee_id: 1, amount: 10 };
    const old = getState().enqueue({ action: 'drop', payload });
    const current = getState().enqueue({ action: 'drop', payload: { ...payload, client_entry_id: 'separate-1' } });
    getState().retry(current.id);
    expect(await retryCashMovement(old.id)).toBe(false);
    expect(getState().queue.map((item) => item.status)).toEqual(['failed', 'syncing']);
  });

  it('never sends a failed entry without an id again', async () => {
    const payload = { branch_id: 1, session_id: 10, employee_id: 1, amount: 10 };
    const noId = getState().enqueue({ action: 'drop', payload });
    getState().markFailed(noId.id, 'Failed to fetch');
    const syncMovement = vi.fn(async () => undefined);

    expect(await retryCashMovement(noId.id, syncMovement)).toBe(false);
    expect(syncMovement).not.toHaveBeenCalled();
    expect(getState().queue).toMatchObject([{ id: noId.id, status: 'failed' }]);
  });

  it('stores paid out as cash_out and paid in as cash_in', () => {
    const payload = {
      branch_id: 4,
      terminal_id: null,
      session_id: 10,
      employee_id: 1,
      amount: 5,
      reason: 'Milk',
      client_entry_id: 'entry-0001',
      occurred_at: '2026-12-12T08:00:00.000Z',
    };
    expect(buildRegisterEntryRequest('paid_out', payload)).toEqual({
      clientEntryId: 'entry-0001',
      type: 'cash_out',
      branchId: '4',
      sessionId: '10',
      amount: 5,
      reason: 'Milk',
      occurredAt: '2026-12-12T08:00:00.000Z',
    });
    expect(buildRegisterEntryRequest('paid_in', payload).type).toBe('cash_in');
    expect(buildRegisterEntryRequest('drop', payload).type).toBe('drop');
  });

  it('sends an expense as its own type with its category', () => {
    const payload = {
      branch_id: 4,
      session_id: 10,
      employee_id: 1,
      amount: 5,
      client_entry_id: 'entry-0004',
      category_id: '31',
    };
    expect(buildRegisterEntryRequest('expense', payload)).toMatchObject({ type: 'expense', categoryId: '31' });
    expect(buildRegisterEntryRequest('expense', { ...payload, category_id: null }).categoryId).toBeUndefined();
  });

  it('sends the supplier an expense paid by id and by name', () => {
    const payload = {
      branch_id: 4,
      session_id: 10,
      employee_id: 1,
      amount: 5,
      client_entry_id: 'entry-0005',
      supplier_id: '12',
      supplier_name: 'Abu Ali Dairy',
    };
    expect(buildRegisterEntryRequest('expense', payload)).toMatchObject({
      type: 'expense',
      supplierId: '12',
      supplierName: 'Abu Ali Dairy',
    });
    const typed = buildRegisterEntryRequest('expense', { ...payload, supplier_id: null });
    expect(typed.supplierId).toBeUndefined();
    expect(typed.supplierName).toBe('Abu Ali Dairy');
  });

  it('sends what arrived and the purchase order it confirms', () => {
    const payload = {
      branch_id: 4,
      session_id: 10,
      employee_id: 1,
      amount: 5,
      client_entry_id: 'entry-0006',
      purchase_order_id: '77',
      items: [
        { product_id: '51', quantity: '2.5', unit_cost: '3', purchase_order_item_id: '701' },
        { product_id: '52', quantity: '1', unit_cost: null, purchase_order_item_id: null },
      ],
    };
    expect(buildRegisterEntryRequest('expense', payload)).toMatchObject({
      purchaseOrderId: '77',
      items: [
        { productId: '51', quantity: '2.5', unitCost: '3', purchaseOrderItemId: '701' },
        { productId: '52', quantity: '1' },
      ],
    });
    expect(buildRegisterEntryRequest('expense', payload).items?.[1]).toEqual({ productId: '52', quantity: '1' });
    const none = buildRegisterEntryRequest('expense', { ...payload, purchase_order_id: null, items: [] });
    expect(none).not.toHaveProperty('items');
    expect(none).not.toHaveProperty('purchaseOrderId');
  });

  it('never sends an expense without an entry id to the older cash endpoints', async () => {
    await expect(
      syncCashMovementWithApi('expense', { branch_id: 4, session_id: 10, employee_id: 1, amount: 5 })
    ).rejects.toThrow(/original entry or swap ID/);
  });

  it('sends the PIN employee token the entry was made with', () => {
    const payload = {
      branch_id: 4,
      session_id: 10,
      employee_id: 1,
      amount: 5,
      client_entry_id: 'entry-0002',
      operator_token: 'signed.employee.token',
    };
    expect(buildRegisterEntryRequest('drop', payload).operatorToken).toBe('signed.employee.token');
    expect(buildRegisterEntryRequest('drop', { ...payload, operator_token: null }).operatorToken).toBeUndefined();
  });

  it('sends the note the cashier added to the reason', () => {
    const payload = { branch_id: 4, session_id: 10, employee_id: 1, amount: 5, client_entry_id: 'entry-0004' };
    expect(buildRegisterEntryRequest('paid_out', { ...payload, note: 'Lemons' }).note).toBe('Lemons');
    expect(buildRegisterEntryRequest('paid_out', payload).note).toBeUndefined();
  });

  it('replays a reason and note made offline, and an older entry that has neither', async () => {
    const entry = { branch_id: 4, session_id: 10, employee_id: 1, amount: 5 };
    getState().enqueue({ action: 'paid_out', payload: { ...entry, client_entry_id: 'older-entry-1' } });
    getState().enqueue({
      action: 'paid_out',
      payload: { ...entry, client_entry_id: 'new-entry-0001', reason: 'small_purchase', note: 'Lemons' },
    });
    const sent: object[] = [];
    const result = await syncPendingCashMovements(async (action, payload) => {
      if (action === 'swap' || action === 'void' || !payload.client_entry_id) {
        throw new Error('Not a Register entry');
      }
      const { clientEntryId, type, reason, note } = buildRegisterEntryRequest(action, {
        ...payload,
        client_entry_id: payload.client_entry_id,
      });
      sent.push({ clientEntryId, type, reason, note });
    });

    expect(result).toEqual({ attempted: 2, synced: 2, failed: 0 });
    expect(sent).toEqual([
      { clientEntryId: 'older-entry-1', type: 'cash_out', reason: undefined, note: undefined },
      { clientEntryId: 'new-entry-0001', type: 'cash_out', reason: 'small_purchase', note: 'Lemons' },
    ]);
  });

  it('sends where cash in came from, so a top-up leaves the safe', () => {
    const payload = { branch_id: 4, session_id: 10, employee_id: 1, amount: 5, client_entry_id: 'entry-0003' };
    expect(buildRegisterEntryRequest('paid_in', { ...payload, source: 'safe' }).source).toBe('safe');
    expect(buildRegisterEntryRequest('paid_in', payload).source).toBeUndefined();
  });
});

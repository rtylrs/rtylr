import { cleanup } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { stagedCashBlocksClose, useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { captureCashReservation } from '../cash-drop/cashReservation';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import { readCloseFigures } from '../close-session/prepareClose';
import { startResending } from './resendTimer';
import { submitInCloseTurn } from './sendQueues';

const queue = () => useCashMovementQueueStore.getState().queue;

/** An entry the server has, whose row could not go at once: only its outcome was noted. */
async function leaveRow() {
  await submitInCloseTurn(async () => {
    const { enqueue, finishReservation } = useCashMovementQueueStore.getState();
    const claim = structuredClone(
      enqueue({
        action: 'paid_out',
        payload: {
          branch_id: 4, terminal_id: 2, session_id: 10, employee_id: 7, amount: 20,
          client_entry_id: 'entry-0001', operator_token: 'signed.employee.token',
        },
        businessId: '101',
        reserve: true,
      })
    );
    useCashMovementQueueStore.setState({ finishReservation: () => false });
    try {
      await captureCashReservation(claim)(false);
    } finally {
      useCashMovementQueueStore.setState({ finishReservation });
    }
  });
  expect(queue().map((row) => row.status)).toEqual(['syncing']);
  expect(stagedCashBlocksClose('101', 10)).toBe(true);
}

beforeEach(() => {
  vi.spyOn(globalThis, 'fetch').mockImplementation(async () => Response.json({}));
  useOfflineQueueStore.setState({ queue: [], online: true });
  resetTradeDrawer();
  openTradeDrawer(10, '7', 4);
});

afterEach(() => {
  vi.useRealTimers();
  cleanup();
  resetTradeDrawer();
  vi.restoreAllMocks();
});

describe('a cash row left behind after its answer, with nothing else waiting', () => {
  it('goes with the next pass, which comes by itself', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const resending = startResending();
    try {
      await leaveRow();
      await vi.advanceTimersByTimeAsync(15_000);
      await vi.waitFor(() => expect(queue()).toEqual([]));
    } finally {
      resending.stop();
    }
    expect(stagedCashBlocksClose('101', 10)).toBe(false);
  });

  it('goes before a close reads its figures', async () => {
    await leaveRow();
    await readCloseFigures();
    expect(queue()).toEqual([]);
    expect(stagedCashBlocksClose('101', 10)).toBe(false);
  });
});

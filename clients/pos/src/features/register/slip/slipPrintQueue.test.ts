import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { syncPendingSlipPrints, type SlipPrintDeps } from './slipPrintQueue';
import { useRegisterSlipStore, type QueuedSlipPrint } from '../../../shared/stores/registerSlipStore';
import { clearTestBusinessToken, setTestBusinessToken } from '../../../test/tokenHelper';

function queued(clientEntryId: string, businessId = '101'): QueuedSlipPrint {
  return {
    clientEntryId,
    businessId,
    branchId: 4,
    printedAt: '2026-12-20T09:05:00.000Z',
    operatorToken: 'pin.token',
  };
}

const refused = (statusCode: number) => Object.assign(new Error('refused'), { statusCode });

describe('slip print queue', () => {
  beforeEach(() => {
    setTestBusinessToken(101);
  });
  afterEach(() => {
    clearTestBusinessToken();
    useRegisterSlipStore.setState({ places: {}, printed: [], prints: [] });
  });

  it('notes each entry once: a reprint is not queued', () => {
    const store = useRegisterSlipStore.getState();
    expect(store.notePrint(queued('entry-0001'))).toBe(true);
    expect(store.notePrint(queued('entry-0001'))).toBe(false);
    expect(useRegisterSlipStore.getState().prints).toHaveLength(1);
  });

  it('sends what waits for this business and keeps what may still go', async () => {
    useRegisterSlipStore.setState({
      prints: [
        queued('sent-00001'),
        queued('unsynced-01'),
        queued('discarded-1'),
        queued('denied-0001'),
        queued('offline-001'),
        queued('refused-001'),
        queued('other-biz-1', '202'),
      ],
    });
    const failures: Record<string, unknown> = {
      'unsynced-01': refused(404),
      'discarded-1': refused(404),
      'denied-0001': refused(403),
      'offline-001': new TypeError('Failed to fetch'),
      'refused-001': refused(400),
    };
    const deps: SlipPrintDeps = {
      send: vi.fn(async (print: QueuedSlipPrint) => {
        if (failures[print.clientEntryId]) throw failures[print.clientEntryId];
      }),
      entryWaiting: (id) => id === 'unsynced-01',
    };

    const result = await syncPendingSlipPrints(deps);

    expect(result).toEqual({ sent: 1, failed: 5, tryAgain: true });
    expect(deps.send).not.toHaveBeenCalledWith(expect.objectContaining({ businessId: '202' }));
    expect(useRegisterSlipStore.getState().prints.map((p) => p.clientEntryId)).toEqual([
      'unsynced-01',
      'denied-0001',
      'offline-001',
      'other-biz-1',
    ]);
  });

  it('stops at an expired sign-in and keeps the rest for the next one', async () => {
    useRegisterSlipStore.setState({ prints: [queued('first-0001'), queued('second-001')] });
    const send = vi.fn(async () => {
      throw refused(401);
    });

    await syncPendingSlipPrints({ send, entryWaiting: () => false });

    expect(send).toHaveBeenCalledTimes(1);
    expect(useRegisterSlipStore.getState().prints).toHaveLength(2);
  });
});

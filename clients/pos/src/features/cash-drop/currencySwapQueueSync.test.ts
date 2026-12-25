import { signInForClose } from '../close-session/closeTestIdentity';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BUSINESS_ID_HEADER, resetBusinessContextForTests } from '@voxire/api';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { syncPendingCashMovements } from './cashMovementQueueSync';
import { syncPendingSessionCloses } from '../close-session/sessionCloseQueueSync';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';

interface SeenRequest {
  url: string;
  businessId: string | null;
  body: Record<string, unknown>;
}

/** Every write sent. The question whether the server answers is a read, and is left out. */
function captureRequests(): SeenRequest[] {
  const seen: SeenRequest[] = [];
  vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
    const headers = new Headers(init?.headers);
    const answer = String(input).endsWith('/sessions/current')
      ? Response.json({ has_open_session: true, session: { id: '50', location_id: '4' } })
      : String(input).endsWith('/sessions/50/bound-close')
        ? Response.json({ message: 'Session closed successfully', replayed: false })
        : Response.json({});
    if ((init?.method ?? 'GET') === 'GET') return answer;
    seen.push({
      url: String(input),
      businessId: headers.get(BUSINESS_ID_HEADER),
      body: JSON.parse(String(init?.body ?? '{}')) as Record<string, unknown>,
    });
    return answer;
  });
  return seen;
}

describe('queued swaps and per-currency closes reach the server whole', () => {
  beforeEach(() => {
    clearTestBusinessToken();
    resetBusinessContextForTests();
    useCashMovementQueueStore.setState({ queue: [] });
    useSessionCloseQueueStore.getState().clear();
    vi.restoreAllMocks();
    setTestBusinessToken(101);
  });

  afterEach(() => {
    clearTestBusinessToken();
    resetBusinessContextForTests();
    useCashMovementQueueStore.setState({ queue: [] });
    useSessionCloseQueueStore.getState().clear();
  });

  it.each([
    [{ client_entry_id: 'entry-0001' }, { client_entry_id: 'entry-0001' }],
    [{ swap_key: 'swap-key-0001' }, { swap_key: 'swap-key-0001' }],
  ])('replays a queued undo of %j to the undo route', async (undoes, named) => {
    useCashMovementQueueStore.getState().enqueue({
      action: 'void',
      payload: {
        branch_id: 10, session_id: 50, employee_id: 1, amount: 10, client_entry_id: 'undo-key-0001', undoes,
        reason: 'wrong_amount', note: 'Typed 25', occurred_at: '2026-12-15T08:00:00.000Z', operator_token: 'pin-token',
      },
    });
    const seen = captureRequests();
    expect(await syncPendingCashMovements()).toEqual({ attempted: 1, synced: 1, failed: 0 });
    expect(seen).toHaveLength(1);
    expect(seen[0].url).toContain('/pos/cash/v1/entries/void');
    expect(seen[0].businessId).toBe('101');
    expect(seen[0].body).toEqual({
      void_key: 'undo-key-0001', ...named, branch_id: '10', session_id: '50', reason: 'wrong_amount',
      note: 'Typed 25', occurred_at: '2026-12-15T08:00:00.000Z', operator_token: 'pin-token',
    });
  });

  it.each([
    ['register_entry_undone', 1, 0],
    ['register_closed', 0, 1],
  ])('takes %s as done: %i, and keeps the refused: %i', async (code, synced, failed) => {
    useCashMovementQueueStore.getState().enqueue({
      action: 'void',
      payload: {
        branch_id: 10, session_id: 50, employee_id: 1, amount: 10, client_entry_id: 'undo-key-0001',
        undoes: { client_entry_id: 'entry-0001' }, reason: 'wrong_amount', operator_token: 'pin-token',
      },
    });
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (input) =>
      String(input).endsWith('/entries/void')
        ? Response.json({ code, message: 'Refused' }, { status: 409 })
        : Response.json({})
    );
    expect(await syncPendingCashMovements()).toEqual({ attempted: 1, synced, failed });
    expect(useCashMovementQueueStore.getState().queue).toHaveLength(failed);
  });

  it('replays a queued swap to the swaps route with its key, both sides and its business', async () => {
    useCashMovementQueueStore.getState().enqueue({
      action: 'swap',
      payload: {
        branch_id: 10,
        terminal_id: 2,
        session_id: 50,
        employee_id: 1,
        amount: 10,
        swap: {
          swap_key: 'swap-key-0001',
          out_currency: 'USD',
          out_amount: 10,
          in_currency: 'LBP',
          in_amount: 895000,
          in_exchange_rate: '89500',
        },
      },
    });
    const seen = captureRequests();

    expect(await syncPendingCashMovements()).toEqual({ attempted: 1, synced: 1, failed: 0 });

    expect(seen).toHaveLength(1);
    expect(seen[0].url).toMatch(/\/pos\/cash\/v1\/swaps$/);
    expect(seen[0].businessId).toBe('101');
    expect(seen[0].body).toMatchObject({
      swap_key: 'swap-key-0001',
      session_id: '50',
      branch_id: '10',
      out_currency: 'USD',
      out_amount: 10,
      in_currency: 'LBP',
      in_amount: 895000,
      in_exchange_rate: '89500',
    });
  });

  it('replays a queued close with the count of each other currency', async () => {
    signInForClose(50);
    useSessionCloseQueueStore.getState().enqueue({
      sessionId: 50,
      closingFloat: 79.5,
      expected: 80,
      variance: -0.5,
      counts: [
        { currency: 'LBP', counted: 890000 },
        { currency: 'KWD', counted: 3.075 },
      ],
    });
    const seen = captureRequests();

    expect(await syncPendingSessionCloses()).toEqual({ attempted: 1, synced: 1, failed: 0 });

    expect(seen).toHaveLength(1);
    expect(seen[0].url).toMatch(/\/sessions\/50\/bound-close$/);
    expect(seen[0].body).toMatchObject({
      mode: 'verified_current',
      closing_float: 79.5,
      counts: [
        { currency: 'LBP', counted: 890000 },
        { currency: 'KWD', counted: 3.075 },
      ],
    });
  });
});

import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { toastMock, syncMovement } = vi.hoisted(() => ({
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn() },
  syncMovement: vi.fn(async (..._sent: unknown[]): Promise<void> => undefined),
}));

vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../../close-session/sessionCash', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../close-session/sessionCash')>()),
  fetchSessionCash: vi.fn(async () => Promise.reject(new TypeError('Failed to fetch'))),
}));
vi.mock('../../close-session/closeSessionWorkflow', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../close-session/closeSessionWorkflow')>()),
  resolveOpenSessionId: vi.fn(async () => 10),
}));
vi.mock('../../../shared/services/reasons/useReasonList', () => ({
  useReasonList: (kind: string) => ({
    list: { kind, reasons: kind === 'correction' ? [{ code: 'wrong_amount' }, { label: 'Wrong till' }] : [] },
    loading: false,
    failed: false,
  }),
}));
vi.mock('../../cash-drop/cashMovementQueueSync', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../cash-drop/cashMovementQueueSync')>()),
  syncCashMovementWithApi: syncMovement,
}));
vi.mock('../useRegisterTypeSelection', () => ({
  useRegisterTypeSelection: () => ({ enabled: undefined, loading: false }),
}));

import RegisterScreen from '../index';
import { useCashDrawerStore, type RegisterEntryDetails } from '../../../shared/stores/cashDrawerStore';
import { stagedCashBlocksClose, useCashMovementQueueStore } from '../../../shared/stores/cashMovementQueueStore';
import { useExpenseCategoryStore } from '../../../shared/stores/expenseCategoryStore';
import { useTillCurrencyStore } from '../../../shared/stores/tillCurrencyStore';
import { openTradeDrawer, resetTradeDrawer } from '../../cash-drop/tradeFixture';
import { retryCashMovement, syncPendingCashMovements } from '../../cash-drop/cashMovementQueueSync';
import { sendAll } from '../../offline-queue/sendQueues';
import { countUnsent, countWaiting } from '../../offline-queue/sessionQueue';
import { switchLanguage } from '../../../test/i18n';

const drawer = () => useCashDrawerStore.getState();
const queue = () => useCashMovementQueueStore.getState().queue;

const entry = (more: Partial<RegisterEntryDetails> = {}): RegisterEntryDetails => ({
  clientEntryId: 'entry-0001',
  kind: 'paid_out',
  method: 'cash',
  employeeId: 7,
  occurredAt: '2026-12-15T08:00:00.000Z',
  ...more,
});
const undoButtons = () => screen.queryAllByRole('button', { name: /^Undo: / });
const refusal = (code: string) =>
  Object.assign(new Error('Refused in English'), {
    statusCode: 409,
    body: JSON.stringify({ code, message: 'Refused in English' }),
  });

async function undo() {
  fireEvent.click(undoButtons()[0]);
  const dialog = screen.getByRole('dialog');
  const confirm = within(dialog).getByRole('button', { name: 'Undo entry' }) as HTMLButtonElement;
  expect(confirm.disabled).toBe(true);
  fireEvent.click(within(dialog).getByRole('radio', { name: 'Wrong amount' }));
  fireEvent.change(within(dialog).getByLabelText('Note (optional)'), { target: { value: 'Typed 25' } });
  await act(async () => {
    fireEvent.click(confirm);
  });
}

beforeEach(() => {
  useTillCurrencyStore.setState({
    base: { code: 'USD', minorUnits: 2, rate: '1' },
    currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }],
    drawerCurrency: 'USD',
    refresh: vi.fn(async () => undefined),
  });
  useExpenseCategoryStore.setState({ categories: [], refresh: vi.fn(async () => undefined) });
  // The queue asks whether the server is there before it sends.
  vi.spyOn(globalThis, 'fetch').mockImplementation(async () => Response.json({}));
  resetTradeDrawer();
  openTradeDrawer(10, '7', 4);
  useCashDrawerStore.setState({ sessionId: 10, movements: [], openingFloat: 100, cashReadable: true });
});

afterEach(async () => {
  cleanup();
  resetTradeDrawer();
  vi.restoreAllMocks();
  syncMovement.mockReset().mockResolvedValue(undefined);
  vi.clearAllMocks();
  await switchLanguage('en');
});

describe('undoing a Register entry', () => {
  it('sends the undo with its own key, the reason and the note, and stops counting the entry', async () => {
    drawer().paidOut(20, 'Ice', undefined, entry());
    render(<RegisterScreen />);
    expect(drawer().expectedCash()).toBe(80);
    await undo();

    expect(syncMovement).toHaveBeenCalledTimes(1);
    const [action, payload] = syncMovement.mock.calls[0] as [string, Record<string, unknown>];
    expect(action).toBe('void');
    expect(payload).toMatchObject({
      undoes: { client_entry_id: 'entry-0001' },
      reason: 'wrong_amount',
      note: 'Typed 25',
      session_id: 10,
      branch_id: 4,
      operator_token: 'signed.employee.token',
    });
    expect(payload.client_entry_id).not.toBe('entry-0001');
    expect(toastMock.success).toHaveBeenCalledWith('Undone: Paid out, $20.00');
    expect(drawer().expectedCash()).toBe(100);
    expect(drawer().movements).toHaveLength(1);
    expect(screen.getByText('Undone')).toBeTruthy();
    expect(undoButtons()).toEqual([]);
    expect(screen.queryByRole('button', { name: /^Print slip/ })).toBeNull();
  });

  it("offers it on the cashier's own entries only, once per swap", () => {
    drawer().recordCashSale(9, 'order-1');
    drawer().paidOut(1, 'Older entry', undefined, entry({ employeeId: undefined }));
    drawer().paidOut(2, 'Colleague', undefined, entry({ employeeId: 8 }));
    drawer().paidOut(3, 'Goods', undefined, entry({ goods: true }));
    drawer().currencySwap({ amount: 4 }, { amount: 5, currency: 'EUR' });
    render(<RegisterScreen />);
    expect(undoButtons()).toEqual([]);
    act(() => {
      drawer().currencySwap({ amount: 10 }, { amount: 9, currency: 'EUR' }, undefined, {
        swapKey: 'swap-0001',
        employeeId: 7,
      });
    });
    expect(undoButtons()).toHaveLength(1);
  });

  it('undoes both sides of a swap', async () => {
    drawer().currencySwap({ amount: 10 }, { amount: 9, currency: 'EUR' }, undefined, {
      swapKey: 'swap-0001',
      employeeId: 7,
    });
    render(<RegisterScreen />);
    await undo();
    expect((syncMovement.mock.calls[0] as unknown[])[1]).toMatchObject({
      undoes: { swap_key: 'swap-0001' },
      swap: { out_currency: 'USD', out_amount: 10, in_currency: 'EUR', in_amount: 9 },
    });
    expect(screen.getAllByText('Undone')).toHaveLength(2);
    expect(drawer().expectedCash()).toBe(100);
  });

  it.each([
    ['register_closed', 'The register has closed. Ask a manager to correct this entry.'],
    ['register_entry_needs_manager', 'This entry cannot be undone at the till. Ask a manager to correct it.'],
    ['something_new', 'Could not undo this entry.'],
  ])('keeps counting the entry when the server refuses with %s', async (code, message) => {
    syncMovement.mockRejectedValueOnce(refusal(code));
    drawer().paidOut(20, 'Ice', undefined, entry());
    render(<RegisterScreen />);
    await undo();
    expect(toastMock.error).toHaveBeenCalledWith(message);
    expect(queue()).toEqual([]);
    expect(drawer().expectedCash()).toBe(80);
    expect(undoButtons()).toHaveLength(1);
  });

  it('waits offline, then either stands or gives the entry back', async () => {
    drawer().paidOut(20, 'Ice', undefined, entry());
    render(<RegisterScreen />);
    syncMovement.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    await undo();
    expect(toastMock.warning).toHaveBeenCalledWith(
      'Undone: Paid out, $20.00. Kept offline and sent when the connection returns.'
    );
    expect(screen.getByText('Undo waiting to be sent')).toBeTruthy();
    expect(drawer().expectedCash()).toBe(100);
    expect(countWaiting(10)).toBe(1);

    await act(async () => {
      await syncPendingCashMovements(vi.fn(async () => Promise.reject(refusal('register_closed'))));
    });
    expect(screen.getByText('Undo not accepted')).toBeTruthy();
    expect(drawer().expectedCash()).toBe(80);
    expect(undoButtons()).toEqual([]);
    // A refused undo stays on the till, and does not hold the close.
    expect(queue()).toHaveLength(1);
    expect(countWaiting(10)).toBe(0);

    await act(async () => {
      expect(await retryCashMovement(queue()[0].id, vi.fn(async () => undefined))).toBe(true);
    });
    expect(screen.getByText('Undone')).toBeTruthy();
    expect(drawer().expectedCash()).toBe(100);
  });
});

describe('dismissing an undo that waited offline', () => {
  const dismiss = (id: string) => useCashMovementQueueStore.getState().dismissUndo(id);
  /** Undone offline, then sent once the connection is back, to this answer. */
  async function answered(answer: () => Promise<void>) {
    render(<RegisterScreen />);
    syncMovement.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    await undo();
    await act(async () => {
      await syncPendingCashMovements(vi.fn(answer));
    });
    return queue()[0].id;
  }

  it('counts the entry again once the server refused it for good', async () => {
    drawer().paidOut(20, 'Ice', undefined, entry());
    const id = await answered(async () => Promise.reject(refusal('register_entry_reviewed')));
    expect(countUnsent(10)).toBe(1);
    act(() => dismiss(id));
    expect(countUnsent(10)).toBe(0);
    expect(drawer().expectedCash()).toBe(80);
    expect(screen.queryByText('Undone')).toBeNull();
    expect(screen.queryByText('Undo not accepted')).toBeNull();
    // It can be tried again, and that undo is the one that counts.
    await undo();
    expect(screen.getByText('Undone')).toBeTruthy();
    expect(drawer().expectedCash()).toBe(100);
  });

  it('counts both sides of a swap again', async () => {
    drawer().currencySwap({ amount: 10 }, { amount: 9, currency: 'EUR' }, undefined, {
      swapKey: 'swap-0001',
      employeeId: 7,
    });
    const id = await answered(async () => Promise.reject(refusal('register_closed')));
    act(() => dismiss(id));
    expect(drawer().expectedCash()).toBe(90);
    expect(undoButtons()).toHaveLength(1);
  });

  it('leaves one the server may have, or could still take', async () => {
    drawer().paidOut(20, 'Ice', undefined, entry());
    const id = await answered(async () => Promise.reject(new TypeError('Failed to fetch')));
    const { markFailed, retry } = useCashMovementQueueStore.getState();
    const kept = () => {
      act(() => dismiss(id));
      expect(countUnsent(10)).toBe(1);
      expect(queue()[0].dismissed).toBeUndefined();
    };
    kept();
    // Given up on after half an hour without an answer.
    act(() => markFailed(id, 'Failed to fetch'));
    kept();
    act(() => markFailed(id, 'Refused in English', 'something_new'));
    kept();
    // Refused before, and being sent again.
    act(() => markFailed(id, 'Refused in English', 'register_closed'));
    act(() => retry(id));
    kept();
    act(() => markFailed(id, 'Failed to fetch'));
    kept();
  });

  it('forgets it once another register has an entry of its own', async () => {
    drawer().paidOut(20, 'Ice', undefined, entry());
    const id = await answered(async () => Promise.reject(refusal('register_closed')));
    act(() => dismiss(id));
    const next = (session_id: number) =>
      useCashMovementQueueStore.getState().enqueue({
        action: 'paid_out',
        payload: { branch_id: 4, session_id, employee_id: 7, amount: 5, client_entry_id: `entry-${session_id}` },
      });
    act(() => void next(10));
    expect(queue().map((row) => row.action)).toEqual(['void', 'paid_out']);
    act(() => void next(11));
    expect(queue().map((row) => row.action)).toEqual(['paid_out', 'paid_out']);
  });
});

it.each([
  ['ar', 'something_new', 'تعذّر التراجع عن هذه العملية.'],
  ['fr', 'something_new', 'Impossible d’annuler cette opération.'],
  ['ar', 'register_closed', 'أُغلق الصندوق. اطلب من مدير تصحيح هذه العملية.'],
] as const)('words a refusal in the language of the till: %s, %s', async (language, code, text) => {
  drawer().paidOut(20, 'Ice', undefined, entry());
  render(<RegisterScreen />);
  syncMovement.mockRejectedValueOnce(refusal(code));
  fireEvent.click(undoButtons()[0]);
  const dialog = within(screen.getByRole('dialog'));
  fireEvent.click(dialog.getByRole('radio', { name: 'Wrong amount' }));
  await act(() => switchLanguage(language));
  await act(async () => {
    fireEvent.click(dialog.getAllByRole('button').slice(-1)[0]);
  });
  expect(toastMock.error).toHaveBeenCalledWith(text);
  expect(drawer().expectedCash()).toBe(80);
});

describe('an undo whose first answer is in doubt', () => {
  /** A reload during the first send leaves the row held, with nothing known about it. */
  async function interrupted() {
    drawer().paidOut(20, 'Ice', undefined, entry());
    render(<RegisterScreen />);
    syncMovement.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    await undo();
    act(() => {
      useCashMovementQueueStore.setState({ queue: queue().map((row) => ({ ...row, status: 'failed' as const })) });
    });
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (input) => {
      const url = String(input);
      if (url.endsWith('/sessions/current'))
        return Response.json({ has_open_session: true, session: { id: '10', location_id: '4' } });
      return Response.json(url.endsWith('/10/cash') ? { cash: { currency: 'USD' } } : {});
    });
    expect(screen.getByText('Undo waiting to be sent')).toBeTruthy();
    expect(drawer().expectedCash()).toBe(100);
    expect(stagedCashBlocksClose('101', 10)).toBe(true);
    return queue()[0].id;
  }

  it('counts the entry again and lets the close go once the server refuses it', async () => {
    const id = await interrupted();
    const sent = vi.fn(async () => Promise.reject(refusal('register_entry_reviewed')));
    await act(async () => {
      expect(await retryCashMovement(id, sent)).toBe(false);
    });
    expect(sent).toHaveBeenCalledTimes(1);
    expect(screen.getByText('Undo not accepted')).toBeTruthy();
    expect(drawer().expectedCash()).toBe(80);
    expect(stagedCashBlocksClose('101', 10)).toBe(false);
    expect(countWaiting(10)).toBe(0);
  });

  it('stays held while no answer comes', async () => {
    const id = await interrupted();
    const sent = vi.fn(async () => Promise.reject(new TypeError('Failed to fetch')));
    await act(async () => {
      expect(await retryCashMovement(id, sent)).toBe(false);
    });
    expect(sent).toHaveBeenCalledTimes(1);
    expect(screen.getByText('Undo waiting to be sent')).toBeTruthy();
    expect(stagedCashBlocksClose('101', 10)).toBe(true);
  });
});

it('does not read as undone when a refusal could not be tidied up at once', async () => {
  drawer().paidOut(20, 'Ice', undefined, entry());
  render(<RegisterScreen />);
  // The undo is still noting the refusal when the next pass is asked for, as on a busy till.
  let noteRefusal!: () => void;
  const passAsked = new Promise<void>((resolve) => { noteRefusal = resolve; });
  const digest = crypto.subtle.digest.bind(crypto.subtle);
  vi.spyOn(crypto.subtle, 'digest').mockImplementation(async (...args) => {
    await passAsked;
    return digest(...args);
  });
  const { finishReservation } = useCashMovementQueueStore.getState();
  // As when another tab took the turn to send: the row stays until a later pass.
  useCashMovementQueueStore.setState({ finishReservation: () => false });
  try {
    syncMovement.mockRejectedValueOnce(refusal('register_closed'));
    await undo();
  } finally {
    useCashMovementQueueStore.setState({ finishReservation });
  }
  expect(queue()).toHaveLength(1);
  expect(toastMock.error).not.toHaveBeenCalled();
  await act(async () => {
    const pass = sendAll();
    noteRefusal();
    await pass;
  });
  expect(toastMock.error).toHaveBeenCalledTimes(1);
  const posts = vi.mocked(fetch).mock.calls.filter(([, init]) => init?.method === 'POST');
  expect(posts).toEqual([]);
  expect(queue()).toEqual([]);
  expect(screen.queryByText('Undone')).toBeNull();
  expect(drawer().expectedCash()).toBe(80);
});

describe('undoing an entry that is still on the till', () => {
  const original = () =>
    useCashMovementQueueStore.getState().enqueue({
      action: 'paid_out',
      payload: { branch_id: 4, session_id: 10, employee_id: 7, amount: 20, client_entry_id: 'entry-0001' },
    });

  it('is not sent before the entry itself', async () => {
    drawer().paidOut(20, 'Ice', undefined, entry());
    original();
    render(<RegisterScreen />);
    await undo();
    expect(syncMovement).not.toHaveBeenCalled();
    expect(queue().map((row) => [row.action, row.status])).toEqual([
      ['paid_out', 'pending'],
      ['void', 'pending'],
    ]);

    // The entry finds no server: the undo keeps waiting behind it.
    const lost = vi.fn(async (..._sent: unknown[]) => Promise.reject(new TypeError('Failed to fetch')));
    await act(async () => {
      await syncPendingCashMovements(lost);
    });
    expect(lost.mock.calls.map(([action]) => action)).toEqual(['paid_out']);
    expect(queue().map((row) => row.status)).toEqual(['pending', 'pending']);

    const sent = vi.fn(async (..._sent: unknown[]) => undefined);
    await act(async () => {
      await syncPendingCashMovements(sent);
    });
    expect(sent.mock.calls.map(([action]) => action)).toEqual(['paid_out', 'void']);
    expect(queue()).toEqual([]);
    expect(screen.getByText('Undone')).toBeTruthy();
  });

  it('fails with an entry the server refused, so the close is not held', async () => {
    drawer().paidOut(20, 'Ice', undefined, entry());
    const row = original();
    render(<RegisterScreen />);
    await undo();
    await act(async () => {
      await syncPendingCashMovements(vi.fn(async () => Promise.reject(refusal('unknown'))));
    });
    expect(queue().map(({ action, status, staged }) => [action, status, staged])).toEqual([
      ['paid_out', 'failed', undefined],
      ['void', 'failed', undefined],
    ]);
    expect(countWaiting(10)).toBe(0);
    expect(drawer().expectedCash()).toBe(80);

    // Its button does nothing until the entry has gone.
    const send = vi.fn(async (..._sent: unknown[]) => undefined);
    const undoRow = queue()[1].id;
    await act(async () => {
      expect(await retryCashMovement(undoRow, send)).toBe(false);
      expect(await retryCashMovement(row.id, send)).toBe(true);
      expect(await retryCashMovement(undoRow, send)).toBe(true);
    });
    expect(send.mock.calls.map(([action]) => action)).toEqual(['paid_out', 'void']);
    await waitFor(() => expect(drawer().expectedCash()).toBe(100));
  });
});

import React from 'react';
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { toastMock, fetchPage, send } = vi.hoisted(() => ({
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
  fetchPage: vi.fn(),
  send: vi.fn(),
}));

vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../../close-session/sessionCash', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../close-session/sessionCash')>()),
  fetchSessionCash: vi.fn(async () => Promise.reject(new TypeError('Failed to fetch'))),
}));
vi.mock('../../../shared/services/reasons/useReasonList', () => ({
  useReasonList: (kind: string) => ({
    list: { kind, reasons: kind === 'correction' ? [{ code: 'wrong_amount' }, { label: 'Wrong till' }] : [] },
    loading: false,
    failed: false,
  }),
}));
vi.mock('../useRegisterTypeSelection', () => ({
  useRegisterTypeSelection: () => ({ enabled: undefined, loading: false }),
}));
vi.mock('./reviewApi', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./reviewApi')>()),
  fetchReviewPage: fetchPage,
  sendReview: send,
}));

import RegisterScreen from '../index';
import { toReviewPage, type ReviewEntry, type ReviewPage } from './reviewApi';
import { MAX_REJECT_REASON } from './rejectReason';
import { useCashDrawerStore } from '../../../shared/stores/cashDrawerStore';
import { useEmployeeSessionStore } from '../../../shared/stores/employeeSessionStore';
import { useExpenseCategoryStore } from '../../../shared/stores/expenseCategoryStore';
import { useOfflineQueueStore } from '../../../shared/stores/offlineQueueStore';
import { useTillCurrencyStore } from '../../../shared/stores/tillCurrencyStore';
import { openTradeDrawer, resetTradeDrawer } from '../../cash-drop/tradeFixture';
import { switchLanguage } from '../../../test/i18n';

const entry = (id: string, more: Partial<ReviewEntry> = {}): ReviewEntry => ({
  id,
  version: 0,
  amount: 12.5,
  currency: 'USD',
  base: null,
  category: 'Ice',
  payee: 'Corner shop',
  description: 'Two bags',
  note: null,
  photoUrl: null,
  recordedBy: 'Rana',
  at: '2026-12-26T08:00:00Z',
  own: false,
  withoutPin: false,
  needsRate: false,
  hasGoods: false,
  ...more,
});
const page = (entries: ReviewEntry[], more: Partial<ReviewPage> = {}): ReviewPage => ({
  entries,
  nextCursor: null,
  waiting: entries.length,
  ...more,
});
const refusal = (statusCode: number, code = '') =>
  Object.assign(new Error('Refused in English'), {
    statusCode,
    body: JSON.stringify({ code, message: 'Refused in English' }),
  });
const SIGN_IN = { locationId: 4, operatorToken: 'signed.employee.token' };
const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement;

async function open(review = true) {
  await act(async () => {
    render(<RegisterScreen />);
  });
  if (review) await click(screen.getByRole('tab', { name: /^To review/ }));
}
const click = (target: HTMLElement) =>
  act(async () => {
    fireEvent.click(target);
  });

beforeEach(() => {
  useTillCurrencyStore.setState({
    base: { code: 'USD', minorUnits: 2, rate: '1' },
    currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }],
    drawerCurrency: 'USD',
    refresh: vi.fn(async () => undefined),
  });
  useExpenseCategoryStore.setState({ categories: [], refresh: vi.fn(async () => undefined) });
  vi.spyOn(globalThis, 'fetch').mockImplementation(async () => Response.json({}));
  resetTradeDrawer();
  openTradeDrawer(10, '7', 4);
  useCashDrawerStore.setState({ sessionId: 10, movements: [], openingFloat: 100, cashReadable: true });
  useOfflineQueueStore.setState({ online: true });
  fetchPage.mockReset().mockResolvedValue(page([entry('1'), entry('2', { category: 'Taxi' })]));
  send.mockReset().mockResolvedValue('approved');
});

afterEach(async () => {
  cleanup();
  resetTradeDrawer();
  vi.restoreAllMocks();
  vi.clearAllMocks();
  await switchLanguage('en');
});

describe('reviewing Register entries at the till', () => {
  it('shows no tab to an employee the server does not let review', async () => {
    fetchPage.mockRejectedValue(refusal(403));
    await open(false);
    expect(fetchPage).toHaveBeenCalledWith(SIGN_IN, null);
    expect(screen.queryByRole('tab')).toBeNull();
    expect(screen.getByText('Opening float')).toBeTruthy();
  });

  it('tells a manager Team did not assign here what is missing, on the list and on a decision', async () => {
    const text = 'Ask an owner to assign you to this location in Team.';
    fetchPage.mockRejectedValueOnce(refusal(403, 'location_not_assigned'));
    await open(false);
    fetchPage.mockRejectedValueOnce(refusal(403, 'location_not_assigned'));
    await click(screen.getByRole('tab', { name: 'To review' }));
    expect(screen.getByRole('alert').textContent).toContain(text);
    expect(screen.queryByRole('listitem')).toBeNull();
    // Assigned meanwhile, and taken off again while the list is open.
    await click(button('Try again'));
    expect(screen.getAllByRole('listitem')).toHaveLength(2);
    send.mockRejectedValue(refusal(403, 'location_not_assigned'));
    fetchPage.mockRejectedValue(refusal(403, 'location_not_assigned'));
    await click(button('Confirm: Ice, $12.50'));
    expect(toastMock.error).toHaveBeenCalledWith(text);
    expect(screen.getByRole('alert').textContent).toContain(text);
    expect(screen.queryByRole('listitem')).toBeNull();
    expect(screen.getByRole('tab', { selected: true }).textContent).toBe('To review');
  });

  it('shows no tab when the server cannot be reached or is older', async () => {
    fetchPage.mockRejectedValue(refusal(404));
    await open(false);
    expect(screen.queryByRole('tab')).toBeNull();
    expect(toastMock.error).not.toHaveBeenCalled();
  });

  it('counts what waits and says what an entry was', async () => {
    fetchPage.mockResolvedValue(
      page(
        [
          entry('1', { base: { amount: 13.5, currency: 'EUR' }, photoUrl: 'https://cdn.example/r.jpg' }),
          entry('2', { category: null, withoutPin: true, recordedBy: null }),
        ],
        { waiting: 60 }
      )
    );
    await open();
    expect(screen.getByRole('tab', { selected: true }).textContent).toBe('To review60');
    const [first, second] = within(screen.getByRole('tabpanel')).getAllByRole('listitem');
    for (const text of ['Ice', 'Corner shop', 'Two bags', '$12.50', '€13.50'])
      expect(within(first).getByText(text)).toBeTruthy();
    expect(first.textContent).toContain('Recorded by Rana');
    expect(within(first).getByRole('link', { name: 'Open the receipt photo' }).getAttribute('href')).toBe(
      'https://cdn.example/r.jpg'
    );
    expect(within(second).getByText('Expense')).toBeTruthy();
    expect(second.textContent).toContain('Recorded without a PIN');
  });

  it('confirms an entry once and takes it off the list', async () => {
    await open();
    const confirm = button('Confirm: Ice, $12.50');
    await act(async () => {
      fireEvent.click(confirm);
      fireEvent.click(confirm);
    });
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith(SIGN_IN, expect.objectContaining({ id: '1', version: 0 }), {
      action: 'confirm',
    });
    expect(toastMock.success).toHaveBeenCalledWith('Confirmed: Ice, $12.50');
    expect(screen.queryByText('Ice')).toBeNull();
    expect(screen.getByRole('tab', { selected: true }).textContent).toBe('To review1');
  });

  it('rejects with the code of the reason and the note', async () => {
    fetchPage.mockResolvedValue(page([entry('1', { hasGoods: true })]));
    send.mockResolvedValue('rejected');
    await open();
    await click(button('Reject: Ice, $12.50'));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText(/^Goods came with this entry/)).toBeTruthy();
    const reject = within(dialog).getByRole('button', { name: 'Reject' }) as HTMLButtonElement;
    expect(reject.disabled).toBe(true);
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Wrong amount' }));
    const note = within(dialog).getByLabelText('Note (optional)');
    fireEvent.change(note, { target: { value: 'x'.repeat(MAX_REJECT_REASON) } });
    expect(reject.disabled).toBe(true);
    expect(within(dialog).getByRole('alert').textContent).toContain('255 characters');
    fireEvent.change(note, { target: { value: 'Typed 25' } });
    await click(reject);
    expect(send).toHaveBeenCalledWith(SIGN_IN, expect.objectContaining({ id: '1' }), {
      action: 'reject',
      reason: 'wrong_amount: Typed 25',
    });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(toastMock.success).toHaveBeenCalledWith('Rejected: Ice, $12.50');
    expect(screen.getByText('Nothing to review')).toBeTruthy();
  });

  it.each([
    ['ar', 'مبلغ خاطئ', 'wrong_amount'],
    ['fr', 'Wrong till', 'Wrong till'],
  ] as const)('sends the same reason from a till in %s: %s', async (language, name, reason) => {
    await switchLanguage(language);
    send.mockResolvedValue('rejected');
    await act(async () => {
      render(<RegisterScreen />);
    });
    await click(screen.getAllByRole('tab')[1]);
    await click(within(screen.getByRole('tabpanel')).getAllByRole('button')[1]);
    const dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('radio', { name }));
    await click(within(dialog).getAllByRole('button').slice(-1)[0]);
    expect(send.mock.calls[0]?.[2]).toEqual({ action: 'reject', reason });
  });

  it('offers no decision on their own entry, and no confirm without a rate', async () => {
    fetchPage.mockResolvedValue(
      page([entry('1', { own: true }), entry('2', { category: 'Taxi', needsRate: true })], { waiting: 1 })
    );
    await open();
    expect(screen.getByText(/^You recorded this one/)).toBeTruthy();
    expect(screen.getByText(/^It has no exchange rate yet/)).toBeTruthy();
    const names = within(screen.getByRole('tabpanel'))
      .getAllByRole('button')
      .map((found) => found.getAttribute('aria-label'));
    expect(names).toEqual(['Reject: Taxi, $12.50']);
  });

  it('reads the list again when someone else was first', async () => {
    send.mockRejectedValue(refusal(409, 'register_review_decided'));
    await open();
    fetchPage.mockResolvedValue(page([entry('2', { category: 'Taxi' })]));
    fetchPage.mockClear();
    await click(button('Confirm: Ice, $12.50'));
    expect(toastMock.error).toHaveBeenCalledWith('This entry already has a decision. To change it, open Finance.');
    expect(fetchPage).toHaveBeenCalledTimes(1);
    expect(screen.queryByText('Ice')).toBeNull();
  });

  it('keeps the entry and the reason when the answer was lost', async () => {
    send.mockRejectedValueOnce(new Error('Failed to fetch')).mockResolvedValue('rejected');
    await open();
    await click(button('Reject: Ice, $12.50'));
    const dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Wrong till' }));
    await click(within(dialog).getByRole('button', { name: 'Reject' }));
    expect(toastMock.error.mock.calls).toEqual([['The decision could not be saved. Try again.']]);
    await click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Reject' }));
    expect(send.mock.calls[1]).toEqual(send.mock.calls[0]);
    expect(screen.queryByText('Ice')).toBeNull();
  });

  it('says it in the manager\'s language and drops a row they may no longer decide on', async () => {
    await switchLanguage('ar');
    await act(async () => {
      render(<RegisterScreen />);
    });
    await click(screen.getAllByRole('tab')[1]);
    fetchPage.mockRejectedValue(refusal(403));
    send.mockRejectedValue(refusal(403));
    await click(within(screen.getByRole('tabpanel')).getAllByRole('button')[0]);
    expect(toastMock.error.mock.calls).toEqual([['تعذّر حفظ القرار. حاول مرة أخرى.']]);
    expect(screen.queryByRole('tab')).toBeNull();
  });

  it('lets go of the dialog when the server never answers', async () => {
    await open();
    await click(button('Reject: Ice, $12.50'));
    const dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Wrong amount' }));
    const real = await vi.importActual<typeof import('./reviewApi')>('./reviewApi');
    send.mockImplementation(real.sendReview);
    vi.mocked(globalThis.fetch).mockImplementation(() => new Promise(() => undefined));
    vi.useFakeTimers();
    try {
      await click(within(dialog).getByRole('button', { name: 'Reject' }));
      const cancel = within(dialog).getByRole('button', { name: 'Cancel' }) as HTMLButtonElement;
      expect(cancel.disabled).toBe(true);
      await act(() => vi.advanceTimersByTimeAsync(real.REVIEW_LIMIT_MS));
      expect(cancel.disabled).toBe(false);
      expect(toastMock.error).toHaveBeenCalledWith('The decision could not be saved. Try again.');
    } finally {
      vi.useRealTimers();
    }
  });

  it('holds the open dialog back while offline', async () => {
    await open();
    await click(button('Reject: Ice, $12.50'));
    const dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Wrong amount' }));
    const reject = within(dialog).getByRole('button', { name: 'Reject' }) as HTMLButtonElement;
    expect(reject.disabled).toBe(false);
    act(() => useOfflineQueueStore.setState({ online: false }));
    expect(reject.disabled).toBe(true);
    expect(within(dialog).getByRole('status').textContent).toContain('No connection');
  });

  it('reads the list again when the tab opens, and never brings a decided entry back', async () => {
    await open(false);
    expect(fetchPage).toHaveBeenCalledTimes(1);
    await click(screen.getByRole('tab', { name: /^To review/ }));
    expect(fetchPage).toHaveBeenCalledTimes(2);
    let late: (value: ReviewPage) => void = () => undefined;
    fetchPage.mockImplementation(() => new Promise((resolve) => (late = resolve)));
    fireEvent.click(screen.getByRole('tab', { name: 'Record' }));
    fireEvent.click(screen.getByRole('tab', { name: /^To review/ }));
    await click(button('Confirm: Ice, $12.50'));
    await act(async () => late(page([entry('1'), entry('2', { category: 'Taxi' })])));
    expect(screen.queryByText('Ice')).toBeNull();
    expect(screen.getByRole('tab', { selected: true }).textContent).toBe('To review1');
  });

  it('tells the result on the other tab, but not to the next person', async () => {
    let answer: (status: string) => void = () => undefined;
    send.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    await open();
    await click(button('Confirm: Ice, $12.50'));
    fireEvent.click(screen.getByRole('tab', { name: 'Record' }));
    await act(async () => answer('approved'));
    expect(toastMock.success).toHaveBeenCalledTimes(1);

    await click(screen.getByRole('tab', { name: /^To review/ }));
    await click(button('Confirm: Taxi, $12.50'));
    const { employee } = useEmployeeSessionStore.getState();
    await act(async () => useEmployeeSessionStore.setState({ employee: { ...employee!, id: '8' } }));
    await act(async () => answer('approved'));
    expect(toastMock.success).toHaveBeenCalledTimes(1);
  });

  it('counts an entry once when it was sent twice', async () => {
    const answers: ((status: string) => void)[] = [];
    send.mockImplementation(() => new Promise((resolve) => answers.push(resolve)));
    await open();
    await click(button('Confirm: Ice, $12.50'));
    await click(screen.getByRole('tab', { name: 'Record' }));
    await click(screen.getByRole('tab', { name: /^To review/ }));
    await click(button('Confirm: Ice, $12.50'));
    expect(answers).toHaveLength(2);
    await act(async () => answers.forEach((answer) => answer('approved')));
    expect(screen.getByRole('tab', { selected: true }).textContent).toBe('To review1');
  });

  it('says so when the cashier undid the entry meanwhile', async () => {
    send.mockResolvedValue('voided');
    await open();
    await click(button('Confirm: Ice, $12.50'));
    expect(toastMock.success).not.toHaveBeenCalled();
    expect(toastMock.warning).toHaveBeenCalledWith(
      'The cashier undid this entry, so there is nothing left to review.'
    );
  });

  it('loads the next page after the last entry shown, and goes on when a page is done', async () => {
    fetchPage.mockResolvedValue(page([entry('1')], { nextCursor: '1', waiting: 2 }));
    await open();
    fetchPage.mockResolvedValue(page([entry('2', { category: 'Taxi' })], { waiting: 2 }));
    await click(button('Show more'));
    expect(fetchPage).toHaveBeenLastCalledWith(SIGN_IN, '1');
    expect(screen.getByText('Ice')).toBeTruthy();
    expect(screen.getByText('Taxi')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Show more' })).toBeNull();
    cleanup();

    fetchPage.mockResolvedValue(page([entry('1')], { nextCursor: '1', waiting: 2 }));
    await open();
    fetchPage.mockResolvedValue(page([entry('2', { category: 'Taxi' })]));
    await click(button('Confirm: Ice, $12.50'));
    expect(screen.getByText('Taxi')).toBeTruthy();
  });

  it('decides nothing offline and reads again once back', async () => {
    await open();
    fetchPage.mockClear();
    act(() => useOfflineQueueStore.setState({ online: false }));
    expect(screen.getByRole('status').textContent).toContain('No connection');
    expect(button('Confirm: Ice, $12.50').disabled).toBe(true);
    expect(button('Reject: Ice, $12.50').disabled).toBe(true);
    await act(async () => useOfflineQueueStore.setState({ online: true }));
    expect(fetchPage).toHaveBeenCalledTimes(1);
    expect(button('Confirm: Ice, $12.50').disabled).toBe(false);
  });

  it("never shows one employee's list to the next", async () => {
    await open();
    let answer: (value: ReviewPage) => void = () => undefined;
    fetchPage.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    const { employee } = useEmployeeSessionStore.getState();
    await act(async () =>
      useEmployeeSessionStore.setState({ employee: { ...employee!, operatorToken: 'another.token' } })
    );
    expect(screen.queryByRole('tab')).toBeNull();
    expect(screen.queryByText('Ice')).toBeNull();
    await act(async () => answer(page([entry('9', { category: 'Bread' })])));
    expect(screen.getAllByRole('tab')).toHaveLength(2);
  });

  it('keeps a half typed entry while the manager reviews', async () => {
    await open(false);
    fireEvent.click(button(/^Other payout/));
    const amount = () => screen.getByLabelText(/^Amount/) as HTMLInputElement;
    fireEvent.change(amount(), { target: { value: '25' } });
    fireEvent.click(screen.getByRole('tab', { name: /^To review/ }));
    fireEvent.keyDown(screen.getByRole('tablist'), { key: 'ArrowLeft' });
    expect(screen.getByRole('tab', { selected: true }).textContent).toBe('Record');
    expect(amount().value).toBe('25');
  });
});

describe('reading a page of reviews', () => {
  it('sends the PIN sign-in, the entry and the version as the server reads them', async () => {
    const real = await vi.importActual<typeof import('./reviewApi')>('./reviewApi');
    const sent: [string, Headers, unknown][] = [];
    vi.mocked(globalThis.fetch).mockImplementation(async (input, init) => {
      const request = new Request(input, init);
      const text = await request.text();
      sent.push([request.method + ' ' + request.url, request.headers, text && JSON.parse(text)]);
      return Response.json(text ? { entry_id: '5', review_status: 'rejected', review_version: 1 } : { reviews: [], waiting: 0 });
    });
    await real.fetchReviewPage(SIGN_IN, '40');
    expect(await real.sendReview(SIGN_IN, { id: '5', version: 0 }, { action: 'reject', reason: 'Twice' })).toBe('rejected');
    const [read, decision] = sent;
    expect(read[0]).toMatch(/^GET .*\/pos\/register-review\/v1\/entries\?/);
    expect(Object.fromEntries(new URL(read[0].slice(4)).searchParams)).toEqual({ location_id: '4', cursor: '40' });
    expect(read[1].get('X-POS-Operator-Token')).toBe('signed.employee.token');
    expect(decision[0]).toMatch(/^POST .*\/pos\/register-review\/v1\/decisions$/);
    expect(decision[2]).toEqual({
      location_id: '4', entry_id: '5', action: 'reject', reason: 'Twice', review_version: 0,
      operator_token: 'signed.employee.token',
    });
  });

  it('keeps what the server says and drops a row it cannot show', () => {
    const base = { id: '5', amount: 100, currency: 'LBP', createdAt: '2026-12-26T09:00:00Z' };
    const read = toReviewPage({
      reviews: [
        {
          entry: { ...base, baseAmount: 1.12, baseCurrency: 'USD', receiptName: 'Bakery', occurredAt: '2026-12-25T09:00:00Z' },
          reviewVersion: 0,
          employeeName: ' Rana ',
          hasGoods: true,
        },
        { entry: { ...base, id: '6', baseAmount: 100, baseCurrency: 'LBP' }, own: true, withoutPin: true },
        { reviewVersion: 0 },
      ] as never,
      nextCursor: '6',
      waiting: 7,
    });
    expect(read.nextCursor).toBe('6');
    expect(read.waiting).toBe(7);
    expect(read.entries).toHaveLength(2);
    expect(read.entries[0]).toMatchObject({
      base: { amount: 1.12, currency: 'USD' },
      payee: 'Bakery',
      recordedBy: 'Rana',
      at: '2026-12-25T09:00:00Z',
      hasGoods: true,
      own: false,
    });
    expect(read.entries[1]).toMatchObject({ base: null, own: true, withoutPin: true, at: base.createdAt });
  });
});

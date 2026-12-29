import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { toastMock, syncMovement, reasonList, typeSelection } = vi.hoisted(() => ({
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
  syncMovement: vi.fn(async () => undefined),
  reasonList: { current: {} as { list?: object; loading: boolean; failed: boolean } },
  typeSelection: {
    current: { enabled: undefined, loading: false } as {
      enabled: readonly string[] | undefined;
      loading: boolean;
      failed?: boolean;
      retry?: () => void;
    },
  },
}));

vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ title, children }: { title: string; children: React.ReactNode }) => (
    <div>
      <h1>{title}</h1>
      {children}
    </div>
  ),
}));
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: vi.fn(async () => Promise.reject(new TypeError('Failed to fetch'))) }));
vi.mock('../close-session/closeSessionWorkflow', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../close-session/closeSessionWorkflow')>()),
  resolveOpenSessionId: vi.fn(async () => 10),
}));
vi.mock('../../shared/services/reasons/useReasonList', () => ({
  useReasonList: () => reasonList.current,
}));
vi.mock('../cash-drop/cashMovementQueueSync', () => ({ syncCashMovementWithApi: syncMovement }));
vi.mock('./useRegisterTypeSelection', () => ({
  useRegisterTypeSelection: () => typeSelection.current,
}));

import RegisterScreen from './index';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useExpenseCategoryStore } from '../../shared/stores/expenseCategoryStore';
import { useStockPickStore } from '../../shared/stores/stockPickStore';
import { switchLanguage } from '../../test/i18n';

function oneCurrency() {
  useTillCurrencyStore.setState({
    base: { code: 'USD', minorUnits: 2, rate: '1' },
    currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }],
    drawerCurrency: 'USD',
    refresh: vi.fn(async () => undefined),
  });
}

describe('RegisterScreen', () => {
  beforeEach(() => {
    reasonList.current = {
      list: { kind: 'cash', reasons: [{ code: 'small_purchase' }, { label: 'Bank run' }] },
      loading: false,
      failed: false,
    };
    typeSelection.current = { enabled: undefined, loading: false };
    oneCurrency();
    useExpenseCategoryStore.setState({ categories: [], refresh: vi.fn(async () => undefined) });
    resetTradeDrawer();
    openTradeDrawer(10, '7', 4);
    useCashDrawerStore.setState({ sessionId: 10, movements: [], openingFloat: 0 });
  });

  afterEach(async () => {
    cleanup();
    resetTradeDrawer();
    vi.clearAllMocks();
    await switchLanguage('en');
  });

  it.each([
    { openingFloat: null, cashReadable: true },
    { openingFloat: 123, cashReadable: false },
  ])('hides unverified drawer amounts %j', (state) => {
    useCashDrawerStore.setState({
      ...state, movements: [{ id: 'm1', type: 'drop', amount: 45, at: '2026-12-15T08:00:00.000Z' }],
    });
    render(<RegisterScreen />);
    expect(screen.queryByText(/^Opening float$/, { selector: 'div' })).toBeNull();
    expect(screen.queryByText(/expected cash/i)).toBeNull();
    if (!state.cashReadable) expect(screen.queryByText(/45\.00/)).toBeNull();
  });

  it('groups the till events and hides the swap while the business takes one currency', () => {
    render(<RegisterScreen />);

    expect(screen.getByRole('heading', { level: 1, name: 'Register' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Opening float/i })).toBeNull();
    const drawer = screen.getByRole('region', { name: 'Drawer and safe' });
    expect(within(drawer).getByRole('button', { name: /Drop to safe/ })).toBeTruthy();
    expect(within(drawer).getByRole('button', { name: /Top up from safe/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Swap currencies/ })).toBeNull();
  });

  it('offers only the types the owner turned on in Dash', () => {
    typeSelection.current = { enabled: ['drop', 'expense', 'something_new'], loading: false };
    render(<RegisterScreen />);

    expect(screen.getByRole('button', { name: /Expense/ })).toBeTruthy();
    expect(screen.getByRole('button', { name: /Drop to safe/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Other payout/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Top up from safe/ })).toBeNull();
    expect(screen.queryByRole('region', { name: 'Money in' })).toBeNull();
  });

  it('hides waste, meals and used in service until the owner turns them on', () => {
    const refresh = vi.fn(async () => undefined);
    useStockPickStore.setState({ refresh });
    const { rerender } = render(<RegisterScreen />);
    expect(screen.queryByRole('region', { name: 'Stock' })).toBeNull();
    expect(refresh).not.toHaveBeenCalled();

    typeSelection.current = { enabled: ['waste', 'staff_meal'], loading: false };
    rerender(<RegisterScreen />);
    const stock = screen.getByRole('region', { name: 'Stock' });
    expect(within(stock).getByRole('button', { name: /Waste/ })).toBeTruthy();
    expect(within(stock).getByRole('button', { name: /Staff meal/ })).toBeTruthy();
    expect(within(stock).queryByRole('button', { name: /Used in service/ })).toBeNull();
    expect(refresh).toHaveBeenCalledWith(4);
  });

  it('says so when the owner turned every type off', () => {
    typeSelection.current = { enabled: [], loading: false };
    render(<RegisterScreen />);

    expect(screen.getByText(/No Register types are turned on/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Expense|Drop to safe|Cash in/ })).toBeNull();
  });

  it("offers no type and a retry when the owner's choice could not be read", () => {
    const retry = vi.fn();
    typeSelection.current = { enabled: undefined, loading: false, failed: true, retry };
    render(<RegisterScreen />);

    expect(screen.getByRole('alert').textContent).toMatch(/could not be read/);
    expect(screen.queryByRole('button', { name: /Expense|Drop to safe|Cash in/ })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(retry).toHaveBeenCalledTimes(1);
  });

  it("waits for the owner's choice before offering any type", () => {
    typeSelection.current = { enabled: undefined, loading: true };
    render(<RegisterScreen />);

    expect(screen.getByRole('status').textContent).toBe('Loading Register types');
    expect(screen.queryByRole('button', { name: /Expense|Drop to safe/ })).toBeNull();
  });

  it('offers the swap once the business takes a second currency', () => {
    useTillCurrencyStore.setState({
      currencies: [
        { code: 'USD', minorUnits: 2, rate: '1' },
        { code: 'LBP', minorUnits: 2, rate: '89500' },
      ],
    });
    render(<RegisterScreen />);
    expect(screen.getByRole('button', { name: /Swap currencies/ })).toBeTruthy();
  });

  it('records a top-up as cash in from the safe, with no reason asked', async () => {
    render(<RegisterScreen />);

    fireEvent.click(screen.getByRole('button', { name: /Top up from safe/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '50' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(syncMovement).toHaveBeenCalledWith(
      'paid_in',
      expect.objectContaining({
        source: 'safe',
        amount: 50,
        branch_id: 4,
        session_id: 10,
        employee_id: 7,
        operator_token: 'signed.employee.token',
      }),
      '101',
    );
    expect(toastMock.success).toHaveBeenCalledWith(
      expect.stringContaining('Top-up of'),
      expect.objectContaining({ action: expect.objectContaining({ label: 'Print slip' }) }),
    );
  });

  it.each(['drawer', 'PIN', 'tenant'])('keeps a successor form intact when the %s changes during a post', async change => {
    let finish!: () => void;
    syncMovement.mockImplementationOnce(() => new Promise<undefined>(resolve => { finish = () => resolve(undefined); }));
    render(<RegisterScreen />);
    const fill = (value: string) => {
      fireEvent.click(screen.getByRole('button', { name: /Top up from safe/ }));
      fireEvent.change(screen.getByLabelText('Amount'), { target: { value } });
    };
    fill('40');
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    act(() => {
      openTradeDrawer(change === 'drawer' ? 11 : 10, change === 'PIN' ? '8' : '7', 4,
        'signed.employee.token', change === 'tenant' ? 202 : 101);
    });
    fill('19');
    await act(async () => { finish(); });
    expect(screen.getByDisplayValue('19')).toBeTruthy();
    expect(toastMock.success).not.toHaveBeenCalled();
    expect(toastMock.warning).not.toHaveBeenCalled();
    expect(toastMock.error).not.toHaveBeenCalled();
    expect(useCashDrawerStore.getState().movements).toEqual([]);
  });

  it('records cash in from outside without a source', async () => {
    render(<RegisterScreen />);

    fireEvent.click(screen.getByRole('button', { name: /^Cash in/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '20' } });
    fireEvent.click(screen.getByRole('radio', { name: 'Bank run' }));
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    const payload = (syncMovement.mock.calls[0] as unknown[])[1] as Record<string, unknown>;
    expect(payload.source).toBeUndefined();
    expect(payload.reason).toBe('Bank run');
    expect(payload.note).toBeUndefined();
  });

  it('needs a reason for cash in, and a note with Other', async () => {
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: /^Cash in/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '20' } });
    const save = screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);

    fireEvent.click(screen.getByRole('radio', { name: 'Other' }));
    expect(save.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText('Note (required)'), { target: { value: ' Found in a jacket ' } });
    expect(save.disabled).toBe(false);
    fireEvent.click(save);

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(syncMovement).toHaveBeenCalledWith(
      'paid_in',
      expect.objectContaining({ reason: 'other', note: 'Found in a jacket' }),
      '101',
    );
    await waitFor(() => expect(save.disabled).toBe(true));
    expect((screen.getByRole('radio', { name: 'Other' }) as HTMLInputElement).checked).toBe(false);
  });

  it('keeps the reason and note on an entry made offline', async () => {
    syncMovement.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    useCashMovementQueueStore.setState({ queue: [] });
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: /^Other payout/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '6' } });
    fireEvent.click(screen.getByRole('radio', { name: 'Small purchase' }));
    fireEvent.change(screen.getByLabelText('Note (optional)'), { target: { value: 'ليمون' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(useCashMovementQueueStore.getState().queue).toHaveLength(1));
    expect(useCashMovementQueueStore.getState().queue[0].payload).toMatchObject({
      amount: 6,
      reason: 'small_purchase',
      note: 'ليمون',
    });
  });

  it('sends what a cashier types on a drop as its note', async () => {
    render(<RegisterScreen />);
    fireEvent.click(screen.getByRole('button', { name: /Drop to safe/ }));
    expect(screen.queryByRole('radio')).toBeNull();
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '80' } });
    fireEvent.change(screen.getByLabelText('Note (optional)'), { target: { value: 'Evening drop' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
    expect(syncMovement).toHaveBeenCalledWith(
      'drop',
      expect.objectContaining({ reason: null, note: 'Evening drop' }),
      '101',
    );
  });

  // A server that gives no cash list may not know the note field, and would
  // drop it without a word.
  describe('without the cash reason list', () => {
    beforeEach(() => {
      reasonList.current = { loading: false, failed: true };
      useCashMovementQueueStore.setState({ queue: [] });
    });

    const type = (name: RegExp, words: string, note: string) => {
      render(<RegisterScreen />);
      fireEvent.click(screen.getByRole('button', { name }));
      fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '6' } });
      const other = screen.queryByRole('radio', { name: 'Other' });
      if (other) fireEvent.click(other);
      fireEvent.change(screen.getByLabelText(note), { target: { value: words } });
      fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    };

    it.each([
      ['Other payout', /^Other payout/, 'paid_out', 'Note (required)'],
      ['Cash in', /^Cash in/, 'paid_in', 'Note (required)'],
      ['a drop', /Drop to safe/, 'drop', 'Note (optional)'],
      ['a top-up', /Top up from safe/, 'paid_in', 'Note (optional)'],
    ])('sends what was typed on %s as the reason', async (_name, button, action, note) => {
      type(button, ' Lemons ', note);
      await waitFor(() => expect(syncMovement).toHaveBeenCalledTimes(1));
      const [sentAs, payload] = syncMovement.mock.calls[0] as unknown as [string, Record<string, unknown>];
      expect(sentAs).toBe(action);
      expect(payload.reason).toBe('Lemons');
      expect(payload).not.toHaveProperty('note');
    });

    it('sends the same later when the entry is saved offline', async () => {
      const { buildRegisterEntryRequest } = await vi.importActual<
        typeof import('../cash-drop/cashMovementQueueSync')
      >('../cash-drop/cashMovementQueueSync');
      syncMovement.mockRejectedValueOnce(new TypeError('Failed to fetch'));
      type(/^Other payout/, 'Lemons', 'Note (required)');
      await waitFor(() => expect(useCashMovementQueueStore.getState().queue).toHaveLength(1));

      const { payload } = useCashMovementQueueStore.getState().queue[0];
      const sent = buildRegisterEntryRequest('paid_out', { ...payload, client_entry_id: payload.client_entry_id ?? '' });
      expect(sent).toMatchObject({ type: 'cash_out', reason: 'Lemons' });
      expect(sent.note).toBeUndefined();
    });

    it('still explains itself and needs the words', () => {
      render(<RegisterScreen />);
      fireEvent.click(screen.getByRole('button', { name: /^Other payout/ }));
      expect(screen.getByRole('alert').textContent).toContain('Pick Other and say what happened in the note');
      fireEvent.click(screen.getByRole('radio', { name: 'Other' }));
      expect((screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement).disabled).toBe(true);
    });
  });

  it('names the drawer currency in the toast of a business that takes one currency', async () => {
    useTillCurrencyStore.setState({
      base: { code: 'LBP', minorUnits: 2, rate: '1' },
      currencies: [{ code: 'LBP', minorUnits: 2, rate: '1' }],
      drawerCurrency: 'LBP',
    });
    render(<RegisterScreen />);

    fireEvent.click(screen.getByRole('button', { name: /Top up from safe/ }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '500000' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(toastMock.success).toHaveBeenCalledTimes(1));
    const shown = String((toastMock.success.mock.calls[0] as unknown[])[0]);
    expect(shown).toMatch(/LBP|ل\.ل/);
    expect(shown).not.toContain('$');
  });

  it('names the change given from a sale in the drawer list', () => {
    useCashDrawerStore.setState({
      cashReadable: true,
      movements: [{ id: 'm1', type: 'change', amount: 3, at: '2026-12-15T08:00:00.000Z' }],
    });
    render(<RegisterScreen />);

    const recent = screen.getByRole('region', { name: 'This drawer' });
    expect(within(recent).getByText('Change given')).toBeTruthy();
  });

  it('renders in Arabic', async () => {
    await switchLanguage('ar');
    render(<RegisterScreen />);

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('الصندوق');
    expect(screen.getByRole('button', { name: /إيداع في الخزنة/ })).toBeTruthy();
  });
});

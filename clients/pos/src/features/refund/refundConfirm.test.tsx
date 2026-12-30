import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
/**
 * A double-submitted refund pays the customer twice, so the confirm dialog
 * must be idempotent: disabled while in flight, guarded in the handler, and
 * re-armed after a definitive refusal so the cashier can retry.
 */
import React from 'react';
import { ApiError } from '@voxire/voxie/pos/orders/refunds/v1/client';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import i18n, { switchLanguage } from '../../test/i18n';
import { closeSessionWithFallback } from '../close-session/closeSessionWorkflow';
import RefundScreen from './index';

const refundAck = { refundId: '17', message: 'Refund processed' };
const refundClient = vi.hoisted(() => ({ processRefund: vi.fn() }));
const orderClient = vi.hoisted(() => ({ getOrderDetail: vi.fn() }));
const recordCashRefund = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
const params = vi.hoisted(() => ({ orderId: '7' }));
const flag = vi.hoisted(() => ({ on: false }));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.on,
}));

vi.mock('../../shared/services/reasons/useReasonList', () => ({
  useReasonList: () => ({
    list: { kind: 'refund', reasons: [{ code: 'wrong_item' }, { label: 'Cold coffee' }] },
    loading: false,
    failed: false,
  }),
}));

const getCurrentSession = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: (client: { name?: string }) => {
    if (client.name === 'SessionServiceClient') return { getCurrentSession };
    if (client.name === 'OrderRefundServiceClient') return refundClient;
    if (client.name === 'OrderServiceClient') return orderClient;
    return {};
  },
}));

vi.mock('react-router-dom', () => ({
  useParams: () => params,
  useNavigate: () => navigate,
}));

vi.mock('sonner', () => ({ toast: toastMock }));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

vi.mock('../../shared/components/ManagerRequired', () => ({ default: () => <div /> }));

vi.mock('../../shared/hooks/useCapabilities', () => ({
  useCapabilities: () => ({ canRefund: true }),
}));

import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer();
  getCurrentSession.mockReset().mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
  useCashDrawerStore.setState({ recordCashRefund });
});
afterEach(() => { cleanup(); resetTradeDrawer(); useTillCurrencyStore.getState().clear(); });

// Plain values: a failed check on an element prints the whole page, which takes minutes.
const isDisabled = (button: HTMLElement): boolean => (button as HTMLButtonElement).disabled;
const valueOf = (field: HTMLElement): string => (field as HTMLInputElement).value;

/** The Idempotency-Key header of each refund request, in order. */
function sentKeys(): unknown[] {
  return refundClient.processRefund.mock.calls.map((call) => call[1]?.headers?.['Idempotency-Key']);
}

async function openConfirmDialog() {
  render(<RefundScreen />);
  fireEvent.click(await screen.findByText('Issue Full Refund'));
  return screen.findByRole('button', { name: 'Refund' });
}

describe('RefundScreen confirm dialog', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    orderClient.getOrderDetail.mockResolvedValue({ order: { id: '7', sessionId: '23', paymentStatus: 'paid', total: 50 } });
    refundClient.processRefund.mockResolvedValue(refundAck);
  });

  afterEach(() => {
    params.orderId = '7';
    cleanup();
  });

  it.each([
    ['en', 'This order used a gift card and can’t be refunded here. No money was returned.'],
    ['ar', 'لا يمكن استرداد قيمة هذا الطلب هنا لأن الدفع شمل بطاقة هدية. لم يُردّ أي مبلغ.'],
    ['fr', 'Impossible de rembourser cette commande ici, car une carte cadeau a été utilisée. Aucun montant n’a été remboursé.'],
  ] as const)('explains a refused gift refund in %s without paying out', async (lang, message) => {
    await switchLanguage(lang);
    refundClient.processRefund.mockRejectedValueOnce(
      new ApiError(409, JSON.stringify({ message: 'Gift card payments cannot be refunded' })),
    );
    const { rerender } = render(<RefundScreen />);
    const issue = await screen.findByRole('button', { name: i18n.t('refund.issueFull') });
    fireEvent.click(issue);
    fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));
    expect((await screen.findByRole('alert')).textContent).toBe(message);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(issue).toHaveProperty('disabled', true);
    fireEvent.click(issue);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(refundClient.processRefund).toHaveBeenCalledTimes(1);
    expect(recordCashRefund).not.toHaveBeenCalled();
    expect(toastMock.success).not.toHaveBeenCalled();
    expect(navigate).not.toHaveBeenCalled();

    params.orderId = '8';
    orderClient.getOrderDetail.mockResolvedValueOnce({ order: { id: '8', sessionId: '23', paymentStatus: 'paid', total: 50 } });
    rerender(<RefundScreen />);
    expect(screen.queryByRole('alert')).toBeNull();
    const next = await screen.findByRole('button', { name: i18n.t('refund.issueFull') });
    expect(next).toHaveProperty('disabled', false);
    fireEvent.click(next);
    fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    expect(refundClient.processRefund).toHaveBeenLastCalledWith(expect.objectContaining({ orderId: '8' }), expect.objectContaining({ headers: { 'X-Business-Id': '101', 'Idempotency-Key': expect.any(String) } }));
  });

  it('sends one refund when confirm is double-clicked', async () => {
    // Never resolves during the test, so the second click lands mid-flight.
    let release: (() => void) | undefined;
    refundClient.processRefund.mockImplementation(
      () =>
        new Promise<typeof refundAck>((resolve) => {
          release = () => resolve(refundAck);
        })
    );

    const confirm = await openConfirmDialog();
    fireEvent.click(confirm);
    fireEvent.click(confirm);
    fireEvent.click(confirm);

    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(1));

    await waitFor(() => expect(release).toBeTypeOf('function'));
    release?.();
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
  });

  it('disables both dialog buttons while the refund is in flight', async () => {
    let release: (() => void) | undefined;
    refundClient.processRefund.mockImplementation(
      () =>
        new Promise<typeof refundAck>((resolve) => {
          release = () => resolve(refundAck);
        })
    );

    const confirm = await openConfirmDialog();
    fireEvent.click(confirm);

    await waitFor(() => expect((confirm as HTMLButtonElement).disabled).toBe(true));
    expect((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled).toBe(true);

    await waitFor(() => expect(release).toBeTypeOf('function'));
    release?.();
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
  });

  it('does not dismiss the dialog on an outside click while in flight', async () => {
    let release: (() => void) | undefined;
    refundClient.processRefund.mockImplementation(
      () =>
        new Promise<typeof refundAck>((resolve) => {
          release = () => resolve(refundAck);
        })
    );

    const confirm = await openConfirmDialog();
    fireEvent.click(confirm);
    await waitFor(() => expect((confirm as HTMLButtonElement).disabled).toBe(true));

    fireEvent.click(screen.getByRole('dialog'));
    expect(screen.getByRole('dialog')).toBeTruthy();

    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.getByRole('dialog')).toBeTruthy();

    await waitFor(() => expect(release).toBeTypeOf('function'));
    release?.();
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
  });

  it('keeps a partial refund and its close turn latched beyond a minute', async () => {
    let release!: () => void;
    refundClient.processRefund.mockImplementationOnce(() => new Promise(resolve => {
      release = () => resolve(refundAck);
    }));
    render(<RefundScreen />);
    fireEvent.click(await screen.findByText('Partial Refund'));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '5' } });
    fireEvent.click(screen.getByRole('button', { name: /Issue / }));
    const confirm = await screen.findByRole('button', { name: 'Refund' });
    vi.useFakeTimers();
    try {
      fireEvent.click(confirm);
      await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
      expect(refundClient.processRefund).toHaveBeenCalledOnce();
      const closeSession = vi.fn(async () => ({ message: 'Closed', replayed: false }));
      const close = closeSessionWithFallback({
        payload: { sessionId: 10, closingFloat: 0 },
        resolveSessionId: async () => 10,
        closeSession,
      });
      await act(async () => { await vi.advanceTimersByTimeAsync(61_000); });
      const disabled = confirm.hasAttribute('disabled');
      fireEvent.click(confirm);
      await act(async () => { await vi.advanceTimersByTimeAsync(1); });
      const closes = closeSession.mock.calls.length;
      await act(async () => {
        release();
        await vi.advanceTimersByTimeAsync(10);
        await close;
      });
      expect({ disabled, closes }).toEqual({ disabled: true, closes: 0 });
      expect(refundClient.processRefund).toHaveBeenCalledOnce();
      expect(closeSession).toHaveBeenCalledOnce();
      expect(recordCashRefund).toHaveBeenCalledWith(5, '7');
    } finally {
      vi.useRealTimers();
    }
  });

  it.each([408, 429, 503, 'connection', 'empty', 'zero', 'overflow', 'missing message', 'malformed'] as const)(
    'requires History review before another refund after %s', async outcome => {
      if (typeof outcome === 'number') {
        refundClient.processRefund.mockRejectedValueOnce(new ApiError(outcome, 'Retry later'));
      } else if (outcome === 'connection') {
        refundClient.processRefund.mockRejectedValueOnce(new TypeError('Failed to fetch'));
      } else {
        refundClient.processRefund.mockResolvedValueOnce({
          empty: {},
          zero: { ...refundAck, refundId: '0' },
          overflow: { ...refundAck, refundId: '9223372036854775808' },
          'missing message': { refundId: '17' },
          malformed: { ...refundAck, refundId: 17 },
        }[outcome]);
      }
      fireEvent.click(await openConfirmDialog());
      expect((await screen.findByRole('alert')).textContent).toMatch(/Check History/);
      expect(screen.queryByRole('dialog')).toBeNull();
      expect(screen.queryByRole('button', { name: 'Issue Full Refund' })).toBeNull();
      expect(refundClient.processRefund).toHaveBeenCalledOnce();
      expect(recordCashRefund).not.toHaveBeenCalled();
      expect(navigate).not.toHaveBeenCalled();
    }
  );

  it('sends a refund key and repeats the same key when the cashier retries an unconfirmed refund', async () => {
    refundClient.processRefund
      .mockRejectedValueOnce(new ApiError(503, 'Retry later'))
      .mockResolvedValueOnce(refundAck);

    fireEvent.click(await openConfirmDialog());
    expect((await screen.findByRole('alert')).textContent).toMatch(/Check History/);
    fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));

    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    const keys = sentKeys();
    expect(keys).toHaveLength(2);
    expect(keys[0]).toMatch(/^[0-9a-f-]{36}$/);
    expect(keys[1]).toBe(keys[0]);
    expect(recordCashRefund).toHaveBeenCalledOnce();
  });

  it('freezes the refund while it is unconfirmed, so the retry resends the first refund', async () => {
    refundClient.processRefund
      .mockRejectedValueOnce(new ApiError(503, 'Retry later'))
      .mockResolvedValueOnce(refundAck);

    fireEvent.click(await openConfirmDialog());
    expect((await screen.findByRole('alert')).textContent).toMatch(/Check History/);
    expect(screen.getAllByRole('button').map((button) => button.textContent)).toEqual(['Try the same refund again']);
    expect(screen.queryByRole('combobox')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));

    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    const [first, second] = refundClient.processRefund.mock.calls;
    expect(second[0]).toEqual(first[0]);
    expect(second[1]).toEqual(first[1]);
    expect(recordCashRefund).toHaveBeenCalledOnce();
  });

  it('offers nothing while the order is being read', async () => {
    let deliver: (detail: unknown) => void = () => {};
    orderClient.getOrderDetail.mockReturnValueOnce(new Promise((resolve) => { deliver = resolve; }));
    render(<RefundScreen />);
    expect(screen.getByRole('status').textContent).toBe('Loading the order…');
    expect(screen.queryAllByRole('button')).toHaveLength(0);

    await act(async () => {
      deliver({ order: { id: '7', sessionId: '23', paymentStatus: 'paid', total: 50, paymentMethod: 'card', cashPaid: 0, cashRefunded: 0 } });
    });
    expect(screen.queryByRole('status')).toBeNull();
    expect(isDisabled(screen.getByRole('button', { name: 'Issue Full Refund' }))).toBe(false);
  });

  describe('an order paid by card and cash', () => {
    const split = { id: '7', sessionId: '23', paymentStatus: 'paid', total: 100, paymentMethod: 'card', cashPaid: 40, cashRefunded: 0 };
    const cashField = () => screen.findByLabelText('Cash part') as Promise<HTMLInputElement>;
    const sent = () => refundClient.processRefund.mock.calls.map((call) => call[0]);
    beforeEach(() => orderClient.getOrderDetail.mockResolvedValue({ order: split }));

    it('starts a full refund from the cash that was paid, and books only that part', async () => {
      render(<RefundScreen />);
      expect((await cashField()).value).toBe('40');
      expect(screen.queryByRole('button', { name: 'Cash' })).toBeNull();
      fireEvent.click(screen.getByRole('button', { name: 'Issue Full Refund' }));
      expect(screen.getByRole('dialog').textContent).toMatch(/In cash: .*40.*other: .*60/);
      fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));

      await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
      expect(sent()).toEqual([expect.objectContaining({ amount: 100, cashAmount: 40 })]);
      expect(recordCashRefund).toHaveBeenCalledExactlyOnceWith(40, '7');
    });

    it('asks for the cash part of a partial refund, and refuses one it cannot give', async () => {
      render(<RefundScreen />);
      await cashField();
      fireEvent.click(screen.getByRole('button', { name: 'Partial Refund' }));
      fireEvent.change(screen.getByPlaceholderText('0.00'), { target: { value: '50' } });
      const issue = screen.getByRole('button', { name: /^Issue / });
      expect((await cashField()).value).toBe('');
      expect(issue).toHaveProperty('disabled', true);
      fireEvent.change(await cashField(), { target: { value: '41' } });
      expect(issue).toHaveProperty('disabled', true);
      expect(screen.getByText(i18n.t('refund.errors.cashPart'))).toBeTruthy();
      fireEvent.change(await cashField(), { target: { value: '0' } });
      expect(issue).toHaveProperty('disabled', false);
      fireEvent.click(issue);
      fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));

      await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
      expect(sent()).toEqual([expect.objectContaining({ amount: 50, cashAmount: 0 })]);
      expect(recordCashRefund).not.toHaveBeenCalled();
    });

    it('keeps the cash part as sent while the refund is unconfirmed', async () => {
      refundClient.processRefund.mockRejectedValueOnce(new ApiError(503, 'Retry later'));
      render(<RefundScreen />);
      fireEvent.change(await cashField(), { target: { value: '25' } });
      fireEvent.click(screen.getByRole('button', { name: 'Issue Full Refund' }));
      fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
      expect((await screen.findByRole('alert')).textContent).toMatch(/Check History/);
      expect(screen.queryByLabelText('Cash part')).toBeNull();
      expect(screen.getByText(/In cash: \$25\.00\. .*other: \$75\.00/)).toBeTruthy();
      fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));

      await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
      expect(sent()[0]).toMatchObject({ cashAmount: 25 });
      expect(sent()[1]).toEqual(sent()[0]);
      expect(recordCashRefund).toHaveBeenCalledExactlyOnceWith(25, '7');
    });

    it.each(['en', 'ar', 'fr'] as const)('says in %s when the cash was already given back, and reads what is left', async (lang) => {
      await switchLanguage(lang);
      try {
        refundClient.processRefund.mockRejectedValueOnce(new ApiError(409, JSON.stringify({
          message: 'The cash part is more than the cash left to refund on this order',
        })));
        render(<RefundScreen />);
        const field = (await screen.findByLabelText(i18n.t('refund.cashPart'))) as HTMLInputElement;
        orderClient.getOrderDetail.mockResolvedValue({ order: { ...split, cashRefunded: 30 } });
        fireEvent.click(screen.getByRole('button', { name: i18n.t('refund.issueFull') }));
        fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));

        const message = i18n.t('refund.errors.cashLeft');
        expect(message).not.toBe('refund.errors.cashLeft');
        expect((await screen.findByRole('alert')).textContent).toBe(message);
        await waitFor(() => expect(field.value).toBe('10'));
        expect(recordCashRefund).not.toHaveBeenCalled();
        expect(navigate).not.toHaveBeenCalled();
      } finally {
        await switchLanguage('en');
      }
    });
  });

  it('asks for the cash part when a cash refund is above the cash of the order', async () => {
    // Paid 12 with the tip, of which the order's 10 counts as cash.
    orderClient.getOrderDetail.mockResolvedValue({
      order: { id: '7', sessionId: '23', paymentStatus: 'paid', total: 10, amountPaid: 12, paymentMethod: 'cash', cashPaid: 10, cashRefunded: 0 },
    });
    render(<RefundScreen />);
    fireEvent.click(await screen.findByRole('button', { name: 'Partial Refund' }));
    const amount = screen.getByPlaceholderText('0.00');
    const issue = screen.getByRole('button', { name: /^Issue / });
    fireEvent.change(amount, { target: { value: '10' } });
    await waitFor(() => expect(issue).toHaveProperty('disabled', false));
    expect(screen.queryByLabelText('Cash part')).toBeNull();

    fireEvent.change(amount, { target: { value: '12' } });
    const field = screen.getByLabelText('Cash part');
    expect(field).toHaveProperty('value', '');
    expect(issue).toHaveProperty('disabled', true);
    expect(screen.getByText(/Up to .*10/)).toBeTruthy();
    fireEvent.change(field, { target: { value: '10' } });
    fireEvent.click(issue);
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));

    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    expect(refundClient.processRefund.mock.calls[0][0]).toMatchObject({ amount: 12, cashAmount: 10 });
    expect(recordCashRefund).toHaveBeenCalledExactlyOnceWith(10, '7');
  });

  it('gives back an order without cash only by card or another way', async () => {
    orderClient.getOrderDetail.mockResolvedValue({
      order: { id: '7', sessionId: '23', paymentStatus: 'paid', total: 50, paymentMethod: 'card', cashPaid: 0, cashRefunded: 0 },
    });
    render(<RefundScreen />);
    expect(await screen.findByText(i18n.t('refund.noCashLeft'))).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Cash' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Issue Full Refund' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    expect(refundClient.processRefund.mock.calls[0][0]).toMatchObject({ amount: 50, cashAmount: 0 });
    expect(recordCashRefund).not.toHaveBeenCalled();
  });

  describe('an order that cannot be read', () => {
    afterEach(() => switchLanguage('en'));

    it.each([
      ['en', 'Could not load this order, so it cannot be refunded yet. Check your connection and try again.', 'Try again'],
      ['ar', 'تعذّر تحميل هذا الطلب، لذلك لا يمكن استرداد قيمته الآن. تحقّق من الاتصال وحاول مرة أخرى.', 'حاول مرة أخرى'],
      ['fr', 'Impossible de charger cette commande : elle ne peut pas encore être remboursée. Vérifiez votre connexion et réessayez.', 'Réessayer'],
    ] as const)('offers in %s only to read it again, and then the refund it allows', async (lang, message, again) => {
      await switchLanguage(lang);
      orderClient.getOrderDetail
        .mockRejectedValueOnce(new TypeError('Failed to fetch'))
        .mockRejectedValueOnce(new ApiError(503, 'Retry later'))
        .mockResolvedValueOnce({
          order: { id: '7', sessionId: '23', paymentStatus: 'paid', total: 50, paymentMethod: 'card', cashPaid: 0, cashRefunded: 0 },
        });
      render(<RefundScreen />);
      for (const reads of [1, 2]) {
        expect((await screen.findByRole('alert')).textContent).toBe(message);
        expect(orderClient.getOrderDetail).toHaveBeenCalledTimes(reads);
        expect(screen.getAllByRole('button').map((button) => button.textContent)).toEqual([again]);
        expect(screen.queryByRole('combobox')).toBeNull();
        fireEvent.click(screen.getByRole('button', { name: again }));
        expect(screen.queryByRole('alert')).toBeNull();
      }

      // Paid by card: once it is read, cash is not among the choices.
      const issue = await screen.findByRole('button', { name: i18n.t('refund.issueFull') });
      expect(screen.queryByRole('alert')).toBeNull();
      expect(screen.queryByRole('button', { name: i18n.t('shared.paymentMethod.cash') })).toBeNull();
      fireEvent.click(issue);
      fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));
      await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
      expect(refundClient.processRefund.mock.calls[0][0]).toMatchObject({ amount: 50, cashAmount: 0 });
      expect(recordCashRefund).not.toHaveBeenCalled();
    });

    it.each([
      ['no order', {}],
      ['another order', { order: { id: '8', sessionId: '23', paymentStatus: 'paid', total: 90 } }],
    ])('treats an answer with %s as not read', async (_name, answer) => {
      orderClient.getOrderDetail.mockResolvedValue(answer);
      render(<RefundScreen />);
      expect((await screen.findByRole('alert')).textContent).toMatch(/Could not load this order/);
      expect(screen.queryByRole('button', { name: 'Issue Full Refund' })).toBeNull();
    });

    it.each([
      ['en', 403, 'You cannot view this order, so you cannot refund it. Ask a manager for the right to view orders.', 'Try again'],
      ['ar', 403, 'لا تملك صلاحية عرض هذا الطلب، لذلك لا يمكنك استرداد قيمته. اطلب من المدير صلاحية عرض الطلبات.', 'حاول مرة أخرى'],
      ['fr', 403, 'Vous n’avez pas le droit de consulter cette commande : vous ne pouvez pas la rembourser. Demandez ce droit à un responsable.', 'Réessayer'],
      ['en', 404, 'This order was not found, so it cannot be refunded.', null],
      ['ar', 404, 'لم يُعثر على هذا الطلب، لذلك لا يمكن استرداد قيمته.', null],
      ['fr', 404, 'Cette commande est introuvable : elle ne peut pas être remboursée.', null],
    ] as const)('says in %s what a %i means, and offers only what can help', async (lang, statusCode, message, again) => {
      await switchLanguage(lang);
      orderClient.getOrderDetail.mockRejectedValue(new ApiError(statusCode, '{}'));
      render(<RefundScreen />);
      expect((await screen.findByRole('alert')).textContent).toBe(message);
      expect(screen.queryAllByRole('button').map((button) => button.textContent)).toEqual(again ? [again] : []);
    });

    it('stops waiting for an answer that never comes, and reads the order on the next try', async () => {
      vi.useFakeTimers();
      try {
        orderClient.getOrderDetail.mockReturnValueOnce(new Promise(() => {}));
        render(<RefundScreen />);
        await act(async () => { await vi.advanceTimersByTimeAsync(9_000); });
        expect(screen.queryByRole('alert')).toBeNull();
        await act(async () => { await vi.advanceTimersByTimeAsync(1_000); });
        expect(screen.getByRole('alert').textContent).toMatch(/Check your connection/);
        fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
        await act(async () => { await vi.advanceTimersByTimeAsync(0); });
        expect(isDisabled(screen.getByRole('button', { name: 'Issue Full Refund' }))).toBe(false);
      } finally {
        vi.useRealTimers();
      }
    });

    it.each(['current', 'ORD-1A2B'])('asks for a valid order when there is none to read (%s)', (id) => {
      params.orderId = id;
      render(<RefundScreen />);
      expect(screen.getByRole('alert').textContent).toBe(i18n.t('refund.errors.selectOrder'));
      expect(screen.queryAllByRole('button')).toHaveLength(0);
      expect(orderClient.getOrderDetail).not.toHaveBeenCalled();
    });
  });

  describe('an order the server refunds in no way', () => {
    afterEach(() => switchLanguage('en'));
    const open = { status: 'open', paymentStatus: 'unpaid' };
    const onAccount = { status: 'paid', paymentStatus: 'paid', paymentMethod: 'on_account' };
    const voided = { status: 'voided', paymentStatus: 'unpaid', paymentMethod: 'cash' };

    it.each([
      ['en', 'an open order', open, 'This order is not paid in full yet, so it cannot be refunded.'],
      ['ar', 'an open order', open, 'لم يُدفع هذا الطلب بالكامل بعد، لذلك لا يمكن استرداد قيمته.'],
      ['fr', 'an open order', open, 'Cette commande n’est pas encore entièrement payée : elle ne peut pas être remboursée.'],
      ['en', 'an order on account', onAccount, 'This order is on the customer’s account, so it cannot be refunded here.'],
      ['ar', 'an order on account', onAccount, 'هذا الطلب مسجّل على حساب العميل، لذلك لا يمكن استرداد قيمته هنا.'],
      ['fr', 'an order on account', onAccount, 'Cette commande est sur le compte du client : elle ne peut pas être remboursée ici.'],
      ['en', 'a voided order', voided, 'This order was voided or cancelled, so it cannot be refunded.'],
      ['ar', 'a voided order', voided, 'أُبطل هذا الطلب أو أُلغي، لذلك لا يمكن استرداد قيمته.'],
      ['fr', 'a voided order', voided, 'Cette commande a été invalidée ou annulée : elle ne peut pas être remboursée.'],
    ] as const)('says only why in %s for %s', async (lang, _name, facts, message) => {
      await switchLanguage(lang);
      orderClient.getOrderDetail.mockResolvedValue({ order: { id: '7', sessionId: '23', total: 50, ...facts } });
      render(<RefundScreen />);
      expect((await screen.findByRole('alert')).textContent).toBe(message);
      expect(screen.queryAllByRole('button')).toHaveLength(0);
      expect(screen.queryByRole('combobox')).toBeNull();
    });

    it('still says that an order was already refunded in full', async () => {
      orderClient.getOrderDetail.mockResolvedValue({ order: {
        id: '7', sessionId: '23', status: 'refunded', paymentStatus: 'refunded', total: 50, paymentMethod: 'cash',
        cashPaid: 50, cashRefunded: 50, refunded: 50,
      } });
      render(<RefundScreen />);
      expect(await screen.findByText(i18n.t('refund.nothingLeft'))).toBeTruthy();
      expect(isDisabled(screen.getByRole('button', { name: 'Issue Full Refund' }))).toBe(true);
    });
  });

  describe('typed amounts', () => {
    afterEach(() => switchLanguage('en'));

    async function typePartial(lang: 'en' | 'ar' | 'fr', typed: string): Promise<HTMLElement> {
      await switchLanguage(lang);
      render(<RefundScreen />);
      fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.partial') }));
      fireEvent.change(screen.getByPlaceholderText('0.00'), { target: { value: typed } });
      // The button names the amount, which is what each case is about.
      const [send] = screen.getAllByRole('button').slice(-1);
      return send;
    }

    it.each([
      ['en', '1,50', 1.5],
      ['ar', '1,50', 1.5],
      ['fr', '1,50', 1.5],
      ['en', '1,500', 1500],
      ['ar', '1,500', 1500],
      ['ar', '\u0661\u0662\u066b\u0665', 12.5],
    ] as const)('sends in %s the amount %s as %s', async (lang, typed, amount) => {
      const send = await typePartial(lang, typed);
      expect(isDisabled(send)).toBe(false);
      fireEvent.click(send);
      fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));
      await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(1));
      expect(refundClient.processRefund.mock.calls[0][0]).toMatchObject({ amount, cashAmount: amount });
    });

    it.each([
      ['fr', '1,500', 'refund.errors.twoWays'],
      ['en', '1.500', 'refund.errors.decimals'],
      ['ar', '1.500', 'refund.errors.decimals'],
      ['fr', '1.500', 'refund.errors.decimals'],
      ['en', '12.345', 'refund.errors.decimals'],
      ['en', '1.500.000', 'refund.errors.separators'],
      ['ar', '1 500', 'refund.errors.separators'],
      ['fr', '1,500,000', 'refund.errors.separators'],
      ['en', '0', 'refund.errors.amountRequired'],
    ] as const)('refuses in %s the amount %s and says why', async (lang, typed, key) => {
      const send = await typePartial(lang, typed);
      expect(isDisabled(send)).toBe(true);
      expect(i18n.exists(key)).toBe(true);
      expect(screen.getByText(i18n.t(key))).toBeTruthy();
    });
  });

  it('reads the cash part the same way, and refuses a third decimal', async () => {
    orderClient.getOrderDetail.mockResolvedValue({
      order: { id: '7', sessionId: '23', paymentStatus: 'paid', total: 100, paymentMethod: 'card', cashPaid: 40, cashRefunded: 0, refunded: 0 },
    });
    render(<RefundScreen />);
    const field = await screen.findByLabelText('Cash part');
    const issue = screen.getByRole('button', { name: 'Issue Full Refund' });
    fireEvent.change(field, { target: { value: '12.345' } });
    expect(isDisabled(issue)).toBe(true);
    expect(screen.getByText(i18n.t('refund.errors.decimals'))).toBeTruthy();
    fireEvent.change(field, { target: { value: '12,50' } });
    fireEvent.click(issue);
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(1));
    expect(refundClient.processRefund.mock.calls[0][0]).toMatchObject({ amount: 100, cashAmount: 12.5 });
  });

  it('shows every amount in the currency of the drawer', async () => {
    useTillCurrencyStore.getState().setDrawerCurrency('LBP');
    orderClient.getOrderDetail.mockResolvedValue({
      order: { id: '7', sessionId: '23', paymentStatus: 'paid', total: 900000, paymentMethod: 'card', cashPaid: 400000, cashRefunded: 0, refunded: 0 },
    });
    const { container } = render(<RefundScreen />);
    await screen.findByLabelText('Cash part');
    expect(container.textContent).toMatch(/Up to LBP.400,000/);
    fireEvent.click(screen.getByRole('button', { name: 'Issue Full Refund' }));
    expect(screen.getByRole('dialog').textContent).toMatch(/In cash: LBP.400,000\. .*other: LBP.500,000/);
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    fireEvent.click(screen.getByRole('button', { name: 'Partial Refund' }));
    fireEvent.change(screen.getByLabelText('Amount'), { target: { value: '150,000' } });
    expect(screen.getByRole('button', { name: /^Issue LBP.150,000$/ })).toBeTruthy();
    expect(container.textContent).not.toContain('$');
  });

  describe('an order refunded in part before', () => {
    const order = { id: '7', sessionId: '23', paymentStatus: 'paid', total: 100, paymentMethod: 'card', cashPaid: 40, cashRefunded: 0, refunded: 80 };

    it('gives back in full only what is left', async () => {
      orderClient.getOrderDetail.mockResolvedValue({ order });
      render(<RefundScreen />);
      // Of the 40 in cash, no more than the 20 left can go back.
      expect(valueOf(await screen.findByLabelText('Cash part'))).toBe('20');
      fireEvent.click(screen.getByRole('button', { name: 'Issue Full Refund' }));
      fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
      await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(1));
      expect(refundClient.processRefund.mock.calls[0][0]).toMatchObject({ amount: 20, cashAmount: 20 });
    });

    it('offers no full refund once nothing is left', async () => {
      orderClient.getOrderDetail.mockResolvedValue({ order: { ...order, refunded: 100 } });
      render(<RefundScreen />);
      expect(await screen.findByText(i18n.t('refund.nothingLeft'))).toBeTruthy();
      expect(isDisabled(screen.getByRole('button', { name: 'Issue Full Refund' }))).toBe(true);
    });

    it.each(['en', 'ar', 'fr'] as const)('says in %s when the refund is more than what is left, and reads the order again', async (lang) => {
      await switchLanguage(lang);
      try {
        orderClient.getOrderDetail.mockResolvedValueOnce({ order: { ...order, refunded: 0 } }).mockResolvedValue({ order });
        refundClient.processRefund.mockRejectedValueOnce(
          new ApiError(400, JSON.stringify({ message: 'Refund exceeds order total' })),
        );
        render(<RefundScreen />);
        const field = await screen.findByLabelText(i18n.t('refund.cashPart'));
        expect(valueOf(field)).toBe('40');
        fireEvent.click(screen.getByRole('button', { name: i18n.t('refund.issueFull') }));
        fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));

        expect(i18n.exists('refund.errors.tooMuch')).toBe(true);
        expect((await screen.findByRole('alert')).textContent).toBe(i18n.t('refund.errors.tooMuch'));
        expect(screen.queryByRole('dialog')).toBeNull();
        expect(toastMock.error).not.toHaveBeenCalled();
        await waitFor(() => expect(valueOf(field)).toBe('20'));
        expect(recordCashRefund).not.toHaveBeenCalled();
      } finally {
        await switchLanguage('en');
      }
    });
  });

  it('unlocks the refund when the retry of a lost answer is refused, and keeps its key', async () => {
    refundClient.processRefund
      .mockRejectedValueOnce(new ApiError(503, 'Retry later'))
      .mockRejectedValueOnce(new ApiError(400, JSON.stringify({ message: 'Refund exceeds order total' })))
      .mockResolvedValueOnce(refundAck);
    fireEvent.click(await openConfirmDialog());
    expect((await screen.findByRole('alert')).textContent).toMatch(/Check History/);
    fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));

    expect(await screen.findByText(i18n.t('refund.errors.tooMuch'))).toBeTruthy();
    // One message, and the screen works again.
    expect(screen.getAllByRole('alert')).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Try the same refund again' })).toBeNull();
    const issue = screen.getByRole('button', { name: 'Issue Full Refund' });
    expect(isDisabled(issue)).toBe(false);
    expect(recordCashRefund).not.toHaveBeenCalled();
    fireEvent.click(issue);
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    expect(new Set(sentKeys()).size).toBe(1);
    expect(sentKeys()).toHaveLength(3);
  });

  it('keeps the amounts of an open confirm window when the order is read again', async () => {
    const paidInCash = { id: '7', sessionId: '23', paymentStatus: 'paid', total: 50, paymentMethod: 'cash', cashPaid: 50, cashRefunded: 0, refunded: 0 };
    let deliver: (detail: unknown) => void = () => {};
    orderClient.getOrderDetail
      .mockResolvedValueOnce({ order: paidInCash })
      .mockReturnValueOnce(new Promise((resolve) => { deliver = resolve; }));
    refundClient.processRefund
      .mockRejectedValueOnce(new ApiError(400, JSON.stringify({ message: 'Refund exceeds order total' })))
      .mockResolvedValueOnce(refundAck);
    fireEvent.click(await openConfirmDialog());
    await screen.findByText(i18n.t('refund.errors.tooMuch'));
    fireEvent.click(screen.getByRole('button', { name: 'Issue Full Refund' }));
    const dialog = await screen.findByRole('dialog');
    expect(dialog.textContent).toMatch(/In cash: \$50\.00\. .*other: \$0\.00/);

    await act(async () => { deliver({ order: { ...paidInCash, cashRefunded: 50, refunded: 50 } }); });
    expect(await screen.findByText(i18n.t('refund.noCashLeft'))).toBeTruthy();
    expect(dialog.textContent).toMatch(/In cash: \$50\.00\. .*other: \$0\.00/);
    fireEvent.click(screen.getByRole('button', { name: 'Refund' }));
    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(2));
    expect(refundClient.processRefund.mock.calls[1][0]).toMatchObject({ amount: 50, cashAmount: 50 });
  });

  it('says when a full refund has no total to give back', async () => {
    orderClient.getOrderDetail.mockResolvedValue({ order: { id: '7', sessionId: '23', paymentStatus: 'paid' } });
    render(<RefundScreen />);
    fireEvent.click(await screen.findByRole('button', { name: 'Issue Full Refund' }));
    expect(toastMock.error).toHaveBeenCalledWith(i18n.t('refund.errors.totalUnknown'));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(refundClient.processRefund).not.toHaveBeenCalled();
  });

  it('uses a new refund key for another order', async () => {
    const { rerender } = render(<RefundScreen />);
    fireEvent.click(await screen.findByText('Issue Full Refund'));
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));

    params.orderId = '8';
    orderClient.getOrderDetail.mockResolvedValue({ order: { id: '8', sessionId: '23', paymentStatus: 'paid', total: 50 } });
    rerender(<RefundScreen />);
    fireEvent.click(await screen.findByText('Issue Full Refund'));
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(2));
    const [first, second] = sentKeys();
    expect(second).not.toBe(first);
  });

  it.each([
    ['en', 'Open a register at this location to refund cash. No money was returned.'],
    ['ar', 'افتح جلسة الصندوق في هذا الموقع لردّ المبلغ نقدًا. لم يُردّ أي مبلغ.'],
    ['fr', 'Ouvrez la caisse à cet emplacement pour rembourser en espèces. Aucun montant n’a été remboursé.'],
  ] as const)('says in %s that a cash refund needs an open register here, without paying out', async (lang, message) => {
    await switchLanguage(lang);
    refundClient.processRefund.mockRejectedValueOnce(
      new ApiError(409, JSON.stringify({ message: 'Open a register at this location to refund cash' })),
    );
    render(<RefundScreen />);
    fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.issueFull') }));
    fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));

    expect((await screen.findByRole('alert')).textContent).toBe(message);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(recordCashRefund).not.toHaveBeenCalled();
    expect(toastMock.success).not.toHaveBeenCalled();
    expect(navigate).not.toHaveBeenCalled();
    await switchLanguage('en');
  });

  it('re-enables confirm after a definitive refusal so the cashier can retry', async () => {
    refundClient.processRefund
      .mockRejectedValueOnce(new ApiError(422, '{"message":"Refused"}'))
      .mockResolvedValueOnce(refundAck);

    const confirm = await openConfirmDialog();
    fireEvent.click(confirm);

    await waitFor(() => expect(toastMock.error).toHaveBeenCalledWith('Refused'));
    // Dialog stays open and the button is live again.
    expect((confirm as HTMLButtonElement).disabled).toBe(false);
    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(1));

    fireEvent.click(confirm);

    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(2));
    expect(navigate).toHaveBeenCalledWith('/receipts');
    const [first, second] = sentKeys();
    expect(second).toBe(first);
  });

  it('shows Arabic labels but records the reason the server knows', async () => {
    await switchLanguage('ar');
    render(<RefundScreen />);

    const reason = (await screen.findByRole('combobox')) as HTMLSelectElement;
    expect(screen.getByRole('option', { name: 'صنف خاطئ' })).toBeTruthy();
    fireEvent.change(reason, { target: { value: 'Wrong item' } });

    fireEvent.click(screen.getByRole('button', { name: 'إجراء استرداد كامل' }));
    fireEvent.click(await screen.findByRole('button', { name: 'استرداد' }));

    await waitFor(() =>
      expect(refundClient.processRefund).toHaveBeenCalledWith(
        expect.objectContaining({ reason: 'Wrong item' }), { headers: { 'X-Business-Id': '101', 'Idempotency-Key': expect.any(String) } }
      )
    );
    expect(toastMock.success).toHaveBeenCalledWith('تم الاسترداد');
  });
});

describe('a refund without an answer, after the screen is gone', () => {
  const split = {
    id: '7', sessionId: '23', paymentStatus: 'paid', total: 100, paymentMethod: 'card', cashPaid: 40, cashRefunded: 0, refunded: 0,
  };
  const lost = new ApiError(503, 'Retry later');
  const stored = () => localStorage.getItem('pos-refund-sent:101:7');
  const buttons = () => screen.getAllByRole('button').map((button) => button.textContent);

  /** Asks for 30 back, 10 of it in cash. */
  async function sendPart(container?: HTMLElement) {
    render(<RefundScreen />, { container });
    fireEvent.click(await screen.findByRole('button', { name: 'Partial Refund' }));
    fireEvent.change(screen.getByPlaceholderText('0.00'), { target: { value: '30' } });
    fireEvent.change(screen.getByLabelText('Cash part'), { target: { value: '10' } });
    fireEvent.change(screen.getByRole('combobox'), { target: { value: 'Wrong item' } });
    fireEvent.click(screen.getByRole('button', { name: /^Issue / }));
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
  }
  async function sendWithoutAnswer() {
    refundClient.processRefund.mockRejectedValueOnce(lost);
    await sendPart();
    await screen.findByText(i18n.t('refund.unconfirmed'));
    cleanup();
  }

  beforeEach(() => {
    vi.clearAllMocks();
    refundClient.processRefund.mockReset().mockResolvedValue(refundAck);
    orderClient.getOrderDetail.mockReset().mockResolvedValue({ order: split });
  });
  afterEach(async () => {
    params.orderId = '7';
    await switchLanguage('en');
  });

  it('can only be sent again as it was, with the same key', async () => {
    await sendWithoutAnswer();
    render(<RefundScreen />);
    await act(async () => {});
    expect(buttons()).toEqual(['Try the same refund again']);
    fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));

    const [first, second] = refundClient.processRefund.mock.calls;
    expect(first[0]).toEqual({ orderId: '7', amount: 30, cashAmount: 10, reason: 'Wrong item' });
    expect(second).toEqual(first);
    expect(recordCashRefund).toHaveBeenCalledExactlyOnceWith(10, '7');
    expect(stored()).toBeNull();
  });

  it('is answered once: the next refund of the order is a new one', async () => {
    await sendWithoutAnswer();
    render(<RefundScreen />);
    fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    cleanup();
    await sendPart();
    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(3));
    const [first, second, third] = sentKeys();
    expect(second).toBe(first);
    expect(third).not.toBe(first);
    await waitFor(() => expect(stored()).toBeNull());
  });

  it.each([
    ['en', 'Refund that was sent', 'In cash: $10.00. By card or other: $20.00.'],
    ['ar', 'الاسترداد الذي أُرسل', 'نقدًا: ⁨$10.00⁩. بالبطاقة أو بطريقة أخرى: ⁨$20.00⁩.'],
    ['fr', 'Remboursement envoyé', 'En espèces : $10.00. Par carte ou autre : $20.00.'],
  ] as const)('shows in %s what was sent', async (lang, title, parts) => {
    await sendWithoutAnswer();
    await switchLanguage(lang);
    render(<RefundScreen />);
    await act(async () => {});
    expect(screen.getByText(title)).toBeTruthy();
    expect(document.body.textContent).toContain(parts);
  });

  it('can be sent again when the order cannot be read', async () => {
    await sendWithoutAnswer();
    orderClient.getOrderDetail.mockRejectedValue(new TypeError('Failed to fetch'));
    render(<RefundScreen />);
    await act(async () => {});
    fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    expect(new Set(sentKeys()).size).toBe(1);
  });

  it('is found when the screen was left before the answer', async () => {
    let answer: (ack: typeof refundAck) => void = () => {};
    refundClient.processRefund.mockReturnValueOnce(new Promise((resolve) => { answer = resolve; }));
    await sendPart();
    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(1));
    cleanup();
    await act(async () => { answer(refundAck); });
    // The answer came to a screen that is gone, so its cash is not booked yet.
    expect(recordCashRefund).not.toHaveBeenCalled();
    render(<RefundScreen />);
    fireEvent.click(await screen.findByRole('button', { name: 'Try the same refund again' }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    expect(new Set(sentKeys()).size).toBe(1);
    expect(recordCashRefund).toHaveBeenCalledExactlyOnceWith(10, '7');
  });

  it('is found by the next person at the till', async () => {
    await sendWithoutAnswer();
    openTradeDrawer(10, '4');
    render(<RefundScreen />);
    await act(async () => {});
    expect(buttons()).toEqual(['Try the same refund again']);
  });

  it('stays with its business and its order', async () => {
    await sendWithoutAnswer();
    params.orderId = '8';
    orderClient.getOrderDetail.mockResolvedValue({ order: { ...split, id: '8' } });
    render(<RefundScreen />);
    expect(await screen.findByRole('button', { name: 'Issue Full Refund' })).toBeTruthy();
    cleanup();
    params.orderId = '7';
    orderClient.getOrderDetail.mockResolvedValue({ order: split });
    openTradeDrawer(10, '3', 1, 'signed.employee.token', 202);
    render(<RefundScreen />);
    expect(await screen.findByRole('button', { name: 'Issue Full Refund' })).toBeTruthy();
  });

  it('shows the refund another tab sent meanwhile', async () => {
    render(<RefundScreen />);
    fireEvent.click(await screen.findByRole('button', { name: 'Issue Full Refund' }));
    const sent = { key: 'other-tab', amount: 30, cash: 10, reason: 'Wrong item' };
    localStorage.setItem('pos-refund-sent:101:7', JSON.stringify(sent));
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
    expect(await screen.findByRole('button', { name: 'Try the same refund again' })).toBeTruthy();
    expect(refundClient.processRefund).not.toHaveBeenCalled();

    // The other tab gets its answer and books the cash, then this one asks again.
    localStorage.removeItem('pos-refund-sent:101:7');
    orderClient.getOrderDetail.mockResolvedValue({ order: { ...split, cashRefunded: 10, refunded: 30 } });
    fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));
    expect(await screen.findByRole('button', { name: 'Issue Full Refund' })).toBeTruthy();
    expect(screen.getByText('Already refunded on this order: $30.00')).toBeTruthy();
    expect(refundClient.processRefund).not.toHaveBeenCalled();
    expect(recordCashRefund).not.toHaveBeenCalled();
    expect(stored()).toBeNull();
  });

  it('is settled in every tab once one of them has the answer', async () => {
    const tabs = [document.createElement('div'), document.createElement('div')].map((container) => {
      document.body.append(container);
      return { container, on: within(container) };
    });
    const [a, b] = tabs;
    const retry = { name: 'Try the same refund again' };
    refundClient.processRefund.mockRejectedValueOnce(lost);
    await sendPart(a.container);
    await a.on.findByRole('button', retry);
    render(<RefundScreen />, { container: b.container });

    // The other tab hears that this refund was never recorded, and makes another one.
    refundClient.processRefund.mockRejectedValueOnce(new ApiError(400, JSON.stringify({ message: 'Refund exceeds order total' })));
    fireEvent.click(b.on.getByRole('button', retry));
    expect(await b.on.findByText(i18n.t('refund.errors.tooMuch'))).toBeTruthy();
    fireEvent.click(await b.on.findByRole('button', { name: 'Issue Full Refund' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    expect(sentKeys()).toHaveLength(3);
    expect(stored()).toBeNull();

    orderClient.getOrderDetail.mockResolvedValue({ order: { ...split, cashRefunded: 10, refunded: 50 } });
    fireEvent.click(a.on.getByRole('button', retry));
    expect(await a.on.findByText('Already refunded on this order: $50.00')).toBeTruthy();
    expect(a.on.queryByRole('button', retry)).toBeNull();
    expect(sentKeys()).toHaveLength(3);
    expect(stored()).toBeNull();

    // What this tab sends next is a refund of its own.
    navigate.mockClear();
    fireEvent.click(a.on.getByRole('button', { name: /^Issue / }));
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    expect(new Set(sentKeys()).size).toBe(3);
    for (const { container } of tabs) container.remove();
  });

  it.each([
    ['en', 'Already refunded on this order: $30.00'],
    ['ar', 'المبلغ المُستردّ سابقًا من هذا الطلب: ⁨$30.00⁩'],
    ['fr', 'Déjà remboursé sur cette commande : $30.00'],
  ] as const)('shows in %s what the order gave back so far, read after the lost answer', async (lang, text) => {
    await switchLanguage(lang);
    refundClient.processRefund.mockRejectedValueOnce(lost);
    render(<RefundScreen />);
    const issue = await screen.findByRole('button', { name: i18n.t('refund.issueFull') });
    orderClient.getOrderDetail.mockResolvedValue({ order: { ...split, cashRefunded: 10, refunded: 30 } });
    fireEvent.click(issue);
    fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));
    expect(await screen.findByText(i18n.t('refund.unconfirmed'))).toBeTruthy();
    expect(await screen.findByText(text)).toBeTruthy();
  });

  it.each([
    [400, 'Refund exceeds order total', 'refund.errors.tooMuch'],
    [400, 'Cash part is more than the refund', 'refund.errors.cashPart'],
    [409, 'The cash part is more than the cash left to refund on this order', 'refund.errors.cashLeft'],
    [409, 'Open a register at this location to refund cash', 'refund.errors.registerRequired'],
    [409, 'Order has not been paid', 'refund.notPaid'],
    [409, "This order is on the customer's account, so it is not refunded from the drawer", 'refund.onAccount'],
    [409, 'Gift card payments cannot be refunded', 'refund.giftCardUnavailable'],
    [403, 'Your POS settings do not allow refunds', 'pinSettings.noRefunds'],
  ])('is settled by the refusal %s %s', async (status, message, text) => {
    await sendWithoutAnswer();
    render(<RefundScreen />);
    refundClient.processRefund.mockRejectedValueOnce(new ApiError(status, JSON.stringify({ message })));
    fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));
    await waitFor(() => expect(screen.getByRole('alert').textContent).toBe(i18n.t(text)));
    expect(stored()).toBeNull();
    expect(recordCashRefund).not.toHaveBeenCalled();
    expect(screen.queryByRole('button', { name: 'Try the same refund again' })).toBeNull();
  });

  it.each([
    ['a refusal that answers the first try too', 400, 'Refund exceeds order total', false],
    ['a refusal that says nothing about the first try', 403, 'Permission denied', true],
    ['a key the server holds for something else', 409, 'This refund key was already used for a different refund', true],
    ['no answer again', 503, 'Retry later', true],
  ])('after %s, is kept: %s %s %s', async (_name, status, message, kept) => {
    await sendWithoutAnswer();
    render(<RefundScreen />);
    refundClient.processRefund.mockRejectedValueOnce(new ApiError(status, JSON.stringify({ message })));
    fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));
    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(stored() !== null).toBe(kept));
    cleanup();
    render(<RefundScreen />);
    expect(await screen.findByRole('button', { name: kept ? 'Try the same refund again' : 'Issue Full Refund' })).toBeTruthy();
  });

  it('is not kept when the server refuses the first try', async () => {
    refundClient.processRefund.mockRejectedValueOnce(new ApiError(403, JSON.stringify({ message: 'Permission denied' })));
    await sendPart();
    await waitFor(() => expect(toastMock.error).toHaveBeenCalled());
    expect(stored()).toBeNull();
  });

  it.each(['en', 'ar', 'fr'] as const)('says in %s that a refund this device cannot store was not sent', async (lang) => {
    await switchLanguage(lang);
    render(<RefundScreen />);
    fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.issueFull') }));
    const store = localStorage.setItem.bind(localStorage);
    const write = vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
      if (key.startsWith('pos-refund-sent')) throw new Error('QuotaExceededError');
      store(key, value);
    });
    try {
      fireEvent.click(await screen.findByRole('button', { name: i18n.t('refund.confirm') }));
      await waitFor(() => expect(toastMock.error).toHaveBeenCalledWith(i18n.t('refund.errors.notStored')));
    } finally {
      write.mockRestore();
    }
    expect(refundClient.processRefund).not.toHaveBeenCalled();
  });
});

describe('RefundScreen reason, with the Register on', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    flag.on = true;
    orderClient.getOrderDetail.mockResolvedValue({ order: { id: '7', sessionId: '23', paymentStatus: 'paid', total: 50 } });
    refundClient.processRefund.mockResolvedValue(refundAck);
  });

  afterEach(() => {
    params.orderId = '7';
    cleanup();
    flag.on = false;
  });

  it('freezes a partial amount and the chosen reason while the refund is unconfirmed', async () => {
    refundClient.processRefund
      .mockRejectedValueOnce(new ApiError(503, 'Retry later'))
      .mockResolvedValueOnce(refundAck);
    render(<RefundScreen />);
    fireEvent.click(await screen.findByRole('button', { name: 'Partial Refund' }));
    fireEvent.change(screen.getByPlaceholderText('0.00'), { target: { value: '12' } });
    fireEvent.click(screen.getByRole('radio', { name: 'Cold coffee' }));
    fireEvent.click(screen.getByRole('button', { name: /^Issue / }));
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));
    expect((await screen.findByRole('alert')).textContent).toMatch(/Check History/);

    expect(screen.queryByPlaceholderText('0.00')).toBeNull();
    expect(screen.queryByRole('radio')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Try the same refund again' }));

    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    const [first, second] = refundClient.processRefund.mock.calls;
    expect(first[0]).toMatchObject({ amount: 12, reason: 'Cold coffee' });
    expect(second).toEqual(first);
  });

  it("sends the owner's reason and the note", async () => {
    render(<RefundScreen />);
    const issue = await screen.findByRole('button', { name: 'Issue Full Refund' });
    expect(issue).toHaveProperty('disabled', true);

    fireEvent.click(screen.getByRole('radio', { name: 'Cold coffee' }));
    fireEvent.change(screen.getByLabelText('Note (optional)'), { target: { value: 'Table 4' } });
    fireEvent.click(issue);
    fireEvent.click(await screen.findByRole('button', { name: 'Refund' }));

    await waitFor(() => expect(refundClient.processRefund).toHaveBeenCalledTimes(1));
    expect(refundClient.processRefund).toHaveBeenCalledWith({
      orderId: '7',
      amount: 50,
      cashAmount: 50,
      reason: 'Cold coffee',
      note: 'Table 4',
    }, { headers: { 'X-Business-Id': '101', 'Idempotency-Key': expect.any(String) } });
  });

  it('holds the refund until Other has a note', async () => {
    render(<RefundScreen />);
    const issue = await screen.findByRole('button', { name: 'Issue Full Refund' });
    fireEvent.click(screen.getByRole('radio', { name: 'Other' }));
    expect(issue).toHaveProperty('disabled', true);
    fireEvent.change(screen.getByLabelText('Note (required)'), { target: { value: '   ' } });
    expect(issue).toHaveProperty('disabled', true);
    fireEvent.change(screen.getByLabelText('Note (required)'), { target: { value: 'Card declined twice' } });
    expect(issue).toHaveProperty('disabled', false);
  });
});

it.each(['closing', 'wrong business', 'changed drawer', 'matching'])('guards historical refund under the current payout drawer (%s)', async variant => {
  vi.clearAllMocks();
  orderClient.getOrderDetail.mockResolvedValue({ order: {
    id: '7', sessionId: '23', paymentStatus: 'paid', total: 50, ownerId: variant === 'wrong business' ? '202' : '101',
  } });
  refundClient.processRefund.mockReset().mockImplementationOnce(async () => {
    if (variant === 'changed drawer') openTradeDrawer(11);
    return refundAck;
  });
  const confirm = await openConfirmDialog();
  if (variant === 'closing') useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 1 });
  fireEvent.click(confirm);
  await waitFor(() => expect(refundClient.processRefund.mock.calls.length + toastMock.error.mock.calls.length).toBeGreaterThan(0));
  if (variant === 'matching') {
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/receipts'));
    expect(recordCashRefund).toHaveBeenCalledWith(50, '7');
    expect(localStorage.getItem('pos-drawer-movement:101:10')).toBeTruthy();
    expect(localStorage.getItem('pos-drawer-movement:101:23')).toBeNull();
  } else {
    if (variant === 'changed drawer') await screen.findByRole('alert');
    else await waitFor(() => expect(confirm).toHaveProperty('disabled', false));
    expect(navigate).not.toHaveBeenCalled();
    expect(recordCashRefund).not.toHaveBeenCalled();
  }
  expect(refundClient.processRefund).toHaveBeenCalledTimes(['matching','changed drawer'].includes(variant) ? 1 : 0);
});

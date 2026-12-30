import React from 'react';
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { act, render, screen, fireEvent, waitFor, cleanup, within } from '@testing-library/react';
import { MemoryRouter, Route, Routes, useParams } from 'react-router-dom';
import type { ListOrdersRequest, Order } from '@voxire/voxie/pos/orders/v1/types';
import { switchLanguage } from '../../test/i18n';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';

const listOrdersMock = vi.hoisted(() => vi.fn());
const getOrderDetailMock = vi.hoisted(() => vi.fn());
const updateOrderStatusMock = vi.hoisted(() => vi.fn());
const voidOrderMock = vi.hoisted(() => vi.fn());
const emailReceiptMock = vi.hoisted(() => vi.fn());
const resolveViewedSessionIdMock = vi.hoisted(() => vi.fn());
const flag = vi.hoisted(() => ({ on: false }));
const caps = vi.hoisted(() => ({ canVoid: true, canRefund: false }));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.on,
}));

vi.mock('../../shared/services/reasons/useReasonList', () => ({
  useReasonList: () => ({
    list: { kind: 'void', reasons: [{ code: 'entered_by_mistake' }, { code: 'customer_left' }] },
    loading: false,
    failed: false,
  }),
}));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({
    listOrders: listOrdersMock,
    getOrderDetail: getOrderDetailMock,
    updateOrderStatus: updateOrderStatusMock,
    voidOrder: voidOrderMock,
    emailReceipt: emailReceiptMock,
  }),
}));

vi.mock('../close-session/closeSessionWorkflow', () => ({
  resolveViewedSessionId: resolveViewedSessionIdMock,
}));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ title, children }: { title: string; children: React.ReactNode }) => (
    <div>
      <h1>{title}</h1>
      {children}
    </div>
  ),
}));

vi.mock('../../shared/hooks/useCapabilities', () => ({
  useCapabilities: () => caps,
}));

import OrdersScreen from './index';
import { forgetSentRefund, keepSentRefund } from '../refund/sentRefund';

const PAST_QUERY = 'served,paid,cancelled,voided,refunded';

/** Answers listOrders like onion: status may be a comma list, results are paged. */
function stubOrders(orders: Order[]) {
  listOrdersMock.mockImplementation(async (req: ListOrdersRequest) => {
    const statuses = String(req.status ?? '')
      .split(',')
      .filter(Boolean);
    const matched = orders.filter((o) => statuses.length === 0 || statuses.includes(String(o.status)));
    const page = req.page ?? 1;
    const pageSize = req.pageSize ?? 50;
    const start = (page - 1) * pageSize;
    return {
      orders: matched.slice(start, start + pageSize),
      total: matched.length,
      hasMore: start + pageSize < matched.length,
    };
  });
}

function order(id: string, status: string, createdAt: string, extra: Partial<Order> = {}): Order {
  return {
    id,
    sessionId: '4',
    staffId: '7',
    orderNumber: `ORD-20261202-${id.padStart(4, '0')}`,
    status,
    total: 5,
    createdAt,
    items: [{ id: `${id}-1`, name: 'Flat White', quantity: 1 }],
    ...extra,
  };
}

function renderOrders(path = '/orders') {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <OrdersScreen />
    </MemoryRouter>
  );
}

/** Card titles ("#4") in the order the list shows them. */
function visibleShortNumbers(): string[] {
  return within(screen.getByRole('tabpanel'))
    .getAllByRole('listitem')
    .map((li) => li.textContent?.match(/^#\d+/)?.[0] ?? '');
}

/** The status chips are the toggle buttons. */
function chipNames(): string[] {
  return screen
    .getAllByRole('button')
    .filter((b) => b.hasAttribute('aria-pressed'))
    .map((b) => b.textContent ?? '');
}

describe('POS OrdersScreen', () => {
  beforeEach(() => {
    listOrdersMock.mockReset();
    getOrderDetailMock.mockReset();
    updateOrderStatusMock.mockReset();
    voidOrderMock.mockReset();
    emailReceiptMock.mockReset();
    resolveViewedSessionIdMock.mockReset();
  });

  afterEach(() => {
    cleanup();
    flag.on = false;
    caps.canRefund = false;
    vi.unstubAllGlobals();
  });

  const MENU_ORDER = order('4', 'pending', '2026-12-02T08:30:00Z', {
    notes: 'Ring the bell\nDelivery address: 12 Hamra St\nDisplay currency: USD',
    items: [
      { id: '4-1', name: 'Burger', quantity: 2, unitPrice: 2, notes: 'no pickles' },
      { id: '4-2', name: 'Fries', quantity: 1, unitPrice: 1 },
      { id: '4-3', name: 'Cola', quantity: 1, unitPrice: 1 },
      { id: '4-4', name: 'Salad', quantity: 1, unitPrice: 1, notes: 'dressing apart' },
    ],
  });

  it('shows the notes a customer left on the menu, even on an item the preview cuts off', async () => {
    stubOrders([MENU_ORDER, order('5', 'pending', '2026-12-02T08:31:00Z')]);
    renderOrders();

    const notes = await screen.findAllByRole('note');
    expect(notes).toHaveLength(1);
    expect(within(notes[0]).getByText('Burger: no pickles')).toBeTruthy();
    expect(within(notes[0]).getByText('Salad: dressing apart')).toBeTruthy();
    expect(within(notes[0]).getByText('Order note: Ring the bell')).toBeTruthy();
    expect(within(notes[0]).getByText('Delivery address: 12 Hamra St')).toBeTruthy();
    expect(screen.queryByText(/Display currency/)).toBeNull();
  });

  it('labels the notes in Arabic and keeps the customer’s words', async () => {
    await switchLanguage('ar');
    stubOrders([order('4', 'pending', '2026-12-02T08:30:00Z', { notes: 'بدون بصل\nDisplay currency: USD' })]);
    renderOrders();

    expect((await screen.findByRole('note')).textContent).toBe('ملاحظة الطلب: \u2068بدون بصل\u2069');
  });

  it('puts the notes on the receipt opened from the list', async () => {
    stubOrders([{ ...MENU_ORDER, sessionId: '0' }]);
    renderOrders();

    fireEvent.click(await screen.findByRole('button', { name: 'Receipt' }));
    const dialog = await screen.findByRole('dialog', { name: 'Receipt for order #4' });
    expect(within(dialog).getByText('no pickles')).toBeTruthy();
    expect(within(dialog).getByText('Ring the bell')).toBeTruthy();
    expect(within(dialog).getByText('12 Hamra St')).toBeTruthy();
  });

  async function openReceipt(money: Partial<Order>) {
    stubOrders([
      order('4', 'pending', '2026-12-02T08:30:00Z', {
        sessionId: '0',
        total: 4.5,
        paymentMethod: 'cash',
        items: [{ id: '4-1', name: 'Flat White', quantity: 1, unitPrice: 4.5 }],
        ...money,
      }),
    ]);
    renderOrders();
    fireEvent.click(await screen.findByRole('button', { name: 'Receipt' }));
    return screen.findByRole('dialog', { name: 'Receipt for order #4' });
  }

  it('says an unpaid order is not paid and shows no payment', async () => {
    const dialog = await openReceipt({ paymentStatus: 'unpaid', amountPaid: 0 });

    expect(within(dialog).queryByText('cash')).toBeNull();
    expect(within(dialog).getByText('NOT PAID')).toBeTruthy();
    expect(within(dialog).getByText('This order is not paid yet.')).toBeTruthy();
  });

  it('shows what is paid and what is left on a partly paid order', async () => {
    const dialog = await openReceipt({ paymentStatus: 'partial', amountPaid: 1.5 });

    expect(within(dialog).getByText('cash').parentElement?.textContent).toBe('cash$1.50');
    expect(within(dialog).getByText('Balance due').parentElement?.textContent).toBe('Balance due$3.00');
    expect(within(dialog).getByText('This order is partly paid. Left to pay: $3.00')).toBeTruthy();
  });

  it('shows the payment alone on a paid order', async () => {
    const dialog = await openReceipt({ paymentStatus: 'paid', amountPaid: 4.5 });

    expect(within(dialog).getByText('cash').parentElement?.textContent).toBe('cash$4.50');
    expect(within(dialog).queryByText(/not paid|balance due|refunded/i)).toBeNull();
  });

  it('says a refunded order was refunded, in the language of the till', async () => {
    const dialog = await openReceipt({ paymentStatus: 'refunded', amountPaid: 4.5 });
    expect(within(dialog).getByText('REFUNDED').parentElement?.textContent).toBe('REFUNDED-$4.50');
    expect(within(dialog).getByText('This order was refunded.')).toBeTruthy();

    await act(() => switchLanguage('ar'));
    expect(within(dialog).getByText('تم استرداد مبلغ هذا الطلب.')).toBeTruthy();
  });

  it('asks for a reason from the owner list before voiding, with the Register on', async () => {
    flag.on = true;
    const confirm = vi.fn();
    vi.stubGlobal('confirm', confirm);
    voidOrderMock.mockRejectedValueOnce(new Error('offline')).mockResolvedValueOnce({});
    stubOrders([order('4', 'pending', '2026-12-02T08:30:00Z')]);
    renderOrders();

    fireEvent.click(await screen.findByRole('button', { name: 'Void' }));
    const dialog = screen.getByRole('dialog');
    expect(confirm).not.toHaveBeenCalled();
    const voidButton = within(dialog).getByRole('button', { name: 'Void' });
    expect(voidButton).toHaveProperty('disabled', true);

    fireEvent.click(within(dialog).getByRole('radio', { name: 'Customer left' }));
    fireEvent.change(within(dialog).getByLabelText('Note (optional)'), { target: { value: ' table 6 ' } });
    fireEvent.click(voidButton);
    await waitFor(() => expect(voidOrderMock).toHaveBeenCalledTimes(1));
    // A refusal keeps the dialog and the cashier's reason, so a retry sends it again.
    expect(within(screen.getByRole('dialog')).getByRole('radio', { name: 'Customer left' })).toHaveProperty(
      'checked',
      true
    );
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Void' }));

    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(voidOrderMock).toHaveBeenLastCalledWith({ orderId: '4', reason: 'customer_left', note: 'table 6' });
  });

  it('never splits the full order number in the void dialog', async () => {
    flag.on = true;
    stubOrders([order('4', 'pending', '2026-12-02T08:30:00Z')]);
    renderOrders();
    fireEvent.click(await screen.findByRole('button', { name: 'Void' }));
    const title = within(screen.getByRole('dialog')).getByRole('heading').textContent ?? '';
    expect(title).toContain('ORD\u201120261202\u20110004');
    expect(title).not.toContain('ORD-');
  });

  it('keeps the plain confirm while the Register is off', async () => {
    vi.stubGlobal('confirm', vi.fn(() => true));
    voidOrderMock.mockResolvedValue({});
    stubOrders([order('4', 'pending', '2026-12-02T08:30:00Z')]);
    renderOrders();

    fireEvent.click(await screen.findByRole('button', { name: 'Void' }));
    await waitFor(() => expect(voidOrderMock).toHaveBeenCalledWith({ orderId: '4', reason: 'Manager void' }));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('opens on Active, keeps finished orders out of it and counts both views like the sidebar', async () => {
    stubOrders([
      order('1', 'served', '2026-12-02T08:00:00Z'),
      order('2', 'cancelled', '2026-12-02T08:10:00Z'),
      order('3', 'preparing', '2026-12-02T08:20:00Z'),
      order('4', 'pending', '2026-12-02T08:30:00Z'),
      order('5', 'paid', '2026-12-02T08:40:00Z'),
      order('6', 'held', '2026-12-02T08:50:00Z'),
    ]);

    renderOrders();

    const activeTab = await screen.findByRole('tab', { name: 'Active 2' });
    expect(activeTab.getAttribute('aria-selected')).toBe('true');
    expect(screen.getByRole('tab', { name: 'Past 3' }).getAttribute('aria-selected')).toBe('false');
    await waitFor(() => expect(visibleShortNumbers()).toEqual(['#4', '#3']));

    // Active asks per status, exactly as the sidebar badge counts; held is in neither view.
    for (const status of ['pending', 'confirmed', 'preparing', 'ready']) {
      expect(listOrdersMock).toHaveBeenCalledWith(expect.objectContaining({ status, page: 1 }));
    }
    expect(listOrdersMock).toHaveBeenCalledWith(
      expect.objectContaining({ status: PAST_QUERY, page: 1, pageSize: 1 })
    );
    expect(screen.queryByText('#6')).toBeNull();
  });

  it('puts pending orders on top of Active, then the oldest first', async () => {
    stubOrders([
      order('7', 'ready', '2026-12-02T10:30:00Z'),
      order('8', 'pending', '2026-12-02T10:20:00Z'),
      order('2', 'confirmed', '2026-12-02T09:00:00Z'),
      order('1', 'pending', '2026-12-01T18:00:00Z'),
    ]);

    renderOrders();

    await waitFor(() => expect(visibleShortNumbers()).toEqual(['#1', '#8', '#2', '#7']));
  });

  it('shows only the chips of the selected view and pages Past newest first from the server', async () => {
    stubOrders([
      order('1', 'pending', '2026-12-02T08:00:00Z'),
      order('2', 'paid', '2026-12-02T08:10:00Z'),
      order('3', 'voided', '2026-12-02T08:20:00Z'),
    ]);

    renderOrders();

    await screen.findByRole('tab', { name: 'Active 1' });
    expect(chipNames()).toEqual(['All', 'Pending', 'Confirmed', 'Preparing', 'Ready']);

    fireEvent.click(screen.getByRole('tab', { name: 'Past 2' }));

    await waitFor(() =>
      expect(listOrdersMock).toHaveBeenCalledWith(
        expect.objectContaining({ status: PAST_QUERY, page: 1, pageSize: 25 })
      )
    );
    expect(screen.getByRole('tab', { name: 'Past 2' }).getAttribute('aria-selected')).toBe('true');
    expect(chipNames()).toEqual(['All', 'Served', 'Paid', 'Cancelled', 'Voided', 'Refunded']);
    await waitFor(() => expect(visibleShortNumbers()).toEqual(['#2', '#3']));

    fireEvent.click(screen.getByRole('button', { name: 'Paid' }));
    await waitFor(() =>
      expect(listOrdersMock).toHaveBeenCalledWith(
        expect.objectContaining({ status: 'paid', page: 1, pageSize: 25 })
      )
    );
    await waitFor(() => expect(visibleShortNumbers()).toEqual(['#2']));
  });

  it('switches views with the arrow keys and moves focus with the selection', async () => {
    stubOrders([order('1', 'pending', '2026-12-02T08:00:00Z')]);

    renderOrders();

    const activeTab = await screen.findByRole('tab', { name: /^Active/ });
    expect(activeTab.tabIndex).toBe(0);
    activeTab.focus();
    fireEvent.keyDown(activeTab, { key: 'ArrowRight' });

    const pastTab = screen.getByRole('tab', { name: /^Past/ });
    expect(pastTab.getAttribute('aria-selected')).toBe('true');
    expect(document.activeElement).toBe(pastTab);
    expect(activeTab.tabIndex).toBe(-1);

    fireEvent.keyDown(pastTab, { key: 'Home' });
    expect(activeTab.getAttribute('aria-selected')).toBe('true');
    expect(screen.getByRole('tabpanel').getAttribute('aria-labelledby')).toBe(activeTab.id);
  });

  it('renders in Arabic and still moves between views with the arrow keys', async () => {
    await switchLanguage('ar');
    stubOrders([order('1', 'pending', '2026-12-02T08:00:00Z')]);

    renderOrders();

    const activeTab = await screen.findByRole('tab', { name: 'النشطة 1' });
    expect(screen.getByRole('heading', { name: 'الطلبات' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'تأكيد وإرسال إلى المطبخ' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'كل الطلبات' })).toBeTruthy();

    // With two tabs both arrows reach the other one, so this pins that the
    // keys still work in Arabic, not which way they point.
    activeTab.focus();
    fireEvent.keyDown(activeTab, { key: 'ArrowLeft' });
    const pastTab = screen.getByRole('tab', { name: /^السابقة/ });
    expect(pastTab.getAttribute('aria-selected')).toBe('true');
    expect(document.activeElement).toBe(pastTab);
  });

  it('titles a card with the short number and keeps the full number beside it', async () => {
    stubOrders([order('4', 'pending', '2026-12-02T08:00:00Z')]);

    renderOrders();

    expect(await screen.findByText('#4')).toBeTruthy();
    expect(screen.getByText('ORD-20261202-0004')).toBeTruthy();
    expect(screen.queryByText('#ORD-20261202-0004')).toBeNull();
  });

  it('sends the short or the full number as the search to every view', async () => {
    stubOrders([order('4', 'pending', '2026-12-02T08:00:00Z')]);

    renderOrders();
    await screen.findByText('#4');

    for (const term of ['#4', 'ORD-20261202-0004']) {
      listOrdersMock.mockClear();
      fireEvent.change(screen.getByPlaceholderText(/Search by order number/), { target: { value: term } });

      await waitFor(() => {
        for (const status of ['pending', 'confirmed', 'preparing', 'ready', PAST_QUERY]) {
          expect(listOrdersMock).toHaveBeenCalledWith(expect.objectContaining({ status, search: term }));
        }
      });
      expect(await screen.findByText('#4')).toBeTruthy();
    }
  });

  it('moves a served order from Active to Past and updates both counts', async () => {
    stubOrders([order('5', 'ready', '2026-12-02T08:00:00Z'), order('6', 'paid', '2026-12-02T07:00:00Z')]);
    updateOrderStatusMock.mockResolvedValue({ message: 'Order status updated' });

    renderOrders();

    await screen.findByRole('tab', { name: 'Active 1' });
    fireEvent.click(await screen.findByRole('button', { name: 'Mark Served' }));

    await waitFor(() =>
      expect(updateOrderStatusMock).toHaveBeenCalledWith({ orderId: '5', body: { status: 'served' } })
    );
    expect(await screen.findByRole('tab', { name: 'Active 0' })).toBeTruthy();
    expect(screen.getByRole('tab', { name: 'Past 2' })).toBeTruthy();
    expect(screen.getByText('No active orders')).toBeTruthy();
  });

  it('shows incoming online menu orders without an open shift and confirms them to the kitchen', async () => {
    resolveViewedSessionIdMock.mockRejectedValue(new Error('No open register session'));
    stubOrders([
      order('2', 'pending', '2026-11-26T22:11:06Z', {
        sessionId: '0',
        orderNumber: 'ORD-20261126-0002',
        customerName: 'Anonymous Client Test',
        items: [{ id: '1', name: 'Iced Matcha Latte', quantity: 1 }],
      }),
      order('3', 'confirmed', '2026-11-26T22:12:00Z', { orderNumber: 'ORD-20261126-0003' }),
    ]);
    updateOrderStatusMock.mockResolvedValue({ message: 'Order status updated' });

    renderOrders();

    expect(await screen.findByText('#2')).toBeTruthy();
    // Default scope ('all') must omit sessionId so online menu orders are never hidden.
    expect(listOrdersMock).toHaveBeenCalledWith(
      expect.not.objectContaining({ sessionId: expect.anything() })
    );
    expect(screen.getAllByText('Online Menu').length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText('Anonymous Client Test')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Confirm & Send to Kitchen' }));
    await waitFor(() => {
      expect(updateOrderStatusMock).toHaveBeenCalledWith({ orderId: '2', body: { status: 'confirmed' } });
    });

    // "Online Menu" keeps only orders without a register session; its Past total is not known.
    fireEvent.click(screen.getByRole('button', { name: 'Online Menu' }));
    await waitFor(() => {
      expect(screen.getByText('#2')).toBeTruthy();
      expect(screen.queryByText('#3')).toBeNull();
    });
    expect(screen.getByRole('tab', { name: 'Active 1' })).toBeTruthy();
    expect(screen.getByRole('tab', { name: 'Past' })).toBeTruthy();
  });

  it('keeps a menu order online once its cash is in a drawer', async () => {
    const paid = { paymentStatus: 'paid', sessionId: '4' };
    stubOrders([
      order('2', 'paid', '2026-11-26T22:11:06Z', { ...paid, staffId: '0' }),
      order('3', 'paid', '2026-11-26T22:12:00Z', paid),
    ]);
    renderOrders('/orders?view=past');

    const label = (id: string) =>
      within(screen.getByText(id).closest('li') as HTMLElement).queryByText('Online Menu');
    expect(await screen.findByText('#2')).toBeTruthy();
    expect(label('#2')).toBeTruthy();
    expect(label('#3')).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Online Menu' }));
    await waitFor(() => expect(screen.queryByText('#3')).toBeNull());
    expect(screen.getByText('#2')).toBeTruthy();
  });

  it('scopes by open register session when This Shift is selected', async () => {
    resolveViewedSessionIdMock.mockResolvedValue(4);
    stubOrders([]);

    renderOrders();

    await waitFor(() => expect(listOrdersMock).toHaveBeenCalled());

    fireEvent.click(screen.getByRole('button', { name: 'This Shift' }));

    await waitFor(() => {
      expect(listOrdersMock).toHaveBeenLastCalledWith(expect.objectContaining({ sessionId: '4' }));
    });
  });

  it('opens a receipt titled with the short number and emails it', async () => {
    stubOrders([
      order('12', 'pending', '2026-11-27T10:00:00Z', {
        sessionId: '0',
        orderNumber: 'ORD-20261127-0012',
        customerName: 'Sam Guest',
        total: 11,
        items: [{ id: '1', name: 'Iced Matcha Latte', quantity: 2 }],
      }),
    ]);
    getOrderDetailMock.mockResolvedValue({
      order: {
        id: '12',
        orderNumber: 'ORD-20261127-0012',
        status: 'pending',
        customerName: 'Sam Guest',
        total: 11.0,
        createdAt: '2026-11-27T10:00:00Z',
        items: [{ id: '1', name: 'Iced Matcha Latte', quantity: 2, unitPrice: 5.5, total: 11.0 }],
      },
    });
    emailReceiptMock.mockResolvedValue({ message: 'Receipt sent' });

    renderOrders();

    await screen.findByText('#12');
    fireEvent.click(screen.getByRole('button', { name: 'Receipt' }));

    const dialog = await screen.findByRole('dialog', { name: 'Receipt for order #12' });
    await waitFor(() => expect(within(dialog).getByText('2× Iced Matcha Latte')).toBeTruthy());
    expect(within(dialog).getByText('Receipt · #12')).toBeTruthy();

    fireEvent.change(screen.getByPlaceholderText('email@example.com'), {
      target: { value: 'guest@example.com' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Email' }));

    await waitFor(() => {
      expect(emailReceiptMock).toHaveBeenCalledWith({ id: '12', email: 'guest@example.com' });
    });
  });

  it('opens on Past for the manager reopen override, where paid orders are', async () => {
    stubOrders([order('9', 'paid', '2026-12-02T08:00:00Z')]);

    renderOrders('/orders?reopen=1');

    const pastTab = await screen.findByRole('tab', { name: /^Past/ });
    expect(pastTab.getAttribute('aria-selected')).toBe('true');
    expect(await screen.findByRole('button', { name: 'Reopen' })).toBeTruthy();
  });

  describe('refunding a paid order', () => {
    const RefundTarget = () => <p>Refund screen for {useParams().orderId}</p>;
    const PAID = [
      order('7', 'paid', '2026-12-02T09:00:00Z', { paymentStatus: 'paid', paymentMethod: 'cash' }),
      order('8', 'paid', '2026-12-02T08:50:00Z', { paymentStatus: 'paid', paymentMethod: 'on_account' }),
      order('6', 'refunded', '2026-12-02T08:40:00Z', { paymentStatus: 'refunded', paymentMethod: 'cash' }),
      order('5', 'served', '2026-12-02T08:30:00Z', { paymentStatus: 'unpaid' }),
    ];

    function renderPast() {
      return render(
        <MemoryRouter initialEntries={['/orders?view=past']}>
          <Routes>
            <Route path="/orders" element={<OrdersScreen />} />
            <Route path="/refund/:orderId" element={<RefundTarget />} />
          </Routes>
        </MemoryRouter>
      );
    }

    function cardOf(short: string): HTMLElement {
      const card = within(screen.getByRole('tabpanel'))
        .getAllByRole('listitem')
        .find((li) => li.textContent?.startsWith(short));
      if (!card) throw new Error(`no card ${short}`);
      return card;
    }

    it('offers Refund only on paid orders the server can refund, and opens the refund screen', async () => {
      caps.canRefund = true;
      stubOrders(PAID);
      renderPast();

      const tab = await screen.findByRole('tab', { name: /^Past/ });
      expect(tab.getAttribute('aria-selected')).toBe('true');
      await screen.findAllByRole('listitem');
      expect(within(cardOf('#8')).queryByRole('button', { name: 'Refund' })).toBeNull();
      expect(within(cardOf('#6')).queryByRole('button', { name: 'Refund' })).toBeNull();
      expect(within(cardOf('#5')).queryByRole('button', { name: 'Refund' })).toBeNull();
      fireEvent.click(within(cardOf('#7')).getByRole('button', { name: 'Refund' }));
      expect(await screen.findByText('Refund screen for 7')).toBeTruthy();
    });

    it('keeps Refund on a refunded order while its refund waits for an answer', async () => {
      caps.canRefund = true;
      setTestBusinessToken(101);
      keepSentRefund('6', '101', { key: 'waiting', amount: 5, cash: 5, reason: 'Wrong item' });
      stubOrders(PAID);
      try {
        renderPast();
        await screen.findAllByRole('listitem');
        expect(within(cardOf('#5')).queryByRole('button', { name: 'Refund' })).toBeNull();
        fireEvent.click(within(cardOf('#6')).getByRole('button', { name: 'Receipt' }));
        const dialog = await screen.findByRole('dialog', { name: 'Receipt for order #6' });
        expect(within(dialog).getByRole('button', { name: 'Refund' })).toBeTruthy();
        fireEvent.click(within(cardOf('#6')).getByRole('button', { name: 'Refund' }));
        expect(await screen.findByText('Refund screen for 6')).toBeTruthy();
      } finally {
        forgetSentRefund('6', '101', 'waiting');
        clearTestBusinessToken();
      }
    });

    it('offers Refund in the receipt of a paid order', async () => {
      caps.canRefund = true;
      stubOrders(PAID);
      renderPast();

      await screen.findAllByRole('listitem');
      fireEvent.click(within(cardOf('#7')).getByRole('button', { name: 'Receipt' }));
      const dialog = await screen.findByRole('dialog', { name: 'Receipt for order #7' });
      fireEvent.click(within(dialog).getByRole('button', { name: 'Refund' }));
      expect(await screen.findByText('Refund screen for 7')).toBeTruthy();
    });

    it('shows no Refund to an operator without the refund capability', async () => {
      stubOrders(PAID);
      renderPast();

      await screen.findAllByRole('listitem');
      expect(screen.queryByRole('button', { name: 'Refund' })).toBeNull();
      fireEvent.click(within(cardOf('#7')).getByRole('button', { name: 'Receipt' }));
      const dialog = await screen.findByRole('dialog', { name: 'Receipt for order #7' });
      expect(within(dialog).queryByRole('button', { name: 'Refund' })).toBeNull();
    });

    it.each([
      ['ar', 'استرداد'],
      ['fr', 'Rembourser'],
    ] as const)('names the Refund button in %s', async (lang, label) => {
      await switchLanguage(lang);
      caps.canRefund = true;
      stubOrders(PAID);
      renderPast();

      await screen.findAllByRole('listitem');
      expect(within(cardOf('#7')).getByRole('button', { name: label })).toBeTruthy();
      await switchLanguage('en');
    });
  });
});

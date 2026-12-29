import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { apiError, droppedConnection } from '../../../test/fakeTillServer';

const { toastMock, client, business } = vi.hoisted(() => ({
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn() },
  client: {
    wasteStock: vi.fn(),
    discardStockUse: vi.fn(),
    listRegisterProducts: vi.fn(),
    listRegisterStaff: vi.fn(),
    listOrders: vi.fn(),
    listSessions: vi.fn(async () => ({ sessions: [] })),
  },
  business: { id: '101' },
}));

vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => client,
}));
vi.mock('../../../shared/services/storage/tenantHydration', () => ({
  getHydratedBusinessId: () => business.id,
  onHydratedBusinessChange: () => () => undefined,
}));
vi.mock('../../../shared/services/reasons/useReasonList', () => ({
  useReasonList: (kind: string) => ({
    list: { kind, reasons: [{ code: kind === 'waste' ? 'expired' : 'shift_meal' }] },
    loading: false,
    failed: false,
  }),
}));

import { useEmployeeSessionStore } from '../../../shared/stores/employeeSessionStore';
import { withPersistenceSuppressed } from '../../../shared/services/storage/posTenantStorage';
import { useOfflineQueueStore } from '../../../shared/stores/offlineQueueStore';
import { useStockPickStore } from '../../../shared/stores/stockPickStore';
import { useCashMovementQueueStore } from '../../../shared/stores/cashMovementQueueStore';
import { useStockUseQueueStore } from '../../../shared/stores/stockUseQueueStore';
import { switchLanguage } from '../../../test/i18n';
import { setTestBusinessToken } from '../../../test/tokenHelper';
import { openTradeDrawer, resetTradeDrawer } from '../../cash-drop/tradeFixture';
import QueuedStockUses from '../../offline-queue/QueuedStockUses';
import { alone, pendingMoneyAtClose, sendWaiting, whenSent } from '../../offline-queue/sendQueues';
import { countQueued, countUnsent, countWaiting, hasWaiting, hasWaitingMoney } from '../../offline-queue/sessionQueue';
import type { StockUseKind } from '../registerTypes';
import StockUseForm from './StockUseForm';
import { syncPendingStockDiscards } from './stockDiscardSync';

const queue = () => useStockUseQueueStore.getState().queue;
const sent = () => client.wasteStock.mock.calls.map(([request]) => request);

const Queue: React.FC = () => <QueuedStockUses entries={useStockUseQueueStore((s) => s.queue)} />;

function open(kind: StockUseKind): void {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={queryClient}>
      <StockUseForm kind={kind} />
      <Queue />
    </QueryClientProvider>
  );
}

const save = () => screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement;
const pick = (name: string) => fireEvent.click(screen.getByRole('button', { name: new RegExp(name) }));
const choose = (reason: string) => fireEvent.click(screen.getByRole('radio', { name: reason }));
const type = (label: string | RegExp, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });

const waitingRow = () => within(screen.getByRole('list', { name: 'Stock entries' })).getByRole('listitem');

async function wasteMilk(): Promise<void> {
  pick('Milk');
  type('Quantity', '1.5');
  choose('Expired');
  fireEvent.click(save());
  await waitFor(() => expect(toastMock.success.mock.calls.length + toastMock.warning.mock.calls.length).toBe(1));
}

beforeEach(() => {
  business.id = '101';
  openTradeDrawer(10, '7', 4);
  useOfflineQueueStore.setState({ online: true, queue: [] });
  useStockUseQueueStore.setState({ queue: [], discards: [] });
  client.discardStockUse.mockResolvedValue({ recorded: true });
  useStockPickStore.setState({
    locationId: 4,
    products: [
      { id: '31', name: 'Milk', sku: 'MLK', unit: 'l' },
      { id: '32', name: 'Chicken sandwich', sku: 'SND', unit: '' },
    ],
    staff: [{ userId: '9', name: 'Rana' }],
    loading: false,
    failed: false,
  });
  client.wasteStock.mockResolvedValue({ movements: [] });
  client.listRegisterProducts.mockResolvedValue({ products: [], hasMore: false });
  client.listOrders.mockResolvedValue({ orders: [] });
});

afterEach(async () => {
  cleanup();
  resetTradeDrawer();
  vi.clearAllMocks();
  await switchLanguage('en');
});

describe('recording stock used without a sale', () => {
  it('sends waste with its reason, as the employee who made it', async () => {
    open('waste');
    expect(save().disabled).toBe(true);
    await wasteMilk();

    const [request, options] = client.wasteStock.mock.calls[0];
    expect(request).toEqual({
      branchId: '4',
      productId: '31',
      quantity: 1.5,
      useKind: 'waste',
      reason: 'expired',
      fromRegister: true,
      occurredAt: expect.stringMatching(/^\d{4}-.*Z$/),
      clientKey: expect.any(String),
    });
    expect(options.headers).toMatchObject({ 'X-POS-Operator-Token': 'signed.employee.token' });
    expect(Object.values(options.headers)).toContain('101');
    expect(toastMock.success).toHaveBeenCalledWith('Waste of 1.5 l Milk saved');
    expect(queue()).toEqual([]);
    expect(save().disabled).toBe(true);
  });

  it('asks what happened when the reason is Other', () => {
    open('waste');
    pick('Milk');
    type('Quantity', '1');
    choose('Other');
    expect(save().disabled).toBe(true);
    type(/note/i, 'Fell on the floor');
    expect(save().disabled).toBe(false);
  });

  it('needs the person who had a staff meal', async () => {
    open('staff_meal');
    pick('Chicken sandwich');
    type('Quantity', '1');
    choose('Shift meal');
    expect(save().disabled).toBe(true);
    type('Who had the meal', '9');
    fireEvent.click(save());
    await waitFor(() => expect(client.wasteStock).toHaveBeenCalledTimes(1));
    expect(sent()[0]).toMatchObject({ useKind: 'staff_meal', relatedUserId: '9', reason: 'shift_meal' });
    expect(sent()[0]).not.toHaveProperty('orderId');
  });

  it('links stock used in service to an order of this location, and needs no reason', async () => {
    client.listOrders.mockResolvedValue({
      orders: [
        { id: '501', orderNumber: 'A-12', locationId: '4' },
        { id: '502', orderNumber: 'B-1', locationId: '5' },
      ],
    });
    open('used_in_service');
    const order = await screen.findByLabelText('Order (optional)');
    expect(within(order).queryByRole('option', { name: 'B-1' })).toBeNull();
    pick('Chicken sandwich');
    type('Quantity', '2');
    fireEvent.change(order, { target: { value: '501' } });
    type(/note/i, 'Dropped at the table');
    fireEvent.click(save());
    await waitFor(() => expect(client.wasteStock).toHaveBeenCalledTimes(1));
    expect(sent()[0]).toMatchObject({ useKind: 'used_in_service', orderId: '501', note: 'Dropped at the table' });
    expect(sent()[0]).not.toHaveProperty('reason');
    expect(sent()[0]).not.toHaveProperty('relatedUserId');
  });

  it('reads on when the newest orders are of other locations', async () => {
    const other = { id: '502', orderNumber: 'B-1', locationId: '5' };
    client.listOrders.mockImplementation(async ({ page }: { page: number }) =>
      page === 1
        ? { orders: [other], hasMore: true }
        : { orders: [other, { id: '501', orderNumber: 'A-12', locationId: '4' }], hasMore: false }
    );
    open('used_in_service');
    const order = await screen.findByLabelText('Order (optional)');
    expect(within(order).getAllByRole('option').map((option) => option.textContent)).toEqual(['No order', 'A-12']);
    expect(client.listOrders).toHaveBeenCalledTimes(2);
  });

  it('stops looking for orders after a few pages', async () => {
    client.listOrders.mockResolvedValue({
      orders: [{ id: '502', orderNumber: 'B-1', locationId: '5' }],
      hasMore: true,
    });
    open('used_in_service');
    await screen.findByText(/No recent order to link/);
    expect(client.listOrders).toHaveBeenCalledTimes(3);
  });

  it('finds a product the till did not keep, only among those that take stock', async () => {
    client.listRegisterProducts.mockResolvedValue({
      products: [{ id: '77', name: 'Oat milk', sku: 'OAT', unit: 'l' }],
      hasMore: false,
    });
    open('waste');
    type('Product or menu item', 'oat');
    fireEvent.click(await screen.findByRole('button', { name: /Oat milk/ }));
    expect(client.listRegisterProducts).toHaveBeenCalledWith(
      expect.objectContaining({ locationId: '4', query: 'oat', takesStock: true }),
      expect.anything()
    );
    expect(screen.getByRole('button', { name: 'Change' })).toBeTruthy();
  });

  it('shows a refusal and keeps what was typed', async () => {
    client.wasteStock.mockRejectedValue(apiError(409, 'This is not turned on for this business.'));
    open('waste');
    pick('Milk');
    type('Quantity', '1');
    choose('Expired');
    fireEvent.click(save());
    await waitFor(() => expect(toastMock.error).toHaveBeenCalledTimes(1));
    expect(queue()).toEqual([]);
    expect((screen.getByLabelText('Quantity') as HTMLInputElement).value).toBe('1');
  });

  it('reads in Arabic', async () => {
    await switchLanguage('ar');
    open('staff_meal');
    expect(screen.getByLabelText('من تناول الوجبة')).toBeTruthy();
    expect(screen.getByLabelText('الكمية')).toBeTruthy();
    expect(screen.getByRole('radio', { name: 'وجبة أثناء الدوام' })).toBeTruthy();
  });
});

describe('while the first send is still on its way', () => {
  let answer: { ok: () => void; drop: () => void };

  async function saveMilk(): Promise<string> {
    client.wasteStock.mockImplementationOnce(
      () =>
        new Promise((resolve, reject) => {
          answer = { ok: () => resolve({ movements: [] }), drop: () => reject(droppedConnection()) };
        })
    );
    open('waste');
    pick('Milk');
    type('Quantity', '1.5');
    choose('Expired');
    fireEvent.click(save());
    await waitFor(() => expect(client.wasteStock).toHaveBeenCalledTimes(1));
    return sent()[0].clientKey;
  }

  it('already keeps the entry, so a reload sends the same one again', async () => {
    const key = await saveMilk();
    // A reload keeps only what is stored.
    withPersistenceSuppressed(() => useStockUseQueueStore.setState({ queue: [] }));
    await useStockUseQueueStore.persist.rehydrate();
    expect(queue()).toMatchObject([{ id: key, businessId: '101', status: 'syncing' }]);

    await sendWaiting();
    expect(sent().map((request) => request.clientKey)).toEqual([key, key]);
    expect(queue()).toEqual([]);
    answer.ok();
  });

  it('keeps the entry in its own business when the till switches before the answer', async () => {
    const key = await saveMilk();
    setTestBusinessToken(202);
    business.id = '202';
    withPersistenceSuppressed(() => useStockUseQueueStore.setState({ queue: [] }));
    await useStockUseQueueStore.persist.rehydrate();
    answer.drop();
    await waitFor(() => expect(save().textContent).toBe('Save'));
    expect(queue()).toEqual([]);

    setTestBusinessToken(101);
    business.id = '101';
    withPersistenceSuppressed(() => useStockUseQueueStore.setState({ queue: [] }));
    await useStockUseQueueStore.persist.rehydrate();
    expect(queue()).toMatchObject([{ id: key, businessId: '101' }]);
    await sendWaiting();
    expect(sent()[1].clientKey).toBe(key);
    expect(queue()).toEqual([]);
  });
});

describe('without a connection', () => {
  beforeEach(() => {
    client.wasteStock.mockRejectedValue(droppedConnection());
  });

  it('keeps the entry on the till, shows it as waiting and sends the same one later', async () => {
    open('waste');
    await wasteMilk();
    expect(toastMock.warning.mock.calls[0][0]).toMatch(/^Waste of 1\.5 l Milk saved\./);
    const row = waitingRow();
    expect(row.textContent).toMatch(/Waste.*1\.5 l Milk.*Expired.*Waiting to be sent/);

    client.wasteStock.mockResolvedValue({ movements: [] });
    await sendWaiting();
    expect(sent()).toHaveLength(2);
    expect(sent()[1]).toEqual(sent()[0]);
    expect(client.wasteStock.mock.calls[1][1].headers).toEqual(client.wasteStock.mock.calls[0][1].headers);
    expect(queue()).toEqual([]);
  });

  it('counts as waiting, but never as money of the drawer and never holds back a close', async () => {
    open('waste');
    await wasteMilk();
    expect(countQueued()).toBe(1);
    expect(hasWaiting()).toBe(true);
    expect(hasWaitingMoney()).toBe(false);
    expect(countWaiting(10)).toBe(0);
    expect(countUnsent(10)).toBe(0);

    const withEntry = pendingMoneyAtClose(10);
    useStockUseQueueStore.setState({ queue: [] });
    expect(withEntry).toBe(pendingMoneyAtClose(10));
  });

  it('is the only thing counted beside an undo the cashier put away', async () => {
    const dismissed = {
      id: 'undo-1',
      action: 'void' as const,
      status: 'failed' as const,
      dismissed: true as const,
      businessId: '101',
      sessionId: 10,
      queuedAt: '2026-12-26T08:00:00.000Z',
      retries: 1,
      payload: { branch_id: 4, session_id: 10, employee_id: 7, amount: 5, client_entry_id: 'undo-key-1' },
    };
    useCashMovementQueueStore.setState({ queue: [dismissed] });
    try {
      expect(countQueued()).toBe(0);
      open('waste');
      await wasteMilk();
      expect(countQueued()).toBe(1);
      expect(hasWaiting()).toBe(true);
      expect(hasWaitingMoney()).toBe(false);
      expect(pendingMoneyAtClose(10)).toBe('[]');
    } finally {
      useCashMovementQueueStore.setState({ queue: [] });
    }
  });

  it('keeps the entry through a business switch and never sends it under the other one', async () => {
    open('waste');
    await wasteMilk();
    client.wasteStock.mockClear();
    client.wasteStock.mockResolvedValue({ movements: [] });

    setTestBusinessToken(202);
    business.id = '202';
    await sendWaiting();
    expect(client.wasteStock).not.toHaveBeenCalled();

    setTestBusinessToken(101);
    business.id = '101';
    await useStockUseQueueStore.persist.rehydrate();
    expect(queue()).toHaveLength(1);
    await sendWaiting();
    expect(client.wasteStock).toHaveBeenCalledTimes(1);
    expect(queue()).toEqual([]);
  });

  it('sends again what a crash cut off', async () => {
    open('waste');
    await wasteMilk();
    const [entry] = queue();
    useStockUseQueueStore.getState().retry(entry.id);
    expect(queue()[0].status).toBe('syncing');

    client.wasteStock.mockResolvedValue({ movements: [] });
    await sendWaiting();
    expect(queue()).toEqual([]);
  });

  it('keeps an entry the server refused, with its answer', async () => {
    open('waste');
    await wasteMilk();
    client.wasteStock.mockRejectedValue(apiError(409, 'This is not turned on for this business.'));
    await sendWaiting();
    await waitFor(() => expect(queue()[0]).toMatchObject({ status: 'failed' }));
    expect(waitingRow().textContent).toMatch(/Not accepted.*not turned on/);
  });

  it('takes a refused entry off the till only when that is confirmed', async () => {
    open('waste');
    await wasteMilk();
    waitingRow();
    expect(screen.queryByRole('button', { name: 'Discard' })).toBeNull();
    client.wasteStock.mockRejectedValue(apiError(409, 'This is not turned on for this business.'));
    await sendWaiting();
    const ask = async () => {
      fireEvent.click(await screen.findByRole('button', { name: 'Discard' }));
      return within(screen.getByRole('dialog'));
    };
    fireEvent.click((await ask()).getByRole('button', { name: 'Cancel' }));
    expect(queue()).toHaveLength(1);

    const dialog = await ask();
    expect(dialog.getByText(/press Retry first/)).toBeTruthy();
    fireEvent.click(dialog.getByRole('button', { name: 'Discard' }));
    expect(queue()).toEqual([]);
    expect(countQueued()).toBe(0);
  });

  it('keeps an entry that another tab began to send again meanwhile', async () => {
    open('waste');
    await wasteMilk();
    client.wasteStock.mockRejectedValue(apiError(409, 'This is not turned on for this business.'));
    await sendWaiting();
    fireEvent.click(await screen.findByRole('button', { name: 'Discard' }));
    const confirm = within(screen.getByRole('dialog')).getByRole('button', { name: 'Discard' });
    const [{ id }] = queue();
    useStockUseQueueStore.getState().retry(id);
    fireEvent.click(confirm);
    expect(queue()).toHaveLength(1);
    // It closed, and a second refusal does not bring it back.
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    act(() => useStockUseQueueStore.getState().markFailed(id, 'Still not turned on'));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  describe('when somebody else is signed in', () => {
    const discard = () => screen.queryByRole('button', { name: 'Discard' });
    const signIn = (id: string, role = 'cashier') =>
      act(() =>
        useEmployeeSessionStore.setState(({ employee }) => ({ employee: employee && { ...employee, id, role } }))
      );

    async function refusedMilk(): Promise<void> {
      open('waste');
      await wasteMilk();
      client.wasteStock.mockRejectedValue(apiError(409, 'This is not turned on for this business.'));
      await act(sendWaiting);
      expect(queue()[0]).toMatchObject({ status: 'failed', employeeId: '7' });
    }

    it('lets only its own cashier or a manager discard a refused entry', async () => {
      await refusedMilk();
      expect(discard()).toBeTruthy();
      expect(screen.queryByText(/or a manager can discard it/)).toBeNull();
      signIn('8');
      expect(discard()).toBeNull();
      expect(screen.getByText(/or a manager can discard it/)).toBeTruthy();
      expect(screen.getByRole('button', { name: 'Retry' })).toBeTruthy();
      signIn('8', 'manager');
      expect(discard()).toBeTruthy();
    });

    it('takes the question away with the employee who asked it', async () => {
      await refusedMilk();
      fireEvent.click(screen.getByRole('button', { name: 'Discard' }));
      expect(screen.getByRole('dialog')).toBeTruthy();
      signIn('8');
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
      signIn('7');
      expect(screen.queryByRole('dialog')).toBeNull();
      expect(queue()).toHaveLength(1);
    });

    it('leaves an entry kept without its employee to a manager', async () => {
      await refusedMilk();
      act(() =>
        useStockUseQueueStore.setState((s) => ({ queue: s.queue.map((q) => ({ ...q, employeeId: undefined })) }))
      );
      expect(discard()).toBeNull();
      signIn('8', 'manager');
      expect(discard()).toBeTruthy();
    });
  });

  it('says that an entry is not confirmed instead of calling it refused', async () => {
    open('waste');
    await wasteMilk();
    // It has failed long enough while the server answers other calls.
    const failingSince = new Date(Date.now() - 31 * 60_000).toISOString();
    act(() =>
      useStockUseQueueStore.setState((s) => ({
        queue: s.queue.map((q) => ({ ...q, failedAttempts: 4, failingSince })),
      }))
    );
    client.wasteStock.mockRejectedValue(apiError(500, 'Failed to record waste'));
    await act(sendWaiting);
    expect(queue()[0].status).toBe('failed');
    expect(waitingRow().textContent).toContain('Not confirmed by the server');

    client.wasteStock.mockRejectedValue(apiError(409, 'This is not turned on for this business.'));
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    await waitFor(() => expect(waitingRow().textContent).toContain('Not accepted'));
    expect(waitingRow().textContent).not.toContain('Not confirmed by the server');
  });

  it('does not say an entry was sent when it was discarded in another tab', async () => {
    open('waste');
    await wasteMilk();
    const calls = client.wasteStock.mock.calls.length;
    const [{ id }] = queue();
    // Another send has the turn when Retry is pressed.
    let finish = (): void => undefined;
    const other = alone(() => new Promise<void>((resolve) => (finish = resolve)));
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    act(() => useStockUseQueueStore.getState().remove(id));
    finish();
    await act(() => other);
    await act(whenSent);
    expect(client.wasteStock.mock.calls).toHaveLength(calls);
    expect(toastMock.success).not.toHaveBeenCalled();
    expect(toastMock.error).not.toHaveBeenCalled();
  });
});

describe('telling the History of a discarded entry', () => {
  const discards = () => useStockUseQueueStore.getState().discards;
  const told = () => client.discardStockUse.mock.calls;

  async function refusedMilk(): Promise<string> {
    client.wasteStock.mockRejectedValue(droppedConnection());
    open('waste');
    await wasteMilk();
    client.wasteStock.mockRejectedValue(apiError(409, 'This is not turned on for this business.'));
    await act(sendWaiting);
    return queue()[0].id;
  }
  const discardIt = async (): Promise<void> => {
    fireEvent.click(screen.getByRole('button', { name: 'Discard' }));
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Discard' }));
    await waitFor(() => expect(queue()).toEqual([]));
  };

  it('says who discarded whose entry, and why it was refused', async () => {
    const id = await refusedMilk();
    const [{ operatorToken: maker, cashierName, request }] = queue();
    act(() =>
      useEmployeeSessionStore.setState(({ employee }) => ({
        employee: employee && { ...employee, id: '8', role: 'manager', operatorToken: 'manager.token' },
      }))
    );
    await discardIt();
    await waitFor(() => expect(discards()).toEqual([]));
    expect(told()).toHaveLength(1);
    const [body, { headers }] = told()[0];
    expect(body).toMatchObject({
      clientKey: id,
      branchId: request.branchId,
      productId: '31',
      quantity: 1.5,
      useKind: 'waste',
      reason: 'expired',
      occurredAt: request.occurredAt,
      madeByToken: maker,
      madeByName: cashierName,
      refusal: 'This is not turned on for this business.',
    });
    expect(Object.values(headers)).toContain('manager.token');
    expect(Object.values(headers)).toContain('101');
    await sendWaiting();
    expect(told()).toHaveLength(1);
  });

  it.each([
    ['no connection', droppedConnection()],
    ['a server error', apiError(500, 'Failed')],
    ['an account of another location', apiError(403, 'Permission denied')],
    ['a server that does not know the call yet', apiError(404, 'Not found')],
    ['a lapsed subscription', apiError(402, 'Payment required')],
    ['a refused PIN sign-in', apiError(401, 'Invalid PIN sign-in')],
  ])('keeps the discard after %s and sends the same one later', async (_why, error) => {
    await refusedMilk();
    client.discardStockUse.mockRejectedValue(error);
    await discardIt();
    await waitFor(() => expect(told()).toHaveLength(1));
    await useStockUseQueueStore.persist.rehydrate();
    expect(discards()).toHaveLength(1);
    // It waits on its own: nothing on the till counts it as unsent.
    expect(countQueued()).toBe(0);
    expect(hasWaiting()).toBe(false);

    client.discardStockUse.mockResolvedValue({ recorded: true });
    await sendWaiting();
    expect(told()[1]).toEqual(told()[0]);
    expect(discards()).toEqual([]);
  });

  it('lets go of a discard the server cannot read, or one of a month ago', async () => {
    await refusedMilk();
    client.discardStockUse.mockRejectedValue(apiError(400, 'client_key is required'));
    await discardIt();
    await waitFor(() => expect(discards()).toEqual([]));

    await refusedMilkAgain();
    client.discardStockUse.mockRejectedValue(apiError(403, 'Permission denied'));
    await discardIt();
    await waitFor(() => expect(told()).toHaveLength(2));
    const monthAgo = new Date(Date.now() - 31 * 24 * 60 * 60_000).toISOString();
    act(() =>
      useStockUseQueueStore.setState((s) => ({ discards: s.discards.map((d) => ({ ...d, queuedAt: monthAgo })) }))
    );
    // The till was off all that time: no answer is no refusal.
    for (const error of [droppedConnection(), apiError(401, 'Unauthorized')]) {
      client.discardStockUse.mockRejectedValue(error);
      await sendWaiting();
      expect(discards()).toHaveLength(1);
    }
    client.discardStockUse.mockRejectedValue(apiError(403, 'Permission denied'));
    await sendWaiting();
    expect(discards()).toEqual([]);

    async function refusedMilkAgain(): Promise<void> {
      cleanup();
      toastMock.warning.mockClear();
      await refusedMilk();
    }
  });

  it('also sends a discard made while another one is on its way', async () => {
    await refusedMilk();
    let answer = (): void => undefined;
    client.discardStockUse.mockReturnValueOnce(
      new Promise((resolve) => (answer = () => resolve({ recorded: true })))
    );
    await discardIt();
    await waitFor(() => expect(told()).toHaveLength(1));
    const [first] = discards();
    act(() => useStockUseQueueStore.setState((s) => ({ discards: [...s.discards, { ...first, id: 'second-1' }] })));
    const second = syncPendingStockDiscards();
    answer();
    await second;
    expect(told().map(([body]) => body.clientKey)).toEqual([first.id, 'second-1']);
    expect(discards()).toEqual([]);
  });

  it('never sends a discard under another business', async () => {
    await refusedMilk();
    client.discardStockUse.mockRejectedValue(droppedConnection());
    await discardIt();
    await waitFor(() => expect(told()).toHaveLength(1));
    client.discardStockUse.mockResolvedValue({ recorded: true });
    setTestBusinessToken(202);
    business.id = '202';
    await sendWaiting();
    expect(told()).toHaveLength(1);
    setTestBusinessToken(101);
    business.id = '101';
    await useStockUseQueueStore.persist.rehydrate();
    await sendWaiting();
    expect(told()).toHaveLength(2);
    expect(discards()).toEqual([]);
  });

  it('finishes a discard that a crash cut off, unless the entry was sent again since', async () => {
    const id = await refusedMilk();
    const entry = queue()[0];
    // Both rows are there: the entry had not been taken out yet.
    act(() => useStockUseQueueStore.getState().discard(id, 'pin.token'));
    const cutOff = { queue: [entry], discards: discards() };
    act(() => useStockUseQueueStore.setState({ ...cutOff, queue: [{ ...entry, id: 'again-1' }] }));
    act(() =>
      useStockUseQueueStore.setState((s) => ({
        discards: s.discards.map((d) => ({ ...d, id: 'again-1' })),
      }))
    );
    await act(sendWaiting);
    expect(queue()).toEqual([]);
    expect(told()).toHaveLength(1);

    const again = { ...entry, id: 'again-2', status: 'syncing' as const };
    act(() =>
      useStockUseQueueStore.setState({ queue: [again], discards: [{ ...cutOff.discards[0], id: 'again-2' }] })
    );
    await syncPendingStockDiscards();
    expect(told()).toHaveLength(1);
    expect(discards()).toEqual([]);
    expect(queue()).toHaveLength(1);
  });
});

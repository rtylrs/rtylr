import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BUSINESS_ID_HEADER } from '@voxire/api';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { hasPendingGift } from './giftSettlement';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { finalizeMultiPayment } from './multiPaymentWorkflow';
import { buildCheckoutOrder, buildCreateOrderPayload, processCheckout } from './checkoutWorkflow';

const send = vi.fn(
  async (_input: RequestInfo | URL, _init?: RequestInit) =>
    new Response(
      JSON.stringify({
        order_id: String(_input).split('/').slice(-2)[0],
        message: 'Payment processed',
      }),
      { status: 200 },
    ),
);
const chargeOrder = vi.fn(async () => undefined);
const payments = [
  {
    id: 'p1',
    method: 'gift_card' as const,
    amount: 15.01,
    reference: 'GC-PRIVATE-1',
    createdAt: '',
  },
  { id: 'p2', method: 'cash' as const, amount: 9.99, createdAt: '' },
];
const order = buildCheckoutOrder({
  id: 'local-1',
  items: [],
  subtotal: 10,
  tax: 0,
  total: 10,
  createdAt: '',
});
const createOrder = vi.fn(async () => ({ orderId: '501' }));
const enqueueOffline = vi.fn();
const checkout = {
  order,
  payload: buildCreateOrderPayload({ items: [], method: 'gift_card' }),
  method: 'gift_card' as const,
  giftCardCode: 'GC-PRIVATE-2',
  createOrder,
  chargeOrder,
  enqueueOffline,
  recordCashSale: vi.fn(),
};

beforeEach(() => {
  vi.clearAllMocks();
  setTestBusinessToken(41, 2);
  useTerminalContextStore.getState().setTerminalContext(1, 3, '41');
  vi.stubGlobal('fetch', send);
});

afterEach(() => {
  vi.unstubAllGlobals();
  useEmployeeSessionStore.setState({ loading: false });
  useEmployeeSessionStore.getState().endSession();
  useTerminalContextStore.getState().clearTerminalContext();
  clearTestBusinessToken();
  localStorage.clear();
});

const key = (i: number) => new Headers(send.mock.calls[i][1]?.headers).get('Idempotency-Key');

describe('gift card payments', () => {
  it('sends one atomic payment with cash and gift amounts in cents', async () => {
    await finalizeMultiPayment({ orderId: '88', payments, chargeOrder });
    expect(chargeOrder).not.toHaveBeenCalled();
    expect(send).toHaveBeenCalledTimes(1);
    expect(String(send.mock.calls[0][0])).toContain('/pos/orders/payments/v2/orders/88/payment');
    expect(JSON.parse(String(send.mock.calls[0][1]?.body))).toEqual({
      order_id: '88',
      tenders: [
        { method: 'gift_card', amount_cents: '1501', code: 'GC-PRIVATE-1' },
        { method: 'cash', amount_cents: '999' },
      ],
    });
    expect(new Headers(send.mock.calls[0][1]?.headers).get(BUSINESS_ID_HEADER)).toBe('41');
    expect(key(0)).toBeTruthy();
  });

  it('fails closed against an older server without redeeming or queueing', async () => {
    send.mockResolvedValueOnce(new Response('{}', { status: 404 }));
    await expect(processCheckout(checkout)).rejects.toThrow();
    expect(send).toHaveBeenCalledTimes(1);
    expect(createOrder).toHaveBeenCalledWith(expect.objectContaining({ paymentMethod: 'split' }));
    expect(chargeOrder).not.toHaveBeenCalled();
    expect(enqueueOffline).not.toHaveBeenCalled();
  });

  it('reuses the original key after a lost response without editing or recreating the order', async () => {
    send.mockRejectedValueOnce(new TypeError('network unavailable'));
    await expect(processCheckout(checkout)).rejects.toThrow();
    expect(hasPendingGift(501)).toBe(true);
    expect(localStorage.getItem('pos-gift-payment:41:501')).not.toContain('GC-PRIVATE');
    const persistExistingOrder = vi.fn();
    const resumed = { ...checkout, existingOrderId: 501, persistExistingOrder };
    const changed = { ...resumed, giftCardCode: 'different' };
    await expect(processCheckout(changed)).rejects.toThrow();
    setTestBusinessToken(41, 3);
    await expect(processCheckout(resumed)).rejects.toThrow();
    setTestBusinessToken(41, 2);
    await processCheckout(resumed);
    expect(persistExistingOrder).not.toHaveBeenCalled();
    expect(createOrder).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledTimes(2);
    expect(key(0)).toBeTruthy();
    expect(key(0)).toEqual(key(1));
    expect(send.mock.calls[0][1]?.body).toEqual(send.mock.calls[1][1]?.body);
  });
});

it.each([200, 503])('retains exact proof for an unconfirmed response (%i)', async (status) => {
  send.mockResolvedValueOnce(new Response('{"order_id":"999"}', { status }));
  const attempt = () => finalizeMultiPayment({ orderId: '88', payments, chargeOrder });
  await expect(attempt()).rejects.toThrow();
  expect(hasPendingGift('88')).toBe(true);
  await attempt();
  expect(key(0)).toBe(key(1));
  expect(hasPendingGift('88')).toBe(false);
});

it('leaves recovery to the original cashier if a PIN changes during the request', async () => {
  send.mockImplementationOnce(async () => {
    useEmployeeSessionStore.setState({
      isActive: true,
      employee: {
        id: '12',
        posUserId: '45',
        locationId: 1,
        name: 'Sam',
        role: 'cashier',
        capabilities: {
          canVoid: false,
          canRefund: false,
          canOpenDrawer: false,
          canApplyDiscount: false,
          maxDiscountPct: 0,
        },
      },
    });
    return new Response('{"order_id":"88"}', { status: 200 });
  });
  const attempt = () => finalizeMultiPayment({ orderId: '88', payments, chargeOrder });
  await expect(attempt()).rejects.toThrow();
  await expect(attempt()).rejects.toThrow();
  useEmployeeSessionStore.getState().endSession();
  useTerminalContextStore.getState().setTerminalContext(1, 4, '41');
  await expect(attempt()).rejects.toThrow();
  useTerminalContextStore.getState().setTerminalContext(1, 3, '41');
  await attempt();
  expect(send).toHaveBeenCalledTimes(2);
  expect(key(0)).toBe(key(1));
});

it('keeps render safe and refuses a debit if storage cannot be read', async () => {
  const read = vi.spyOn(localStorage, 'getItem').mockImplementation(() => {
    throw new Error('storage denied');
  });
  try {
    expect(hasPendingGift('88')).toBe(false);
    await expect(finalizeMultiPayment({ orderId: '88', payments, chargeOrder })).rejects.toThrow();
    expect(send).not.toHaveBeenCalled();
  } finally {
    read.mockRestore();
  }
});

it('requires a definite storage read before editing or switching a pending order to another tender', async () => {
  const persistExistingOrder = vi.fn();
  const resumed = { ...checkout, existingOrderId: 501, persistExistingOrder };
  send.mockRejectedValueOnce(new TypeError('lost reply'));
  await expect(processCheckout(checkout)).rejects.toThrow();
  const proof = localStorage.getItem('pos-gift-payment:41:501');
  expect(proof).toBeTruthy();
  const read = vi.spyOn(localStorage, 'getItem').mockImplementation(() => {
    throw new Error('storage denied');
  });
  try {
    expect(hasPendingGift(501)).toBe(false);
    await expect(processCheckout({ ...resumed, method: 'card' })).rejects.toThrow();
    await expect(processCheckout(resumed)).rejects.toThrow();
    for (const entries of [payments, payments.slice(1)]) {
      await expect(finalizeMultiPayment({ orderId: '501', payments: entries, chargeOrder })).rejects.toThrow();
    }
    expect(persistExistingOrder).not.toHaveBeenCalled();
    expect(chargeOrder).not.toHaveBeenCalled();
    expect(send).toHaveBeenCalledTimes(1);
  } finally {
    read.mockRestore();
  }
  expect(localStorage.getItem('pos-gift-payment:41:501')).toBe(proof);
});

const operator = {
  id: '12',
  posUserId: '45',
  locationId: 1,
  role: 'cashier',
  name: 'Sam',
  operatorToken: 'synthetic-operator',
  operatorTokenExpiresAt: '2099-01-01T00:00:00Z',
  capabilities: {
    canVoid: false,
    canRefund: false,
    canOpenDrawer: false,
    canApplyDiscount: false,
    maxDiscountPct: 0,
  },
};

it.each([
  { operatorTokenExpiresAt: '2020-01-01T00:00:00Z' },
  { operatorTokenExpiresAt: null },
  { operatorToken: '  ' },
  { posUserId: '0' },
  { locationId: 2 },
])('requires an active PIN session before creating an order (%j)', async (details) => {
  useEmployeeSessionStore.setState({ isActive: true, employee: { ...operator, ...details } });
  await expect(processCheckout(checkout)).rejects.toThrow();
  expect(createOrder).not.toHaveBeenCalled();
  expect(send).not.toHaveBeenCalled();
});

it('blocks gift payments during PIN authentication', async () => {
  useEmployeeSessionStore.setState({ loading: true });
  await expect(processCheckout(checkout)).rejects.toThrow();
  expect(createOrder).not.toHaveBeenCalled();
});

it('requires a new confirmation on PIN renewal and permits exact recovery for the same employee', async () => {
  useEmployeeSessionStore.setState({ isActive: true, employee: operator });
  send.mockImplementationOnce(async () => {
    useEmployeeSessionStore.setState({ employee: { ...operator, operatorToken: 'renewed' } });
    return new Response('{"order_id":"88"}', { status: 200 });
  });
  const attempt = () => finalizeMultiPayment({ orderId: '88', payments, chargeOrder });
  await expect(attempt()).rejects.toThrow();
  expect(hasPendingGift(88)).toBe(true);
  expect(localStorage.getItem('pos-gift-payment:41:88')).not.toContain(operator.operatorToken);
  await attempt();
  expect(key(0)).toBe(key(1));
});

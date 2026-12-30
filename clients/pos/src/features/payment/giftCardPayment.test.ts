import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BUSINESS_ID_HEADER } from '@voxire/api';
import { useCartStore } from '../../shared/stores/cartStore';
import { withPersistenceSuppressed } from '../../shared/services/storage/posTenantStorage';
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
  useCartStore.getState().clearCart();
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

function linkedOrder() {
  useCartStore.getState().addItem({ productId: 1, name: 'Latte', unitPrice: 10, notes: 'Oat' });
  useCartStore.getState().setServerOrderId(501);
  const items = useCartStore.getState().items;
  const payCheckout = () => processCheckout({ ...checkout, existingOrderId: 501, giftCartItems: items });
  const payMulti = () => finalizeMultiPayment({
    orderId: '501',
    payments: [{ ...payments[0], amount: 10, reference: checkout.giftCardCode }],
    chargeOrder,
  });
  return { payCheckout, payMulti, items };
}

it.each(['checkout', 'multi'])('recovers a lost %s gift payment from the other screen', async (from) => {
  const { payCheckout, payMulti, items } = linkedOrder();
  const [first, retry] = from === 'checkout' ? [payCheckout, payMulti] : [payMulti, payCheckout];
  send.mockRejectedValueOnce(new TypeError('lost reply'));
  await expect(first()).rejects.toThrow();
  expect(send).toHaveBeenCalledTimes(1);
  useCartStore.setState({ items: [{ ...items[0], notes: 'Almond' }] });
  await expect(retry()).rejects.toThrow();
  expect(send).toHaveBeenCalledTimes(1);
  useCartStore.setState({ items });
  await retry();
  expect(send).toHaveBeenCalledTimes(2);
  expect(key(0)).toBeTruthy();
  expect(key(0)).toBe(key(1));
  expect(send.mock.calls[1][1]?.body).toBe(send.mock.calls[0][1]?.body);
  expect(hasPendingGift(501)).toBe(false);
});

it('does not use unrelated cart lines when retrying a standalone ticket', async () => {
  const { items } = linkedOrder();
  const attempt = () => finalizeMultiPayment({ orderId: '88', payments, chargeOrder });
  send.mockRejectedValueOnce(new TypeError('lost reply'));
  await expect(attempt()).rejects.toThrow();
  useCartStore.setState({ items: [{ ...items[0], notes: 'Almond' }] });
  await attempt();
  expect(key(0)).toBe(key(1));
});

it('refuses to settle a linked ticket with edits missing from storage', async () => {
  const { payMulti, items } = linkedOrder();
  withPersistenceSuppressed(() => useCartStore.setState({ items: [{ ...items[0], notes: 'Almond' }] }));
  await expect(payMulti()).rejects.toThrow();
  expect(send).not.toHaveBeenCalled();
  expect(hasPendingGift(501)).toBe(false);
});

it.each(['checkout', 'multi'])('rechecks cart contents after hashing on %s', async (from) => {
  const { payCheckout, payMulti, items } = linkedOrder();
  const hash = crypto.subtle.digest.bind(crypto.subtle);
  const digest = vi.spyOn(crypto.subtle, 'digest').mockImplementationOnce(async (...args) => {
    const result = await hash(...args);
    useCartStore.setState({ items: [{ ...items[0], notes: 'Almond' }] });
    return result;
  });
  try {
    await expect(from === 'checkout' ? payCheckout() : payMulti()).rejects.toThrow();
    expect(digest).toHaveBeenCalled();
    expect(send).not.toHaveBeenCalled();
    expect(hasPendingGift(501)).toBe(false);
  } finally {
    digest.mockRestore();
  }
});

it.each([
  [409, 'gift_payment_drawer_closed', false],
  [409, 'Session closed', true],
  [403, 'gift_payment_drawer_closed', true],
  [404, 'Missing', true],
  [500, 'gift_payment_drawer_closed', true],
] as const)('handles recovery after HTTP %i %s', async (status, message, pending) => {
  const attempt = () => finalizeMultiPayment({ orderId: '88', payments, chargeOrder });
  send.mockRejectedValueOnce(new TypeError('lost reply'));
  await expect(attempt()).rejects.toThrow();
  send.mockResolvedValueOnce(new Response(JSON.stringify({ message }), { status }));
  await expect(attempt()).rejects.toThrow();
  expect(key(0)).toBe(key(1));
  expect(hasPendingGift(88)).toBe(pending);
});

it('keeps the original pending attempt on a business change during a definitive rejection', async () => {
  const attempt = () => finalizeMultiPayment({ orderId: '88', payments, chargeOrder });
  send.mockRejectedValueOnce(new TypeError('lost reply'));
  await expect(attempt()).rejects.toThrow();
  send.mockImplementationOnce(async () => {
    setTestBusinessToken(42, 2);
    return new Response('{"message":"gift_payment_drawer_closed"}', { status: 409 });
  });
  await expect(attempt()).rejects.toThrow();
  expect(hasPendingGift(88)).toBe(false);
  setTestBusinessToken(41, 2);
  expect(hasPendingGift(88)).toBe(true);
});

it('rejects checkout when a newer stored cart differs from the items captured for payment', async () => {
  const { payCheckout, items } = linkedOrder();
  useCartStore.setState({ items: [{ ...items[0], notes: 'Almond' }] });
  await expect(payCheckout()).rejects.toThrow();
  expect(send).not.toHaveBeenCalled();
});

it.each([0, -1, 1.004])('rejects an invalid cash row of %s in a gift settlement', async (amount) => {
  const entries = [payments[0], { ...payments[1], amount }];
  await expect(finalizeMultiPayment({ orderId: '88', payments: entries, chargeOrder })).rejects.toThrow();
  expect(send).not.toHaveBeenCalled();
  expect(hasPendingGift(88)).toBe(false);
});

it('does not clear a replacement proof when an earlier retry returns its closed drawer refusal', async () => {
  const attempt = () => finalizeMultiPayment({ orderId: '88', payments, chargeOrder });
  send.mockRejectedValueOnce(new TypeError('lost reply'));
  await expect(attempt()).rejects.toThrow();
  send.mockImplementationOnce(async () => {
    localStorage.setItem('pos-gift-payment:41:88', 'replacement');
    return new Response('{"message":"gift_payment_drawer_closed"}', { status: 409 });
  });
  await expect(attempt()).rejects.toThrow();
  expect(localStorage.getItem('pos-gift-payment:41:88')).toBe('replacement');
});

it('keeps another cart with identical items from taking over a resumed gift order during save', async () => {
  const { items } = linkedOrder();
  await expect(processCheckout({
    ...checkout,
    existingOrderId: 501,
    giftCartItems: items,
    persistExistingOrder: async () => {
      useCartStore.setState({ localOrderId: 'different-cart' });
      return checkout.order.total;
    },
  })).rejects.toThrow();
  expect(send).not.toHaveBeenCalled();
});

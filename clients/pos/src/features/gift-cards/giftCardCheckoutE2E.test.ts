import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import {
  buildCheckoutOrder,
  buildCreateOrderPayload,
  processCheckout,
} from '../payment/checkoutWorkflow';
import { finalizeMultiPayment } from '../payment/multiPaymentWorkflow';
import { showPaymentError } from '../payment/paymentFailure';
import i18n from '../../test/i18n';
import type { CartItem } from '../../shared/stores/cartStore';
import { DrawerTradeError } from '../close-session/drawerTrade';
import type { PaymentEntry } from '../../shared/types/pos';

const settleGiftPayment = vi.hoisted(() => vi.fn());
const toast = vi.hoisted(() => ({ error: vi.fn() }));
vi.mock('sonner', () => ({ toast }));
vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ settleGiftPayment }),
}));

beforeEach(() => {
  vi.clearAllMocks();
  setTestBusinessToken(10);
  settleGiftPayment.mockResolvedValue({ orderId: '301' });
});
afterEach(clearTestBusinessToken);

const item: CartItem = {
  lineId: '2::',
  id: '2::',
  productId: 2,
  name: 'Pizza',
  unitPrice: 25,
  price: 25,
  quantity: 2,
  modifiers: [],
  discountPct: 0,
  discountAmount: 0,
  taxRate: 0,
  status: 'pending',
  notes: '',
};

describe('gift card checkout', () => {
  const chargeOrder = vi.fn();
  const order = buildCheckoutOrder({
    id: 'local-2',
    items: [item],
    subtotal: 50,
    tax: 0,
    total: 50,
    customerId: 1,
    createdAt: '2026-05-13T10:00:00.000Z',
  });
  const checkout = {
    order,
    method: 'gift_card' as const,
    giftCardCode: 'GC-FULL',
    payload: buildCreateOrderPayload({ items: [item], method: 'gift_card' }),
    createOrder: vi.fn(async () => ({ orderId: '301' })),
    chargeOrder,
    enqueueOffline: vi.fn(),
    recordCashSale: vi.fn(),
  };

  it('sends the full order amount once without a zero balance charge', async () => {
    expect(await processCheckout(checkout)).toEqual({ status: 'online', orderId: 301 });
    expect(settleGiftPayment).toHaveBeenCalledWith(
      { orderId: '301', tenders: [{ code: 'GC-FULL', method: 'gift_card', amountCents: '5000' }] },
      expect.objectContaining({
        headers: expect.objectContaining({ 'Idempotency-Key': expect.any(String) }),
      }),
    );
    expect(chargeOrder).not.toHaveBeenCalled();
  });

  it('never settles the remainder or books cash if the server refuses a card', async () => {
    settleGiftPayment.mockRejectedValueOnce({ statusCode: 409 });
    await expect(processCheckout(checkout)).rejects.toMatchObject({ key: 'payment.failed.paymentRefused' });
    expect(chargeOrder).not.toHaveBeenCalled();
    expect(checkout.enqueueOffline).not.toHaveBeenCalled();
    expect(checkout.recordCashSale).not.toHaveBeenCalled();
  });

  it.each([
    [403, "You don't have permission to access this resource"],
    [400, 'Tenders must exactly cover the order total'],
    [409, 'Original register session unavailable'],
  ])('is not sure of a card that is refused with %i after a try without an answer', async (statusCode, message) => {
    const refusal = Object.assign(new Error('refused'), { statusCode, body: JSON.stringify({ message }) });
    const text = async () => {
      const error = await processCheckout({ ...checkout, existingOrderId: 301 }).catch((thrown: unknown) => thrown);
      showPaymentError(error, (key) => i18n.t(key), { orderId: 301, methods: ['gift_card'] });
      return toast.error.mock.lastCall?.[0];
    };
    const notSure = 'We could not confirm the payment. Check the order before taking money again.';
    settleGiftPayment.mockRejectedValueOnce(new TypeError('Failed to fetch')).mockRejectedValueOnce(refusal);
    expect(await text()).toBe(notSure);
    const [first] = settleGiftPayment.mock.calls;
    expect(await text()).toBe(notSure);
    expect(settleGiftPayment.mock.calls[1]).toEqual(first);
    showPaymentError(new DrawerTradeError(), (key) => i18n.t(key), { orderId: 301 });
    expect(toast.error.mock.lastCall?.[0]).toBe(notSure);
  });

  it.each([[20], [15, 15]])('sends the cards and remaining cash together', async (...amounts) => {
    const payments: PaymentEntry[] = amounts.map((amount, index) => ({
      id: String(index),
      method: 'gift_card',
      reference: 'GC-' + index,
      amount,
      createdAt: '',
    }));
    const cash = 50 - amounts.reduce((sum, n) => sum + n, 0);
    payments.push({ id: 'cash', method: 'cash', amount: cash, createdAt: '' });
    await finalizeMultiPayment({ orderId: '301', payments, chargeOrder });
    expect(settleGiftPayment).toHaveBeenCalledTimes(1);
    expect(settleGiftPayment.mock.calls[0][0].tenders).toEqual([
      ...amounts.map((amount, index) => ({
        method: 'gift_card',
        code: 'GC-' + index,
        amountCents: String(amount * 100),
      })),
      { method: 'cash', amountCents: String(cash * 100) },
    ]);
    expect(chargeOrder).not.toHaveBeenCalled();
  });
});

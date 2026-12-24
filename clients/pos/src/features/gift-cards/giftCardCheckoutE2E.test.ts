import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import {
  buildCheckoutOrder,
  buildCreateOrderPayload,
  processCheckout,
} from '../payment/checkoutWorkflow';
import { finalizeMultiPayment } from '../payment/multiPaymentWorkflow';
import type { CartItem } from '../../shared/stores/cartStore';
import type { PaymentEntry } from '../../shared/types/pos';

const settleGiftPayment = vi.hoisted(() => vi.fn());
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
    await expect(processCheckout(checkout)).rejects.toMatchObject({ statusCode: 409 });
    expect(chargeOrder).not.toHaveBeenCalled();
    expect(checkout.enqueueOffline).not.toHaveBeenCalled();
    expect(checkout.recordCashSale).not.toHaveBeenCalled();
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

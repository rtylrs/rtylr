import { describe, expect, it } from 'vitest';
import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { buildReceiptFromOrder } from './orderReceipt';

function paidWith(paymentMethod: string): Order {
  return { id: '41', total: 12.5, paymentMethod, paidAt: '2026-12-14T10:00:00Z', items: [] };
}

describe('buildReceiptFromOrder', () => {
  it('keeps an order put on account as on account', () => {
    expect(buildReceiptFromOrder(paidWith('on_account')).payments[0].method).toBe('on_account');
  });

  it('keeps the methods it knows and calls the rest other', () => {
    expect(buildReceiptFromOrder(paidWith('card')).payments[0].method).toBe('card');
    expect(buildReceiptFromOrder(paidWith('qr')).payments[0].method).toBe('other');
  });

  // onion sends 'cash' as the method of an order nobody has paid yet.
  const order = (extra: Partial<Order>): Order => ({
    id: '42',
    total: 4.5,
    paymentMethod: 'cash',
    createdAt: '2026-12-17T08:00:00Z',
    items: [],
    ...extra,
  });

  it('lists no payment on an unpaid order', () => {
    const receipt = buildReceiptFromOrder(order({ paymentStatus: 'unpaid', amountPaid: 0, paidAt: '' }));

    expect(receipt.payments).toEqual([]);
    expect(receipt.paymentStatus).toBe('unpaid');
  });

  it('takes an order with no payment status and no payment time as unpaid', () => {
    const receipt = buildReceiptFromOrder(order({ paymentStatus: '', paidAt: '' }));

    expect(receipt.payments).toEqual([]);
    expect(receipt.paymentStatus).toBe('unpaid');
  });

  it('lists what a paid order left in the till, without the change', () => {
    const receipt = buildReceiptFromOrder(
      order({ paymentStatus: 'paid', amountPaid: 20, changeDue: 15.5, paidAt: '2026-12-17T08:05:00Z' }),
    );

    expect(receipt.payments).toMatchObject([{ method: 'cash', amount: 4.5 }]);
    expect(receipt.paymentStatus).toBe('paid');
  });

  it('lists the total when a paid order has no amount, as an online payment does', () => {
    const receipt = buildReceiptFromOrder(order({ paymentStatus: 'paid', amountPaid: 0, changeDue: 0 }));

    expect(receipt.payments).toMatchObject([{ amount: 4.5 }]);
  });

  it('lists only the part paid on a partly paid order', () => {
    const receipt = buildReceiptFromOrder(order({ paymentStatus: 'partial', amountPaid: 1.5 }));

    expect(receipt.payments).toMatchObject([{ method: 'cash', amount: 1.5 }]);
    expect(receipt.paymentStatus).toBe('partial');
  });

  it('keeps the payment of a refunded order and says it was refunded', () => {
    const receipt = buildReceiptFromOrder(
      order({ paymentStatus: 'refunded', amountPaid: 4.5, paidAt: '2026-12-17T08:05:00Z' }),
    );

    expect(receipt.payments).toMatchObject([{ method: 'cash', amount: 4.5 }]);
    expect(receipt.paymentStatus).toBe('refunded');
  });
});

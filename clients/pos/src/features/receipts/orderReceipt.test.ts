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
});

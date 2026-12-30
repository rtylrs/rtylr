import { describe, expect, it } from 'vitest';
import { buildReceiptFromOrder, printedAmounts, printedPaymentMethod } from './receiptArtifact';
import type { Order } from '../../shared/types/pos';
import { roundCents } from '../../shared/utils/orderCalc';

const order: Order = {
  id: 'local-1',
  status: 'paid',
  items: [{ id: 'line-1', name: 'Burger', price: 10, quantity: 2 }],
  subtotal: 20,
  tax: 1.6,
  tip: 0,
  discount: 0,
  total: 21.6,
  createdAt: '2026-05-06T00:00:00.000Z',
  paidAt: '2026-05-06T00:01:00.000Z',
};

describe('buildReceiptFromOrder', () => {
  it('creates a durable printable receipt for a paid checkout order', () => {
    expect(
      buildReceiptFromOrder({
        order,
        method: 'cash',
        printedAt: '2026-05-06T00:02:00.000Z',
      })
    ).toEqual({
      id: 'receipt-local-1',
      orderId: 'local-1',
      total: 21.6,
      printedAt: '2026-05-06T00:02:00.000Z',
      items: [{ name: 'Burger', qty: 2, price: 10 }],
      payments: [
        {
          id: 'payment-local-1',
          method: 'cash',
          amount: 21.6,
          createdAt: '2026-05-06T00:02:00.000Z',
        },
      ],
    });
  });
});

describe('buildReceiptFromOrder notes', () => {
  it('keeps what the customer wrote, without the status tags', () => {
    expect(
      buildReceiptFromOrder({
        order: {
          ...order,
          items: [{ ...order.items[0], notes: ' no onion ' }],
          notes: 'Ring twice\nDelivery address: 12 Hamra Street\nDisplay currency: USD [Held: table 4]',
        },
        method: 'cash',
        printedAt: '2026-05-06T00:02:00.000Z',
      }),
    ).toMatchObject({
      items: [{ note: 'no onion' }],
      note: 'Ring twice',
      deliveryAddress: '12 Hamra Street',
    });
  });
});

describe('printedAmounts', () => {
  const sale = (subtotal: number, discount: number, tax: number, total: number, tip = 0) => ({
    subtotal, discount, tax, tip, total,
  });
  // The rule of the receipt printer: core/src/validation/receipt.rs.
  const printable = (lines: ReturnType<typeof printedAmounts>) =>
    lines.discount <= lines.subtotal &&
    Math.abs(lines.subtotal - lines.discount + lines.tax + lines.tip - lines.total) < 0.005;

  it('keeps lines that add up', () => {
    expect(printedAmounts(sale(20, 2, 1.8, 20.8, 1))).toEqual(sale(20, 2, 1.8, 20.8, 1));
  });

  it.each([
    ['a tax with a part of a cent', sale(12.5, 0, 1.375, 13.88), sale(12.5, 0, 1.38, 13.88)],
    ['10% off 2.05', sale(2.05, 0.205, 0, 1.84), sale(2.05, 0.21, 0, 1.84)],
    ['a saved order a cent short', sale(1.25, 0.12, 0, 1.12), sale(1.25, 0.13, 0, 1.12)],
    ['a saved order a cent over', sale(1.25, 0.13, 0, 1.13), sale(1.25, 0.12, 0, 1.13)],
    ['a cent with a tax and no discount', sale(10, 0, 1.1, 11.09), sale(9.99, 0, 1.1, 11.09)],
    ['a cent the other way without a discount', sale(10, 0, 1.1, 11.11), sale(10.01, 0, 1.1, 11.11)],
  ])('sends lines that add up: %s', (_, given, printed) => {
    expect(printedAmounts(given)).toEqual(printed);
    expect(printable(printed)).toBe(true);
  });

  it.each([
    ['miss the total by more than a cent', sale(8, 2, 0.88, 8.88), 8.88],
    ['take off more than the subtotal', sale(1, 1, 0.01, 0), 0],
    ['are not known', sale(Number.NaN, 0, 0, 5), 5],
  ])('prints the total alone when the lines %s', (_, given, total) => {
    expect(printedAmounts(given)).toEqual(sale(total, 0, 0, total));
  });

  it('adds up for every price, discount and tax rate, and keeps the lines', () => {
    for (let cents = 1; cents <= 3000; cents += 7) {
      for (const off of [0, 0.05, 0.1, 0.125, 0.33]) {
        for (const rate of [0, 0.05, 0.11, 0.155]) {
          const subtotal = cents / 100;
          const discount = subtotal * off;
          const tax = (subtotal - discount) * rate;
          const printed = printedAmounts(sale(subtotal, discount, tax, subtotal - discount + tax));
          expect(printable(printed)).toBe(true);
          expect(Math.abs(printed.tax - tax)).toBeLessThan(0.0051);
          expect(Math.abs(roundCents(printed.subtotal - subtotal))).toBeLessThanOrEqual(0.01);
        }
      }
    }
  });
});

describe('printedPaymentMethod', () => {
  it('spells the on account method as words for the printer', () => {
    expect(printedPaymentMethod('on_account')).toBe('on account');
  });

  it('sends every other method as it is', () => {
    expect(printedPaymentMethod('cash')).toBe('cash');
    expect(printedPaymentMethod('gift_card')).toBe('gift_card');
  });
});

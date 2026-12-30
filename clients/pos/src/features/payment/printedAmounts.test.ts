/** From the lines in the cart to the money lines that the receipt printer gets. */
import { afterEach, describe, expect, it } from 'vitest';
import { useCartStore } from '../../shared/stores/cartStore';
import { lineBeforeDiscount, roundTotal } from '../../shared/utils/orderCalc';
import { printedAmounts } from './receiptArtifact';

const cart = () => useCartStore.getState();

interface Product { unitPrice: number; taxRate: number; quantity?: number; discountPct?: number; discountAmount?: number }

function sell(product: Product, orderPercent = 0) {
  cart().newOrder();
  cart().addItem({ productId: 1, name: 'Cake', ...product });
  if (orderPercent) cart().setOrderDiscount({ type: 'percentage', value: orderPercent });
}

/** What the payment page prints for the cart. */
const lines = () =>
  printedAmounts({
    subtotal: cart().items.reduce((sum, item) => sum + lineBeforeDiscount(item), 0),
    discount: cart().discountTotal(),
    tax: cart().taxTotal(),
    tip: 0,
    total: cart().total(),
  });

/** The rule of the receipt printer: core/src/validation/receipt.rs. */
const printable = (sale: ReturnType<typeof printedAmounts>) =>
  Object.values(sale).every((line) => line >= 0) &&
  sale.discount <= sale.subtotal + 0.005 &&
  Math.abs(sale.subtotal - sale.discount + sale.tax + sale.tip - sale.total) < 0.005;

/** The totals of a saved order: the server rounds each of them by itself. */
function takeServerTotals() {
  const { subtotal, taxTotal, total, orderDiscount } = cart();
  const net = subtotal();
  cart().takeServerTotals({
    subtotal: roundTotal(net),
    taxAmount: roundTotal(taxTotal()),
    discountAmount: roundTotal((net * (orderDiscount?.value ?? 0)) / 100),
    total: roundTotal(total()),
  } as Parameters<ReturnType<typeof cart>['takeServerTotals']>[0]);
}

afterEach(() => cart().newOrder());

describe('the printed lines of a sale', () => {
  it.each([
    [0.5, 200, 11, 0],
    [0.25, 400, 10, 0],
    [0.5, 200, 5, 0],
    [0.25, 400, 11, 10],
  ])('are taken by the printer: steps of %d, %i sales, %i%% tax, %i%% off', (step, count, taxRate, percent) => {
    const refused: string[] = [];
    for (let i = 1; i <= count; i++) {
      sell({ unitPrice: i * step, taxRate }, percent);
      const check = (from: string) => {
        const sale = lines();
        // A total alone is taken as well, but each of these sales has a tax line.
        if (!printable(sale) || Math.abs(sale.tax - cart().taxTotal()) > 0.0051) refused.push(`${from} ${i * step}`);
      };
      check('till');
      takeServerTotals();
      check('server');
    }
    expect(refused).toEqual([]);
  });

  it.each([
    ['a percentage', { discountPct: 20 }],
    ['an amount', { discountAmount: 2 }],
  ])('count %s off a single product once', (_, own) => {
    sell({ unitPrice: 10, taxRate: 10, ...own });
    expect(lines()).toEqual({ subtotal: 10, discount: 2, tax: 0.8, tip: 0, total: 8.8 });
    sell({ unitPrice: 10, taxRate: 10, ...own }, 50);
    expect(lines()).toEqual({ subtotal: 10, discount: 6, tax: 0.4, tip: 0, total: 4.4 });
  });

  it('add up in lira', () => {
    sell({ unitPrice: 445000, taxRate: 11, quantity: 2, discountPct: 10 });
    expect(lines()).toEqual({ subtotal: 890000, discount: 89000, tax: 88110, tip: 0, total: 889110 });
  });
});

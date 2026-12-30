import { beforeEach, expect, it } from 'vitest';
import { useCartStore } from '../../shared/stores/cartStore';
import { confirmOrderTotal, OrderTotalChangedError } from './orderTotal';

/** The server writes a total with two decimals, an exact half to the even cent. */
function stored(value: number): number {
  const half = Number.isInteger(value * 8) && !Number.isInteger(value * 4);
  return half ? (2 * Math.round(value * 50)) / 100 : Number(value.toFixed(2));
}

/** domain/resume.rs, Edit::totals: what saving the cart as it is now gives. */
function saved() {
  const { items, orderDiscount } = useCartStore.getState();
  const subtotal = items.reduce((sum, item) => sum + item.unitPrice * item.quantity, 0);
  const tax = items.reduce((sum, item) => sum + item.unitPrice * item.quantity * (item.taxRate / 100), 0);
  const off = Math.min(orderDiscount?.value ?? 0, subtotal);
  const taxed = tax * (1 - off / subtotal);
  return {
    subtotal: stored(subtotal),
    discountAmount: stored(off),
    taxAmount: stored(taxed),
    total: stored(Math.max(0, subtotal - off + taxed)),
  };
}

const confirm = () => confirmOrderTotal(saved());
const fill = (lines: Array<[price: number, quantity: number, taxRate: number]>, percent = 0) => {
  const cart = useCartStore.getState();
  cart.replaceItemsFromProducts(lines.map(([unitPrice, quantity, taxRate], i) => ({
    productId: i + 1, name: `P${i}`, unitPrice, quantity, taxRate,
  })));
  const subtotal = lines.reduce((sum, [price, quantity]) => sum + price * quantity, 0);
  if (percent) cart.setOrderDiscount({ type: 'fixed', value: stored((subtotal * percent) / 100) });
};

beforeEach(() => useCartStore.getState().newOrder());

it.each([
  ['three lines at 11% less 10%', [[4.35, 1, 11], [2.71, 3, 11], [3.99, 2, 11]], 10],
  ['three lines at 11% less 15%', [[4.35, 1, 11], [2.71, 3, 11], [3.99, 2, 11]], 15],
  ['three lines with the tax in their prices less 10%', [[4.35, 1, 0], [2.71, 3, 0], [3.99, 2, 0]], 10],
] as const)('confirms %s at once', (_order, lines, percent) => {
  fill(lines.map(([price, quantity, tax]) => [price, quantity, tax]), percent);
  expect(confirm()).toBe(saved().total);
});

it('asks once when the server rounds half a cent the other way, then takes its total', () => {
  fill([[3.75, 1, 10]]);
  expect(useCartStore.getState().total()).toBe(4.125);
  expect(confirm).toThrow(OrderTotalChangedError);
  expect(useCartStore.getState().total()).toBe(4.12);
  expect(confirm()).toBe(4.12);
});

it('never asks a second time for an order nobody changed', () => {
  let seed = 7;
  const next = (below: number) => (seed = (seed * 48271) % 2147483647) % below;
  let asked = 0;
  for (let i = 0; i < 3000; i++) {
    const lira = i % 3 === 0;
    fill(
      Array.from({ length: 1 + next(5) }, () => [
        lira ? (1 + next(400)) * 5000 : (1 + next(3000)) / 100, 1 + next(4), [0, 5, 10, 11][next(4)],
      ]),
      next(4) * 5,
    );
    const { total } = saved();
    try {
      expect(confirm()).toBe(total);
    } catch (error) {
      if (!(error instanceof OrderTotalChangedError)) throw error;
      asked += 1;
      expect(confirm()).toBe(total);
    }
  }
  expect(asked).toBeLessThan(60);
});

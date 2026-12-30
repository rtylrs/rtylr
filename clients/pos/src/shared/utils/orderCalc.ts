// Pure helpers for order-level calculations.

import type { OrderLineItem } from '../types/pos';

/** Sum of all line item prices (price * quantity). */
export function orderSubtotal(items: OrderLineItem[]): number {
  return items.reduce((sum, item) => sum + item.price * item.quantity, 0);
}

/** What a cart line costs with its extras, before its own discount. */
export function lineBeforeDiscount(line: {
  unitPrice: number;
  quantity: number;
  modifiers: readonly { priceDelta: number }[];
}): number {
  const extras = line.modifiers.reduce((sum, extra) => sum + extra.priceDelta, 0);
  return (line.unitPrice + extras) * line.quantity;
}

/** Round a currency amount to two decimal places. */
export function roundCents(amount: number): number {
  return Math.round(amount * 100) / 100;
}

/**
 * A total in cents, as the server writes it: 4.995 is 5.00, where roundCents
 * gives 4.99. An exact half goes to the even cent: 4.125 is 4.12.
 */
export function roundTotal(total: number): number {
  // toFixed goes by the exact value too, but takes an exact half up. A half
  // cent is only exact in eighths: .125, .375, .625 and .875.
  const half = Number.isInteger(total * 8) && !Number.isInteger(total * 4);
  return half ? (2 * Math.round(total * 50)) / 100 : Number(total.toFixed(2));
}

/** Calculate tax amount from a subtotal and a tax rate (0-1). */
export function calcTax(subtotal: number, taxRate: number): number {
  if (!Number.isFinite(subtotal) || subtotal < 0) return 0;
  if (!Number.isFinite(taxRate) || taxRate < 0) return 0;
  return roundCents(subtotal * taxRate);
}

/** Calculate the change due when tendering cash. Returns 0 if tendered < due. */
export function calcChange(tendered: number, amountDue: number): number {
  if (!Number.isFinite(tendered) || tendered < 0) return 0;
  if (!Number.isFinite(amountDue) || amountDue < 0) return 0;
  return Math.max(0, roundCents(tendered - amountDue));
}

/** Check whether a cash tender covers the full amount due. */
export function canCharge(tendered: number, amountDue: number): boolean {
  if (!Number.isFinite(tendered) || !Number.isFinite(amountDue)) return false;
  if (amountDue <= 0) return false;
  return tendered >= amountDue;
}

/** Apply a percentage discount (0-100) to a subtotal. */
export function applyPercentDiscount(subtotal: number, pct: number): number {
  if (!Number.isFinite(subtotal) || subtotal < 0) return 0;
  const clampedPct = Math.min(100, Math.max(0, pct));
  return roundCents(subtotal * (1 - clampedPct / 100));
}

/** Apply a flat discount to a subtotal, flooring at 0. */
export function applyFlatDiscount(subtotal: number, flatAmount: number): number {
  if (!Number.isFinite(subtotal) || subtotal < 0) return 0;
  if (!Number.isFinite(flatAmount) || flatAmount < 0) return subtotal;
  return Math.max(0, roundCents(subtotal - flatAmount));
}

/**
 * Split a total evenly across N seats, giving any rounding remainder to the
 * first seat. With `whole`, a total without decimals is split without them.
 */
export function splitEvenly(total: number, seats: number, whole = false): number[] {
  if (!Number.isFinite(total) || total < 0) return [];
  const n = Math.floor(seats);
  if (n <= 1) return [roundCents(total)];
  // Counted in cents: 2.3 * 100 is 229.99999999999997 and would lose one.
  const cents = Math.round(total * 100);
  const step = whole && cents % 100 === 0 ? 100 : 1;
  const perSeat = Math.floor(cents / step / n) * step;
  return [(cents - perSeat * (n - 1)) / 100, ...Array<number>(n - 1).fill(perSeat / 100)];
}

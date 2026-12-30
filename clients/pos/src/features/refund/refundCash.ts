import type { Order } from '@voxire/voxie/pos/orders/v1/types';

/** What goes back in cash: the whole refund, none of it, or the amount the cashier gave. */
export type CashPart = 'all' | 'none' | number;

/** How the refund of an order may be handed back. */
export type CashChoice =
  /** All in cash or all another way: the order was paid in cash, or its cash part is not known. */
  | { kind: 'pick'; left?: number }
  /** The order has no cash left to give back. */
  | { kind: 'other' }
  /** Part of the order was paid in cash, so the cashier says how much of the refund is. */
  | { kind: 'part'; left: number };

const toCents = (value: number): number => Math.round(value * 100);

/**
 * Reads how much cash an order took from its amounts. The payment method only
 * names the larger part, so an order paid by card can still hold cash.
 */
export function cashChoice(order: Pick<Order, 'total' | 'cashPaid' | 'cashRefunded'> | null): CashChoice {
  if (!order || order.cashPaid === undefined) return { kind: 'pick' };
  const paid = toCents(order.cashPaid);
  const left = paid - toCents(order.cashRefunded ?? 0);
  if (left <= 0) return { kind: 'other' };
  // Paid in cash alone: what an earlier refund gave back does not make it a split.
  return paid >= toCents(order.total ?? 0) ? { kind: 'pick', left: left / 100 } : { kind: 'part', left: left / 100 };
}

/**
 * The cash a refund can take when the cashier has to say how much of it is
 * cash, or null when picking a method says it all. An order paid in cash needs
 * it too once the refund is above its cash, as with an older order's tip.
 */
export function cashLimit(choice: CashChoice, inCash: boolean, refund: number): number | null {
  if (choice.kind === 'part') return choice.left;
  if (choice.kind === 'other' || !inCash || choice.left === undefined) return null;
  return toCents(refund) > toCents(choice.left) ? choice.left : null;
}

/** The cash part a cashier typed, or null when it is not an amount this refund can give back in cash. */
export function readCashPart(typed: string, refund: number, left: number): number | null {
  if (typed.trim() === '') return null;
  const cash = Number(typed);
  if (!Number.isFinite(cash) || cash < 0 || toCents(cash) / 100 !== cash) return null;
  return toCents(cash) <= Math.min(toCents(refund), toCents(left)) ? cash : null;
}

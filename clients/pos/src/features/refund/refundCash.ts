import type { Order } from '@voxire/voxie/pos/orders/v1/types';
import { readsTwoWays, typedDecimal } from '../../shared/utils/amount';
import { normalizeDigits } from '../../shared/utils/digits';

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

/**
 * What a full refund gives back: the order's total less what went back before.
 * The receipt on this till stands in for an order that is not read; 0 when
 * neither has a total or nothing is left.
 */
export function leftToRefund(order: Pick<Order, 'total' | 'refunded'> | null, receiptTotal = 0): number {
  if (!order?.total) return receiptTotal;
  return Math.max(toCents(order.total) - toCents(order.refunded ?? 0), 0) / 100;
}

/** An amount of money as typed, or why it is not one the server can keep. */
export type TypedMoney =
  | { value: number }
  | { problem: 'twoWays' | 'decimals' | 'separators' | 'amount' };

const DECIMALS_KEPT = 2;
const TOO_MANY_DECIMALS = /^\d+[.,\u066b]\d{3,}$/;
/** A number written with spaces, points or commas in a way that is not read, such as 1.500.000. */
const SEPARATED = /^\d+(?:[\s.,\u066b\u066c]+\d+)+$/;

/**
 * Reads typed money. More than two decimals are refused, even zeros: "1.500"
 * is as likely to mean fifteen hundred as one and a half.
 */
export function readMoney(typed: string, locale: string): TypedMoney {
  if (readsTwoWays(typed, locale)) return { problem: 'twoWays' };
  const plain = typedDecimal(typed, locale);
  if (plain === null) {
    const text = normalizeDigits(typed.trim());
    if (TOO_MANY_DECIMALS.test(text)) return { problem: 'decimals' };
    return { problem: SEPARATED.test(text) ? 'separators' : 'amount' };
  }
  if ((plain.split('.')[1] ?? '').length > DECIMALS_KEPT) return { problem: 'decimals' };
  return { value: Number(plain) };
}

/** Whether a refund can give back this much in cash. */
export function cashFits(cash: number, refund: number, left: number): boolean {
  return toCents(cash) <= Math.min(toCents(refund), toCents(left));
}

import type { Receipt } from '../types/pos';

const MAX_LABEL_LENGTH = 40;

const isDigit = (ch: string): boolean => ch >= '0' && ch <= '9';
const isLetter = (ch: string): boolean => ch.toLowerCase() !== ch.toUpperCase();

/**
 * What the Rennili board and the customer's phone call an order, mirroring
 * pager's ShortOrderNumber: the digits after the last separator of a POS
 * number ("ORD-20261201-0042" -> "42"). A number without such a part ("A17",
 * "42") is kept whole.
 */
export function shortOrderNumber(number: string): string {
  const trimmed = number.trim();
  let start = trimmed.length;
  while (start > 0 && isDigit(trimmed[start - 1])) start--;
  if (start === trimmed.length || start === 0 || isLetter(trimmed[start - 1])) {
    return Array.from(trimmed).slice(0, MAX_LABEL_LENGTH).join('');
  }
  return trimmed.slice(start).replace(/^0+/, '') || '0';
}

/** The number a receipt prints big (`short`) and the full POS number behind it. */
export function receiptOrderNumbers(receipt: Pick<Receipt, 'orderId' | 'orderNumber'>): {
  short: string;
  full: string;
} {
  const full = receipt.orderNumber?.trim() || receipt.orderId;
  return { short: shortOrderNumber(full), full };
}

import type { PaymentEntry } from '../../shared/types/pos';

const cents = (amount: number): number => Math.round(amount * 100);

/**
 * The typed parts as sent to the payment screen, or null unless every part has
 * an amount and together they make the exact total. An order keeps two decimals
 * in every currency, so the parts are compared in hundredths.
 */
export function exactAmountParts(total: number, typed: readonly number[]): string[] | null {
  const parts = typed.map(cents);
  const exact = typed.every((amount, i) => parts[i] > 0 && !isTooFine(amount));
  if (parts.length < 2 || !exact || parts.reduce((sum, part) => sum + part, 0) !== cents(total)) return null;
  return parts.map((part) => (part / 100).toFixed(2));
}

/** Whether an amount is finer than the hundredths an order keeps. */
export function isTooFine(amount: number): boolean {
  return Math.abs(amount * 100 - cents(amount)) >= 0.0001;
}

/** The parts an order was split into by amount, when the route carries them. */
export function parseAmountParts(state: unknown): number[] | null {
  if (!state || typeof state !== 'object' || !('amountParts' in state) || !Array.isArray(state.amountParts)) return null;
  const parts = state.amountParts.map((part: unknown) =>
    typeof part === 'string' && /^\d+\.\d{2}$/.test(part) ? Number(part) : 0);
  return parts.length >= 2 && parts.every((part) => part > 0) ? parts : null;
}

/** Whether the parts still make the total of the order as the server has it. */
export function partsMakeTotal(parts: readonly number[], total: number): boolean {
  return parts.reduce((sum, part) => sum + cents(part), 0) === cents(total);
}

/** The first part still open and what is left of it. The last open one takes all that remains. */
export function nextAmountPart(
  parts: readonly number[],
  payments: readonly Pick<PaymentEntry, 'part' | 'amount'>[],
  remaining: number,
): { n: number; amount: number } | null {
  if (remaining <= 0.001) return null;
  const open = parts
    .map((amount, i) => {
      const paid = payments.reduce((sum, p) => (p.part === i + 1 ? sum + p.amount : sum), 0);
      return { n: i + 1, amount: (cents(amount) - cents(paid)) / 100 };
    })
    .filter((part) => part.amount > 0);
  if (open.length === 0) return null;
  const [next] = open;
  return { n: next.n, amount: open.length === 1 ? remaining : Math.min(next.amount, remaining) };
}

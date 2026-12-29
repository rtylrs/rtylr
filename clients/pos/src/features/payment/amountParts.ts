const cents = (amount: number): number => Math.round(amount * 100);

/**
 * The typed parts as sent to the payment screen, or null unless every part has
 * an amount and together they make the exact total. An order keeps two decimals
 * in every currency, so the parts are compared in hundredths.
 */
export function exactAmountParts(total: number, typed: readonly number[]): string[] | null {
  const parts = typed.map(cents);
  const exact = typed.every((amount, i) => parts[i] > 0 && Math.abs(amount * 100 - parts[i]) < 0.0001);
  if (parts.length < 2 || !exact || parts.reduce((sum, part) => sum + part, 0) !== cents(total)) return null;
  return parts.map((part) => (part / 100).toFixed(2));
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

/** The next part to take after the payments already added. The last one takes all that remains. */
export function nextAmountPart(
  parts: readonly number[],
  paid: readonly number[],
  remaining: number,
): { n: number; amount: number } | null {
  if (remaining <= 0.001) return null;
  const open = parts.map((part, i) => ({ n: i + 1, amount: part }));
  for (const amount of paid) {
    const taken = open.findIndex((part) => cents(part.amount) === cents(amount));
    if (taken !== -1) open.splice(taken, 1);
  }
  if (open.length === 0) return null;
  const [next] = open;
  return { n: next.n, amount: open.length === 1 ? remaining : Math.min(next.amount, remaining) };
}

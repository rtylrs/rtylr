const NUMBER_INPUT = /^[+-]?\d*(?:\.(\d*))?(?:e([+-]?\d+))?$/i;

/**
 * How many decimals a typed amount really carries: "12.05" has 2, and
 * "12.500" has 1, since trailing zeros change nothing the server stores.
 * A number input also accepts exponent notation, so "1e-3" has 3 and
 * "1.25e1" has 1. Text that is not a number has no fixed count and never
 * fits a currency's decimals.
 */
export function typedDecimals(amountInput: string): number {
  const match = NUMBER_INPUT.exec(amountInput.trim());
  if (!match) return Number.POSITIVE_INFINITY;
  const fraction = (match[1] ?? '').replace(/0+$/, '');
  const exponent = Number(match[2] ?? '0');
  return Math.max(0, fraction.length - exponent);
}

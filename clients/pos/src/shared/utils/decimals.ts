/**
 * How many decimals a typed amount really carries: "12.05" has 2, and
 * "12.500" has 1, since trailing zeros change nothing the server stores.
 */
export function typedDecimals(amountInput: string): number {
  const [, fraction = ''] = amountInput.trim().split('.');
  return fraction.replace(/0+$/, '').length;
}

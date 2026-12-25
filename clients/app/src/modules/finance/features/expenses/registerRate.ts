import { plainDecimal } from '../../../../shared/lib/decimalInput';

/**
 * The typed rate in the only form the server reads one in, a plain decimal
 * above zero, or undefined. A comma before exactly three digits may be a
 * thousands comma, and reading 89,500 as 89.5 would make the expense worth a
 * thousand times too much, so it is refused.
 */
export function parseRate(typed: string): string | undefined {
  if (/,[\d٠-٩۰-۹]{3}$/.test(typed.trim())) return undefined;
  const rate = plainDecimal(typed);
  return /^\d+(\.\d+)?$/.test(rate) && Number(rate) > 0 ? rate : undefined;
}

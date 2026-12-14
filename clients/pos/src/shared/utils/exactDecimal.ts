/**
 * Exact fractions for money that crosses currencies. A sale paid in lira with
 * change in dollars is valued at decimal rates, and binary floating point
 * would let the till suggest change the server then refuses, leaving an
 * offline sale that can never sync. These match the server's own exact math.
 */
export interface Fraction {
  n: bigint;
  d: bigint;
}

const PLAIN_DECIMAL = /^\d+(?:\.\d+)?$/;

/** A plain positive or zero decimal string as a fraction; null otherwise. */
export function parseDecimal(value: string): Fraction | null {
  const s = value.trim();
  if (!PLAIN_DECIMAL.test(s)) return null;
  const [whole, fraction = ''] = s.split('.');
  return reduce({ n: BigInt(whole + fraction), d: 10n ** BigInt(fraction.length) });
}

/** amount as a fraction, exact to the decimals it is written with. */
export function fromAmount(amount: number, decimals: number): Fraction | null {
  if (!Number.isFinite(amount) || amount < 0) return null;
  return parseDecimal(amount.toFixed(Math.max(0, Math.min(decimals, 20))));
}

function gcd(a: bigint, b: bigint): bigint {
  let x = a < 0n ? -a : a;
  let y = b < 0n ? -b : b;
  while (y) [x, y] = [y, x % y];
  return x || 1n;
}

function reduce(f: Fraction): Fraction {
  const g = gcd(f.n, f.d);
  const sign = f.d < 0n ? -1n : 1n;
  return { n: (sign * f.n) / g, d: (sign * f.d) / g };
}

export const ZERO: Fraction = { n: 0n, d: 1n };

export function add(a: Fraction, b: Fraction): Fraction {
  return reduce({ n: a.n * b.d + b.n * a.d, d: a.d * b.d });
}

export function sub(a: Fraction, b: Fraction): Fraction {
  return reduce({ n: a.n * b.d - b.n * a.d, d: a.d * b.d });
}

export function mul(a: Fraction, b: Fraction): Fraction {
  return reduce({ n: a.n * b.n, d: a.d * b.d });
}

export function div(a: Fraction, b: Fraction): Fraction {
  if (b.n === 0n) throw new RangeError('division by zero');
  return reduce({ n: a.n * b.d, d: a.d * b.n });
}

/** Negative, zero or positive as a is below, equal to or above b. */
export function compare(a: Fraction, b: Fraction): number {
  const left = a.n * b.d;
  const right = b.n * a.d;
  return left < right ? -1 : left > right ? 1 : 0;
}

/** f rounded down to `decimals`, as a number: change never gives away more. */
export function floorTo(f: Fraction, decimals: number): number {
  const scale = 10n ** BigInt(decimals);
  const scaled = f.n * scale;
  let units = scaled / f.d;
  if (scaled < 0n && units * f.d !== scaled) units -= 1n;
  return Number(units) / Number(scale);
}

/** f rounded up to `decimals`, as a number: what is still due is never understated. */
export function ceilTo(f: Fraction, decimals: number): number {
  const scale = 10n ** BigInt(decimals);
  const scaled = f.n * scale;
  let units = scaled / f.d;
  if (scaled > 0n && units * f.d !== scaled) units += 1n;
  return Number(units) / Number(scale);
}

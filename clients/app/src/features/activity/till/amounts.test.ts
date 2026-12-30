import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { lineSummary } from '@voxire/utils/pos-history';

type State = Record<string, unknown> | null;
interface Case {
  name: string;
  action: string;
  before: State;
  after: State;
  amounts: { amount: number; currency: string | null }[];
}
const file = path.resolve(
  import.meta.dirname,
  '../../../../../../services/onion/contexts/pos-audit/src/amounts.json'
);
const cases = JSON.parse(fs.readFileSync(file, 'utf8')) as Case[];

// The server's amount filter is tested with the same cases, so a line is never
// found by an amount other than the one it shows.
describe('the amount a line shows', () => {
  it.each(cases)('$name', ({ action, before, after, amounts }) => {
    const { amount, currency, swap } = lineSummary({ action, before, after });
    const legs = swap ? [swap.out, swap.in].map((leg) => leg.split(' ')) : [];
    const single = amount === null ? [] : [{ amount: Number(amount.toFixed(6)), currency }];
    const shown = swap
      ? legs.map(([value, code]) => ({ amount: Number(value), currency: code }))
      : single;
    expect(shown).toEqual(amounts);
  });
});

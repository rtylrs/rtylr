import { describe, expect, it } from 'vitest';
import { isUnused, lineProblems, shownProblems } from './draftLines';

const line = (productId: string, quantity: string, cost?: string) => ({
  productId,
  quantity,
  cost,
  minQuantity: 0.001,
});

describe('lineProblems', () => {
  it.each([
    ['nothing filled in', line('', '', ''), []],
    ['a complete line', line('4', '2', '1.5'), []],
    ['a typed cost of 0', line('4', '2', '0'), []],
    ['a form without costs', line('4', '2'), []],
    ['no product', line('', '2', '1'), ['product']],
    ['no quantity', line('4', '', '1'), ['quantity']],
    ['a quantity of 0', line('4', '0', '1'), ['quantity']],
    ['a quantity the server rounds away', line('4', '0.0004', '1'), ['quantityMin']],
    ['a blank cost', line('4', '2', ''), ['cost']],
    ['a negative cost', line('4', '2', '-1'), ['costNegative']],
    ['only a cost', line('', '', '3'), ['product', 'quantity']],
  ])('%s', (_name, values, problems) => {
    expect(lineProblems(values, {})).toEqual(problems);
  });

  it('reports a saved line that was emptied, which would otherwise be deleted in silence', () => {
    expect(isUnused(line('', '', ''), { saved: true })).toBe(false);
    expect(lineProblems(line('', '', ''), { saved: true })).toEqual([
      'product',
      'quantity',
      'cost',
    ]);
  });

  it('shows only what was asked for and is still missing', () => {
    expect(shownProblems(line('4', '', ''), {})).toEqual([]);
    expect(shownProblems(line('4', '', ''), { asked: ['product', 'quantity'] })).toEqual([
      'quantity',
    ]);
  });
});

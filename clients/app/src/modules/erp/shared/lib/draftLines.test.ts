import { describe, expect, it } from 'vitest';
import { isUnused, lineProblems, readLine, shownProblems } from './draftLines';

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
    expect(lineProblems(values, {}, '.')).toEqual(problems);
    expect(lineProblems(values, {}, ',')).toEqual(problems);
  });

  it.each([
    ['2k', '1', ['quantityUnclear']],
    ['1.2345', '1', ['quantityUnclear']],
    ['-2', '1', ['quantity']],
    ['0.0000', '1', ['quantity']],
    ['0,0004', '1', ['quantityMin']],
    ['2', '1.500', ['costUnclear']],
    ['2', '1.5.', ['costUnclear']],
    ['2', '-1,50', ['costNegative']],
  ])('checks a quantity of %s at a cost of %s', (quantity, cost, problems) => {
    expect(lineProblems(line('4', quantity, cost), {}, '.')).toEqual(problems);
    expect(lineProblems(line('4', quantity, cost), {}, ',')).toEqual(problems);
  });

  it('asks what 1,500 means where a comma is the decimal mark', () => {
    const values = line('4', '1,500', '1,500');
    expect(lineProblems(values, {}, '.')).toEqual([]);
    expect(readLine(values, '.')).toEqual({ quantity: 1500, cost: 1500 });
    expect(lineProblems(values, {}, ',')).toEqual(['quantityTwoWays', 'costTwoWays']);
  });

  it('reports a saved line that was emptied, which would otherwise be deleted in silence', () => {
    expect(isUnused(line('', '', ''), { saved: true })).toBe(false);
    expect(lineProblems(line('', '', ''), { saved: true }, '.')).toEqual([
      'product',
      'quantity',
      'cost',
    ]);
  });

  it('shows only what was asked for and is still missing', () => {
    expect(shownProblems(line('4', '', ''), {}, '.')).toEqual([]);
    expect(shownProblems(line('4', '', ''), { asked: ['product', 'quantity'] }, '.')).toEqual([
      'quantity',
    ]);
  });
});

describe('readLine', () => {
  it.each([
    ['0,125', '8,50', { quantity: 0.125, cost: 8.5 }],
    ['1.500', '1.500,50', { quantity: 1.5, cost: 1500.5 }],
    ['٢٫٥', '١٢٫٥٠', { quantity: 2.5, cost: 12.5 }],
    ['1 500', '1,500.50', { quantity: 1500, cost: 1500.5 }],
  ])('reads a quantity of %s at a cost of %s', (quantity, cost, numbers) => {
    expect(readLine(line('4', quantity, cost), '.')).toEqual(numbers);
    expect(readLine(line('4', quantity, cost), ',')).toEqual(numbers);
  });

  it('reads a form without costs', () => {
    expect(readLine({ quantity: '2,5' }, '.')).toEqual({ quantity: 2.5, cost: 0 });
  });
});

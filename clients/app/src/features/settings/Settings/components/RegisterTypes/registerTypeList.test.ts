import { describe, expect, it } from 'vitest';
import { TILL_TYPES, sameSelection, withType } from './registerTypeList';

/** What the API returns for a business that never saved a selection. */
const DEFAULTS = [
  'expense',
  'paid_out',
  'cash_in',
  'drop',
  'top_up',
  'swap',
  'float',
  'customer_payment',
  'customer_deposit',
];

describe('Register type selection', () => {
  it('lists every type the till can record today, and only those', () => {
    expect(TILL_TYPES.map((type) => type.id)).toEqual([
      'supplier_payment',
      'expense',
      'paid_out',
      'cash_in',
      'drop',
      'top_up',
      'swap',
      'waste',
      'staff_meal',
      'used_in_service',
    ]);
  });

  it('turns a type off and keeps the types this page does not show', () => {
    expect(withType(DEFAULTS, 'paid_out', false)).toEqual([
      'expense',
      'cash_in',
      'drop',
      'top_up',
      'swap',
      'float',
      'customer_payment',
      'customer_deposit',
    ]);
  });

  it('turns Pay a supplier on first, keeping the types this page does not show', () => {
    expect(withType(DEFAULTS, 'supplier_payment', true)).toEqual(['supplier_payment', ...DEFAULTS]);
  });

  it('turns a type back on in the order the till shows it', () => {
    expect(withType(['float', 'swap', 'expense'], 'drop', true)).toEqual([
      'expense',
      'drop',
      'swap',
      'float',
    ]);
  });

  it('can turn every type off', () => {
    const none = TILL_TYPES.reduce<string[]>(
      (ids, type) => withType(ids, type.id, false),
      ['expense', 'swap']
    );
    expect(none).toEqual([]);
  });

  it('never repeats a type turned on twice', () => {
    expect(withType(['expense'], 'expense', true)).toEqual(['expense']);
  });

  it('compares selections without caring about order', () => {
    expect(sameSelection(['expense', 'drop'], ['drop', 'expense'])).toBe(true);
    expect(sameSelection(['expense'], ['expense', 'drop'])).toBe(false);
    expect(sameSelection([], [])).toBe(true);
  });
});

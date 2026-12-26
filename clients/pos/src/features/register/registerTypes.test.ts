import { describe, expect, it } from 'vitest';
import { availableRegisterTypes } from './registerTypes';

const ids = (currencyCount: number, enabled?: readonly string[]) =>
  availableRegisterTypes(currencyCount, enabled).map((type) => type.id);

describe('availableRegisterTypes', () => {
  it("offers today's list while the business's choice is unknown", () => {
    expect(ids(2)).toEqual(['supplier_payment', 'expense', 'paid_out', 'cash_in', 'drop', 'top_up', 'swap']);
  });

  it('offers what the owner turned on, in the picker order', () => {
    expect(ids(2, ['swap', 'expense', 'float', 'customer_payment', 'supplier_payment'])).toEqual([
      'supplier_payment',
      'expense',
      'swap',
    ]);
  });

  it('offers nothing when the owner turned every type off', () => {
    expect(ids(2, [])).toEqual([]);
  });

  it('ignores a type this till does not know yet', () => {
    expect(ids(1, ['drop', 'something_new'])).toEqual(['drop']);
  });

  it('offers waste, staff meals and used in service only when the owner turned them on', () => {
    expect(ids(1, ['used_in_service', 'waste', 'staff_meal', 'drop'])).toEqual([
      'drop',
      'waste',
      'staff_meal',
      'used_in_service',
    ]);
    expect(ids(1, ['waste'])).toEqual(['waste']);
    for (const id of ['waste', 'staff_meal', 'used_in_service']) {
      expect(ids(1)).not.toContain(id);
    }
  });

  it('still hides the swap while the business takes one currency', () => {
    expect(ids(1, ['swap', 'drop'])).toEqual(['drop']);
  });
});

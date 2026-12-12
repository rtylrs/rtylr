import { describe, expect, it } from 'vitest';
import { initialWarehouseChoice } from './initialWarehouse';

describe('initialWarehouseChoice', () => {
  it('uses the settings default when it is one of the warehouses', () => {
    expect(initialWarehouseChoice(['1', '2'], 2)).toBe('2');
  });

  it('ignores a settings default that is not one of the warehouses', () => {
    expect(initialWarehouseChoice(['1', '2'], 7)).toBe('');
  });

  it('uses the only warehouse when the default does not match', () => {
    expect(initialWarehouseChoice(['4'], 1)).toBe('4');
    expect(initialWarehouseChoice(['4'], undefined)).toBe('4');
  });

  it('leaves the choice empty with several warehouses and no default', () => {
    expect(initialWarehouseChoice(['1', '2'], undefined)).toBe('');
  });

  it('is empty when there are no warehouses', () => {
    expect(initialWarehouseChoice([], 1)).toBe('');
  });
});

import { describe, expect, it } from 'vitest';
import { receivingSearch } from './receivingSearch';

describe('the order a Receiving link names', () => {
  it('keeps a positive id, as text or as the number the router may parse it into', () => {
    expect(receivingSearch.parse({ order: '101' })).toEqual({ order: '101' });
    expect(receivingSearch.parse({ order: 101 })).toEqual({ order: '101' });
    expect(receivingSearch.parse({ order: '9223372036854775807' })).toEqual({
      order: '9223372036854775807',
    });
  });

  it('drops anything else, so Receiving opens as usual', () => {
    for (const order of ['0', '-1', '01', '1.5', 'abc', '', '12345678901234567890', null, {}]) {
      expect(receivingSearch.parse({ order })).toEqual({ order: undefined });
    }
    expect(receivingSearch.parse({})).toEqual({ order: undefined });
  });
});

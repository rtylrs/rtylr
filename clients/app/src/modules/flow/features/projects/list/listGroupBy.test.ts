import { describe, expect, it } from 'vitest';
import { parseListGroupBy } from './listGroupBy';

describe('parseListGroupBy', () => {
  it('keeps a known grouping', () => {
    expect(parseListGroupBy({ groupBy: 'due' })).toEqual({ groupBy: 'due' });
  });

  it('groups by status for nothing stored or anything unknown', () => {
    for (const raw of [undefined, null, 'due', 7, {}, { groupBy: 'colour' }]) {
      expect(parseListGroupBy(raw)).toEqual({ groupBy: 'status' });
    }
  });
});

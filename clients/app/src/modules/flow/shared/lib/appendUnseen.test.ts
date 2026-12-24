import { describe, it, expect } from 'vitest';
import { appendUnseen } from './appendUnseen';

describe('appendUnseen', () => {
  it('adds only the rows an earlier page did not give', () => {
    const all = [{ id: '1' }, { id: '2' }];
    appendUnseen(all, [{ id: '2' }, { id: '3' }]);
    expect(all).toEqual([{ id: '1' }, { id: '2' }, { id: '3' }]);
  });

  it('treats a numeric and a string id for the same task as one row', () => {
    const all: { id: string | number }[] = [{ id: 7 }];
    appendUnseen(all, [{ id: '7' }, { id: 8 }]);
    expect(all).toEqual([{ id: 7 }, { id: 8 }]);
  });

  it('keeps the first copy when one page repeats a row', () => {
    const all: { id: string; title: string }[] = [];
    appendUnseen(all, [
      { id: '1', title: 'first' },
      { id: '1', title: 'again' },
    ]);
    expect(all).toEqual([{ id: '1', title: 'first' }]);
  });
});

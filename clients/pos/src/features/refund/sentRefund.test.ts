import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { forgetSentRefund, keepSentRefund, readSentRefund, type SentRefund } from './sentRefund';

const refund: SentRefund = { key: 'k-1', amount: 12.5, cash: 2.5, reason: 'other', note: 'Cold coffee' };

describe('a refund that waits for its answer', () => {
  beforeEach(() => setTestBusinessToken(101));
  afterEach(clearTestBusinessToken);

  it('is read back for its own order only, until it is forgotten', () => {
    expect(readSentRefund('7')).toBeNull();
    expect(keepSentRefund('7', '101', refund)).toBe(true);
    expect(readSentRefund('7')).toEqual(refund);
    expect(readSentRefund('8')).toBeNull();
    forgetSentRefund('7', '101', 'another key');
    expect(readSentRefund('7')).toEqual(refund);
    forgetSentRefund('7', '101', 'k-1');
    expect(readSentRefund('7')).toBeNull();
  });

  it('stays with its business', () => {
    keepSentRefund('7', '101', refund);
    clearTestBusinessToken();
    setTestBusinessToken(202);
    expect(readSentRefund('7')).toBeNull();
    forgetSentRefund('7', '101', 'k-1');
    expect(keepSentRefund('9', '101', refund)).toBe(false);
    clearTestBusinessToken();
    setTestBusinessToken(101);
    expect(readSentRefund('7')).toEqual(refund);
  });

  it('says when this device cannot store it', () => {
    const write = vi.spyOn(localStorage, 'setItem').mockImplementation(() => { throw new Error('QuotaExceededError'); });
    try {
      expect(keepSentRefund('7', '101', refund)).toBe(false);
    } finally {
      write.mockRestore();
    }
  });

  it.each([
    ['no JSON', '{'],
    ['no key', JSON.stringify({ ...refund, key: '' })],
    ['no amount', JSON.stringify({ ...refund, amount: 0 })],
    ['more cash than the refund', JSON.stringify({ ...refund, cash: 20 })],
    ['no reason', JSON.stringify({ ...refund, reason: undefined })],
  ])('does not read a damaged one (%s)', (_name, text) => {
    localStorage.setItem('pos-refund-sent:101:7', text);
    expect(readSentRefund('7')).toBeNull();
  });
});

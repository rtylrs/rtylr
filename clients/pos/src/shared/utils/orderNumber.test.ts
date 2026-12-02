import { describe, expect, it } from 'vitest';
import { receiptOrderNumbers, shortOrderNumber } from './orderNumber';

describe('shortOrderNumber', () => {
  // Same table as pager's TestShortOrderNumbers: the receipt must print what
  // the Rennili board and the customer's phone call the order.
  it.each([
    ['ORD-20261202-0042', '42'],
    ['ORD-20261202-0000', '0'],
    ['A17', 'A17'],
    ['42', '42'],
    ['Sara', 'Sara'],
    ['', ''],
  ])('%s -> %s', (number, short) => {
    expect(shortOrderNumber(number)).toBe(short);
  });
});

describe('receiptOrderNumbers', () => {
  it('prints the short POS number and keeps the full one', () => {
    expect(
      receiptOrderNumbers({ orderId: 'local-lz3k9x', orderNumber: 'ORD-20261201-0042' }),
    ).toEqual({ short: '42', full: 'ORD-20261201-0042' });
  });

  it('falls back to the order id when an offline sale has no number yet', () => {
    expect(receiptOrderNumbers({ orderId: 'local-lz3k9x' })).toEqual({
      short: 'local-lz3k9x',
      full: 'local-lz3k9x',
    });
  });
});

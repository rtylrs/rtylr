import { describe, expect, it } from 'vitest';
import { cashChoice, cashLimit, readCashPart } from './refundCash';

describe('cashChoice', () => {
  it.each([
    ['an order that is not read yet', null, { kind: 'pick' }],
    ['a server that does not say', { total: 100 }, { kind: 'pick' }],
    ['a cash order', { total: 100, cashPaid: 100, cashRefunded: 0 }, { kind: 'pick', left: 100 }],
    ['a cash order refunded in part', { total: 100, cashPaid: 100, cashRefunded: 30 }, { kind: 'pick', left: 70 }],
    ['a card order', { total: 100, cashPaid: 0, cashRefunded: 0 }, { kind: 'other' }],
    ['a larger card part', { total: 100, cashPaid: 40, cashRefunded: 0 }, { kind: 'part', left: 40 }],
    ['a larger cash part', { total: 100, cashPaid: 60, cashRefunded: 0 }, { kind: 'part', left: 60 }],
    ['a split refunded in part', { total: 100, cashPaid: 40, cashRefunded: 15.1 }, { kind: 'part', left: 24.9 }],
    ['a split with its cash gone', { total: 100, cashPaid: 40, cashRefunded: 40 }, { kind: 'other' }],
  ] as const)('reads %s', (_name, order, choice) => {
    expect(cashChoice(order)).toEqual(choice);
  });
});

describe('cashLimit', () => {
  it.each([
    ['a split order', { kind: 'part', left: 40 }, false, 20, 40],
    ['a cash refund the cash covers', { kind: 'pick', left: 10 }, true, 10, null],
    ['a cash refund above the cash', { kind: 'pick', left: 10 }, true, 10.01, 10],
    ['the same refund by card', { kind: 'pick', left: 10 }, false, 12, null],
    ['an order whose cash is not known', { kind: 'pick' }, true, 12, null],
    ['an order without cash', { kind: 'other' }, true, 12, null],
  ] as const)('reads %s', (_name, choice, inCash, refund, limit) => {
    expect(cashLimit(choice, inCash, refund)).toBe(limit);
  });
});

describe('readCashPart', () => {
  it.each([
    ['0', 0],
    ['40', 40],
    ['12.35', 12.35],
    ['', null],
    ['-1', null],
    ['40.01', null],
    ['1.234', null],
    ['abc', null],
  ])('reads %j', (typed, cash) => {
    expect(readCashPart(typed, 100, 40)).toBe(cash);
  });

  it('is never more than the refund itself', () => {
    expect(readCashPart('20', 15, 40)).toBeNull();
    expect(readCashPart('15', 15, 40)).toBe(15);
  });
});

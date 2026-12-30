import { describe, expect, it } from 'vitest';
import { cashChoice, cashFits, cashLimit, leftToRefund, readMoney } from './refundCash';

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

describe('leftToRefund', () => {
  it.each([
    ['an order never refunded', { total: 100, refunded: 0 }, 30, 100],
    ['an order refunded in part', { total: 100, refunded: 30.1 }, 100, 69.9],
    ['an order refunded in full', { total: 100, refunded: 100 }, 100, 0],
    ['a tip refunded on top of the total', { total: 10, refunded: 12 }, 10, 0],
    ['a server that does not say', { total: 100 }, 30, 100],
    ['an order without a total', { total: 0 }, 30, 30],
    ['an order that is not read', null, 30, 30],
    ['no order and no receipt', null, undefined, 0],
  ] as const)('reads %s', (_name, order, receipt, left) => {
    expect(leftToRefund(order, receipt)).toBe(left);
  });
});

describe('readMoney', () => {
  const cases: [string, string, string | number][] = [
    ['0', 'en', 0],
    ['40', 'en', 40],
    ['12.35', 'en', 12.35],
    ['1,50', 'en', 1.5],
    ['1,50', 'ar', 1.5],
    ['1,50', 'fr', 1.5],
    ['1,500', 'en', 1500],
    ['1,500', 'ar', 1500],
    ['1,500', 'fr', 'twoWays'],
    ['1.500', 'en', 'decimals'],
    ['1.500', 'ar', 'decimals'],
    ['1.500', 'fr', 'decimals'],
    ['12.345', 'en', 'decimals'],
    ['12.345', 'ar', 'decimals'],
    ['12.345', 'fr', 'decimals'],
    ['12,3456', 'fr', 'decimals'],
    ['\u0661\u0662\u066b\u0665\u0660', 'ar', 12.5],
    ['\u0661\u066c\u0665\u0660\u0660', 'ar', 1500],
    ['\u0661\u0662\u066b\u0663\u0664\u0665', 'ar', 'decimals'],
    ['89,500,000', 'en', 89500000],
    ['1,500,000', 'en', 1500000],
    ['1,500,000', 'ar', 1500000],
    ['1,500,000', 'fr', 'separators'],
    ['1.500.000', 'en', 'separators'],
    ['1.500.000', 'ar', 'separators'],
    ['1.500.000', 'fr', 'separators'],
    ['1 500', 'en', 'separators'],
    ['1\u202f500', 'fr', 'separators'],
    ['\u0661\u066b\u0665\u0660\u0660\u066b\u0660\u0660\u0660', 'ar', 'separators'],
    ['', 'en', 'amount'],
    ['-1', 'en', 'amount'],
    ['1e3', 'en', 'amount'],
    ['abc', 'en', 'amount'],
  ];
  it.each(cases)('reads %j in %s as %s', (typed, locale, read) => {
    expect(readMoney(typed, locale)).toEqual(typeof read === 'number' ? { value: read } : { problem: read });
  });
});

describe('cashFits', () => {
  it.each([
    [40, 100, 40, true],
    [40.01, 100, 40, false],
    [15, 15, 40, true],
    [20, 15, 40, false],
    [0, 15, 40, true],
  ])('says whether %s of a refund of %s fits %s left', (cash, refund, left, fits) => {
    expect(cashFits(cash, refund, left)).toBe(fits);
  });
});

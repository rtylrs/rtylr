import { describe, expect, it, vi } from 'vitest';
import { buildRefundRequest, processRefund } from './refundWorkflow';

describe('buildRefundRequest', () => {
  it('rejects non-numeric order ids before calling the API', () => {
    expect(() =>
      buildRefundRequest({
        orderId: 'current',
        amount: 42,
        reason: 'Customer complaint',
        cashPart: 'all',
      })
    ).toThrow('Select a valid order before refunding.');
  });

  it('builds a partial refund request and records drawer cash for a confirmed cash refund', () => {
    const result = buildRefundRequest({
      orderId: '7',
      amount: 15.5,
      reason: 'Wrong item',
      cashPart: 'all',
    });

    expect(result).toEqual({
      payload: {
        orderId: '7',
        amount: 15.5,
        cashAmount: 15.5,
        reason: 'Wrong item',
      },
      cashRefundAmount: 15.5,
    });
  });

  it('does not touch the cash drawer when the confirmed method is not cash', () => {
    const result = buildRefundRequest({
      orderId: '7',
      amount: 15.5,
      reason: 'Wrong item',
      cashPart: 'none',
    });

    expect(result.cashRefundAmount).toBe(0);
  });

  it.each([0, -1, NaN])('refuses the amount %s', (amount) => {
    expect(() => buildRefundRequest({ orderId: '7', amount, reason: 'Wrong item', cashPart: 'none' })).toThrow(
      'Enter a refund amount greater than zero.'
    );
  });
});

describe('the cash part of a refund', () => {
  const request = (cashPart: 'all' | 'none' | number) =>
    buildRefundRequest({ orderId: '7', amount: 100, reason: 'Wrong item', cashPart });

  it.each([['all', 100], ['none', 0], [40, 40], [0, 0]] as const)('sends and books %s as %s', (part, cash) => {
    expect(request(part)).toMatchObject({ payload: { amount: 100, cashAmount: cash }, cashRefundAmount: cash });
  });

  it.each([-1, 100.01, NaN])('refuses %s', (part) => {
    expect(() => request(part)).toThrow('The cash part must be between zero and the refund.');
  });
});

describe('processRefund', () => {
  it('records a cash drawer refund only after the API refund succeeds', async () => {
    const refundOrder = vi.fn(async () => undefined);
    const recordCashRefund = vi.fn();

    await processRefund({
      orderId: '7',
      amount: 42,
      reason: 'Customer complaint',
      cashPart: 'all',
      refundOrder,
      recordCashRefund,
    });

    expect(refundOrder).toHaveBeenCalledWith({
      orderId: '7',
      amount: 42,
      cashAmount: 42,
      reason: 'Customer complaint',
    });
    expect(recordCashRefund).toHaveBeenCalledWith(42, '7');
  });
});

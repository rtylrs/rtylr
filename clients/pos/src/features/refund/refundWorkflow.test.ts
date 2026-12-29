import { describe, expect, it, vi } from 'vitest';
import { buildRefundRequest, processRefund } from './refundWorkflow';
import type { Receipt } from '../../shared/types/pos';

const receipt: Receipt = {
  id: 'receipt-order-1',
  orderId: 'order-1',
  total: 42,
  printedAt: '2026-05-06T10:00:00.000Z',
  items: [],
  payments: [
    {
      id: 'payment-order-1',
      method: 'cash',
      amount: 42,
      createdAt: '2026-05-06T10:00:00.000Z',
    },
  ],
};

describe('buildRefundRequest', () => {
  it('rejects non-numeric order ids before calling the API', () => {
    expect(() =>
      buildRefundRequest({
        orderId: 'current',
        fullRefund: true,
        amountInput: '',
        reason: 'Customer complaint',
        receipt,
        cashPart: 'all',
      })
    ).toThrow('Select a valid order before refunding.');
  });

  it('builds a partial refund request and records drawer cash for a confirmed cash refund', () => {
    const result = buildRefundRequest({
      orderId: '7',
      fullRefund: false,
      amountInput: '15.50',
      reason: 'Wrong item',
      receipt,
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
      fullRefund: false,
      amountInput: '15.50',
      reason: 'Wrong item',
      receipt,
      cashPart: 'none',
    });

    expect(result.cashRefundAmount).toBe(0);
  });

  it('uses the server order total for a full refund before falling back to the receipt', () => {
    const fromOrder = buildRefundRequest({
      orderId: '7',
      fullRefund: true,
      amountInput: '',
      reason: 'Customer complaint',
      orderTotal: 55,
      cashPart: 'all',
    });
    expect(fromOrder.payload.amount).toBe(55);

    const fromReceipt = buildRefundRequest({
      orderId: '7',
      fullRefund: true,
      amountInput: '',
      reason: 'Customer complaint',
      receipt,
      cashPart: 'all',
    });
    expect(fromReceipt.payload.amount).toBe(42);
  });

  it('throws an honest error when neither the order nor a receipt has a total', () => {
    expect(() =>
      buildRefundRequest({
        orderId: '7',
        fullRefund: true,
        amountInput: '',
        reason: 'Customer complaint',
        cashPart: 'all',
      })
    ).toThrow('Cannot determine order total for full refund.');
  });
});

describe('the cash part of a refund', () => {
  const request = (cashPart: 'all' | 'none' | number) =>
    buildRefundRequest({ orderId: '7', fullRefund: true, amountInput: '', reason: 'Wrong item', orderTotal: 100, cashPart });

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
      fullRefund: true,
      amountInput: '',
      reason: 'Customer complaint',
      orderTotal: 42,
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

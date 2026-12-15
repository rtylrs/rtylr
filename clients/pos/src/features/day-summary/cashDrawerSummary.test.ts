import { describe, expect, it } from 'vitest';
import { buildLocalDaySummary, localDate, normalizeDaySummaryResponse } from './cashDrawerSummary';
import type { CashMovement } from '../../shared/stores/cashDrawerStore';

const movements: CashMovement[] = [
  {
    id: 'sale-2',
    type: 'sale',
    amount: 30,
    reason: 'order-2',
    at: '2026-05-06T12:00:00.000Z',
  },
  {
    id: 'refund-1',
    type: 'refund',
    amount: 10,
    reason: 'order-1',
    at: '2026-05-06T11:00:00.000Z',
  },
  {
    id: 'drop-1',
    type: 'drop',
    amount: 50,
    reason: 'safe',
    at: '2026-05-06T10:30:00.000Z',
  },
  {
    id: 'sale-1',
    type: 'sale',
    amount: 70,
    reason: 'order-1',
    at: '2026-05-06T10:00:00.000Z',
  },
  {
    id: 'prior-day-sale',
    type: 'sale',
    amount: 15.1,
    reason: 'order-old',
    at: '2026-05-04T14:55:00.000Z',
  },
];

describe('cashDrawerSummary', () => {
  it('derives offline day summary from only the requested date movements', () => {
    expect(
      buildLocalDaySummary({
        date: '2026-05-06',
        openingFloat: 100,
        movements,
      })
    ).toEqual({
      date: '2026-05-06',
      grossSales: 100,
      netSales: 90,
      taxCollected: 0,
      tips: 0,
      refunds: 10,
      voids: 0,
      orderCount: 2,
      averageTicket: 50,
      cashDrops: 50,
      openingFloat: 100,
      closingCash: 140,
      expectedCashSource: 'device',
      cashSalesAllRegisters: 100,
    });
  });

  // Two registers open at once: the day's business-wide cash sales (60) come
  // from both, so adding them to this drawer overstated it. The session's own
  // figure from the server is the expected cash; the 60 is shown on its own.
  it("shows the open session's own expected cash, not every register's cash sales", () => {
    expect(
      normalizeDaySummaryResponse(
        {
          totalSales: 100.5,
          totalTax: 10.25,
          totalTips: 8,
          totalRefunds: 2,
          totalOrders: 4,
          paymentBreakdown: { cash: 60, card: 40.5 },
        },
        {
          date: '2026-05-06',
          openingFloat: 100,
          movements,
          sessionCash: {
            openingFloat: 100,
            cashSales: 25,
            cashRefunds: 5,
            drops: 20,
            paidIns: 0,
            paidOuts: 0,
            expectedCash: 100,
            otherCurrencies: [],
          },
        },
      ),
    ).toEqual({
      date: '2026-05-06',
      grossSales: 100.5,
      netSales: 98.5,
      taxCollected: 10.25,
      tips: 8,
      refunds: 2,
      voids: 0,
      orderCount: 4,
      averageTicket: 25.125,
      cashDrops: 20,
      openingFloat: 100,
      closingCash: 100,
      expectedCashSource: 'server',
      cashSalesAllRegisters: 60,
    });
  });

  // Offline, expected cash is this device's own drawer (100 + 100 sales - 10
  // refund - 50 drop), labelled as such, never float plus business-wide cash.
  it("falls back to this device's own drawer when the session figure is unavailable", () => {
    const summary = normalizeDaySummaryResponse(
      { totalSales: 100.5, totalOrders: 4, paymentBreakdown: { cash: 60 } },
      { date: '2026-05-06', openingFloat: 100, movements, sessionCash: null },
    );
    expect(summary.closingCash).toBe(140);
    expect(summary.expectedCashSource).toBe('device');
    expect(summary.cashSalesAllRegisters).toBe(60);
  });

  // The day is the register's calendar day. Built from local parts, so it holds
  // in any time zone; toISOString() gave the 11th east of UTC.
  it('names the local calendar day, not the UTC one', () => {
    expect(localDate(new Date(2026, 11, 12, 0, 30))).toBe('2026-12-12');
    expect(localDate(new Date(2026, 11, 11, 23, 30))).toBe('2026-12-11');
  });

  it('excludes prior-day local drawer sales from expected cash when an earlier session stayed open', () => {
    const priorDays: CashMovement[] = [
      { id: 'mv-1', type: 'sale', amount: 4.5, at: '2026-11-30T14:18:00.000Z' },
      { id: 'mv-2', type: 'sale', amount: 9, at: '2026-12-01T15:03:00.000Z' },
      { id: 'mv-3', type: 'sale', amount: 1.6, at: '2026-12-03T14:55:00.000Z' },
    ];

    expect(
      normalizeDaySummaryResponse(
        {},
        { date: '2026-12-04', openingFloat: 50, movements: priorDays },
      ),
    ).toMatchObject({
      date: '2026-12-04',
      grossSales: 0,
      orderCount: 0,
      openingFloat: 50,
      cashDrops: 0,
      closingCash: 50,
    });

    expect(
      normalizeDaySummaryResponse(
        {
          totalSales: 2.5,
          totalOrders: 1,
          paymentBreakdown: { cash: 2.5 },
        },
        {
          date: '2026-12-05',
          openingFloat: 50,
          movements: [
            ...priorDays,
            { id: 'mv-4', type: 'sale', amount: 2.5, at: '2026-12-05T14:55:00.000Z' },
          ],
        },
      ),
    ).toMatchObject({
      date: '2026-12-05',
      grossSales: 2.5,
      netSales: 2.5,
      orderCount: 1,
      openingFloat: 50,
      cashDrops: 0,
      closingCash: 52.5,
    });
  });
});

describe('day summary currency', () => {
  it('carries the session currency so a lira drawer is never shown in dollars', () => {
    const summary = buildLocalDaySummary({ date: '2026-05-06', openingFloat: 895000, movements: [], currency: 'LBP' });
    expect(summary.currency).toBe('LBP');
  });

  it('moves the drawer by its own swap legs and leaves other currencies out', () => {
    const swaps: CashMovement[] = [
      { id: 's-out', type: 'swap_out', amount: 10, at: '2026-05-06T09:00:00.000Z' },
      { id: 's-in', type: 'swap_in', amount: 895000, currency: 'LBP', at: '2026-05-06T09:00:00.000Z' },
      { id: 'k-in', type: 'swap_in', amount: 5, at: '2026-05-06T09:30:00.000Z' },
      { id: 'k-out', type: 'swap_out', amount: 1.535, currency: 'KWD', at: '2026-05-06T09:30:00.000Z' },
    ];
    const summary = buildLocalDaySummary({ date: '2026-05-06', openingFloat: 100, movements: swaps });
    // 100 - 10 out + 5 in; the lira and dinar legs are counted apart.
    expect(summary.closingCash).toBe(95);
  });

  it('counts a sale paid in lira once and takes its dollar change off the sales', () => {
    const sale: CashMovement[] = [
      { id: 'own', type: 'sale', amount: 0, reason: 'o-1', at: '2026-05-06T10:00:00.000Z' },
      { id: 'lbp', type: 'sale', amount: 1_000_000, currency: 'LBP', reason: 'o-1', at: '2026-05-06T10:00:00.000Z' },
      { id: 'chg', type: 'change', amount: 1.17, reason: 'o-1', at: '2026-05-06T10:00:00.000Z' },
      { id: 'cash', type: 'sale', amount: 12, reason: 'o-2', at: '2026-05-06T11:00:00.000Z' },
    ];
    const summary = buildLocalDaySummary({ date: '2026-05-06', openingFloat: 100, movements: sale });
    expect(summary.closingCash).toBe(110.83);
    // Two sales, not three: the lira leg is the same sale as its zero dollar leg.
    expect(summary.orderCount).toBe(2);
  });
});


import { activeCloseScope } from './closeIdentity';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { signInForClose } from './closeTestIdentity';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';

const getSessionCash = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async (original) => ({ ...(await original<typeof import('@voxire/api')>()), createOneKitClient: () => ({ getSessionCash }) }));

import { fetchSessionCash } from './sessionCash';
import { buildLocalDaySummary, normalizeDaySummaryResponse } from '../day-summary/cashDrawerSummary';
import type { CashMovement } from '../../shared/stores/cashDrawerStore';

describe('fetchSessionCash', () => {
  beforeEach(() => {
    signInForClose(7);
    getSessionCash.mockReset();
    useTillCurrencyStore.setState({ drawerCurrency: null });
  });

  it("remembers the session's currency for when the session can no longer be read", async () => {
    getSessionCash.mockResolvedValue({ cash: { currency: ' lbp ', expectedCash: 895000 } });

    const cash = await fetchSessionCash(async () => 7);

    expect(getSessionCash).toHaveBeenCalledWith({ id: '7' });
    expect(cash.currency).toBe('LBP');
    expect(useTillCurrencyStore.getState().drawerCurrency).toBe('LBP');
  });

  it('reconciles a mixed-currency day with Close without adding foreign cash to the base drawer', async () => {
    const movements: CashMovement[] = [];
    const record = (type: CashMovement['type'], amount: number, currency?: string) => {
      movements.push({
        id: String(movements.length + 1),
        at: '2026-12-03T12:00:00',
        type,
        amount,
        ...(currency ? { currency } : {}),
      });
    };
    record('sale', 50);
    record('refund', 5);
    record('drop', 20);
    record('paid_in', 10);
    record('paid_out', 3);
    record('swap_out', 2);
    record('swap_in', 180000, 'LBP');
    record('paid_out', 80000, 'LBP');
    record('paid_in', 12, 'EUR');
    record('paid_out', 12, 'EUR');
    const day = { date: '2026-12-03', openingFloat: 100, currency: 'USD', movements };
    const offline = buildLocalDaySummary(day);
    expect(offline.closingCash).toBe(130);
    expect(offline.movementTotals).toEqual(expect.arrayContaining([
      expect.objectContaining({ currency: 'LBP', kind: 'cash_out', amount: '80000.000' }),
      expect.objectContaining({ currency: 'USD', kind: 'cash_out', amount: '3.000' }),
      expect.objectContaining({ currency: 'EUR', kind: 'cash_in', amount: '12.000' }),
    ]));

    getSessionCash.mockResolvedValueOnce({
      cash: {
        currency: 'USD', openingFloat: 100, cashSales: 50, cashRefunds: 5,
        drops: 20, paidIns: 10, paidOuts: 3, swapsOut: 2, expectedCash: 130,
        movementTotals: [
          { currency: 'USD', kind: 'drop', paymentMethod: 'cash', amount: '20.000' },
          { currency: 'LBP', kind: 'swap_in', paymentMethod: 'cash', amount: '180000.000' },
          { currency: 'USD', kind: 'void', paymentMethod: 'cash', amount: '5.000' },
        ],
        otherCurrencies: [
          { currency: 'LBP', cashIn: 180000, cashOut: 80000, expectedCash: 100000 },
          // A zero expected balance may be omitted by the server.
          { currency: 'EUR', cashIn: 12, cashOut: 12 },
        ],
      },
    });
    const sessionCash = await fetchSessionCash(async () => 7);
    expect(sessionCash.otherCurrencies).toEqual([
      { currency: 'LBP', cashIn: 180000, cashOut: 80000, expectedCash: 100000 },
      { currency: 'EUR', cashIn: 12, cashOut: 12, expectedCash: 0 },
    ]);
    const online = normalizeDaySummaryResponse(
      { totalSales: 150, totalRefunds: 5, totalTax: 0, totalTips: 0, totalOrders: 2, paymentBreakdown: { cash: 150 } },
      { ...day, sessionCash },
    );
    expect(online.closingCash).toBe(offline.closingCash);
    expect(online.closingCash).toBe(sessionCash.expectedCash);
    expect(online.movementTotals).toEqual(sessionCash.movementTotals);
    expect(online.movementTotals?.map((row) => row.amount)).toEqual(['20.000', '180000.000']);
    expect(online.cashSalesAllRegisters).toBe(150);
  });

  it('ignores an old response after the drawer changes and returns', async () => {
    getSessionCash.mockImplementationOnce(async () => {
      signInForClose(8);
      signInForClose(7);
      return { cash: { currency: 'EUR', expectedCash: 75 } };
    });
    await expect(fetchSessionCash(async () => 7)).rejects.toThrow();
    expect(useTillCurrencyStore.getState().drawerCurrency).toBeNull();
  });

  it('keeps verified drawer access offline when the authorized snapshot omitted totals', async () => {
    const scope = activeCloseScope() ?? undefined;
    useRegisterSessionStore.getState().setActiveSession({ id: 7, openingFloat: 90, scope });
    useCashDrawerStore.setState({ sessionId: 7, opened: true, openingFloat: 90, scope, cashReadable: true });
    getSessionCash.mockResolvedValueOnce({ cash: { currency: 'USD', expectedCash: 90 } })
      .mockRejectedValueOnce(new TypeError('Failed to fetch'));
    const snapshot = await fetchSessionCash(async () => 7);
    expect(snapshot.movementTotals).toBeUndefined();
    expect(snapshot.expectedCash).toBe(90);
    await expect(fetchSessionCash(async () => 7)).rejects.toThrow('Failed to fetch');
    expect(useCashDrawerStore.getState().cashReadable).toBe(true);
  });

  it('does not restore cached amounts offline after a cash refusal', async () => {
    const scope = activeCloseScope() ?? undefined;
    useRegisterSessionStore.getState().setActiveSession({ id: 7, openingFloat: 90, scope });
    useCashDrawerStore.setState({ sessionId: 7, opened: true, openingFloat: 90, scope, cashReadable: true });
    const denial = Object.assign(new Error('Forbidden'), { statusCode: 403 });
    getSessionCash.mockRejectedValueOnce(denial).mockRejectedValueOnce(new TypeError('Failed to fetch'));
    await expect(fetchSessionCash(async () => 7)).rejects.toBe(denial);
    await expect(fetchSessionCash(async () => 7)).rejects.toThrow('Failed to fetch');
    expect(useCashDrawerStore.getState().cashReadable).toBe(false);
  });

  it('keeps the remembered currency when the read fails', async () => {
    useTillCurrencyStore.setState({ drawerCurrency: 'KWD' });
    getSessionCash.mockRejectedValue(new TypeError('Failed to fetch'));

    await expect(fetchSessionCash(async () => 7)).rejects.toThrow('Failed to fetch');
    expect(useTillCurrencyStore.getState().drawerCurrency).toBe('KWD');
  });
});

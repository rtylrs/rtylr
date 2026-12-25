import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { processCurrencySwap, suggestedSwapAmount, type ProcessCurrencySwapParams } from './currencySwapWorkflow';
import { buildCurrencySwapRequest } from './cashMovementQueueSync';
import type { EntryCurrency } from './cashDrawerWorkflow';
import { useCashMovementQueueStore, type CashMovementPayload, type CurrencySwapPayload } from '../../shared/stores/cashMovementQueueStore';
import { openTradeDrawer, resetTradeDrawer } from './tradeFixture';

beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer(10, '3', 1, 'pin-token');
});
afterEach(resetTradeDrawer);

const USD: EntryCurrency = { code: 'USD', minorUnits: 2, rate: '1', isBase: true, isDrawerCurrency: true };
const LBP: EntryCurrency = { code: 'LBP', minorUnits: 2, rate: '89500', isBase: false, isDrawerCurrency: false };
const KWD: EntryCurrency = { code: 'KWD', minorUnits: 3, rate: '0.307', isBase: false, isDrawerCurrency: false };

function params(overrides: Partial<ProcessCurrencySwapParams> = {}): ProcessCurrencySwapParams {
  return {
    out: USD,
    outAmountInput: '10',
    into: LBP,
    inAmountInput: '895000',
    reason: ' Customer change ',
    drawer: { currencySwap: vi.fn() },
    context: {
      branchId: 1, terminalId: 2, employeeId: 3, activeSessionId: 10,
      operatorToken: 'pin-token', resolveSessionId: vi.fn(async () => 10),
    },
    syncMovement: vi.fn(async () => undefined),
    enqueueMovement: vi.fn(useCashMovementQueueStore.getState().enqueue),
    ...overrides,
  };
}

function sentSwap(syncMovement: ProcessCurrencySwapParams['syncMovement']): CashMovementPayload & { swap: CurrencySwapPayload } {
  const call = vi.mocked(syncMovement).mock.calls[0];
  expect(call[0]).toBe('swap');
  const payload = call[1];
  if (!payload.swap) throw new Error('no swap sent');
  return { ...payload, swap: payload.swap };
}

describe('processCurrencySwap', () => {
  it('sends dollars out and lira in, each with its rate, under one swap key', async () => {
    const p = params();
    const result = await processCurrencySwap(p);

    expect(result).toEqual({ outAmount: 10, inAmount: 895000, queued: false });
    const payload = sentSwap(p.syncMovement);
    expect(payload.swap).toMatchObject({
      out_currency: 'USD',
      out_amount: 10,
      out_exchange_rate: null,
      in_currency: 'LBP',
      in_amount: 895000,
      in_exchange_rate: '89500',
    });
    expect(payload.swap.swap_key.length).toBeGreaterThanOrEqual(8);
    expect(payload).toMatchObject({ session_id: 10, branch_id: 1, employee_id: 3, reason: 'Customer change' });

    const request = buildCurrencySwapRequest(payload);
    expect(request).toEqual({
      swapKey: payload.swap.swap_key,
      branchId: '1',
      terminalId: '2',
      sessionId: '10',
      outCurrency: 'USD',
      outAmount: 10,
      inCurrency: 'LBP',
      inAmount: 895000,
      inExchangeRate: '89500',
      reason: 'Customer change',
      occurredAt: payload.occurred_at,
      operatorToken: 'pin-token',
    });
    // The drawer's own dollars leave; the lira come in apart from them.
    expect(p.drawer.currencySwap).toHaveBeenCalledWith(
      { amount: 10 },
      { amount: 895000, currency: 'LBP' },
      'Customer change',
      { swapKey: payload.swap.swap_key, employeeId: 3 }
    );
  });

  it('keeps the fils of a Kuwaiti dinar and refuses a third decimal for lira', async () => {
    const kwd = params({ out: KWD, outAmountInput: '3.075', into: USD, inAmountInput: '10' });
    await processCurrencySwap(kwd);
    expect(sentSwap(kwd.syncMovement).swap).toMatchObject({ out_amount: 3.075, out_exchange_rate: '0.307' });

    const exponent = params({ outAmountInput: '1e-3' });
    await expect(processCurrencySwap(exponent)).rejects.toThrow('This currency does not take that many decimals.');
    expect(exponent.enqueueMovement).not.toHaveBeenCalled();

    const lira = params({ inAmountInput: '895000.005' });
    await expect(processCurrencySwap(lira)).rejects.toThrow('This currency does not take that many decimals.');
    expect(lira.syncMovement).not.toHaveBeenCalled();
    expect(lira.drawer.currencySwap).not.toHaveBeenCalled();
  });

  it('refuses a swap within one currency before anything is sent', async () => {
    const p = params({ into: { ...USD } });
    await expect(processCurrencySwap(p)).rejects.toThrow('Pick two different currencies to swap.');
    expect(p.syncMovement).not.toHaveBeenCalled();
  });

  it('queues the same swap, key and session included, when the server cannot be reached', async () => {
    const syncMovement = vi.fn(async () => {
      throw new TypeError('Failed to fetch');
    });
    const p = params({ syncMovement });
    const result = await processCurrencySwap(p);

    expect(result.queued).toBe(true);
    const sent = sentSwap(syncMovement);
    expect(p.enqueueMovement).toHaveBeenCalledWith({ action: 'swap', payload: sent, businessId: '101', reserve: true });
    expect(p.drawer.currencySwap).toHaveBeenCalledTimes(1);
  });

  it('never queues a swap the server refused', async () => {
    const refused = Object.assign(new Error('Currency not accepted at this location'), { statusCode: 400 });
    const p = params({ syncMovement: vi.fn(async () => Promise.reject(refused)) });
    await expect(processCurrencySwap(p)).rejects.toBe(refused);
    expect(useCashMovementQueueStore.getState().latest()).toEqual([]);
    expect(p.drawer.currencySwap).not.toHaveBeenCalled();
  });
});

describe('suggestedSwapAmount', () => {
  it('converts through the base at the till rates, in the decimals the currency takes', () => {
    expect(suggestedSwapAmount(10, USD, LBP)).toBe(895000);
    expect(suggestedSwapAmount(895000, LBP, USD)).toBe(10);
    expect(suggestedSwapAmount(10, USD, KWD)).toBe(3.07);
    expect(suggestedSwapAmount(100000, LBP, KWD)).toBe(0.343);
  });

  it('suggests nothing while a rate is unknown', () => {
    expect(suggestedSwapAmount(10, USD, { ...LBP, rate: undefined })).toBeNull();
    expect(suggestedSwapAmount(0, USD, LBP)).toBeNull();
  });
});

import { describe, expect, it } from 'vitest';
import type { TillCurrency } from '../../shared/stores/tillCurrencyStore';
import { amountDueIn, planSaleCash, saleCashDrawerCurrency, type PlanSaleCashParams } from './saleCashWorkflow';

const currencies: TillCurrency[] = [
  { code: 'USD', minorUnits: 2, rate: '1' },
  { code: 'LBP', minorUnits: 2, rate: '89500' },
  { code: 'KWD', minorUnits: 3, rate: '0.3075' },
  { code: 'EUR', minorUnits: 2 },
];

function plan(overrides: Partial<PlanSaleCashParams>) {
  return planSaleCash({
    cashPart: 10,
    drawerCurrency: 'USD',
    changeCurrency: 'USD',
    rows: [],
    currencies,
    ...overrides,
  });
}

describe('planSaleCash', () => {
  it('pays a dollar sale in lira and gives the change in dollars, rounded down', () => {
    const p = plan({ rows: [{ currency: 'LBP', amountInput: '1000000' }] });
    expect(p.covered).toBe(true);
    // 1,000,000 lira is $11.17318...: $1.17 back, never $1.18.
    expect(p.changeAmount).toBe(1.17);
    expect(p.tendered).toEqual([{ currency: 'LBP', amount: 1_000_000, exchangeRate: '89500' }]);
    expect(p.change).toEqual([{ currency: 'USD', amount: 1.17 }]);
    expect(p.otherCurrency).toBe(true);
    expect(p.orderExchangeRate).toBeUndefined();
  });

  it('gives the change in lira when the cashier picks it', () => {
    const p = plan({ rows: [{ currency: 'USD', amountInput: '20' }], changeCurrency: 'LBP' });
    expect(p.changeAmount).toBe(895_000);
    expect(p.change).toEqual([{ currency: 'LBP', amount: 895_000, exchangeRate: '89500' }]);
    expect(p.otherCurrency).toBe(true);
  });

  it('adds up mixed tender and says what is still due', () => {
    const short = plan({
      rows: [
        { currency: 'USD', amountInput: '5' },
        { currency: 'LBP', amountInput: '400000' },
      ],
    });
    expect(short.covered).toBe(false);
    // 400,000 lira is $4.4692...; $0.5307... is still owed, shown rounded up.
    expect(short.stillDue).toBe(0.54);
    expect(short.change).toEqual([]);

    const exact = plan({
      rows: [
        { currency: 'USD', amountInput: '5' },
        { currency: 'LBP', amountInput: '447500' },
      ],
    });
    expect(exact.covered).toBe(true);
    expect(exact.changeAmount).toBe(0);
    expect(exact.stillDue).toBe(0);
  });

  it('keeps dinars to three decimals', () => {
    const p = plan({ cashPart: 9.5, rows: [{ currency: 'KWD', amountInput: '3.075' }], changeCurrency: 'KWD' });
    expect(p.covered).toBe(true);
    // $0.50 is 0.15375 dinars: 0.153 back.
    expect(p.changeAmount).toBe(0.153);
    expect(plan({ rows: [{ currency: 'KWD', amountInput: '3.0751' }] }).problem).toBe('decimals');
  });

  it('allows half a cent short, as the server does', () => {
    // 89,950 lira is $1.00503: within half a cent of $1.01.
    expect(plan({ cashPart: 1.01, rows: [{ currency: 'LBP', amountInput: '89950' }] }).covered).toBe(true);
    expect(plan({ cashPart: 1.01, rows: [{ currency: 'LBP', amountInput: '89900' }] }).covered).toBe(false);
  });

  it('sends the till rate of a lira drawer so the sale is valued at it', () => {
    const p = plan({
      cashPart: 895_000,
      drawerCurrency: 'LBP',
      changeCurrency: 'LBP',
      rows: [{ currency: 'USD', amountInput: '20' }],
    });
    expect(p.covered).toBe(true);
    expect(p.changeAmount).toBe(895_000);
    expect(p.orderExchangeRate).toBe('89500');
    expect(p.tendered).toEqual([{ currency: 'USD', amount: 20 }]);
  });

  it('pays in the drawer currency alone exactly as before', () => {
    const p = plan({ rows: [{ currency: 'USD', amountInput: '20' }] });
    expect(p.covered).toBe(true);
    expect(p.changeAmount).toBe(10);
    expect(p.otherCurrency).toBe(false);
  });

  it('refuses a currency the till has no rate for', () => {
    expect(plan({ rows: [{ currency: 'EUR', amountInput: '10' }] }).problem).toBe('noRate');
    expect(plan({ changeCurrency: 'EUR', rows: [{ currency: 'USD', amountInput: '20' }] }).problem).toBe('noRate');
  });

  it('ignores empty rows and needs some cash', () => {
    const p = plan({ rows: [{ currency: 'LBP', amountInput: '' }, { currency: 'USD', amountInput: '0' }] });
    expect(p.covered).toBe(false);
    expect(p.tendered).toEqual([]);
    expect(p.stillDue).toBe(10);
  });

  it.each([
    ['LBP', '100,000'],
    ['LBP', '8,50'],
    ['LBP', 'abc'],
    ['LBP', '-5'],
    ['EUR', '\u0668\u066b\u0665'],
  ])('stops the sale and names the row when %s %s cannot be read, although another row covers it', (currency, amountInput) => {
    const p = plan({ rows: [{ currency: 'USD', amountInput: '20' }, { currency, amountInput }] });
    expect(p.problem).toBe('unreadable');
    expect(p.problemCurrency).toBe(currency);
    expect(p.covered).toBe(false);
    expect(p.tendered).toEqual([]);
  });

  it('reads 100.000 in a lira row as one hundred, which the panel shows', () => {
    const p = plan({ rows: [{ currency: 'LBP', amountInput: '100.000' }] });
    expect(p.problem).toBeNull();
    expect(p.tendered[0].amount).toBe(100);
    expect(p.covered).toBe(false);
  });

  it('counts an amount typed in Arabic digits', () => {
    const p = plan({ rows: [{ currency: 'LBP', amountInput: '\u0661\u0660\u0660\u0660\u0660\u0660\u0660' }] });
    expect(p.problem).toBeNull();
    expect(p.tendered).toEqual([{ currency: 'LBP', amount: 1_000_000, exchangeRate: '89500' }]);
  });

  it('stops the sale when a row holds cash in a currency the business no longer takes', () => {
    const p = plan({ rows: [{ currency: 'USD', amountInput: '20' }, { currency: 'GBP', amountInput: '5' }] });
    expect(p.problem).toBe('notTaken');
    expect(p.problemCurrency).toBe('GBP');
    expect(p.covered).toBe(false);
  });

  it('still passes over a row left empty or at zero', () => {
    const p = plan({
      rows: [{ currency: 'USD', amountInput: '20' }, { currency: 'LBP', amountInput: ' ' }, { currency: 'KWD', amountInput: '0.000' }],
    });
    expect(p.problem).toBeNull();
    expect(p.covered).toBe(true);
    expect(p.tendered).toHaveLength(1);
  });

  it('says the total in every currency, rounded up so paying it covers the sale', () => {
    const due = (currency: string, cashPart = 10) => amountDueIn({ cashPart, drawerCurrency: 'USD', currency, currencies });
    expect(due('USD')).toBe(10);
    expect(due('LBP')).toBe(895_000);
    expect(due('KWD')).toBe(3.075);
    // $1.01 is 90,395 lira exactly; $1.013 would round up.
    expect(due('LBP', 1.01)).toBe(90_395);
    expect(due('EUR')).toBeNull();
    const p = plan({ cashPart: 1.01, rows: [{ currency: 'LBP', amountInput: String(due('LBP', 1.01)) }] });
    expect(p.covered).toBe(true);
  });
});

describe('saleCashDrawerCurrency', () => {
  it('offers the panel in the drawer currency the server gave', () => {
    expect(saleCashDrawerCurrency(currencies, 'USD')).toBe('USD');
    expect(saleCashDrawerCurrency(currencies, 'LBP')).toBe('LBP');
  });

  it('keeps the plain input until the drawer currency is known', () => {
    // Never guess the base: a lira till planned in dollars refuses every sale.
    expect(saleCashDrawerCurrency(currencies, null)).toBeNull();
  });

  it('keeps the plain input for a drawer currency it cannot value', () => {
    // A location currency the business never added.
    expect(saleCashDrawerCurrency(currencies, 'SAR')).toBeNull();
    // An accepted currency with no rate yet.
    expect(saleCashDrawerCurrency(currencies, 'EUR')).toBeNull();
  });

  it('keeps the plain input when the business takes one currency', () => {
    expect(saleCashDrawerCurrency([{ code: 'USD', minorUnits: 2, rate: '1' }], 'USD')).toBeNull();
  });
});


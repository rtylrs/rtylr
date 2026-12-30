import type { TillCurrency } from '../../shared/stores/tillCurrencyStore';
import type { OfflineCashLine } from '../../shared/types/pos';
import { typedDecimals } from '../../shared/utils/decimals';
import { normalizeDigits } from '../../shared/utils/digits';
import {
  ZERO,
  add,
  ceilTo,
  compare,
  div,
  floorTo,
  fromAmount,
  mul,
  parseDecimal,
  sub,
  type Fraction,
} from '../../shared/utils/exactDecimal';

/** One currency of cash the customer hands over, as typed. */
export interface TenderRow {
  currency: string;
  amountInput: string;
}

export interface PlanSaleCashParams {
  /** What the sale takes in cash, in the drawer's currency. */
  cashPart: number;
  /** The drawer's own currency: the order is in it. */
  drawerCurrency: string;
  /** The currency the change is given in. */
  changeCurrency: string;
  rows: TenderRow[];
  /** The base first, then every other currency the business takes. */
  currencies: TillCurrency[];
}

export type SaleCashProblem = 'decimals' | 'noRate' | 'unreadable' | 'notTaken';

export interface SaleCashPlan {
  /** Cash handed over, one line per currency, at the till's rates. */
  tendered: OfflineCashLine[];
  /** Change given back: one line, or none when nothing is owed. */
  change: OfflineCashLine[];
  /** The change, in changeCurrency, rounded down to its decimals. */
  changeAmount: number;
  changeCurrency: string;
  /** What is still owed, in the drawer's currency, rounded up; 0 once covered. */
  stillDue: number;
  covered: boolean;
  problem: SaleCashProblem | null;
  /** The row that stops the sale, by its currency. */
  problemCurrency?: string;
  /**
   * True when any cash or the change is in another currency than the
   * drawer's: only then does the sale send its lines. A sale in the drawer's
   * own currency alone is paid exactly as before.
   */
  otherCurrency: boolean;
  /** The till's rate for the drawer's currency, sent when it is not the base. */
  orderExchangeRate?: string;
}

/** The cash typed in a row, or null when it is not an amount. */
export function readCash(typed: string): number | null {
  const amount = Number(normalizeDigits(typed.trim()));
  return Number.isFinite(amount) && amount >= 0 ? amount : null;
}

function rateOf(currency: TillCurrency, baseCode: string): Fraction | null {
  return parseDecimal(currency.code === baseCode ? '1' : currency.rate ?? '');
}

/**
 * Works out a cash sale taken in any of the currencies the business accepts:
 * what the cash is worth at the till's rates, the change in the currency the
 * cashier picked, and what is still owed. Everything is exact, the way the
 * server checks it, and change is rounded down to its currency's decimals so
 * a sale the till accepts is never one the server refuses later. Half of the
 * drawer currency's last decimal may be short, as on the server.
 */
export function planSaleCash({
  cashPart,
  drawerCurrency,
  changeCurrency,
  rows,
  currencies,
}: PlanSaleCashParams): SaleCashPlan {
  const baseCode = currencies[0]?.code ?? drawerCurrency;
  const find = (code: string): TillCurrency | undefined => currencies.find((c) => c.code === code);
  const empty: SaleCashPlan = {
    tendered: [],
    change: [],
    changeAmount: 0,
    changeCurrency,
    stillDue: 0,
    covered: false,
    problem: null,
    otherCurrency: false,
  };

  const order = find(drawerCurrency);
  const orderRate = order ? rateOf(order, baseCode) : null;
  const changeTo = find(changeCurrency);
  const changeRate = changeTo ? rateOf(changeTo, baseCode) : null;
  const need = order && orderRate ? fromAmount(cashPart, order.minorUnits) : null;
  if (!order || !orderRate || !changeTo || !changeRate || !need) {
    return { ...empty, problem: 'noRate' };
  }

  const amounts = new Map<string, number>();
  for (const row of rows) {
    const input = normalizeDigits(row.amountInput.trim());
    const amount = readCash(input);
    if (!input || amount === 0) continue;
    // Passing over cash that was handed over would leave it out of the drawer and the change.
    if (amount === null) return { ...empty, problem: 'unreadable', problemCurrency: row.currency };
    const currency = find(row.currency);
    if (!currency) return { ...empty, problem: 'notTaken', problemCurrency: row.currency };
    if (typedDecimals(input) > currency.minorUnits) return { ...empty, problem: 'decimals' };
    amounts.set(currency.code, (amounts.get(currency.code) ?? 0) + amount);
  }

  let worth = ZERO;
  const tendered: OfflineCashLine[] = [];
  for (const [code, amount] of amounts) {
    const currency = find(code);
    const rate = currency ? rateOf(currency, baseCode) : null;
    const exact = currency ? fromAmount(amount, currency.minorUnits) : null;
    if (!currency || !rate || !exact) return { ...empty, problem: 'noRate' };
    worth = add(worth, div(exact, rate));
    tendered.push({
      currency: code,
      amount: Number(amount.toFixed(currency.minorUnits)),
      ...(code === baseCode || !currency.rate ? {} : { exchangeRate: currency.rate }),
    });
  }

  const needWorth = div(need, orderRate);
  const slack = div({ n: 1n, d: 2n * 10n ** BigInt(order.minorUnits) }, orderRate);
  const covered = tendered.length > 0 && cashPart > 0 && compare(worth, sub(needWorth, slack)) >= 0;
  const excess = sub(worth, needWorth);
  const changeAmount = covered && compare(excess, ZERO) > 0 ? floorTo(mul(excess, changeRate), changeTo.minorUnits) : 0;
  const stillDue = covered ? 0 : ceilTo(mul(sub(needWorth, worth), orderRate), order.minorUnits);

  const change: OfflineCashLine[] =
    changeAmount > 0
      ? [
          {
            currency: changeTo.code,
            amount: changeAmount,
            ...(changeTo.code === baseCode || !changeTo.rate ? {} : { exchangeRate: changeTo.rate }),
          },
        ]
      : [];
  const otherCurrency =
    tendered.some((line) => line.currency !== drawerCurrency) ||
    (changeAmount > 0 && changeTo.code !== drawerCurrency);

  return {
    tendered,
    change,
    changeAmount,
    changeCurrency: changeTo.code,
    stillDue: Math.max(0, stillDue),
    covered,
    problem: null,
    otherCurrency,
    ...(drawerCurrency === baseCode || !order.rate ? {} : { orderExchangeRate: order.rate }),
  };
}

/**
 * What the cash part comes to in `currency` at the till's rates, rounded up
 * to its decimals so paying it always covers the sale; null while a rate is
 * unknown. Shown beside each currency so the cashier can say the total in it.
 */
export function amountDueIn({
  cashPart,
  drawerCurrency,
  currency,
  currencies,
}: Pick<PlanSaleCashParams, 'cashPart' | 'drawerCurrency' | 'currencies'> & { currency: string }): number | null {
  const baseCode = currencies[0]?.code ?? drawerCurrency;
  const order = currencies.find((c) => c.code === drawerCurrency);
  const target = currencies.find((c) => c.code === currency);
  const orderRate = order ? rateOf(order, baseCode) : null;
  const targetRate = target ? rateOf(target, baseCode) : null;
  const need = order ? fromAmount(cashPart, order.minorUnits) : null;
  if (!order || !target || !orderRate || !targetRate || !need) return null;
  return ceilTo(mul(div(need, orderRate), targetRate), target.minorUnits);
}

/**
 * The drawer currency the panel for cash in any currency can work in, or null
 * to keep the plain cash input. It needs a second currency to offer, the
 * drawer's own currency as the server gave it (never a guess: a lira till
 * planned as dollars would refuse every correct sale), and a rate for that
 * currency. A location currency the business has not added, or one with no
 * rate yet, keeps the plain input, which needs no conversion at all.
 */
export function saleCashDrawerCurrency(
  currencies: TillCurrency[],
  storedDrawerCurrency: string | null,
): string | null {
  if (currencies.length < 2 || !storedDrawerCurrency) return null;
  const baseCode = currencies[0]?.code;
  const drawer = currencies.find((c) => c.code === storedDrawerCurrency);
  if (!drawer || !rateOf(drawer, baseCode ?? drawer.code)) return null;
  return drawer.code;
}

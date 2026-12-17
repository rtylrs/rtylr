import type { CSSProperties } from 'react';
import type { Expense } from '../../shared/services/financeApi';
import { formatMoney, type Currency } from '../../shared/lib/money';

/** The values finance_expenses.payment_method accepts, in the order offered. */
export const PAYMENT_METHODS = ['card', 'cash', 'bank_transfer', 'other'] as const;

/** Badge colours for the expense review states. */
export const expenseStatusStyle: Record<string, CSSProperties> = {
  pending: { background: 'var(--finance-warning-soft)', color: 'var(--finance-warning)' },
  approved: { background: 'var(--finance-success-soft)', color: 'var(--finance-success)' },
  rejected: { background: 'var(--finance-danger-soft)', color: 'var(--finance-danger)' },
};

/** An expense a cashier paid at the till, which only a manager's review changes. */
export function isFromRegister(expense: Pick<Expense, 'sourceType'>): boolean {
  return expense.sourceType === 'pos_register_entry';
}

/** A till expense no manager has confirmed or corrected yet. */
export function needsRegisterReview(
  expense: Pick<Expense, 'sourceType' | 'reviewStatus'>
): boolean {
  return isFromRegister(expense) && expense.reviewStatus === 'pending';
}

/** An amount with all of its currency's decimals: a dinar has three. */
export function formatExact(amount: number, currency: string): string {
  let digits = 2;
  try {
    const { maximumFractionDigits = 2 } = new Intl.NumberFormat('en', {
      style: 'currency',
      currency,
    }).resolvedOptions();
    digits = Math.max(digits, maximumFractionDigits);
  } catch {
    // Not a currency code the browser knows: two decimals, as everywhere else.
  }
  return formatMoney(amount, currency as Currency, digits);
}

/** Keeps an amount in one piece, sign first, inside an Arabic sentence. */
export function isolateLtr(text: string): string {
  return `\u2066${text}\u2069`;
}

const LAST_PAYMENT_METHOD_KEY = 'finance.expenses.lastPaymentMethod';

/** The method used for the previous expense, so a card-only business picks it once. */
export function lastPaymentMethod(): string {
  try {
    const saved = window.localStorage.getItem(LAST_PAYMENT_METHOD_KEY);
    if (saved && (PAYMENT_METHODS as readonly string[]).includes(saved)) return saved;
  } catch {
    // Storage can be unavailable (private mode); fall through to the default.
  }
  return 'card';
}

export function rememberPaymentMethod(method: string): void {
  try {
    window.localStorage.setItem(LAST_PAYMENT_METHOD_KEY, method);
  } catch {
    // Not remembering is harmless.
  }
}

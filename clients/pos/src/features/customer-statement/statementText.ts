import { isRTL } from '@voxire/i18n';
import { formatExactCurrency, formatShortDate } from '../../shared/utils/format';
import { localDate } from '../day-summary/cashDrawerSummary';
import type { CurrencyStatement, CustomerStatement, StatementLine } from './statementApi';

export type Translate = (key: string, options?: Record<string, string>) => string;

/**
 * The most lines per currency a message lists. The whole message travels in a
 * link, and a long one is cut or refused on the way to WhatsApp. Earlier lines
 * are not dropped from the sum: the message opens on the balance before the
 * first line it lists.
 */
export const MESSAGE_LINES = 20;

/** A calendar day in the reader's language. Midday keeps it that day everywhere. */
export function statementDay(day: string, language: string): string {
  return formatShortDate(`${day}T12:00:00`, language);
}

/**
 * Whether a day is still to come. The server dates what happens at the till by
 * the UTC day, which can be ahead of the till's own, so both have to be past.
 */
export function isLater(day: string, now: Date = new Date()): boolean {
  return day > localDate(now) && day > now.toISOString().slice(0, 10);
}

/** The day of a line, saying so when it is still to come. */
export function lineDay(day: string, language: string, t: Translate, now?: Date): string {
  const date = statementDay(day, language);
  return isLater(day, now) ? t('customerStatement.datedLater', { date }) : date;
}

/**
 * What a line is: the order or invoice, or the payment and how it was made.
 * One cancelled after a payment is not a sale, so it never reads as one.
 */
export function lineTitle(line: StatementLine, t: Translate): string {
  const what =
    line.number !== null && (line.kind === 'order' || line.kind === 'invoice')
      ? t(`customerStatement.kinds.${line.kind}Numbered`, { number: line.number })
      : t(`customerStatement.kinds.${line.kind}`);
  if (line.cancelled) return t('customerStatement.cancelled', { what });
  return line.method === null
    ? what
    : t('customerStatement.paidBy', {
        what,
        method: t(`customerStatement.methods.${line.method}`),
      });
}

/** A balance in words, since a minus sign does not say who owes whom. */
export function balanceText(
  balance: number,
  currency: string,
  t: Translate,
  reader: 'till' | 'customer' | 'customerThen'
): string {
  if (balance === 0) return t('customerStatement.settled');
  const amount = formatExactCurrency(Math.abs(balance), currency);
  const side = balance > 0 ? 'owes' : 'holds';
  return t(`customerStatement.${reader}.${side}`, { amount });
}

/** A change with its sign: plus adds to the debt, minus takes from it. */
export function signedAmount(amount: number, currency: string): string {
  const value = formatExactCurrency(Math.abs(amount), currency);
  if (amount === 0) return value;
  return amount > 0 ? `+${value}` : `−${value}`;
}

function currencySection(
  statement: CurrencyStatement,
  { to, today, language, now }: StatementMessage,
  t: Translate
): string {
  const listed = statement.lines.slice(-MESSAGE_LINES);
  const skipped = statement.lines.length - listed.length;
  const before = skipped > 0 ? statement.lines[skipped - 1].balance : statement.opening;
  return [
    statement.currency,
    t('customerStatement.message.before', {
      balance: balanceText(before, statement.currency, t, 'customer'),
    }),
    ...listed.map((line) =>
      t('customerStatement.message.line', {
        date: lineDay(line.date, language, t, now),
        what: lineTitle(line, t),
        amount: signedAmount(line.amount, statement.currency),
      })
    ),
    to < today
      ? t('customerStatement.message.then', {
          date: statementDay(to, language),
          balance: balanceText(statement.closing, statement.currency, t, 'customerThen'),
        })
      : t('customerStatement.message.now', {
          balance: balanceText(statement.closing, statement.currency, t, 'customer'),
        }),
  ].join('\n');
}

export interface StatementMessage {
  statement: CustomerStatement;
  businessName: string;
  from: string;
  to: string;
  /** The till's day. A period that ended before it closes on a past balance. */
  today: string;
  language: string;
  now?: Date;
}

/**
 * Marks each line as right to left. A chat takes a line's direction from its
 * first letter, and a line may open on a Latin name or a date.
 */
function rightToLeft(text: string): string {
  return text.replace(/^(?=.)/gm, '\u200F');
}

/** The statement as a message to the customer, one section per currency. */
export function statementMessage(message: StatementMessage, t: Translate): string {
  const { statement, businessName, from, to, language } = message;
  const heading = [
    businessName,
    t('customerStatement.message.title', { name: statement.name }),
    t('customerStatement.message.period', {
      from: statementDay(from, language),
      to: statementDay(to, language),
    }),
  ].filter((line) => line !== '');
  const text = [
    heading.join('\n'),
    ...statement.statements.map((one) => currencySection(one, message, t)),
  ].join('\n\n');
  return isRTL(language) ? rightToLeft(text) : text;
}

/**
 * The WhatsApp link for a message. Only a number written with its country code
 * can be addressed; a local one would reach a stranger abroad, so WhatsApp
 * asks the cashier to pick the chat instead.
 */
export function whatsAppLink(phone: string | null, message: string): string {
  const compact = (phone ?? '').replace(/[\s().-]/g, '');
  const international = /^(?:\+|00)([1-9]\d{7,14})$/.exec(compact);
  return `https://wa.me/${international?.[1] ?? ''}?text=${encodeURIComponent(message)}`;
}

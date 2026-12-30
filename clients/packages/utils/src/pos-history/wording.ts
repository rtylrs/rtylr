import type { HistoryLine } from './line';
import {
  codedReasonKey,
  isRejection,
  isTillAccount,
  lineSummary,
  namesChosenPerson,
  personName,
  reasonCodes,
  reasonList,
  reviewedKey,
  splitRejection,
  valueKey,
  type LineSummary,
  type NamedSetting,
  type OrderDetail,
  type ReasonListName,
  type RecordField,
} from './record';

/** The app's own strings, so the till and the Portal say a line the same way. */
export interface HistoryWords {
  /** A string by its key under the app's History strings. */
  text(key: string, options?: Record<string, string>): string;
  /** A built-in reason in words, or null when that list has no such reason. */
  reason(list: ReasonListName, code: string): string | null;
  setting(name: NamedSetting): string;
  /** A date and time as the reader writes them. */
  when(iso: string): string;
}

const REVIEWED = 'register.entry.reviewed';

/**
 * What happened, in words. A review says what was reviewed. An action this app
 * does not know yet never shows its code.
 */
export function actionText(
  line: Pick<HistoryLine, 'action' | 'before' | 'after'>,
  words: HistoryWords
): string {
  const reviewed = line.action === REVIEWED ? reviewedKey(lineSummary(line)) : null;
  if (reviewed) return words.text(reviewed);
  return words.text(`actions.${line.action.replace(/\./g, '_')}`, {
    defaultValue: words.text('otherEvent'),
  });
}

export function whoText(line: HistoryLine, words: HistoryWords): string {
  return personName(line) ?? words.text('unknownPerson', { id: line.employeeId });
}

/** What the person of a line is called beside their name. */
export function personLabel(line: HistoryLine, words: HistoryWords): string {
  if (isTillAccount(line)) return words.text('tillAccount');
  return words.text(namesChosenPerson(line) ? 'chosenPerson' : 'who');
}

/** The person where no label stands beside them: a till's account is said to be one. */
export function personText(line: HistoryLine, words: HistoryWords): string {
  const name = whoText(line, words);
  return isTillAccount(line) ? words.text('tillAccountName', { name }) : name;
}

export function registerText(
  line: HistoryLine,
  names: ReadonlyMap<string, string>,
  words: HistoryWords
): string | null {
  if (!line.terminalId) return null;
  return names.get(line.terminalId) ?? words.text('registerNumber', { id: line.terminalId });
}

/** The reason as the reader should see it: a stored code in words, free text as written. */
export function reasonText(line: HistoryLine, reason: string, words: HistoryWords): string {
  const list = reasonList(line);
  if (list && isRejection(line)) {
    const { reason: code, note } = splitRejection(reason);
    const named = words.reason(list, code);
    if (named) return note ? `${named}: ${note}` : named;
  }
  return reasonCodes(line, reason)
    .map((code) => {
      const key = codedReasonKey(line, code);
      if (key) return words.text(key);
      return (list && words.reason(list, code)) ?? code;
    })
    .join(words.text('listSeparator'));
}

function settingsText(names: readonly NamedSetting[], words: HistoryWords): string {
  return names.map((name) => words.setting(name)).join(words.text('listSeparator'));
}

const DATE_FIELDS: ReadonlySet<RecordField> = new Set(['made_at', 'entry_made_at', 'discarded_at']);

/** A value of a line's record: a stored code in words, anything else as written. */
export function recordValueText(
  line: HistoryLine,
  field: RecordField,
  value: string,
  words: HistoryWords
): string {
  if (field === 'settings') return settingsText(value.split(' ') as NamedSetting[], words);
  if (DATE_FIELDS.has(field)) return words.when(value);
  if (field === 'reason') return reasonText(line, value, words);
  const key = valueKey(field, value);
  return key ? words.text(key) : value;
}

/** What an order line is about: the item, the tables, the driver, the split, then the order. */
function orderAbout(order: OrderDetail, words: HistoryWords): string | null {
  const parts: string[] = [];
  if (order.item) {
    parts.push(
      order.item.quantity === null
        ? order.item.name
        : words.text('orderItem', {
            quantity: String(order.item.quantity),
            name: order.item.name,
          })
    );
  }
  for (const item of order.removed) {
    parts.push(
      words.text('removedItem', {
        quantity: String(item.quantity),
        name: item.name,
      })
    );
  }
  for (const item of order.added) {
    parts.push(
      words.text('addedItem', {
        quantity: String(item.quantity),
        name: item.name,
      })
    );
  }
  if (order.toTable) {
    parts.push(
      order.fromTable
        ? words.text('movedTables', {
            from: order.fromTable,
            to: order.toTable,
          })
        : words.text('movedTo', { to: order.toTable })
    );
  }
  if (order.fromDriver && order.toDriver) {
    parts.push(words.text('movedTables', { from: order.fromDriver, to: order.toDriver }));
  } else if (order.fromDriver || order.toDriver) {
    parts.push(order.toDriver ?? order.fromDriver ?? '');
  }
  if (order.splitInto !== null) {
    parts.push(words.text('splitInto', { count: String(order.splitInto) }));
  }
  if (order.number) parts.push(words.text('orderNumber', { number: order.number }));
  return parts.length > 0 ? parts.join(' \u00b7 ') : null;
}

const RECORDED = 'register.entry.recorded';

/** What the line says happened: the entry type for a new entry, otherwise its action. */
export function eventText(line: HistoryLine, summary: LineSummary, words: HistoryWords): string {
  if (line.action !== RECORDED) return actionText(line, words);
  // A supplier payment is an expense on the server; the line names who was paid.
  if (summary.type === 'expense' && summary.supplierName)
    return words.text('paidSupplier', { name: summary.supplierName });
  const typeKey = summary.type ? valueKey('type', summary.type) : null;
  return typeKey ? words.text(typeKey) : actionText(line, words);
}

/** Whom or what the line is about, beside what happened. */
export function aboutText(
  line: HistoryLine,
  summary: LineSummary,
  words: HistoryWords
): string | null {
  if (summary.madeAt) return words.text('madeAt', { time: words.when(summary.madeAt) });
  if (summary.settings.length > 0) return settingsText(summary.settings, words);
  if (summary.subject) return summary.subject;
  if (namesChosenPerson(line)) return whoText(line, words);
  if (summary.order) return orderAbout(summary.order, words);
  if (summary.closeCount) {
    const { expected, counted } = summary.closeCount;
    const currency = summary.currency ?? '';
    return counted
      ? words.text('countedOf', { counted, expected, currency })
      : words.text('expectedOnly', { expected, currency });
  }
  if (summary.swap)
    return words.text('swapFor', {
      out: summary.swap.out,
      in: summary.swap.in,
    });
  return summary.description ?? summary.receiptName;
}

/** The line's headline: what happened, and what it was about. */
export function headline(line: HistoryLine, summary: LineSummary, words: HistoryWords): string {
  const what = eventText(line, summary, words);
  const about = aboutText(line, summary, words);
  return about ? `${what} \u00b7 ${about}` : what;
}

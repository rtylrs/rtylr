import React, { useEffect, useMemo, useState } from 'react';
import { Navigate } from 'react-router-dom';
import { ArrowRight, History as HistoryIcon, Pointer, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import ScreenLayout from '../../layouts/ScreenLayout';
import EmptyState from '../../shared/components/EmptyState';
import Skeleton from '../../shared/components/Skeleton';
import { OTHER_REASON } from '../../shared/services/reasons/reasonChoice';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { formatCurrency, formatDate, formatTime } from '../../shared/utils/format';
import {
  HISTORY_GROUPS,
  fetchLocationStaff,
  fetchLocationTerminalNames,
  type HistoryGroup,
  type HistoryLine,
  type StaffMember,
} from './historyApi';
import {
  lineSummary,
  isTillAccount,
  namesChosenPerson,
  personName,
  reasonKey,
  recordRows,
  valueKey,
  withPeopleFrom,
  type LineBadge,
  type LineSummary,
  type OrderDetail,
  type RecordField,
} from './historyRecord';
import { defaultHistoryFilters, useHistory, type HistoryFilters } from './useHistory';

const fieldClass =
  'h-11 min-w-0 rounded-lg border border-pos-border bg-white/8 px-3 text-base text-pos-text outline-none focus:border-white/25';

function seenAsLines(people: StaffMember[]): Pick<HistoryLine, 'employeeId' | 'employeeName'>[] {
  return people.map((member) => ({ employeeId: member.userId, employeeName: member.name }));
}

type Translate = (key: string, options?: Record<string, string>) => string;

/** What happened, in words. An action this till does not know yet never shows its code. */
function actionText(action: string, t: Translate): string {
  return t(`history.actions.${action.replace(/\./g, '_')}`, { defaultValue: t('history.otherEvent') });
}

function whoText(line: HistoryLine, t: Translate): string {
  return personName(line) ?? t('history.unknownPerson', { id: line.employeeId });
}

/** Who a list row names: the till's account is said to be one, not a person at the till. */
function rowPerson(line: HistoryLine, t: Translate): string {
  const name = whoText(line, t);
  return isTillAccount(line) ? t('history.tillAccountName', { name }) : name;
}

function listText(keys: string[], t: Translate): string {
  return keys.map((key) => t(key)).join(t('history.listSeparator'));
}

const RECORDED = 'register.entry.recorded';

/** The line's headline: the entry type for a new entry, otherwise what happened to it. */
function headline(
  line: HistoryLine,
  summary: LineSummary,
  t: Translate,
  language: string
): string {
  const recorded = line.action === RECORDED;
  const typeKey = recorded && summary.type ? valueKey('type', summary.type) : null;
  let what = typeKey ? t(typeKey) : actionText(line.action, t);
  // A supplier payment is an expense on the server; the line names who was paid.
  if (recorded && summary.type === 'expense' && summary.supplierName)
    what = t('history.paidSupplier', { name: summary.supplierName });
  let about = summary.description ?? summary.receiptName;
  if (summary.swap) about = t('history.swapFor', { out: summary.swap.out, in: summary.swap.in });
  if (summary.closeCount) {
    const { expected, counted } = summary.closeCount;
    const currency = summary.currency ?? '';
    about = counted
      ? t('history.countedOf', { counted, expected, currency })
      : t('history.expectedOnly', { expected, currency });
  }
  if (summary.order) about = orderAbout(summary.order, t);
  if (namesChosenPerson(line)) about = whoText(line, t);
  if (summary.subject) about = summary.subject;
  if (summary.settings.length > 0) about = listText(summary.settings, t);
  if (summary.madeAt) about = t('history.madeAt', { time: formatDate(summary.madeAt, language) });
  return about ? `${what} · ${about}` : what;
}

/** What an order line is about: the item, the tables, the split, then the order. */
function orderAbout(
  order: OrderDetail,
  t: (key: string, options?: Record<string, string>) => string
): string | null {
  const parts: string[] = [];
  if (order.item) {
    parts.push(
      order.item.quantity === null
        ? order.item.name
        : t('history.orderItem', { quantity: String(order.item.quantity), name: order.item.name })
    );
  }
  for (const item of order.removed) {
    parts.push(t('history.removedItem', { quantity: String(item.quantity), name: item.name }));
  }
  for (const item of order.added) {
    parts.push(t('history.addedItem', { quantity: String(item.quantity), name: item.name }));
  }
  if (order.toTable) {
    parts.push(
      order.fromTable
        ? t('history.movedTables', { from: order.fromTable, to: order.toTable })
        : t('history.movedTo', { to: order.toTable })
    );
  }
  if (order.fromDriver && order.toDriver) {
    parts.push(t('history.movedTables', { from: order.fromDriver, to: order.toDriver }));
  } else if (order.fromDriver || order.toDriver) {
    parts.push(order.toDriver ?? order.fromDriver ?? '');
  }
  if (order.splitInto !== null) {
    parts.push(t('history.splitInto', { count: String(order.splitInto) }));
  }
  if (order.number) parts.push(t('history.orderNumber', { number: order.number }));
  return parts.length > 0 ? parts.join(' · ') : null;
}

/** Marks that ask a manager to look: a flagged rate, an override, an item already cooked. */
const ATTENTION_BADGES: ReadonlySet<LineBadge> = new Set([
  'flagged',
  'rate',
  'override',
  'kitchen',
]);

function signedAmount(summary: LineSummary): string | null {
  if (summary.amount === null) return null;
  const amount = formatCurrency(Math.abs(summary.amount), summary.currency ?? undefined);
  if (summary.direction === 'out') return `\u2212${amount}`;
  if (summary.direction === 'in') return `+${amount}`;
  return amount;
}

function registerName(
  line: HistoryLine,
  names: Map<string, string>,
  t: (key: string, options: { id: string }) => string
): string | null {
  if (!line.terminalId) return null;
  return names.get(line.terminalId) ?? t('history.registerNumber', { id: line.terminalId });
}

/** The reason as the reader should see it: a stored code in words, free text as written. */
function reasonText(line: HistoryLine, reason: string, t: (key: string) => string): string {
  // Flagged goods carry every flag, comma separated.
  const codes = line.action === 'register.entry.goods_flagged' ? reason.split(',') : [reason];
  return codes
    .map((code) => {
      const key = reasonKey(line, code);
      return key ? t(key) : code;
    })
    .join(', ');
}

const LineRow: React.FC<{
  line: HistoryLine;
  registers: Map<string, string>;
  selected: boolean;
  onSelect: () => void;
}> = ({ line, registers, selected, onSelect }) => {
  const { t, i18n } = useTranslation();
  const summary = lineSummary(line);
  const amount = signedAmount(summary);
  const reason = line.reason ?? summary.reason;
  const details = [
    // The headline of a refused PIN already says whose it was.
    namesChosenPerson(line) ? null : rowPerson(line, t),
    registerName(line, registers, t),
    reason ? t('history.reasonInline', { reason: reasonText(line, reason, t) }) : null,
    // A drop or a top-up has no reason, and Other says nothing without its note.
    !reason || reason === OTHER_REASON ? line.note || null : null,
  ].filter((part): part is string => part !== null);
  return (
    <button
      type="button"
      onClick={onSelect}
      aria-current={selected ? 'true' : undefined}
      className={`w-full min-h-11 rounded-lg border p-3 text-start transition ${
        selected
          ? 'border-white/30 bg-white/10'
          : 'border-pos-border bg-pos-card hover:border-white/20'
      }`}
    >
      <span className="flex items-baseline justify-between gap-3">
        <span className="min-w-0 truncate text-sm font-semibold text-pos-text" dir="auto">
          {headline(line, summary, t, i18n.language)}
        </span>
        {amount !== null && (
          <span
            dir="ltr"
            className={`shrink-0 text-sm font-semibold tabular-nums ${
              summary.direction === 'in' ? 'text-emerald-300' : 'text-pos-text'
            }`}
          >
            {amount}
          </span>
        )}
      </span>
      <span className="mt-1 flex flex-wrap items-center gap-x-1 text-xs text-pos-muted">
        {details.map((part, index) => (
          <React.Fragment key={`${index}-${part}`}>
            <span dir="auto" className="line-clamp-2 min-w-0 break-words">
              {part}
            </span>
            <span aria-hidden="true">·</span>
          </React.Fragment>
        ))}
        <time dateTime={line.createdAt}>{formatTime(line.createdAt, i18n.language)}</time>
      </span>
      {summary.badges.length > 0 && (
        <span className="mt-2 flex flex-wrap gap-1.5">
          {summary.badges.map((badge) => (
            <span
              key={badge}
              className={`rounded-full px-2 py-0.5 text-xs font-medium ${
                ATTENTION_BADGES.has(badge)
                  ? 'bg-amber-500/15 text-amber-300'
                  : 'bg-white/8 text-pos-text'
              }`}
            >
              {badge === 'foreign'
                ? t('history.badges.foreign', { currency: summary.currency ?? '' })
                : t(`history.badges.${badge}`)}
            </span>
          ))}
        </span>
      )}
    </button>
  );
};

function personLabel(line: HistoryLine): string {
  if (isTillAccount(line)) return 'history.tillAccount';
  return namesChosenPerson(line) ? 'history.chosenPerson' : 'history.who';
}

const DATE_FIELDS: ReadonlySet<RecordField> = new Set(['made_at', 'entry_made_at', 'discarded_at']);

const LineDetail: React.FC<{
  line: HistoryLine;
  registers: Map<string, string>;
  onClose: () => void;
}> = ({ line, registers, onClose }) => {
  const { t, i18n } = useTranslation();
  // The reason is shown above the record, so the record does not repeat it.
  const rows = recordRows(line).filter((row) => row.field !== 'reason' || !line.reason);
  const shown = (field: RecordField, value: string): string => {
    if (field === 'settings') return listText(value.split(' '), t);
    if (DATE_FIELDS.has(field)) return formatDate(value, i18n.language);
    const key = field === 'reason' ? reasonKey(line, value) : valueKey(field, value);
    return key ? t(key) : value;
  };
  return (
    <section
      aria-labelledby="history-detail-title"
      className="space-y-4 rounded-lg border border-pos-border bg-pos-card p-4"
    >
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 id="history-detail-title" className="text-base font-semibold text-pos-text">
            {actionText(line.action, t)}
          </h2>
          <p className="text-sm text-pos-muted">{formatDate(line.createdAt, i18n.language)}</p>
        </div>
        <button
          type="button"
          onClick={onClose}
          aria-label={t('history.closeDetail')}
          className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-white/8 text-pos-text hover:bg-white/14"
        >
          <X className="h-5 w-5" aria-hidden="true" />
        </button>
      </div>
      <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
        <dt className="text-pos-muted">
          {t(personLabel(line))}
        </dt>
        <dd className="text-pos-text">{whoText(line, t)}</dd>
        {line.terminalId && (
          <>
            <dt className="text-pos-muted">{t('history.register')}</dt>
            <dd className="text-pos-text">{registerName(line, registers, t)}</dd>
          </>
        )}
        {line.reason && (
          <>
            <dt className="text-pos-muted">{t('history.reason')}</dt>
            <dd className="text-pos-text">{reasonText(line, line.reason, t)}</dd>
          </>
        )}
        {line.note && (
          <>
            <dt className="text-pos-muted">{t('history.note')}</dt>
            <dd className="text-pos-text break-words">{line.note}</dd>
          </>
        )}
        {line.correctsId && (
          <>
            <dt className="text-pos-muted">{t('history.corrects')}</dt>
            <dd className="text-pos-text">{t('history.lineNumber', { id: line.correctsId })}</dd>
          </>
        )}
      </dl>
      {rows.length > 0 && (
        <div className="space-y-2">
          <h3 className="text-sm font-semibold text-pos-text">{t('history.record')}</h3>
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
            {rows.map((row) => (
              <React.Fragment key={row.field}>
                <dt className="text-pos-muted">{t(`history.fields.${row.field}`)}</dt>
                <dd className="text-pos-text break-words">
                  {row.before !== null && row.before !== row.after ? (
                    <>
                      <span className="text-pos-muted line-through">
                        {shown(row.field, row.before)}
                      </span>{' '}
                      <ArrowRight aria-hidden className="pos-directional-icon inline size-4" />{' '}
                    </>
                  ) : null}
                  <span dir="auto">
                    {row.after === null ? t('history.removed') : shown(row.field, row.after)}
                  </span>
                </dd>
              </React.Fragment>
            ))}
          </dl>
        </div>
      )}
    </section>
  );
};

const HistoryView: React.FC = () => {
  const { t } = useTranslation();
  const [filters, setFilters] = useState<HistoryFilters>(defaultHistoryFilters);
  const [selected, setSelected] = useState<HistoryLine | null>(null);
  const [staff, setStaff] = useState<StaffMember[]>([]);
  const [registers, setRegisters] = useState<Map<string, string>>(() => new Map());
  const history = useHistory(filters);
  const locationId = useTerminalContextStore((s) => s.locationId);
  const operatorToken = useEmployeeSessionStore((s) => s.employee?.operatorToken ?? null);
  const seesEveryone = history.scope === 'location' || history.scope === 'business';
  // The staff list needs Use the Register, which a reader with History alone
  // may lack, so people named on the lines read so far fill it in.
  const [seen, setSeen] = useState<StaffMember[]>([]);
  useEffect(() => {
    setSeen((known) => withPeopleFrom(known, history.lines));
  }, [history.lines]);
  useEffect(() => {
    setSeen([]);
  }, [locationId]);
  const people = useMemo(() => withPeopleFrom(staff, seenAsLines(seen)), [staff, seen]);

  useEffect(() => {
    if (!seesEveryone || !locationId) return;
    let cancelled = false;
    // The person filter is a convenience: without the list, History still loads.
    fetchLocationStaff(locationId, operatorToken)
      .then((members) => {
        if (!cancelled) setStaff(members);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [seesEveryone, locationId, operatorToken]);

  useEffect(() => {
    if (!locationId) return;
    let cancelled = false;
    // Register names are a convenience: without them a line shows the register's number.
    fetchLocationTerminalNames(locationId)
      .then((names) => {
        if (!cancelled) setRegisters(names);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [locationId]);

  const update = (patch: Partial<HistoryFilters>) => {
    setSelected(null);
    setFilters((current) => ({ ...current, ...patch }));
  };

  const scopeHint = useMemo(() => {
    if (history.scope === 'own') return t('history.scope.own');
    if (history.scope === 'location') return t('history.scope.location');
    if (history.scope === 'business') return t('history.scope.business');
    return null;
  }, [history.scope, t]);

  return (
    <ScreenLayout title={t('history.title')} subtitle={scopeHint ?? undefined}>
      <div className="space-y-4 p-4 md:p-5">
        <div
          role="group"
          aria-label={t('history.filters')}
          className="flex flex-wrap items-end gap-3"
        >
          <label className="flex flex-col gap-1 text-xs text-pos-muted">
            {t('history.day')}
            <input
              type="date"
              value={filters.day}
              max={defaultHistoryFilters().day}
              onChange={(e) => e.target.value && update({ day: e.target.value })}
              className={fieldClass}
            />
          </label>
          <div
            role="radiogroup"
            aria-label={t('history.register')}
            className="flex gap-1 rounded-lg bg-white/5 p-1"
          >
            {[true, false].map((thisRegister) => (
              <button
                key={String(thisRegister)}
                type="button"
                role="radio"
                aria-checked={filters.thisRegister === thisRegister}
                onClick={() => update({ thisRegister })}
                className={`h-11 rounded-md px-3 text-sm font-medium ${
                  filters.thisRegister === thisRegister
                    ? 'bg-white/14 text-pos-text'
                    : 'text-pos-muted hover:text-pos-text'
                }`}
              >
                {thisRegister ? t('history.thisRegister') : t('history.allRegisters')}
              </button>
            ))}
          </div>
          <label className="flex flex-col gap-1 text-xs text-pos-muted">
            {t('history.kind')}
            <select
              value={filters.group ?? ''}
              onChange={(e) =>
                update({
                  group: (e.target.value || null) as HistoryGroup | null,
                })
              }
              className={fieldClass}
            >
              <option value="">{t('history.allKinds')}</option>
              {HISTORY_GROUPS.map((group) => (
                <option key={group} value={group}>
                  {t(`history.groups.${group}`)}
                </option>
              ))}
            </select>
          </label>
          {seesEveryone && (
            <label className="flex flex-col gap-1 text-xs text-pos-muted">
              {t('history.person')}
              <select
                value={filters.employeeId ?? ''}
                onChange={(e) => update({ employeeId: e.target.value || null })}
                className={fieldClass}
              >
                <option value="">{t('history.everyone')}</option>
                {people.map((member) => (
                  <option key={member.userId} value={member.userId}>
                    {member.name}
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>

        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          <div className={selected ? 'hidden lg:block' : undefined}>
            {!history.hasLocation ? (
              <EmptyState icon={HistoryIcon} title={t('history.noRegister')} />
            ) : history.loading ? (
              <Skeleton rows={8} />
            ) : history.error !== null ? (
              <EmptyState
                icon={HistoryIcon}
                title={t('history.loadFailed')}
                message={history.error || undefined}
                action={
                  <button
                    type="button"
                    onClick={() => void history.reload()}
                    className="h-11 rounded-lg bg-white/10 px-5 font-semibold text-pos-text"
                  >
                    {t('history.retry')}
                  </button>
                }
              />
            ) : history.lines.length === 0 ? (
              <EmptyState icon={HistoryIcon} title={t('history.empty')} />
            ) : (
              <div className="space-y-3">
                <ul className="space-y-2">
                  {history.lines.map((line) => (
                    <li key={line.id}>
                      <LineRow
                        line={line}
                        registers={registers}
                        selected={selected?.id === line.id}
                        onSelect={() => setSelected(line)}
                      />
                    </li>
                  ))}
                </ul>
                {history.loadMoreFailed && (
                  <p role="alert" className="text-sm text-pos-muted">
                    {t('history.loadMoreFailed')}
                  </p>
                )}
                {history.hasMore && (
                  <button
                    type="button"
                    onClick={() => void history.loadMore()}
                    disabled={history.loadingMore}
                    className="h-11 w-full rounded-lg bg-white/8 font-semibold text-pos-text disabled:opacity-50"
                  >
                    {history.loadingMore ? t('history.loading') : t('history.loadMore')}
                  </button>
                )}
              </div>
            )}
          </div>
          <div className={selected ? undefined : 'hidden lg:block'}>
            {selected ? (
              <LineDetail line={selected} registers={registers} onClose={() => setSelected(null)} />
            ) : (
              <EmptyState icon={Pointer} title={t('history.selectLine')} />
            )}
          </div>
        </div>
      </div>
    </ScreenLayout>
  );
};

// History ships dark behind the POS Register flag; nothing is read while it
// is off.
const HistoryScreen: React.FC = () => {
  const enabled = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  return enabled ? <HistoryView /> : <Navigate to="/" replace />;
};

export default HistoryScreen;

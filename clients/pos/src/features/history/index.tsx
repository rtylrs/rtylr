import React, { useEffect, useMemo, useState } from 'react';
import { Navigate } from 'react-router-dom';
import { History as HistoryIcon, Pointer, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import ScreenLayout from '../../layouts/ScreenLayout';
import EmptyState from '../../shared/components/EmptyState';
import Skeleton from '../../shared/components/Skeleton';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { formatDate, formatTime } from '../../shared/utils/format';
import {
  HISTORY_GROUPS,
  fetchLocationStaff,
  type HistoryGroup,
  type HistoryLine,
  type StaffMember,
} from './historyApi';
import { recordRows, valueKey, type RecordField } from './historyRecord';
import { defaultHistoryFilters, useHistory, type HistoryFilters } from './useHistory';

const fieldClass =
  'h-11 min-w-0 rounded-lg border border-pos-border bg-white/8 px-3 text-base text-pos-text outline-none focus:border-white/25';

function actionKey(action: string): string {
  return `history.actions.${action.replace(/\./g, '_')}`;
}

const LineDetail: React.FC<{ line: HistoryLine; onClose: () => void }> = ({ line, onClose }) => {
  const { t, i18n } = useTranslation();
  const rows = recordRows(line);
  const shown = (field: RecordField, value: string): string => {
    const key = valueKey(field, value);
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
            {t(actionKey(line.action), { defaultValue: line.action })}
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
        <dt className="text-pos-muted">{t('history.who')}</dt>
        <dd className="text-pos-text">
          {line.employeeName ?? t('history.unknownPerson', { id: line.employeeId })}
        </dd>
        {line.terminalId && (
          <>
            <dt className="text-pos-muted">{t('history.register')}</dt>
            <dd className="text-pos-text">
              {t('history.registerNumber', { id: line.terminalId })}
            </dd>
          </>
        )}
        {line.reason && (
          <>
            <dt className="text-pos-muted">{t('history.reason')}</dt>
            <dd className="text-pos-text">{line.reason}</dd>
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
                      <span aria-hidden="true" className="pos-directional-icon inline-block">
                        →
                      </span>{' '}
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
  const { t, i18n } = useTranslation();
  const [filters, setFilters] = useState<HistoryFilters>(defaultHistoryFilters);
  const [selected, setSelected] = useState<HistoryLine | null>(null);
  const [staff, setStaff] = useState<StaffMember[]>([]);
  const history = useHistory(filters);
  const locationId = useTerminalContextStore((s) => s.locationId);
  const operatorToken = useEmployeeSessionStore((s) => s.employee?.operatorToken ?? null);
  const seesEveryone = history.scope === 'location' || history.scope === 'business';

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
                {staff.map((member) => (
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
                      <button
                        type="button"
                        onClick={() => setSelected(line)}
                        aria-current={selected?.id === line.id ? 'true' : undefined}
                        className={`w-full min-h-11 rounded-lg border p-3 text-start transition ${
                          selected?.id === line.id
                            ? 'border-white/30 bg-white/10'
                            : 'border-pos-border bg-pos-card hover:border-white/20'
                        }`}
                      >
                        <span className="flex items-baseline justify-between gap-3">
                          <span className="text-sm font-semibold text-pos-text">
                            {t(actionKey(line.action), {
                              defaultValue: line.action,
                            })}
                          </span>
                          <time
                            dateTime={line.createdAt}
                            className="shrink-0 text-xs text-pos-muted"
                          >
                            {formatTime(line.createdAt, i18n.language)}
                          </time>
                        </span>
                        <span className="mt-1 block text-xs text-pos-muted">
                          {line.employeeName ?? t('history.unknownPerson', { id: line.employeeId })}
                          {line.reason ? ` · ${line.reason}` : ''}
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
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
              <LineDetail line={selected} onClose={() => setSelected(null)} />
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

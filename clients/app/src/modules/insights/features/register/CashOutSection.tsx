import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { Banknote, ChevronLeft, ChevronRight, Info } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { EmptyState } from '@voxire/ui';
import {
  useRegisterCashOut,
  type CashOutGroupBy,
  type CashOutGroupItem,
} from '../../shared/hooks/queries/useInsightsRegister';
import {
  formatExactCurrencyAmount,
  formatUnknownRegisterType,
  type ExactCurrencyAmount,
} from '../../shared/utils/exactMoney';
import { formatNumber } from '../../shared/lib/format';
import { refreshEmptyStateAction } from '../../shared/lib/refreshAction';
import { SkeletonRow } from '../../shared/components/Skeleton';
import ErrorState from '../../shared/components/ErrorState';

const GROUP_OPTIONS: readonly CashOutGroupBy[] = ['type', 'category', 'supplier', 'location'];

const KNOWN_TYPE_KEYS: Readonly<Record<string, string>> = {
  cash_out: 'insights.register.cashOut.types.cash_out',
  expense: 'insights.register.cashOut.types.expense',
  supplier_payment: 'insights.register.cashOut.types.supplier_payment',
  bill_payment: 'insights.register.cashOut.types.bill_payment',
  staff_tip: 'insights.register.cashOut.types.staff_tip',
  staff_advance: 'insights.register.cashOut.types.staff_advance',
  owner_draw: 'insights.register.cashOut.types.owner_draw',
};

interface CashOutSectionProps {
  from: string;
  to: string;
  locationId?: string;
  dateRangeValid: boolean;
  onServerContextResolved?: (resolved: { from: string; to: string; timezone: string }) => void;
}

function CurrencyAmountList({
  items,
  language,
  emphasis = 'primary',
}: {
  items: ExactCurrencyAmount[];
  language: string;
  emphasis?: 'primary' | 'secondary';
}): React.JSX.Element {
  return (
    <div className="flex flex-wrap gap-2">
      {items.map((item) => (
        <span
          key={item.currency}
          dir="ltr"
          className={
            emphasis === 'primary'
              ? 'inline-flex items-center rounded-lg px-2.5 py-1 text-sm font-semibold tabular-nums'
              : 'inline-flex items-center rounded-md px-2 py-0.5 text-xs font-medium tabular-nums'
          }
          style={
            emphasis === 'primary'
              ? {
                  background: 'var(--hub-hover)',
                  color: 'var(--hub-text)',
                  border: '1px solid var(--hub-border)',
                }
              : {
                  background: 'var(--hub-card)',
                  color: 'var(--hub-text-muted)',
                  border: '1px solid var(--hub-border)',
                }
          }
        >
          {formatExactCurrencyAmount(item.amount, item.currency, item.minorUnits, language)}
        </span>
      ))}
    </div>
  );
}

const CashOutSection: React.FC<CashOutSectionProps> = ({
  from,
  to,
  locationId,
  dateRangeValid,
  onServerContextResolved,
}) => {
  const { t, i18n } = useTranslation();
  const [groupBy, setGroupBy] = useState<CashOutGroupBy>('type');
  const filterKey = `${from}|${to}|${locationId ?? ''}|${groupBy}`;
  const [pageState, setPageState] = useState({ key: filterKey, page: 1 });
  if (pageState.key !== filterKey) {
    setPageState({ key: filterKey, page: 1 });
  }
  const page = pageState.key === filterKey ? pageState.page : 1;

  const { data, isLoading, isError, refetch } = useRegisterCashOut(
    { from, to, locationId, groupBy, page, limit: 20 },
    dateRangeValid
  );

  React.useEffect(() => {
    if (data?.timezone && onServerContextResolved) {
      onServerContextResolved({ from: data.from, to: data.to, timezone: data.timezone });
    }
  }, [data?.from, data?.to, data?.timezone, onServerContextResolved]);

  const resolveGroupLabel = (group: CashOutGroupItem): string => {
    if (groupBy === 'type') {
      if (group.isUnassigned || !group.key) {
        return t('insights.register.cashOut.unassigned.type');
      }
      const knownKey = KNOWN_TYPE_KEYS[group.key];
      if (knownKey) {
        return t(knownKey);
      }
      return formatUnknownRegisterType(group.key) || t('insights.register.cashOut.unassigned.type');
    }
    if (group.isUnassigned || !group.label) {
      if (groupBy === 'category') return t('insights.register.cashOut.unassigned.category');
      if (groupBy === 'supplier') return t('insights.register.cashOut.unassigned.supplier');
      return t('insights.register.cashOut.unassigned.location');
    }
    return group.label;
  };

  const lang = i18n.language || 'en';
  const totals = data?.totals ?? [];
  const baseTotals = data?.baseTotals ?? [];
  const missingBaseCount = data?.missingBaseAmountCount ?? 0;
  const groups = data?.groups ?? [];
  const pagination = data?.pagination;

  return (
    <section
      aria-labelledby="register-cash-out-heading"
      className="rounded-xl p-4 sm:p-5 space-y-4"
      style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
    >
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div>
          <GuideBeside guide="insights.register.cash" className="gap-4 pe-5 min-h-11">
            <h2
              id="register-cash-out-heading"
              className="text-base font-semibold"
              style={{ color: 'var(--hub-text)' }}
            >
              {t('insights.register.cashOut.title')}
            </h2>
          </GuideBeside>
          <p className="text-xs mt-0.5" style={{ color: 'var(--hub-text-muted)' }}>
            {t('insights.register.cashOut.subtitle')}
          </p>
        </div>
        {dateRangeValid && !isLoading && !isError && data && (
          <span
            className="text-xs font-medium self-start sm:self-auto rounded-full px-2.5 py-1"
            style={{ background: 'var(--hub-hover)', color: 'var(--hub-text-muted)' }}
          >
            {t('insights.register.cashOut.entriesCount', {
              count: data.entryCount,
              formatted: formatNumber(data.entryCount),
            })}
          </span>
        )}
      </div>

      {/* Group-by tabs (minimum 44px touch targets) */}
      <div
        role="tablist"
        aria-label={t('insights.register.cashOut.groupByLabel')}
        className="grid grid-cols-2 sm:inline-flex gap-1.5 rounded-lg p-1"
        style={{ background: 'var(--hub-hover)', border: '1px solid var(--hub-border)' }}
      >
        {GROUP_OPTIONS.map((option) => {
          const active = groupBy === option;
          return (
            <button
              key={option}
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => setGroupBy(option)}
              className="min-h-[44px] px-3 py-2 rounded-md text-xs sm:text-sm font-medium transition-colors"
              style={
                active
                  ? {
                      background: 'var(--hub-card)',
                      color: 'var(--hub-text)',
                      border: '1px solid var(--hub-border)',
                    }
                  : {
                      background: 'transparent',
                      color: 'var(--hub-text-muted)',
                      border: '1px solid transparent',
                    }
              }
            >
              {t(`insights.register.cashOut.groupBy.${option}`)}
            </button>
          );
        })}
      </div>

      {!dateRangeValid ? (
        <div
          className="rounded-lg px-4 py-6 text-center text-xs"
          style={{
            background: 'var(--hub-bg)',
            color: 'var(--hub-text-muted)',
            border: '1px solid var(--hub-border)',
          }}
        >
          {t('insights.register.filters.invalidRangePrompt')}
        </div>
      ) : isError ? (
        <ErrorState
          message={t('insights.register.errors.cashOut')}
          onRetry={() => void refetch()}
        />
      ) : isLoading ? (
        <div className="space-y-2" aria-busy="true">
          {Array.from({ length: 5 }).map((_, i) => (
            <SkeletonRow key={i} cols={3} />
          ))}
        </div>
      ) : !data || data.entryCount === 0 ? (
        <EmptyState
          icon={Banknote}
          title={t('insights.register.cashOut.empty.title')}
          description={t('insights.register.cashOut.empty.description')}
          action={refreshEmptyStateAction(t('common.refresh'), () => refetch())}
          size="compact"
        />
      ) : (
        <div className="space-y-4">
          {/* Summary cards: totals per currency + stored base currency total */}
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            <div
              className="rounded-lg p-3.5 space-y-2"
              style={{ background: 'var(--hub-bg)', border: '1px solid var(--hub-border)' }}
            >
              <p className="text-xs font-medium" style={{ color: 'var(--hub-text-muted)' }}>
                {t('insights.register.cashOut.totalsByCurrency')}
              </p>
              <CurrencyAmountList items={totals} language={lang} emphasis="primary" />
            </div>

            <div
              className="rounded-lg p-3.5 space-y-2"
              style={{ background: 'var(--hub-bg)', border: '1px solid var(--hub-border)' }}
            >
              <p className="text-xs font-medium" style={{ color: 'var(--hub-text-muted)' }}>
                {t('insights.register.cashOut.baseTotalTitle')}
              </p>
              {baseTotals.length > 0 ? (
                <CurrencyAmountList items={baseTotals} language={lang} emphasis="primary" />
              ) : (
                <p className="text-xs" style={{ color: 'var(--hub-text-dim)' }}>
                  {t('insights.register.cashOut.noBaseAmounts')}
                </p>
              )}
              {missingBaseCount > 0 && (
                <p
                  className="flex items-start gap-1.5 text-xs"
                  style={{ color: 'var(--hub-text-muted)' }}
                >
                  <Info size={14} className="shrink-0 mt-0.5" aria-hidden="true" />
                  <span>
                    {t('insights.register.cashOut.missingBaseAmountNote', {
                      count: missingBaseCount,
                      formatted: formatNumber(missingBaseCount),
                    })}
                  </span>
                </p>
              )}
            </div>
          </div>

          {/* Paginated group breakdown */}
          <div className="space-y-2">
            {groups.map((group) => (
              <div
                key={`${groupBy}-${group.key}`}
                className="rounded-lg px-3.5 py-3 flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between"
                style={{ background: 'var(--hub-hover)', border: '1px solid var(--hub-border)' }}
              >
                <div className="min-w-0">
                  <p
                    className="text-sm font-medium break-words"
                    style={{
                      color: group.isUnassigned ? 'var(--hub-text-muted)' : 'var(--hub-text)',
                    }}
                  >
                    {resolveGroupLabel(group)}
                  </p>
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-1 mt-0.5 text-xs">
                    <span style={{ color: 'var(--hub-text-dim)' }}>
                      {t('insights.register.cashOut.entriesCount', {
                        count: group.entryCount,
                        formatted: formatNumber(group.entryCount),
                      })}
                    </span>
                    {group.missingBaseAmountCount > 0 && (
                      <span style={{ color: 'var(--hub-text-dim)' }}>
                        {t('insights.register.cashOut.groupMissingBase', {
                          count: group.missingBaseAmountCount,
                          formatted: formatNumber(group.missingBaseAmountCount),
                        })}
                      </span>
                    )}
                  </div>
                </div>

                <div className="flex flex-col items-start sm:items-end gap-1.5">
                  <CurrencyAmountList items={group.totals} language={lang} emphasis="primary" />
                  {group.baseTotals.length > 0 &&
                    (group.totals.length > 1 ||
                      group.totals[0]?.currency !== group.baseTotals[0]?.currency) && (
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-[11px]" style={{ color: 'var(--hub-text-dim)' }}>
                          {t('insights.register.cashOut.baseShort')}
                        </span>
                        <CurrencyAmountList
                          items={group.baseTotals}
                          language={lang}
                          emphasis="secondary"
                        />
                      </div>
                    )}
                </div>
              </div>
            ))}
          </div>

          {/* Pagination controls */}
          {pagination && pagination.totalPages > 1 && (
            <nav
              aria-label={t('insights.register.pagination.label')}
              className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t"
              style={{ borderColor: 'var(--hub-border)' }}
            >
              <span className="text-xs" style={{ color: 'var(--hub-text-muted)' }}>
                {t('insights.register.pagination.summary', {
                  page: formatNumber(pagination.page),
                  totalPages: formatNumber(pagination.totalPages),
                  total: formatNumber(pagination.total),
                })}
              </span>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={!pagination.hasPrev}
                  onClick={() => setPageState({ key: filterKey, page: Math.max(1, page - 1) })}
                  className="inline-flex items-center justify-center gap-1 min-h-[44px] min-w-[44px] px-3 rounded-lg text-xs font-medium disabled:opacity-40"
                  style={{
                    background: 'var(--hub-hover)',
                    color: 'var(--hub-text)',
                    border: '1px solid var(--hub-border)',
                  }}
                >
                  <ChevronLeft size={16} aria-hidden="true" className="rtl:rotate-180" />
                  <span>{t('insights.register.pagination.previous')}</span>
                </button>
                <button
                  type="button"
                  disabled={!pagination.hasNext}
                  onClick={() => setPageState({ key: filterKey, page: page + 1 })}
                  className="inline-flex items-center justify-center gap-1 min-h-[44px] min-w-[44px] px-3 rounded-lg text-xs font-medium disabled:opacity-40"
                  style={{
                    background: 'var(--hub-hover)',
                    color: 'var(--hub-text)',
                    border: '1px solid var(--hub-border)',
                  }}
                >
                  <span>{t('insights.register.pagination.next')}</span>
                  <ChevronRight size={16} aria-hidden="true" className="rtl:rotate-180" />
                </button>
              </div>
            </nav>
          )}
        </div>
      )}
    </section>
  );
};

export default CashOutSection;

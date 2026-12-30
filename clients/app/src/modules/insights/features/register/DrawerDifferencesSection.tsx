import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { ChevronLeft, ChevronRight, Info, Scale } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { EmptyState } from '@voxire/ui';
import {
  useRegisterDrawerDifferences,
  type DrawerCurrencyDifferenceItem,
} from '../../shared/hooks/queries/useInsightsRegister';
import { formatExactCurrencyAmount } from '../../shared/utils/exactMoney';
import { formatNumber } from '../../shared/lib/format';
import { refreshEmptyStateAction } from '../../shared/lib/refreshAction';
import { SkeletonRow } from '../../shared/components/Skeleton';
import ErrorState from '../../shared/components/ErrorState';

interface DrawerDifferencesSectionProps {
  from: string;
  to: string;
  locationId?: string;
  dateRangeValid: boolean;
  onServerContextResolved?: (resolved: { from: string; to: string; timezone: string }) => void;
}

function isZeroAmount(raw: string): boolean {
  const digits = raw.replace(/[^0-9]/g, '');
  return digits.length === 0 || /^0+$/.test(digits);
}

function netToneColor(raw: string): string {
  if (isZeroAmount(raw)) return 'var(--hub-text)';
  return raw.trim().startsWith('-') ? 'var(--delta-down)' : 'var(--delta-up)';
}

function formatSignedCurrencyAmount(
  amount: string,
  currency: string,
  minorUnits: number,
  language: string,
  sign?: '+' | '-'
): string {
  if (isZeroAmount(amount)) {
    return formatExactCurrencyAmount('0', currency, minorUnits, language);
  }
  const trimmed = amount.trim();
  const resolvedSign = sign ?? (trimmed.startsWith('-') ? '-' : '+');
  const unsigned = trimmed.replace(/^[-+]/, '');
  return `${resolvedSign}${formatExactCurrencyAmount(unsigned, currency, minorUnits, language)}`;
}

function CurrencyDifferenceCard({
  item,
  language,
  compact = false,
}: {
  item: DrawerCurrencyDifferenceItem;
  language: string;
  compact?: boolean;
}): React.JSX.Element {
  const { t } = useTranslation();
  const overZero = isZeroAmount(item.overAmount);
  const shortZero = isZeroAmount(item.shortAmount);

  return (
    <div
      className={compact ? 'rounded-lg p-3 space-y-2' : 'rounded-lg p-3.5 space-y-2.5'}
      style={{ background: 'var(--hub-bg)', border: '1px solid var(--hub-border)' }}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-semibold tracking-wide" style={{ color: 'var(--hub-text)' }}>
          {item.currency}
        </span>
        <span className="text-[11px]" style={{ color: 'var(--hub-text-dim)' }}>
          {t('insights.register.drawerDifferences.closeCounts', {
            over: formatNumber(item.overCount),
            short: formatNumber(item.shortCount),
            exact: formatNumber(item.exactCount),
          })}
        </span>
      </div>

      <div className="grid grid-cols-1 sm:grid-cols-3 gap-1.5 sm:gap-2">
        <div className="flex items-center justify-between gap-2 sm:block">
          <p className="text-[11px]" style={{ color: 'var(--hub-text-muted)' }}>
            {t('insights.register.drawerDifferences.over')}
          </p>
          <p
            className="text-xs sm:text-sm font-semibold tabular-nums whitespace-nowrap sm:mt-0.5 text-end sm:text-start"
            style={{ color: overZero ? 'var(--hub-text-muted)' : 'var(--delta-up)' }}
          >
            <span dir="ltr" className="inline-block">
              {formatSignedCurrencyAmount(
                item.overAmount,
                item.currency,
                item.minorUnits,
                language,
                '+'
              )}
            </span>
          </p>
        </div>

        <div className="flex items-center justify-between gap-2 sm:block">
          <p className="text-[11px]" style={{ color: 'var(--hub-text-muted)' }}>
            {t('insights.register.drawerDifferences.short')}
          </p>
          <p
            className="text-xs sm:text-sm font-semibold tabular-nums whitespace-nowrap sm:mt-0.5 text-end sm:text-start"
            style={{ color: shortZero ? 'var(--hub-text-muted)' : 'var(--delta-down)' }}
          >
            <span dir="ltr" className="inline-block">
              {formatSignedCurrencyAmount(
                item.shortAmount,
                item.currency,
                item.minorUnits,
                language,
                '-'
              )}
            </span>
          </p>
        </div>

        <div className="flex items-center justify-between gap-2 sm:block">
          <p className="text-[11px]" style={{ color: 'var(--hub-text-muted)' }}>
            {t('insights.register.drawerDifferences.net')}
          </p>
          <p
            className="text-xs sm:text-sm font-semibold tabular-nums whitespace-nowrap sm:mt-0.5 text-end sm:text-start"
            style={{ color: netToneColor(item.netAmount) }}
          >
            <span dir="ltr" className="inline-block">
              {formatSignedCurrencyAmount(item.netAmount, item.currency, item.minorUnits, language)}
            </span>
          </p>
        </div>
      </div>
    </div>
  );
}

const DrawerDifferencesSection: React.FC<DrawerDifferencesSectionProps> = ({
  from,
  to,
  locationId,
  dateRangeValid,
  onServerContextResolved,
}) => {
  const { t, i18n } = useTranslation();
  const filterKey = `${from}|${to}|${locationId ?? ''}`;
  const [pageState, setPageState] = useState({ key: filterKey, page: 1 });
  if (pageState.key !== filterKey) {
    setPageState({ key: filterKey, page: 1 });
  }
  const page = pageState.key === filterKey ? pageState.page : 1;

  const { data, isLoading, isError, refetch } = useRegisterDrawerDifferences(
    { from, to, locationId, page, limit: 20 },
    dateRangeValid
  );

  React.useEffect(() => {
    if (data?.timezone && onServerContextResolved) {
      onServerContextResolved({ from: data.from, to: data.to, timezone: data.timezone });
    }
  }, [data?.from, data?.to, data?.timezone, onServerContextResolved]);

  const lang = i18n.language || 'en';
  const totals = data?.totals ?? [];
  const cashiers = data?.cashiers ?? [];
  const pagination = data?.pagination;
  const openExcluded = data?.openSessionsExcluded ?? 0;
  const uncountedExcluded = data?.uncountedSessionsExcluded ?? 0;
  const uncountedCurrenciesExcluded = data?.uncountedCurrencyCountsExcluded ?? 0;
  const hasExclusions =
    openExcluded > 0 || uncountedExcluded > 0 || uncountedCurrenciesExcluded > 0;

  return (
    <section
      aria-labelledby="register-drawer-diff-heading"
      className="rounded-xl p-4 sm:p-5 space-y-4"
      style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
    >
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div>
          <GuideBeside guide="insights.register.drawer" className="gap-4 pe-5 min-h-11">
            <h2
              id="register-drawer-diff-heading"
              className="text-base font-semibold"
              style={{ color: 'var(--hub-text)' }}
            >
              {t('insights.register.drawerDifferences.title')}
            </h2>
          </GuideBeside>
          <p className="text-xs mt-0.5" style={{ color: 'var(--hub-text-muted)' }}>
            {t('insights.register.drawerDifferences.subtitle')}
          </p>
        </div>
        {dateRangeValid && !isLoading && !isError && data && (
          <span
            className="text-xs font-medium self-start sm:self-auto rounded-full px-2.5 py-1"
            style={{ background: 'var(--hub-hover)', color: 'var(--hub-text-muted)' }}
          >
            {t('insights.register.drawerDifferences.countedSessions', {
              count: data.countedSessionsCount,
              formatted: formatNumber(data.countedSessionsCount),
            })}
          </span>
        )}
      </div>

      {dateRangeValid && !isLoading && !isError && hasExclusions && (
        <div
          className="rounded-lg px-3.5 py-2.5 flex items-start gap-2 text-xs"
          style={{
            background: 'var(--hub-hover)',
            color: 'var(--hub-text-muted)',
            border: '1px solid var(--hub-border)',
          }}
        >
          <Info size={14} className="shrink-0 mt-0.5" aria-hidden="true" />
          <div className="space-y-0.5">
            {openExcluded > 0 && (
              <p>
                {t('insights.register.drawerDifferences.excludedOpen', {
                  count: openExcluded,
                  formatted: formatNumber(openExcluded),
                })}
              </p>
            )}
            {uncountedExcluded > 0 && (
              <p>
                {t('insights.register.drawerDifferences.excludedUncounted', {
                  count: uncountedExcluded,
                  formatted: formatNumber(uncountedExcluded),
                })}
              </p>
            )}
            {uncountedCurrenciesExcluded > 0 && (
              <p>
                {t('insights.register.drawerDifferences.excludedUncountedCurrencies', {
                  count: uncountedCurrenciesExcluded,
                  formatted: formatNumber(uncountedCurrenciesExcluded),
                })}
              </p>
            )}
          </div>
        </div>
      )}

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
          message={t('insights.register.errors.drawerDifferences')}
          onRetry={() => void refetch()}
        />
      ) : isLoading ? (
        <div className="space-y-2" aria-busy="true">
          {Array.from({ length: 4 }).map((_, i) => (
            <SkeletonRow key={i} cols={3} />
          ))}
        </div>
      ) : !data || data.countedSessionsCount === 0 ? (
        <EmptyState
          icon={Scale}
          title={t('insights.register.drawerDifferences.empty.title')}
          description={t('insights.register.drawerDifferences.empty.description')}
          action={refreshEmptyStateAction(t('common.refresh'), () => refetch())}
          size="compact"
        />
      ) : (
        <div className="space-y-4">
          {/* Overall totals per currency */}
          <div className="space-y-2">
            <p className="text-xs font-medium" style={{ color: 'var(--hub-text-muted)' }}>
              {t('insights.register.drawerDifferences.overallTotals')}
            </p>
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
              {totals.map((item) => (
                <CurrencyDifferenceCard key={item.currency} item={item} language={lang} />
              ))}
            </div>
          </div>

          {/* Paginated cashier breakdown */}
          <div className="space-y-2.5">
            <p className="text-xs font-medium" style={{ color: 'var(--hub-text-muted)' }}>
              {t('insights.register.drawerDifferences.byCashier')}
            </p>
            {cashiers.map((cashier) => (
              <div
                key={cashier.cashierKey}
                className="rounded-lg p-3.5 space-y-3"
                style={{ background: 'var(--hub-hover)', border: '1px solid var(--hub-border)' }}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <p
                    className="text-sm font-medium break-words"
                    style={{
                      color: cashier.isUnassigned ? 'var(--hub-text-muted)' : 'var(--hub-text)',
                    }}
                  >
                    {cashier.isUnassigned || !cashier.cashierName
                      ? t('insights.register.drawerDifferences.unknownCashier')
                      : cashier.cashierName}
                  </p>
                  <span className="text-xs" style={{ color: 'var(--hub-text-dim)' }}>
                    {t('insights.register.drawerDifferences.sessionsCount', {
                      count: cashier.sessionCount,
                      formatted: formatNumber(cashier.sessionCount),
                    })}
                  </span>
                </div>

                <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
                  {cashier.currencies.map((cur) => (
                    <CurrencyDifferenceCard
                      key={`${cashier.cashierKey}-${cur.currency}`}
                      item={cur}
                      language={lang}
                      compact
                    />
                  ))}
                </div>
              </div>
            ))}
          </div>

          {pagination && pagination.totalPages > 1 && (
            <nav
              aria-label={t('insights.register.drawerDifferences.paginationLabel')}
              className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t"
              style={{ borderColor: 'var(--hub-border)' }}
            >
              <span className="text-xs" style={{ color: 'var(--hub-text-muted)' }}>
                {t('insights.register.drawerDifferences.paginationSummary', {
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

export default DrawerDifferencesSection;

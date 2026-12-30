import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { ChevronLeft, ChevronRight, Info, Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { EmptyState } from '@voxire/ui';
import {
  useRegisterWasteCost,
  type WasteCostGroupBy,
  type WasteCostGroupItem,
} from '../../shared/hooks/queries/useInsightsRegister';
import { formatExactCurrencyAmount } from '../../shared/utils/exactMoney';
import { formatNumber } from '../../shared/lib/format';
import { refreshEmptyStateAction } from '../../shared/lib/refreshAction';
import { SkeletonRow } from '../../shared/components/Skeleton';
import ErrorState from '../../shared/components/ErrorState';

interface WasteCostSectionProps {
  from: string;
  to: string;
  locationId?: string;
  dateRangeValid: boolean;
  onServerContextResolved?: (resolved: { from: string; to: string; timezone: string }) => void;
}

const GROUP_OPTIONS: readonly WasteCostGroupBy[] = ['product', 'location'];

function resolveGroupLabel(
  group: WasteCostGroupItem,
  groupBy: WasteCostGroupBy,
  t: (key: string) => string
): string {
  if (group.isUnassigned || !group.label) {
    return groupBy === 'location'
      ? t('insights.register.wasteCost.unassigned.location')
      : t('insights.register.wasteCost.unassigned.product');
  }
  return group.label;
}

const WasteCostSection: React.FC<WasteCostSectionProps> = ({
  from,
  to,
  locationId,
  dateRangeValid,
  onServerContextResolved,
}) => {
  const { t, i18n } = useTranslation();
  const [groupBy, setGroupBy] = useState<WasteCostGroupBy>('product');
  const filterKey = `${from}|${to}|${locationId ?? ''}|${groupBy}`;
  const [pageState, setPageState] = useState({ key: filterKey, page: 1 });
  if (pageState.key !== filterKey) {
    setPageState({ key: filterKey, page: 1 });
  }
  const page = pageState.key === filterKey ? pageState.page : 1;

  const { data, isLoading, isError, refetch } = useRegisterWasteCost(
    { from, to, locationId, groupBy, page, limit: 20 },
    dateRangeValid
  );

  React.useEffect(() => {
    if (data?.timezone && onServerContextResolved) {
      onServerContextResolved({ from: data.from, to: data.to, timezone: data.timezone });
    }
  }, [data?.from, data?.to, data?.timezone, onServerContextResolved]);

  const lang = i18n.language || 'en';
  const totals = data?.totals ?? [];
  const groups = data?.groups ?? [];
  const pagination = data?.pagination;
  const costLayerCount = data?.costLayerEntryCount ?? 0;
  const fallbackProductCostCount = data?.fallbackProductCostEntryCount ?? 0;
  const missingCostCount = data?.missingCostEntryCount ?? 0;
  const showValuationNote =
    Boolean(data?.isEstimated) ||
    costLayerCount > 0 ||
    fallbackProductCostCount > 0 ||
    missingCostCount > 0;

  return (
    <section
      aria-labelledby="register-waste-cost-heading"
      className="rounded-xl p-4 sm:p-5 space-y-4"
      style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
    >
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div>
          <div className="flex flex-wrap items-center gap-2">
            <GuideBeside guide="insights.register.waste" className="gap-4 pe-5 min-h-11">
              <h2
                id="register-waste-cost-heading"
                className="text-base font-semibold"
                style={{ color: 'var(--hub-text)' }}
              >
                {t('insights.register.wasteCost.title')}
              </h2>
            </GuideBeside>
            {dateRangeValid && !isLoading && !isError && data && data.isEstimated && (
              <span
                className="text-[11px] font-medium rounded-full px-2 py-0.5"
                style={{
                  background: 'var(--hub-hover)',
                  color: 'var(--hub-text-muted)',
                  border: '1px solid var(--hub-border)',
                }}
              >
                {t('insights.register.wasteCost.estimatedBadge')}
              </span>
            )}
          </div>
          <p className="text-xs mt-0.5" style={{ color: 'var(--hub-text-muted)' }}>
            {t('insights.register.wasteCost.subtitle')}
          </p>
        </div>

        {dateRangeValid && !isLoading && !isError && data && (
          <span
            className="text-xs font-medium self-start sm:self-auto rounded-full px-2.5 py-1"
            style={{ background: 'var(--hub-hover)', color: 'var(--hub-text-muted)' }}
          >
            {t('insights.register.wasteCost.entriesCount', {
              count: data.entryCount,
              formatted: formatNumber(data.entryCount),
            })}
          </span>
        )}
      </div>

      {/* Grouping tabs: 44px touch targets */}
      <div
        role="tablist"
        aria-label={t('insights.register.wasteCost.groupByLabel')}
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
              className="min-h-[44px] px-3.5 rounded-md text-xs font-medium transition-colors"
              style={{
                background: active ? 'var(--hub-card)' : 'transparent',
                color: active ? 'var(--hub-text)' : 'var(--hub-text-muted)',
                boxShadow: active ? '0 1px 2px rgba(0, 0, 0, 0.08)' : undefined,
              }}
            >
              {t(`insights.register.wasteCost.groupBy.${option}`)}
            </button>
          );
        })}
      </div>

      {dateRangeValid &&
        !isLoading &&
        !isError &&
        data &&
        data.entryCount > 0 &&
        showValuationNote && (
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
              {data.isEstimated && <p>{t('insights.register.wasteCost.estimateNotice')}</p>}
              {costLayerCount > 0 && (
                <p>
                  {t('insights.register.wasteCost.costLayerCount', {
                    count: costLayerCount,
                    formatted: formatNumber(costLayerCount),
                  })}
                </p>
              )}
              {fallbackProductCostCount > 0 && (
                <p>
                  {t('insights.register.wasteCost.fallbackProductCostCount', {
                    count: fallbackProductCostCount,
                    formatted: formatNumber(fallbackProductCostCount),
                  })}
                </p>
              )}
              {missingCostCount > 0 && (
                <p>
                  {t('insights.register.wasteCost.missingCostNote', {
                    count: missingCostCount,
                    formatted: formatNumber(missingCostCount),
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
          message={t('insights.register.errors.wasteCost')}
          onRetry={() => void refetch()}
        />
      ) : isLoading ? (
        <div className="space-y-2" aria-busy="true">
          {Array.from({ length: 4 }).map((_, i) => (
            <SkeletonRow key={i} cols={3} />
          ))}
        </div>
      ) : !data || data.entryCount === 0 ? (
        <EmptyState
          icon={Trash2}
          title={t('insights.register.wasteCost.empty.title')}
          description={t('insights.register.wasteCost.empty.description')}
          action={refreshEmptyStateAction(t('common.refresh'), () => refetch())}
          size="compact"
        />
      ) : (
        <div className="space-y-4">
          {/* Overall estimated totals per currency (never mixing currencies) */}
          <div
            className="rounded-lg p-3.5 space-y-2"
            style={{ background: 'var(--hub-bg)', border: '1px solid var(--hub-border)' }}
          >
            <p className="text-xs font-medium" style={{ color: 'var(--hub-text-muted)' }}>
              {t('insights.register.wasteCost.totalsByCurrency')}
            </p>
            {totals.length === 0 ? (
              <p className="text-xs" style={{ color: 'var(--hub-text-dim)' }}>
                {t('insights.register.wasteCost.noCostedEntries')}
              </p>
            ) : (
              <div className="flex flex-wrap gap-2">
                {totals.map((item) => (
                  <span
                    key={item.currency}
                    className="inline-flex items-center rounded-lg px-2.5 py-1.5 text-sm font-semibold tabular-nums"
                    style={{ background: 'var(--hub-hover)', color: 'var(--hub-text)' }}
                  >
                    <span dir="ltr" className="inline-block">
                      {formatExactCurrencyAmount(item.amount, item.currency, item.minorUnits, lang)}
                    </span>
                  </span>
                ))}
              </div>
            )}
          </div>

          {/* Grouped waste breakdown */}
          <div className="space-y-2">
            {groups.map((group) => {
              const label = resolveGroupLabel(group, groupBy, t);
              const qtyDisplay =
                groupBy === 'product' && group.quantity
                  ? group.unit
                    ? `${group.quantity} ${group.unit}`
                    : group.quantity
                  : undefined;

              return (
                <div
                  key={group.key}
                  className="rounded-lg p-3.5 flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between"
                  style={{ background: 'var(--hub-hover)', border: '1px solid var(--hub-border)' }}
                >
                  <div className="min-w-0">
                    <p
                      className="text-sm font-medium break-words"
                      style={{
                        color: group.isUnassigned ? 'var(--hub-text-muted)' : 'var(--hub-text)',
                      }}
                    >
                      {label}
                    </p>
                    <div
                      className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-xs mt-0.5"
                      style={{ color: 'var(--hub-text-dim)' }}
                    >
                      {qtyDisplay && (
                        <span dir="ltr" className="inline-block font-medium">
                          {qtyDisplay}
                        </span>
                      )}
                      <span>
                        {t('insights.register.wasteCost.entriesCount', {
                          count: group.entryCount,
                          formatted: formatNumber(group.entryCount),
                        })}
                      </span>
                      {group.missingCostEntryCount > 0 && (
                        <span>
                          {t('insights.register.wasteCost.groupMissingCost', {
                            count: group.missingCostEntryCount,
                            formatted: formatNumber(group.missingCostEntryCount),
                          })}
                        </span>
                      )}
                    </div>
                  </div>

                  <div className="flex flex-wrap items-center gap-1.5 sm:justify-end">
                    {group.totals.length === 0 ? (
                      <span
                        className="text-xs rounded-md px-2 py-1"
                        style={{
                          background: 'var(--hub-card)',
                          color: 'var(--hub-text-muted)',
                          border: '1px solid var(--hub-border)',
                        }}
                      >
                        {t('insights.register.wasteCost.noCostSet')}
                      </span>
                    ) : (
                      group.totals.map((item) => (
                        <span
                          key={item.currency}
                          className="inline-flex items-center rounded-md px-2 py-1 text-xs font-semibold tabular-nums"
                          style={{
                            background: 'var(--hub-card)',
                            color: 'var(--hub-text)',
                            border: '1px solid var(--hub-border)',
                          }}
                        >
                          <span dir="ltr" className="inline-block">
                            {formatExactCurrencyAmount(
                              item.amount,
                              item.currency,
                              item.minorUnits,
                              lang
                            )}
                          </span>
                        </span>
                      ))
                    )}
                  </div>
                </div>
              );
            })}
          </div>

          {pagination && pagination.totalPages > 1 && (
            <nav
              aria-label={t('insights.register.wasteCost.paginationLabel')}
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

export default WasteCostSection;

import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useMemo } from 'react';
import { HelmetContainer } from '@voxire/components';
import { TrendingUp, ArrowUpRight, ArrowDownRight, PieChart } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { Line, Bar } from 'react-chartjs-2';
import { useChartColors } from '../../shared/hooks/useChartColors';
import type { ChartOptions } from 'chart.js';
import { EmptyState } from '@voxire/ui';
import { refreshEmptyStateAction } from '../../shared/lib/refreshAction';
import {
  useRevenueSeries,
  useRevenueByApp,
  useRevenueComparison,
} from '../../shared/hooks/queries/useRevenue';
import { useInsightsSettings } from '../../shared/hooks/queries/useInsightsSettings';
import { formatMoney, type Currency } from '../../shared/utils/money';
import { formatPercent, NO_DATA } from '../../shared/lib/format';
import { CardSkeleton, SkeletonBlock } from '../../shared/components/Skeleton';
import ErrorState from '../../shared/components/ErrorState';
import IncompleteRevenue from '../../shared/components/IncompleteRevenue';

const Revenue: React.FC = (): React.JSX.Element => {
  const { t } = useTranslation();
  const { data: series, isLoading, isError, refetch } = useRevenueSeries();
  const {
    data: byApp,
    isLoading: byAppLoading,
    isError: byAppFailed,
    refetch: refetchByApp,
  } = useRevenueByApp();
  const {
    data: comparison,
    isLoading: compLoading,
    isError: compFailed,
    refetch: refetchComparison,
  } = useRevenueComparison();
  const { data: settings } = useInsightsSettings();
  const currency = (settings?.defaultCurrency as Currency) || 'USD';
  const { colors, chartScope } = useChartColors();

  const areaOptions: ChartOptions<'line'> = useMemo(
    () => ({
      responsive: true,
      maintainAspectRatio: false,
      animation: false,
      plugins: {
        legend: { display: false },
        tooltip: {
          backgroundColor: colors.card,
          titleColor: colors.label,
          bodyColor: colors.text,
          borderColor: colors.border,
          borderWidth: 1,
          padding: 10,
          callbacks: {
            label: (ctx): string => formatMoney((ctx.raw as number) * 100, currency),
          },
        },
      },
      scales: {
        x: {
          grid: { display: false },
          ticks: {
            color: colors.label,
            font: { size: 11 },
            maxTicksLimit: 6,
          },
          border: { display: false },
        },
        y: {
          grid: { color: colors.border },
          ticks: {
            color: colors.label,
            font: { size: 11 },
            callback: (value): string => formatMoney((value as number) * 100, currency),
          },
          border: { display: false },
        },
      },
    }),
    [colors, currency]
  );

  const barOptions: ChartOptions<'bar'> = useMemo(
    () => ({
      responsive: true,
      maintainAspectRatio: false,
      animation: false,
      plugins: {
        legend: { display: false },
        tooltip: {
          backgroundColor: colors.card,
          titleColor: colors.label,
          bodyColor: colors.text,
          borderColor: colors.border,
          borderWidth: 1,
          padding: 10,
          callbacks: {
            label: (ctx): string => formatMoney((ctx.raw as number) * 100, currency),
          },
        },
      },
      scales: {
        x: {
          grid: { display: false },
          ticks: { color: colors.label, font: { size: 11 } },
          border: { display: false },
        },
        y: {
          grid: { color: colors.border },
          ticks: {
            color: colors.label,
            font: { size: 11 },
            callback: (value): string => formatMoney((value as number) * 100, currency),
          },
          border: { display: false },
        },
      },
    }),
    [colors, currency]
  );

  if (isError) {
    return <ErrorState message={t('insights.errors.generic')} onRetry={refetch} />;
  }

  // The server sends every day of the range, so a range without sales is a row of zeros.
  const seriesRows = series?.series ?? [];
  const hasTrend = seriesRows.some((p) => p.amountMinorUnits !== 0);
  const areaData = {
    labels: seriesRows.map((p) => p.date),
    datasets: [
      {
        data: seriesRows.map((p) => p.amountMinorUnits / 100),
        borderColor: colors.accent,
        backgroundColor: colors.muted,
        fill: true,
        tension: 0.35,
        borderWidth: 2,
        pointRadius: 0,
        pointHoverRadius: 4,
      },
    ],
  };

  const appRows = byApp?.byApp ?? [];
  const hasApps = appRows.some((a) => a.amountMinorUnits !== 0);
  const barData = {
    labels: appRows.map((a) => t(`appNames.short.${a.app}`, { defaultValue: a.app })),
    datasets: [
      {
        data: appRows.map((a) => a.amountMinorUnits / 100),
        backgroundColor: colors.muted,
        hoverBackgroundColor: colors.accent,
        borderColor: colors.accent,
        borderWidth: 1,
        borderRadius: 4,
      },
    ],
  };

  const deltaPct = comparison?.deltaPct ?? 0;
  const deltaUp = deltaPct > 0;
  const current = comparison?.thisPeriod ?? 0;
  const previous = comparison?.lastPeriod ?? 0;
  // A zero that is short of a source does not say that there were no sales.
  const none = (part: { missingSources?: string[] } | undefined, text: string): string =>
    part?.missingSources?.length ? t('insights.incompleteRevenue.hint') : text;
  const hint = (text: string): React.JSX.Element => (
    <p className="text-xs mt-1" style={{ color: 'var(--hub-text-muted)' }}>
      {none(comparison, text)}
    </p>
  );

  return (
    <div className="space-y-6 max-w-7xl">
      <HelmetContainer title={t('insights.revenue.metaTitle')} />
      <div ref={chartScope} className="flex items-center justify-between">
        <div>
          <GuideBeside guide="insights.revenue" className="gap-4 pe-5 min-h-11">
            <h1 className="text-xl font-semibold" style={{ color: 'var(--hub-text)' }}>
              {t('insights.revenue.title')}
            </h1>
          </GuideBeside>
          <p className="text-sm mt-0.5" style={{ color: 'var(--hub-text-muted)' }}>
            {t('insights.revenue.subtitle')}
          </p>
        </div>
      </div>

      <IncompleteRevenue
        missing={[series?.missingSources, byApp?.missingSources, comparison?.missingSources]}
      />

      {compLoading ? (
        <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
          {Array.from({ length: 3 }).map((_, i) => (
            <CardSkeleton key={i} />
          ))}
        </div>
      ) : compFailed ? (
        <ErrorState message={t('insights.errors.generic')} onRetry={refetchComparison} />
      ) : (
        <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
          <div
            className="rounded-xl p-5"
            style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
          >
            <GuideBeside guide="insights.revenue.comparison" className="gap-4 pe-5 min-h-11">
              <p className="text-xs font-medium" style={{ color: 'var(--hub-text-muted)' }}>
                {t('insights.revenue.currentPeriod')}
              </p>
            </GuideBeside>
            <p className="text-2xl font-bold mt-1" style={{ color: 'var(--hub-text)' }}>
              {current === 0 ? NO_DATA : formatMoney(current, currency)}
            </p>
            {current === 0 ? (
              hint(t('insights.revenue.noData.current'))
            ) : previous === 0 ? (
              hint(t('insights.revenue.noData.comparison'))
            ) : (
              <div className="flex items-center gap-1 mt-1">
                {deltaPct === 0 ? (
                  <span className="text-xs" style={{ color: 'var(--hub-text-dim)' }}>
                    {formatPercent(0)} {t('insights.revenue.vsPrevious')}
                  </span>
                ) : (
                  <>
                    {deltaUp ? (
                      <ArrowUpRight size={12} style={{ color: 'var(--delta-up)' }} />
                    ) : (
                      <ArrowDownRight size={12} style={{ color: 'var(--delta-down)' }} />
                    )}
                    <span
                      className="text-xs"
                      style={{ color: deltaUp ? 'var(--delta-up)' : 'var(--delta-down)' }}
                    >
                      {formatPercent(deltaPct)} {t('insights.revenue.vsPrevious')}
                    </span>
                  </>
                )}
              </div>
            )}
          </div>
          <div
            className="rounded-xl p-5"
            style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
          >
            <p className="text-xs font-medium" style={{ color: 'var(--hub-text-muted)' }}>
              {t('insights.revenue.previousPeriod')}
            </p>
            <p className="text-2xl font-bold mt-1" style={{ color: 'var(--hub-text)' }}>
              {previous === 0 ? NO_DATA : formatMoney(previous, currency)}
            </p>
            {previous === 0 && hint(t('insights.revenue.noData.previous'))}
          </div>
          <div
            className="rounded-xl p-5"
            style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
          >
            <p className="text-xs font-medium" style={{ color: 'var(--hub-text-muted)' }}>
              {t('insights.revenue.difference')}
            </p>
            <p className="text-2xl font-bold mt-1" style={{ color: 'var(--hub-text)' }}>
              {current === 0 && previous === 0
                ? NO_DATA
                : formatMoney(current - previous, currency)}
            </p>
            {current === 0 && previous === 0 && hint(t('insights.revenue.noData.difference'))}
          </div>
        </div>
      )}

      <div
        className="rounded-xl p-5"
        style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
      >
        <div className="flex items-center gap-2 mb-4">
          <TrendingUp size={14} style={{ color: 'var(--accent)' }} />
          <h2 className="text-sm font-semibold" style={{ color: 'var(--hub-text)' }}>
            {t('insights.revenue.trend')}
          </h2>
        </div>
        {isLoading ? (
          <SkeletonBlock className="h-56 w-full" />
        ) : !hasTrend ? (
          <EmptyState
            icon={TrendingUp}
            title={t('insights.revenue.emptyTrend.title')}
            description={none(series, t('insights.revenue.emptyTrend.description'))}
            action={refreshEmptyStateAction(t('common.refresh'), () => refetch())}
          />
        ) : (
          <div style={{ height: 220 }} aria-label={t('insights.charts.revenueTrend')}>
            <Line data={areaData} options={areaOptions} />
          </div>
        )}
      </div>

      <div
        className="rounded-xl p-5"
        style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
      >
        <GuideBeside guide="insights.revenue.sources" className="gap-4 pe-5 min-h-11">
          <h2 className="text-sm font-semibold mb-4" style={{ color: 'var(--hub-text)' }}>
            {t('insights.revenue.byApp')}
          </h2>
        </GuideBeside>
        {byAppLoading ? (
          <SkeletonBlock className="h-44 w-full" />
        ) : byAppFailed ? (
          <ErrorState message={t('insights.errors.generic')} onRetry={refetchByApp} />
        ) : !hasApps ? (
          <EmptyState
            icon={PieChart}
            title={t('insights.revenue.emptyByApp.title')}
            description={none(byApp, t('insights.revenue.emptyByApp.description'))}
            action={refreshEmptyStateAction(t('common.refresh'), () => refetchByApp())}
          />
        ) : (
          <div style={{ height: 180 }} aria-label={t('insights.charts.revenueByApp')}>
            <Bar data={barData} options={barOptions} />
          </div>
        )}
      </div>
    </div>
  );
};

export default Revenue;

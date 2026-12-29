import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { GuideMarker } from '@voxire/guide';
import React from 'react';
import { HelmetContainer } from '@voxire/components';
import { Link } from '@tanstack/react-router';
import {
  DollarSign,
  ShoppingCart,
  Users,
  Percent,
  ArrowUpRight,
  ArrowDownRight,
  BarChart3,
  CheckCircle2,
  AlertTriangle,
  FileText,
  Clock,
  Target,
  Trophy,
  Repeat,
  Timer,
  type LucideIcon,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { Bar } from 'react-chartjs-2';
import { useChartColors } from '../../shared/hooks/useChartColors';
import type { ChartOptions } from 'chart.js';
import { EmptyState } from '@voxire/ui';
import { refreshEmptyStateAction } from '../../shared/lib/refreshAction';
import {
  useHoursSummary,
  useInsightsDashboard,
  useSalesSummary,
  useWorkSummary,
} from '../../shared/hooks/queries/useInsightsDashboard';
import { useInvoiceAging } from '../../shared/hooks/queries/useInsightsFinancial';
import { useRevenueSeries } from '../../shared/hooks/queries/useRevenue';
import { useInsightsSettings } from '../../shared/hooks/queries/useInsightsSettings';
import { formatMoney, type Currency } from '../../shared/utils/money';
import { formatHours, formatNumber, formatPercent, NO_DATA } from '../../shared/lib/format';
import { CardSkeleton } from '../../shared/components/Skeleton';
import { Figure, FigureGrid } from '../../shared/components/Figures';
import ErrorState from '../../shared/components/ErrorState';
import IncompleteRevenue from '../../shared/components/IncompleteRevenue';
import CaretAskBar from '../../shared/components/CaretAskBar';

export const formatToday = (language: string): string =>
  new Date().toLocaleDateString(language, {
    weekday: 'long',
    year: 'numeric',
    month: 'long',
    day: 'numeric',
  });

const sparklineOptions: ChartOptions<'bar'> = {
  responsive: true,
  maintainAspectRatio: false,
  animation: false,
  plugins: { legend: { display: false }, tooltip: { enabled: false } },
  scales: {
    x: { display: false },
    y: { display: false },
  },
};

interface DeltaBadgeProps {
  deltaPct: number;
}

const DeltaBadge = ({ deltaPct }: DeltaBadgeProps): React.JSX.Element => {
  const { t } = useTranslation();
  if (deltaPct === 0) {
    return (
      <div className="flex items-center gap-1 mt-1">
        <span className="text-xs" style={{ color: 'var(--hub-text-dim)' }}>
          {formatPercent(0)} {t('insights.dashboard.vsPrior')}
        </span>
      </div>
    );
  }
  const up = deltaPct > 0;
  return (
    <div className="flex items-center gap-1 mt-1">
      {up ? (
        <ArrowUpRight size={12} style={{ color: 'var(--delta-up)' }} />
      ) : (
        <ArrowDownRight size={12} style={{ color: 'var(--delta-down)' }} />
      )}
      <span className="text-xs" style={{ color: up ? 'var(--delta-up)' : 'var(--delta-down)' }}>
        {formatPercent(deltaPct)} {t('insights.dashboard.vsPrior')}
      </span>
    </div>
  );
};

interface Stat {
  id: string;
  label: string;
  value: string;
  icon: LucideIcon;
  detail?: string;
  deltaPct?: number;
  sparkline?: boolean;
  /** Why the card has no figure. Set, it replaces the value with a dash. */
  emptyHint?: string | false;
}

const StatFigure = ({ stat }: { stat: Stat }): React.JSX.Element => (
  <>
    <Figure>{stat.emptyHint ? NO_DATA : stat.value}</Figure>
    {(stat.emptyHint || stat.detail) && (
      <p className="text-xs mt-1" style={{ color: 'var(--hub-text-muted)' }}>
        {stat.emptyHint || stat.detail}
      </p>
    )}
    {stat.deltaPct !== undefined && !(stat.emptyHint && stat.deltaPct === 0) && (
      <DeltaBadge deltaPct={stat.deltaPct} />
    )}
  </>
);

const Dashboard: React.FC = (): React.JSX.Element => {
  const { t, i18n } = useTranslation();
  const { data, isLoading, isError, refetch } = useInsightsDashboard();
  const { data: seriesData } = useRevenueSeries();
  const { data: settings } = useInsightsSettings();
  const { data: work } = useWorkSummary();
  const { data: sales } = useSalesSummary();
  const { data: hours } = useHoursSummary();
  const { data: agingData } = useInvoiceAging();
  const { colors, chartScope } = useChartColors();
  const currency = (settings?.defaultCurrency as Currency) || 'USD';

  if (isError) {
    return <ErrorState message={t('insights.errors.generic')} onRetry={refetch} />;
  }

  const revenueSparkPoints = (seriesData?.series ?? []).slice(-12);
  const sparklineData = {
    labels: revenueSparkPoints.map((p) => p.date),
    datasets: [
      {
        data: revenueSparkPoints.map((p) => p.amountMinorUnits / 100),
        backgroundColor: colors.muted,
        hoverBackgroundColor: colors.accent,
        borderColor: colors.accent,
        borderWidth: 1,
        borderRadius: 3,
      },
    ],
  };

  // A zero that is short of a source does not say that there were no sales.
  const noRevenue = (text: string): string | false =>
    data?.revenue.value === 0 &&
    (data.missingSources?.length ? t('insights.incompleteRevenue.hint') : text);

  const stats: Stat[] = [
    {
      id: 'revenue',

      label: t('insights.dashboard.cards.revenue'),
      value: data ? formatMoney(data.revenue.value, currency) : NO_DATA,
      deltaPct: data?.revenue.deltaPct ?? 0,
      emptyHint: noRevenue(t('insights.dashboard.noData.revenue')),
      icon: DollarSign,
      sparkline: true,
    },
    {
      id: 'customers',

      label: t('insights.dashboard.cards.customers'),
      value: data ? formatNumber(data.customers.value) : NO_DATA,
      deltaPct: data?.customers.deltaPct ?? 0,
      emptyHint: data?.customers.value === 0 && t('insights.dashboard.noData.customers'),
      icon: Users,
    },
    {
      id: 'orders',

      label: t('insights.dashboard.cards.orders'),
      value: data ? formatNumber(data.orders.value) : NO_DATA,
      deltaPct: data?.orders.deltaPct ?? 0,
      emptyHint: data?.orders.value === 0 && t('insights.dashboard.noData.orders'),
      icon: ShoppingCart,
    },
    {
      id: 'margin',

      label: t('insights.dashboard.cards.margin'),
      value: data ? `${data.margin.value.toFixed(1)}%` : NO_DATA,
      deltaPct: data?.margin.deltaPct ?? 0,
      // The margin is a share of revenue, so without revenue there is none to show.
      emptyHint: noRevenue(t('insights.dashboard.noData.margin')),
      icon: Percent,
    },
  ];

  const agingBuckets = agingData?.buckets ?? [];
  const unpaidMinor = agingBuckets.reduce((sum, b) => sum + b.amountMinorUnits, 0);
  const overdueMinor = agingBuckets
    .filter((b) => b.bucket !== 'current')
    .reduce((sum, b) => sum + b.amountMinorUnits, 0);

  const hasSales = !!sales && (sales.openDealCount > 0 || sales.recentWonDealCount > 0);
  const hasContracts = !!sales && sales.activeContractCount > 0;
  const hasHours = !!hours && (hours.logged.value > 0 || hours.priorMinutes > 0);
  const projectMinutes = new Map((hours?.projects ?? []).map((p) => [p.projectId, p.minutes]));
  const serviceStats: Stat[] = [
    ...(sales && hasSales
      ? [
          {
            id: 'deals-open',
            label: t('insights.dashboard.service.openPipeline'),
            value: formatMoney(sales.openPipelineValue, currency),
            icon: Target,
            detail: t('insights.dashboard.service.openDeals', {
              count: sales.openDealCount,
              formatted: formatNumber(sales.openDealCount),
            }),
            emptyHint: sales.openDealCount === 0 && t('insights.dashboard.noData.openPipeline'),
          },
          {
            id: 'deals-won',
            label: t('insights.dashboard.service.wonThisMonth'),
            value: formatMoney(sales.won.value, currency),
            icon: Trophy,
            deltaPct: sales.won.deltaPct,
            emptyHint: sales.won.value === 0 && t('insights.dashboard.noData.won'),
          },
        ]
      : []),
    ...(sales && hasContracts
      ? [
          {
            id: 'recurring-revenue',
            label: t('insights.dashboard.service.recurringRevenue'),
            value: formatMoney(sales.mrr.value, currency),
            icon: Repeat,
            detail: t('insights.dashboard.service.activeContracts', {
              count: sales.activeContractCount,
              formatted: formatNumber(sales.activeContractCount),
            }),
            deltaPct: sales.mrr.deltaPct,
            emptyHint: sales.mrr.value === 0 && t('insights.dashboard.noData.recurringRevenue'),
          },
        ]
      : []),
    ...(work && work.totalTasks > 0
      ? [
          {
            id: 'tasks-done',
            label: t('insights.dashboard.service.tasksDone'),
            value: t('insights.dashboard.service.tasksDoneValue', {
              done: formatNumber(work.completedTasks),
              total: formatNumber(work.totalTasks),
            }),
            icon: CheckCircle2,
          },
          {
            id: 'tasks-overdue',
            label: t('insights.dashboard.service.overdueTasks'),
            value: formatNumber(work.overdueTasks),
            icon: AlertTriangle,
          },
        ]
      : []),
    ...(hours && hasHours
      ? [
          {
            id: 'hours-logged',
            label: t('insights.dashboard.service.hoursLogged'),
            value: t('insights.dashboard.service.hoursValue', {
              hours: formatHours(hours.logged.value, i18n.language),
            }),
            icon: Timer,
            deltaPct: hours.logged.deltaPct,
            emptyHint: hours.logged.value === 0 && t('insights.dashboard.noData.hours'),
          },
        ]
      : []),
    ...(unpaidMinor > 0
      ? [
          {
            id: 'invoices-unpaid',
            label: t('insights.dashboard.service.unpaidInvoices'),
            value: formatMoney(unpaidMinor, currency),
            icon: FileText,
          },
          {
            id: 'invoices-overdue',
            label: t('insights.dashboard.service.overdueInvoices'),
            value: formatMoney(overdueMinor, currency),
            icon: Clock,
            emptyHint: overdueMinor === 0 && t('insights.dashboard.noData.overdueInvoices'),
          },
        ]
      : []),
  ];
  const projects = (work?.projects ?? []).slice(0, 6);

  // Deals, contracts, Work tasks and hours, and unpaid invoices count as
  // activity too: a service business with a pipeline, projects and invoices
  // but no POS orders is not empty.
  const isEmpty =
    !!data &&
    !data.missingSources?.length &&
    data.revenue.value === 0 &&
    data.customers.value === 0 &&
    data.orders.value === 0 &&
    (work?.totalTasks ?? 0) === 0 &&
    unpaidMinor === 0 &&
    !hasSales &&
    !hasContracts &&
    !hasHours;

  return (
    <div className="space-y-6 max-w-7xl mx-auto">
      <HelmetContainer title={t('insights.dashboard.metaTitle')} />
      <div ref={chartScope}>
        <CaretAskBar />
      </div>

      <div>
        <GuideBeside guide="insights.dashboard" className="gap-4 pe-5 min-h-11">
          <h1 className="text-xl font-semibold" style={{ color: 'var(--hub-text)' }}>
            {t('insights.dashboard.title')}
          </h1>
        </GuideBeside>
        <p className="text-sm mt-0.5" style={{ color: 'var(--hub-text-muted)' }}>
          {formatToday(i18n.language)}
        </p>
      </div>

      <IncompleteRevenue missing={[data?.missingSources, seriesData?.missingSources]} />

      {isLoading ? (
        <div className="grid grid-cols-2 lg:grid-cols-4 gap-4">
          {Array.from({ length: 4 }).map((_, i) => (
            <CardSkeleton key={i} />
          ))}
        </div>
      ) : (
        <FigureGrid>
          {stats.map((stat) => {
            const Icon = stat.icon;
            return (
              <div
                key={stat.id}
                className="rounded-xl p-3.5 sm:p-5"
                style={{
                  background: 'var(--hub-card)',
                  border: '1px solid var(--hub-border)',
                }}
              >
                <div className="flex items-center justify-between mb-3">
                  <span className="text-xs font-medium" style={{ color: 'var(--hub-text-muted)' }}>
                    {stat.label}
                  </span>
                  {stat.id === 'revenue' && (
                    <GuideMarker topic="insights.dashboard.comparison" className="mx-3" />
                  )}
                  <span
                    className="flex items-center justify-center h-7 w-7 rounded-lg"
                    style={{ background: 'var(--accent-muted)' }}
                  >
                    <Icon size={14} style={{ color: 'var(--accent-on-muted)' }} />
                  </span>
                </div>
                <StatFigure stat={stat} />
                {stat.sparkline && revenueSparkPoints.some((p) => p.amountMinorUnits !== 0) && (
                  // The chart follows the card's width and never sets it.
                  <div
                    className="w-0 min-w-full"
                    style={{ height: 44, marginTop: 12 }}
                    aria-label={t('insights.charts.revenueSparkline')}
                  >
                    <Bar data={sparklineData} options={sparklineOptions} />
                  </div>
                )}
              </div>
            );
          })}
        </FigureGrid>
      )}

      {serviceStats.length > 0 && (
        <section aria-labelledby="insights-service-heading" className="space-y-3">
          <GuideBeside
            guide="insights.dashboard.pipeline"
            enabled={hasSales || hasContracts}
            className="gap-4 pe-5 min-h-11"
          >
            <h2
              id="insights-service-heading"
              className="text-sm font-semibold"
              style={{ color: 'var(--hub-text)' }}
            >
              {t('insights.dashboard.service.title')}
            </h2>
          </GuideBeside>
          <FigureGrid>
            {serviceStats.map((stat) => {
              const Icon = stat.icon;
              return (
                <div
                  key={stat.id}
                  className="rounded-xl p-3.5 sm:p-5"
                  style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
                >
                  <div className="flex items-center justify-between mb-3">
                    <span
                      className="text-xs font-medium"
                      style={{ color: 'var(--hub-text-muted)' }}
                    >
                      {stat.label}
                    </span>
                    <span
                      className="flex items-center justify-center h-7 w-7 rounded-lg"
                      style={{ background: 'var(--accent-muted)' }}
                    >
                      <Icon size={14} style={{ color: 'var(--accent-on-muted)' }} />
                    </span>
                  </div>
                  <StatFigure stat={stat} />
                </div>
              );
            })}
          </FigureGrid>
        </section>
      )}

      {projects.length > 0 && (
        <section
          aria-labelledby="insights-projects-heading"
          className="rounded-xl p-5 space-y-3"
          style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
        >
          <h2
            id="insights-projects-heading"
            className="text-sm font-semibold"
            style={{ color: 'var(--hub-text)' }}
          >
            {t('insights.dashboard.service.projectsTitle')}
          </h2>
          <ul className="space-y-3">
            {projects.map((project) => {
              const pct = Math.min(100, Math.max(0, Math.round(project.progressPct)));
              const minutes = projectMinutes.get(project.id) ?? 0;
              return (
                <li key={project.id} className="space-y-1">
                  <div className="flex items-center justify-between gap-3 text-sm">
                    <Link
                      to="/insights/projects/$projectId"
                      params={{ projectId: project.id }}
                      className="truncate hover:underline"
                      style={{ color: 'var(--hub-text)' }}
                    >
                      {project.name}
                    </Link>
                    <span className="shrink-0 text-xs" style={{ color: 'var(--hub-text-muted)' }}>
                      {t('insights.dashboard.service.tasksDoneValue', {
                        done: formatNumber(project.completedTasks),
                        total: formatNumber(project.totalTasks),
                      })}
                      {minutes > 0 &&
                        ` · ${t('insights.dashboard.service.hoursThisMonth', {
                          hours: formatHours(minutes, i18n.language),
                        })}`}
                    </span>
                  </div>
                  <div
                    role="progressbar"
                    aria-label={project.name}
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={pct}
                    className="h-1.5 rounded-full overflow-hidden"
                    style={{ background: 'var(--hub-border)' }}
                  >
                    <div
                      className="h-full rounded-full"
                      style={{ width: `${pct}%`, background: 'var(--accent)' }}
                    />
                  </div>
                </li>
              );
            })}
          </ul>
        </section>
      )}

      {!isLoading && isEmpty && (
        <EmptyState
          icon={BarChart3}
          title={t('insights.dashboard.emptyTitle')}
          description={t('insights.dashboard.emptyDescription')}
          action={refreshEmptyStateAction(t('common.refresh'), () => refetch())}
        />
      )}
    </div>
  );
};

export default Dashboard;

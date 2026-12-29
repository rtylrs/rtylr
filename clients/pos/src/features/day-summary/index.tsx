import React from 'react';
import { AlertTriangle, Banknote, ChartNoAxesCombined, DoorClosed, DoorOpen } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import ScreenLayout from '../../layouts/ScreenLayout';
import Skeleton from '../../shared/components/Skeleton';
import EmptyState from '../../shared/components/EmptyState';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useSettingsStore } from '../../shared/stores/settingsStore';
import { useDaySummary } from './useDaySummary';
import MovementTotals from '../close-session/MovementTotals';
import { localDate } from './cashDrawerSummary';
import { formatCurrency } from '../../shared/utils/format';

const Stat: React.FC<{ label: string; value: string; tone?: 'positive' | 'negative' }> = ({
  label,
  value,
  tone,
}) => (
  <div className="p-4 rounded-xl bg-pos-card border border-pos-border">
    <div className="text-xs text-pos-muted uppercase tracking-wider">{label}</div>
    <div
      className={`mt-1 text-2xl font-bold ${
        tone === 'negative'
          ? 'text-destructive'
          : tone === 'positive'
            ? 'text-emerald-300'
            : 'text-pos-text'
      }`}
    >
      {value}
    </div>
  </div>
);

const DaySummaryScreen: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { summary, loading, error } = useDaySummary();
  const registerStatus = useRegisterSessionStore((s) => s.status);
  const activeSession = useRegisterSessionStore((s) => s.activeSession);
  const cashDrawerEnabled = useSettingsStore((s) => s.features.cashDrawer);

  const openedAt = activeSession?.openedAt ? new Date(activeSession.openedAt) : null;
  const openedDate = openedAt && !Number.isNaN(openedAt.getTime()) ? localDate(openedAt) : undefined;
  const hasPriorDayOpenSession = Boolean(
    registerStatus === 'open' && openedDate && summary?.date && openedDate < summary.date
  );

  const headerActions =
    registerStatus === 'none' ? (
      <button
        type="button"
        onClick={() => navigate('/')}
        className="inline-flex min-h-11 items-center gap-1.5 px-3.5 py-2 rounded-lg bg-pos-text text-pos-bg text-xs font-semibold hover:opacity-90 transition"
      >
        <DoorOpen className="h-4 w-4" aria-hidden="true" />
        {t('daySummary.openRegister')}
      </button>
    ) : (
      <div className="flex flex-wrap items-center gap-2">
        {cashDrawerEnabled && (
          <button
            type="button"
            onClick={() => navigate('/cash-drop')}
            className="inline-flex min-h-11 items-center gap-1.5 px-3 py-2 rounded-lg bg-white/8 hover:bg-white/14 border border-pos-border text-pos-text text-xs font-medium transition"
          >
            <Banknote className="h-4 w-4" aria-hidden="true" />
            {t('daySummary.cashDrop')}
          </button>
        )}
        <button
          type="button"
          onClick={() => navigate('/close-session')}
          className="inline-flex min-h-11 items-center gap-1.5 px-3.5 py-2 rounded-lg bg-pos-text text-pos-bg text-xs font-semibold hover:opacity-90 transition"
        >
          <DoorClosed className="h-4 w-4" aria-hidden="true" />
          {t('daySummary.closeRegister')}
        </button>
      </div>
    );

  return (
    <ScreenLayout
      title={<span className="block whitespace-normal">{t('daySummary.title')}</span>}
      subtitle={summary?.date}
    >
      <div className="p-5 space-y-4">
        {registerStatus !== 'unknown' && headerActions}
        {hasPriorDayOpenSession && (
          <div
            role="status"
            className="flex flex-wrap items-center justify-between gap-3 max-w-5xl rounded-xl border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm text-amber-200"
          >
            <span>{t('daySummary.priorDayOpen', { date: openedDate })}</span>
            <button
              type="button"
              onClick={() => navigate('/close-session')}
              className="px-3 py-1.5 rounded-lg bg-amber-400 text-black text-xs font-semibold hover:bg-amber-300 transition"
            >
              {t('daySummary.closeAndCount')}
            </button>
          </div>
        )}
        {loading ? (
          <Skeleton rows={8} />
        ) : summary ? (
          <div className="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-4 gap-3 max-w-5xl">
            {!error && (
              <>
                <Stat label={t('daySummary.stats.grossSales')} value={formatCurrency(summary.grossSales, summary.currency)} tone="positive" />
                <Stat label={t('daySummary.stats.netSales')} value={formatCurrency(summary.netSales, summary.currency)} />
                <Stat label={t('daySummary.stats.tax')} value={formatCurrency(summary.taxCollected, summary.currency)} />
                <Stat label={t('daySummary.stats.tips')} value={formatCurrency(summary.tips, summary.currency)} tone="positive" />
                <Stat label={t('daySummary.stats.refunds')} value={formatCurrency(summary.refunds, summary.currency)} tone="negative" />
                <Stat label={t('daySummary.stats.voids')} value={formatCurrency(summary.voids, summary.currency)} tone="negative" />
                <Stat label={t('daySummary.stats.orders')} value={String(summary.orderCount)} />
                <Stat label={t('daySummary.stats.averageTicket')} value={formatCurrency(summary.averageTicket, summary.currency)} />
                <Stat
                  label={t('daySummary.stats.cashSalesAllRegisters')}
                  value={formatCurrency(summary.cashSalesAllRegisters, summary.currency)}
                />
              </>
            )}
            {summary.openingFloat != null && summary.cashDrops != null && summary.closingCash != null && (
              <>
                <Stat label={t('daySummary.stats.openingFloat')} value={formatCurrency(summary.openingFloat, summary.currency)} />
                <Stat label={t('daySummary.stats.cashDrops')} value={formatCurrency(summary.cashDrops, summary.currency)} />
                <Stat
                  label={
                    summary.expectedCashSource === 'server'
                      ? t('daySummary.stats.expectedCashServer')
                      : t('daySummary.stats.expectedCashOffline')
                  }
                  value={formatCurrency(summary.closingCash, summary.currency)}
                />
                <MovementTotals rows={summary.movementTotals} device={summary.expectedCashSource === 'device'} />
              </>
            )}
          </div>
        ) : error ? (
          <EmptyState icon={AlertTriangle} title={t('daySummary.loadError')} message={error} />
        ) : (
          <EmptyState icon={ChartNoAxesCombined} title={t('daySummary.noData')} />
        )}
      </div>
    </ScreenLayout>
  );
};

export default DaySummaryScreen;

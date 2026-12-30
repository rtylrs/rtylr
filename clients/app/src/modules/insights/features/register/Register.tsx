import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useCallback, useState } from 'react';
import { HelmetContainer } from '@voxire/components';
import { Link } from '@tanstack/react-router';
import { Calendar, Globe, MapPin, ScrollText } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { tillHistoryLink } from '../../../../features/activity/till/search';
import { useUserStore } from '../../../../shared/stores/userStore';
import { useRegisterLocations } from '../../shared/hooks/queries/useInsightsRegister';
import { presetRangeInTimeZone, type RegisterDatePreset } from './registerDateRange';
import CashOutSection from './CashOutSection';
import DrawerDifferencesSection from './DrawerDifferencesSection';
import WasteCostSection from './WasteCostSection';

export interface ResolvedRegisterContext {
  from: string;
  to: string;
  timezone: string;
}

const Register: React.FC = (): React.JSX.Element => {
  const { t } = useTranslation();
  // Keep customRange null until the user picks dates or a preset so the initial
  // requests let the server resolve the default 30-day window in the business's
  // reporting time zone without an extra round-trip.
  const [customRange, setCustomRange] = useState<{ from: string; to: string } | null>(null);
  const [serverContext, setServerContext] = useState<ResolvedRegisterContext>({
    from: '',
    to: '',
    timezone: '',
  });
  const [locationId, setLocationId] = useState<string>('');

  const {
    data: locations = [],
    isLoading: locationsLoading,
    isError: locationsError,
    refetch: refetchLocations,
  } = useRegisterLocations();

  const displayedFrom = customRange ? customRange.from : serverContext.from;
  const displayedTo = customRange ? customRange.to : serverContext.to;
  const queryFrom = customRange ? customRange.from : '';
  const queryTo = customRange ? customRange.to : '';

  const dateRangeValid =
    customRange === null ||
    Boolean(customRange.from && customRange.to && customRange.from <= customRange.to);

  const access = useUserStore((state) => state.user?.effectiveAccess);
  const historySearch =
    dateRangeValid && displayedFrom && displayedTo
      ? tillHistoryLink(access, { from: displayedFrom, to: displayedTo, locationId })
      : null;

  const handleServerContextResolved = useCallback((resolved: ResolvedRegisterContext) => {
    setServerContext((prev) => {
      const nextTimezone = resolved.timezone || prev.timezone;
      const nextFrom = resolved.from || prev.from;
      const nextTo = resolved.to || prev.to;
      if (prev.timezone === nextTimezone && prev.from === nextFrom && prev.to === nextTo) {
        return prev;
      }
      return { from: nextFrom, to: nextTo, timezone: nextTimezone };
    });
  }, []);

  const handleFromChange = (nextFrom: string) => {
    setCustomRange({ from: nextFrom, to: displayedTo });
  };

  const handleToChange = (nextTo: string) => {
    setCustomRange({ from: displayedFrom, to: nextTo });
  };

  const applyPreset = (preset: RegisterDatePreset) => {
    setCustomRange(presetRangeInTimeZone(preset, serverContext.timezone));
  };

  return (
    <div className="space-y-5 max-w-7xl">
      <HelmetContainer title={t('insights.register.metaTitle')} />

      <div className="flex flex-col gap-1 sm:flex-row sm:items-end sm:justify-between">
        <div>
          <GuideBeside guide="insights.register" className="gap-4 pe-5 min-h-11">
            <h1 className="text-xl font-semibold" style={{ color: 'var(--hub-text)' }}>
              {t('insights.register.title')}
            </h1>
          </GuideBeside>
          <p className="text-xs sm:text-sm mt-0.5" style={{ color: 'var(--hub-text-muted)' }}>
            {t('insights.register.subtitle')}
          </p>
        </div>
        {serverContext.timezone && (
          <div
            className="inline-flex items-center gap-1.5 text-xs self-start sm:self-auto rounded-full px-2.5 py-1"
            style={{
              background: 'var(--hub-card)',
              color: 'var(--hub-text-muted)',
              border: '1px solid var(--hub-border)',
            }}
          >
            <Globe size={13} aria-hidden="true" />
            <span>
              {t('insights.register.filters.timezone', { timezone: serverContext.timezone })}
            </span>
          </div>
        )}
      </div>

      {/* Filters card: 390px mobile-first stacked layout with 44px touch targets */}
      <div
        className="rounded-xl p-4 space-y-3"
        style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
      >
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
          <GuideBeside guide="insights.register.range" className="gap-4 pe-5 min-h-11">
            <label
              className="flex min-w-0 flex-1 flex-col gap-1 text-xs font-medium"
              style={{ color: 'var(--hub-text-muted)' }}
            >
              <span className="inline-flex items-center gap-1.5">
                <Calendar size={13} aria-hidden="true" />
                {t('insights.register.filters.from')}
              </span>
              <input
                type="date"
                value={displayedFrom}
                onChange={(e) => handleFromChange(e.target.value)}
                className="min-h-[44px] w-full rounded-lg px-3 py-2 text-sm"
                style={{
                  background: 'var(--hub-bg)',
                  color: 'var(--hub-text)',
                  border: '1px solid var(--hub-border)',
                }}
              />
            </label>
          </GuideBeside>

          <label
            className="flex flex-col gap-1 text-xs font-medium"
            style={{ color: 'var(--hub-text-muted)' }}
          >
            <span className="inline-flex items-center gap-1.5">
              <Calendar size={13} aria-hidden="true" />
              {t('insights.register.filters.to')}
            </span>
            <input
              type="date"
              value={displayedTo}
              onChange={(e) => handleToChange(e.target.value)}
              className="min-h-[44px] w-full rounded-lg px-3 py-2 text-sm"
              style={{
                background: 'var(--hub-bg)',
                color: 'var(--hub-text)',
                border: '1px solid var(--hub-border)',
              }}
            />
          </label>

          <label
            className="flex flex-col gap-1 text-xs font-medium sm:col-span-2 lg:col-span-1"
            style={{ color: 'var(--hub-text-muted)' }}
          >
            <span className="inline-flex items-center gap-1.5">
              <MapPin size={13} aria-hidden="true" />
              {t('insights.register.filters.location')}
            </span>
            <select
              value={locationId}
              disabled={locationsLoading}
              onChange={(e) => setLocationId(e.target.value)}
              className="min-h-[44px] w-full rounded-lg px-3 py-2 text-sm"
              style={{
                background: 'var(--hub-bg)',
                color: 'var(--hub-text)',
                border: '1px solid var(--hub-border)',
              }}
            >
              <option value="">{t('insights.register.filters.allLocations')}</option>
              {locations.map((loc) => (
                <option key={loc.id} value={loc.id}>
                  {loc.name}
                </option>
              ))}
            </select>
          </label>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
          <div className="flex flex-wrap gap-2">
            {(
              [
                ['7d', t('insights.register.filters.presets.last7Days')],
                ['30d', t('insights.register.filters.presets.last30Days')],
                ['month', t('insights.register.filters.presets.thisMonth')],
              ] as const
            ).map(([preset, label]) => (
              <button
                key={preset}
                type="button"
                onClick={() => applyPreset(preset)}
                className="min-h-[44px] px-3 rounded-lg text-xs font-medium"
                style={{
                  background: 'var(--hub-hover)',
                  color: 'var(--hub-text)',
                  border: '1px solid var(--hub-border)',
                }}
              >
                {label}
              </button>
            ))}
          </div>

          {locationsError && (
            <button
              type="button"
              onClick={() => void refetchLocations()}
              className="min-h-[44px] px-3 rounded-lg text-xs font-medium"
              style={{
                color: 'var(--delta-down)',
                border: '1px solid var(--hub-border)',
              }}
            >
              {t('insights.register.errors.locationsRetry')}
            </button>
          )}
        </div>

        {!dateRangeValid && (
          <p role="alert" className="text-xs font-medium" style={{ color: 'var(--delta-down)' }}>
            {t('insights.register.filters.invalidRange')}
          </p>
        )}
      </div>

      {historySearch && (
        <GuideBeside guide="insights.register.history" className="gap-4 pe-5 min-h-11">
          <Link
            to="/audit/till"
            search={historySearch}
            className="inline-flex min-h-[44px] items-center gap-2 rounded-lg px-3 text-sm font-medium"
            style={{
              background: 'var(--hub-card)',
              color: 'var(--hub-text)',
              border: '1px solid var(--hub-border)',
            }}
          >
            <ScrollText size={16} aria-hidden="true" />
            {t('insights.register.openHistory')}
          </Link>
        </GuideBeside>
      )}

      <CashOutSection
        from={queryFrom}
        to={queryTo}
        locationId={locationId || undefined}
        dateRangeValid={dateRangeValid}
        onServerContextResolved={handleServerContextResolved}
      />

      <DrawerDifferencesSection
        from={queryFrom}
        to={queryTo}
        locationId={locationId || undefined}
        dateRangeValid={dateRangeValid}
        onServerContextResolved={handleServerContextResolved}
      />

      <WasteCostSection
        from={queryFrom}
        to={queryTo}
        locationId={locationId || undefined}
        dateRangeValid={dateRangeValid}
        onServerContextResolved={handleServerContextResolved}
      />
    </div>
  );
};

export default Register;

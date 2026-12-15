import React, { useCallback, useState } from 'react';
import { HelmetContainer } from '@voxire/components';
import { Calendar, Globe, MapPin } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { resolveDateRange } from '../../shared/utils/dateRange';
import { useRegisterLocations } from '../../shared/hooks/queries/useInsightsRegister';
import CashOutSection from './CashOutSection';
import DrawerDifferencesSection from './DrawerDifferencesSection';
import WasteCostSection from './WasteCostSection';

function localISODate(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

const Register: React.FC = (): React.JSX.Element => {
  const { t } = useTranslation();
  const defaults = resolveDateRange(undefined);
  const [from, setFrom] = useState(defaults.from);
  const [to, setTo] = useState(defaults.to);
  const [locationId, setLocationId] = useState<string>('');
  const [timezone, setTimezone] = useState<string>('');

  const {
    data: locations = [],
    isLoading: locationsLoading,
    isError: locationsError,
    refetch: refetchLocations,
  } = useRegisterLocations();

  const dateRangeValid = Boolean(from && to && from <= to);

  const handleTimezoneResolved = useCallback((tz: string) => {
    setTimezone(tz);
  }, []);

  const applyPreset = (preset: '7d' | '30d' | 'month') => {
    const now = new Date();
    const end = localISODate(now);
    if (preset === '7d') {
      const start = new Date(now.getTime() - 6 * 24 * 60 * 60 * 1000);
      setFrom(localISODate(start));
      setTo(end);
      return;
    }
    if (preset === '30d') {
      const start = new Date(now.getTime() - 29 * 24 * 60 * 60 * 1000);
      setFrom(localISODate(start));
      setTo(end);
      return;
    }
    const startOfMonth = new Date(now.getFullYear(), now.getMonth(), 1);
    setFrom(localISODate(startOfMonth));
    setTo(end);
  };

  return (
    <div className="space-y-5 max-w-7xl">
      <HelmetContainer title={t('insights.register.metaTitle')} />

      <div className="flex flex-col gap-1 sm:flex-row sm:items-end sm:justify-between">
        <div>
          <h1 className="text-xl font-semibold" style={{ color: 'var(--hub-text)' }}>
            {t('insights.register.title')}
          </h1>
          <p className="text-xs sm:text-sm mt-0.5" style={{ color: 'var(--hub-text-muted)' }}>
            {t('insights.register.subtitle')}
          </p>
        </div>
        {timezone && (
          <div
            className="inline-flex items-center gap-1.5 text-xs self-start sm:self-auto rounded-full px-2.5 py-1"
            style={{
              background: 'var(--hub-card)',
              color: 'var(--hub-text-muted)',
              border: '1px solid var(--hub-border)',
            }}
          >
            <Globe size={13} aria-hidden="true" />
            <span>{t('insights.register.filters.timezone', { timezone })}</span>
          </div>
        )}
      </div>

      {/* Filters card: 390px mobile-first stacked layout with 44px touch targets */}
      <div
        className="rounded-xl p-4 space-y-3"
        style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
      >
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
          <label
            className="flex flex-col gap-1 text-xs font-medium"
            style={{ color: 'var(--hub-text-muted)' }}
          >
            <span className="inline-flex items-center gap-1.5">
              <Calendar size={13} aria-hidden="true" />
              {t('insights.register.filters.from')}
            </span>
            <input
              type="date"
              value={from}
              onChange={(e) => setFrom(e.target.value)}
              className="min-h-[44px] w-full rounded-lg px-3 py-2 text-sm"
              style={{
                background: 'var(--hub-bg)',
                color: 'var(--hub-text)',
                border: '1px solid var(--hub-border)',
              }}
            />
          </label>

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
              value={to}
              onChange={(e) => setTo(e.target.value)}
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

      <CashOutSection
        from={from}
        to={to}
        locationId={locationId || undefined}
        dateRangeValid={dateRangeValid}
        onTimezoneResolved={handleTimezoneResolved}
      />

      <DrawerDifferencesSection
        from={from}
        to={to}
        locationId={locationId || undefined}
        dateRangeValid={dateRangeValid}
      />

      <WasteCostSection
        from={from}
        to={to}
        locationId={locationId || undefined}
        dateRangeValid={dateRangeValid}
      />
    </div>
  );
};

export default Register;

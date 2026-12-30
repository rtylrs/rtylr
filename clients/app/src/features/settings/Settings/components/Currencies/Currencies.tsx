import React, { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { canEffectiveAccess, canEffectiveAccessBusinessWide } from '@voxire/permissions';
import { History, Loader2, Plus, X } from 'lucide-react';
import type { AcceptedCurrency, ExchangeRate } from '@voxire/voxie/hub/currency/v1/types';
import { PageHeader } from '../../../../../shared/components/dash/PageHeader';
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Input,
  Label,
  Select,
} from '../../../../../shared/components/ui';
import {
  useAcceptedCurrencies,
  useAddCurrency,
  useClearExchangeRate,
  useCurrencySettings,
  useExchangeRateChanges,
  useExchangeRates,
  useRemoveCurrency,
  useSetCurrencySettings,
  useSetExchangeRate,
  useSupportedCurrencies,
} from '../../../../../shared/hooks/queries/useCurrencies';
import { useUserStore } from '../../../../../shared/stores/userStore';
import { currencyName, describeRate, formatRate, normalizeRate, normalizeRateGap } from './rate';

/** Who may change the accepted currencies, and override rates, from Dash. */
export const MANAGE_PERMISSION = 'hub:business:settings:manage';

/**
 * A POS manager may also override rates, when the role covers every location:
 * the API allows the same, since a rate applies to the whole business.
 */
export const POS_RATE_PERMISSION = 'pos:cash:approve';

const TOUCH = 'min-h-11';
const FIELD = 'h-11 text-base sm:text-sm';

function formatWhen(value: string | undefined, locale: string): string | null {
  if (!value) return null;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return null;
  return new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' }).format(date);
}

const Currencies: React.FC = () => {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const user = useUserStore((state) => state.user);
  const access = user?.effectiveAccess;
  const canManage = canEffectiveAccess(access, MANAGE_PERMISSION);
  const canOverride = canManage || canEffectiveAccessBusinessWide(access, POS_RATE_PERMISSION);

  const canViewSettings = canManage || canEffectiveAccess(access, 'hub:business:settings:view');
  const businessId = access?.businessId;

  const currencies = useAcceptedCurrencies();
  const rates = useExchangeRates();

  const accepted = currencies.data ?? [];
  const base = accepted.find((c) => c.isBase) ?? accepted[0];
  const loading = currencies.isLoading || rates.isLoading;
  const failed = currencies.isError || rates.isError;

  return (
    <>
      <HelmetContainer title={`${t('common.nav.currencies')} · rtylr`} />
      <div className="portal-management-page space-y-6">
        <PageHeader
          title={t('common.nav.currencies')}
          description={t('settings.currencies.description')}
        />

        {loading ? (
          <div className="flex items-center justify-center py-16" role="status">
            <Loader2 size={20} className="animate-spin" aria-hidden />
            <span className="sr-only">{t('settings.currencies.loading')}</span>
          </div>
        ) : failed || !base ? (
          <Card>
            <CardContent className="py-6">
              <p role="alert">{t('settings.currencies.loadFailed')}</p>
              <Button
                variant="outline"
                className={`mt-4 ${TOUCH}`}
                onClick={() => {
                  void currencies.refetch();
                  void rates.refetch();
                }}
              >
                {t('settings.currencies.retry')}
              </Button>
            </CardContent>
          </Card>
        ) : (
          <>
            <AcceptedCurrenciesCard
              accepted={accepted}
              base={base}
              canManage={canManage}
              locale={locale}
            />
            <RatesCard
              base={base.code}
              rates={rates.data?.rates ?? []}
              canManage={canOverride}
              locale={locale}
            />
            {businessId && canViewSettings ? (
              <RateGapCard
                key={`${businessId}:${canManage}`}
                businessId={businessId}
                canManage={canManage}
                locale={locale}
              />
            ) : null}
          </>
        )}
      </div>
    </>
  );
};

function hundredths(percent: string): string {
  const [whole, fraction = ''] = percent.split('.');
  return whole.padStart(3, '0') + fraction.padEnd(2, '0');
}

function RateGapCard({
  businessId,
  canManage,
  locale,
}: {
  businessId: string;
  canManage: boolean;
  locale: string;
}) {
  const { t } = useTranslation();
  const settings = useCurrencySettings(businessId);
  const save = useSetCurrencySettings(businessId);
  const [draft, setDraft] = useState<string | null>(null);
  const saved = settings.data?.registerRateGapPercent;
  const value = canManage && draft !== null ? draft : saved ? formatRate(saved, locale) : '';
  const normalized = normalizeRateGap(value, locale);
  const invalid = draft !== null && draft.trim() !== '' && normalized === null;
  const canSave =
    canManage &&
    !save.isPending &&
    normalized !== null &&
    saved !== undefined &&
    hundredths(normalized) !== hundredths(saved);
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t('settings.currencies.gapTitle')}</CardTitle>
        <CardDescription>{t('settings.currencies.gapDescription')}</CardDescription>
      </CardHeader>
      <CardContent>
        {settings.isPending ? (
          <p role="status">{t('settings.currencies.loading')}</p>
        ) : settings.isError ? (
          <>
            <p role="alert">{t('settings.currencies.gapLoadFailed')}</p>
            <Button variant="outline" className={TOUCH} onClick={() => void settings.refetch()}>
              {t('settings.currencies.retry')}
            </Button>
          </>
        ) : (
          <form
            className="space-y-2"
            onSubmit={(event) => {
              event.preventDefault();
              if (!canSave || normalized === null) return;
              save.mutate(normalized, { onSuccess: () => setDraft(null) });
            }}
          >
            <Label htmlFor="register-rate-gap">{t('settings.currencies.gapLabel')}</Label>
            <div className="flex flex-col gap-2 sm:flex-row">
              <Input
                id="register-rate-gap"
                className="h-11 text-base sm:w-40 sm:text-base"
                dir="ltr"
                inputMode="decimal"
                autoComplete="off"
                readOnly={!canManage}
                disabled={save.isPending}
                value={value}
                aria-invalid={invalid}
                aria-describedby={invalid ? 'register-rate-gap-error' : undefined}
                onChange={(event) => {
                  save.reset();
                  setDraft(event.target.value);
                }}
              />
              {canManage ? (
                <Button type="submit" className={TOUCH} disabled={!canSave}>
                  {t('settings.currencies.gapSave')}
                </Button>
              ) : null}
            </div>
            {invalid ? (
              <p role="alert" id="register-rate-gap-error">
                {t('settings.currencies.gapInvalid')}
              </p>
            ) : null}
            {save.isError ? <p role="alert">{t('settings.currencies.gapSaveFailed')}</p> : null}
            {save.isSuccess ? <p role="status">{t('settings.currencies.gapSaved')}</p> : null}
          </form>
        )}
      </CardContent>
    </Card>
  );
}

interface AcceptedCurrenciesCardProps {
  accepted: AcceptedCurrency[];
  base: AcceptedCurrency;
  canManage: boolean;
  locale: string;
}

const AcceptedCurrenciesCard: React.FC<AcceptedCurrenciesCardProps> = ({
  accepted,
  base,
  canManage,
  locale,
}) => {
  const { t } = useTranslation();
  const add = useAddCurrency();
  const remove = useRemoveCurrency();
  const [choice, setChoice] = useState('');
  const [confirming, setConfirming] = useState<string | null>(null);
  const supported = useSupportedCurrencies();

  const options = useMemo(() => {
    const taken = new Set(accepted.map((c) => c.code));
    return (supported.data ?? [])
      .map(({ code }) => code)
      .filter((code) => !taken.has(code))
      .map((code) => ({ code, name: currencyName(code, locale) }))
      .sort((a, b) => a.name.localeCompare(b.name, locale));
  }, [accepted, locale, supported.data]);

  return (
    <Card>
      <CardHeader>
        <CardTitle>{t('settings.currencies.acceptedTitle')}</CardTitle>
        <CardDescription>
          {t('settings.currencies.acceptedDescription', { base: base.code })}
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        <ul className="divide-y divide-[var(--dash-border)]">
          {accepted.map((currency) => (
            <li key={currency.code} className="flex items-center gap-3 py-3">
              <span className="text-sm font-semibold tabular-nums" dir="ltr">
                {currency.code}
              </span>
              <span className="min-w-0 flex-1 truncate text-sm">
                {currencyName(currency.code, locale)}
              </span>
              {currency.isBase ? (
                <Badge variant="secondary">{t('settings.currencies.base')}</Badge>
              ) : canManage ? (
                confirming === currency.code ? (
                  <span className="flex flex-wrap items-center justify-end gap-2">
                    <Button
                      variant="destructive"
                      size="sm"
                      className={TOUCH}
                      disabled={remove.isPending}
                      onClick={() =>
                        remove.mutate(currency.code, { onSettled: () => setConfirming(null) })
                      }
                    >
                      {t('settings.currencies.confirmRemove', { code: currency.code })}
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      className={TOUCH}
                      onClick={() => setConfirming(null)}
                    >
                      {t('settings.currencies.cancel')}
                    </Button>
                  </span>
                ) : (
                  <Button
                    variant="ghost"
                    size="sm"
                    className={TOUCH}
                    aria-label={t('settings.currencies.remove', { code: currency.code })}
                    onClick={() => setConfirming(currency.code)}
                  >
                    <X aria-hidden />
                  </Button>
                )
              ) : null}
            </li>
          ))}
        </ul>

        {canManage && supported.isError ? (
          <div className="space-y-2">
            <p role="alert" className="text-sm">
              {t('settings.currencies.addUnavailable')}
            </p>
            <Button variant="outline" className={TOUCH} onClick={() => void supported.refetch()}>
              {t('settings.currencies.retry')}
            </Button>
          </div>
        ) : canManage ? (
          <form
            className="flex flex-col gap-2 sm:flex-row sm:items-end"
            onSubmit={(event) => {
              event.preventDefault();
              if (!choice) return;
              add.mutate(choice, { onSuccess: () => setChoice('') });
            }}
          >
            <div className="flex-1 space-y-1">
              <Label htmlFor="currency-add">{t('settings.currencies.addLabel')}</Label>
              <Select
                id="currency-add"
                className={FIELD}
                value={choice}
                onChange={(event) => setChoice(event.target.value)}
              >
                <option value="">{t('settings.currencies.addPlaceholder')}</option>
                {options.map(({ code, name }) => (
                  <option key={code} value={code}>
                    {`${name} (${code})`}
                  </option>
                ))}
              </Select>
            </div>
            <Button type="submit" className={TOUCH} disabled={!choice || add.isPending}>
              <Plus aria-hidden />
              {t('settings.currencies.add')}
            </Button>
          </form>
        ) : (
          <p className="text-sm" style={{ color: 'var(--dash-text-dim)' }}>
            {t('settings.currencies.readOnly')}
          </p>
        )}
      </CardContent>
    </Card>
  );
};

interface RatesCardProps {
  base: string;
  rates: ExchangeRate[];
  canManage: boolean;
  locale: string;
}

const RatesCard: React.FC<RatesCardProps> = ({ base, rates, canManage, locale }) => {
  const { t } = useTranslation();
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t('settings.currencies.ratesTitle')}</CardTitle>
        <CardDescription>{t('settings.currencies.ratesDescription', { base })}</CardDescription>
      </CardHeader>
      <CardContent>
        {rates.length === 0 ? (
          <p className="text-sm" style={{ color: 'var(--dash-text-dim)' }}>
            {t('settings.currencies.noRates')}
          </p>
        ) : (
          <ul className="divide-y divide-[var(--dash-border)]">
            {rates.map((rate) => (
              <RateRow
                key={rate.code}
                base={base}
                rate={rate}
                canManage={canManage}
                locale={locale}
              />
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  );
};

interface RateRowProps {
  base: string;
  rate: ExchangeRate;
  canManage: boolean;
  locale: string;
}

const RateRow: React.FC<RateRowProps> = ({ base, rate, canManage, locale }) => {
  const { t } = useTranslation();
  const setRate = useSetExchangeRate();
  const clearRate = useClearExchangeRate();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState('');
  const [showHistory, setShowHistory] = useState(false);

  const normalized = normalizeRate(draft, locale);
  const invalid = draft.trim() !== '' && normalized === null;
  const when = formatWhen(rate.rateAt, locale);
  const inputId = `rate-${rate.code}`;
  const historyId = `rate-history-${rate.code}`;

  return (
    <li className="space-y-3 py-4">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <span className="text-sm font-semibold tabular-nums" dir="ltr">
          {rate.code}
        </span>
        <span className="min-w-0 flex-1 text-sm">
          {rate.rate ? (
            <span dir="ltr">{`1 ${base} = ${formatRate(rate.rate, locale)} ${rate.code}`}</span>
          ) : (
            t('settings.currencies.noRateYet')
          )}
        </span>
        <Badge variant={rate.source === 'manual' ? 'warning' : 'outline'}>
          {t(`settings.currencies.source.${rate.source}`)}
        </Badge>
      </div>

      <div className="space-y-1 text-xs" style={{ color: 'var(--dash-text-dim)' }}>
        {when ? (
          <p>
            {rate.source === 'manual'
              ? t('settings.currencies.overrideSetAt', { when })
              : t('settings.currencies.fetchedAt', { when })}
          </p>
        ) : null}
        {rate.source === 'manual' && rate.autoRate ? (
          <p>
            {t('settings.currencies.automaticBeside')}{' '}
            <span dir="ltr">{formatRate(rate.autoRate, locale)}</span>
          </p>
        ) : null}
      </div>

      {editing ? (
        <form
          className="flex flex-col gap-2 sm:flex-row sm:items-end"
          onSubmit={(event) => {
            event.preventDefault();
            if (!normalized) return;
            setRate.mutate(
              { code: rate.code, rate: normalized },
              {
                onSuccess: () => {
                  setEditing(false);
                  setDraft('');
                },
              }
            );
          }}
        >
          <div className="flex-1 space-y-1">
            <Label htmlFor={inputId}>
              {t('settings.currencies.overrideLabel', { base, code: rate.code })}
            </Label>
            <Input
              id={inputId}
              className={FIELD}
              inputMode="decimal"
              dir="ltr"
              autoComplete="off"
              value={draft}
              aria-invalid={invalid}
              aria-describedby={
                invalid ? `${inputId}-error` : normalized ? `${inputId}-read` : undefined
              }
              onChange={(event) => setDraft(event.target.value)}
            />
            {invalid ? (
              <p id={`${inputId}-error`} className="text-xs" role="alert">
                {t('settings.currencies.invalidRate')}
              </p>
            ) : null}
            {normalized ? (
              <p id={`${inputId}-read`} className="text-xs text-[var(--dash-text-dim)]">
                {t('settings.currencies.readAs')}
                {describeRate(normalized, base, rate.code, locale).map((line) => (
                  <React.Fragment key={line}>
                    {' '}
                    <span dir="ltr" className="me-2 inline-block">
                      {line}
                    </span>
                  </React.Fragment>
                ))}
              </p>
            ) : null}
          </div>
          <div className="flex gap-2">
            <Button type="submit" className={TOUCH} disabled={!normalized || setRate.isPending}>
              {t('settings.currencies.save')}
            </Button>
            <Button
              type="button"
              variant="ghost"
              className={TOUCH}
              onClick={() => {
                setEditing(false);
                setDraft('');
              }}
            >
              {t('settings.currencies.cancel')}
            </Button>
          </div>
        </form>
      ) : (
        <div className="flex flex-wrap gap-2">
          {canManage ? (
            <Button
              variant="outline"
              size="sm"
              className={TOUCH}
              onClick={() => {
                setDraft(
                  rate.source === 'manual' && rate.rate ? formatRate(rate.rate, locale) : ''
                );
                setEditing(true);
              }}
              aria-label={t('settings.currencies.overrideFor', { code: rate.code })}
            >
              {t('settings.currencies.override')}
            </Button>
          ) : null}
          {canManage && rate.source === 'manual' ? (
            <Button
              variant="ghost"
              size="sm"
              className={TOUCH}
              disabled={clearRate.isPending}
              onClick={() => clearRate.mutate(rate.code)}
              aria-label={t('settings.currencies.clearOverrideFor', { code: rate.code })}
            >
              {t('settings.currencies.clearOverride')}
            </Button>
          ) : null}
          <Button
            variant="ghost"
            size="sm"
            className={TOUCH}
            aria-expanded={showHistory}
            aria-controls={historyId}
            aria-label={
              showHistory
                ? t('settings.currencies.hideHistoryFor', { code: rate.code })
                : t('settings.currencies.historyFor', { code: rate.code })
            }
            onClick={() => setShowHistory((open) => !open)}
          >
            <History aria-hidden />
            {showHistory ? t('settings.currencies.hideHistory') : t('settings.currencies.history')}
          </Button>
        </div>
      )}

      <div id={historyId}>
        {showHistory ? <RateHistory code={rate.code} locale={locale} /> : null}
      </div>
    </li>
  );
};

const RateHistory: React.FC<{ code: string; locale: string }> = ({ code, locale }) => {
  const { t } = useTranslation();
  const changes = useExchangeRateChanges(code);
  const rows = changes.data?.pages.flatMap((page) => page.changes) ?? [];

  if (changes.isLoading) {
    return (
      <p className="text-xs" role="status">
        {t('settings.currencies.loading')}
      </p>
    );
  }
  if (changes.isError) {
    return (
      <p className="text-xs" role="alert">
        {t('settings.currencies.historyFailed')}
      </p>
    );
  }
  if (rows.length === 0) {
    return <p className="text-xs">{t('settings.currencies.noHistory')}</p>;
  }
  return (
    <div className="space-y-2 rounded-lg p-3" style={{ background: 'var(--dash-hover)' }}>
      <ol className="space-y-2">
        {rows.map((change) => (
          <li key={change.id} className="text-xs">
            <span className="font-medium">{t(`settings.currencies.change.${change.source}`)}</span>
            {' · '}
            <span dir="ltr">
              {`${change.previousRate ? formatRate(change.previousRate, locale) : t('settings.currencies.none')} → ${
                change.rate ? formatRate(change.rate, locale) : t('settings.currencies.none')
              }`}
            </span>
            {' · '}
            <span>{formatWhen(change.changedAt, locale)}</span>
          </li>
        ))}
      </ol>
      {changes.hasNextPage ? (
        <Button
          variant="ghost"
          size="sm"
          className={TOUCH}
          disabled={changes.isFetchingNextPage}
          onClick={() => void changes.fetchNextPage()}
        >
          {t('settings.currencies.loadMore')}
        </Button>
      ) : null}
    </div>
  );
};

export default Currencies;

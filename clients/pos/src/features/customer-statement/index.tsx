import React, { useState } from 'react';
import { Navigate, useParams } from 'react-router-dom';
import { AlertTriangle, Copy, MessageCircle, ReceiptText } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import ScreenLayout from '../../layouts/ScreenLayout';
import EmptyState from '../../shared/components/EmptyState';
import Skeleton from '../../shared/components/Skeleton';
import { useSettingsStore } from '../../shared/stores/settingsStore';
import { formatExactCurrency } from '../../shared/utils/format';
import { isTauri } from '../../shared/utils/platform';
import { localDate } from '../day-summary/cashDrawerSummary';
import type { CurrencyStatement } from './statementApi';
import {
  balanceText,
  lineDay,
  lineTitle,
  signedAmount,
  statementDay,
  statementMessage,
  whatsAppLink,
} from './statementText';
import { useCustomerStatement, type StatementPeriod } from './useCustomerStatement';

const fieldClass =
  'h-11 min-w-0 rounded-lg border border-pos-border bg-white/8 px-3 text-base text-pos-text outline-none focus:border-white/25';
const actionClass =
  'inline-flex h-11 items-center justify-center gap-2 whitespace-nowrap rounded-lg px-4 text-sm font-semibold';

const DEFAULT_MONTHS = 3;

export function defaultStatementPeriod(now: Date = new Date()): StatementPeriod {
  // The first of the month, so counting months back never lands on a day the
  // earlier month does not have.
  const start = new Date(now.getFullYear(), now.getMonth() - DEFAULT_MONTHS, 1);
  return { from: localDate(start), to: '' };
}

interface CurrencySectionProps {
  statement: CurrencyStatement;
  /** The last day of a period that ended; null while it runs to now. */
  endedOn: string | null;
}

const CurrencySection: React.FC<CurrencySectionProps> = ({ statement, endedOn }) => {
  const { t, i18n } = useTranslation();
  const { currency } = statement;
  const headingId = `statement-${currency}`;
  return (
    <section
      aria-labelledby={headingId}
      className="overflow-hidden rounded-lg border border-pos-border bg-pos-card"
    >
      <header className="space-y-1 border-b border-pos-border p-4">
        <h2 id={headingId} className="text-xs font-semibold text-pos-muted">
          {currency}
        </h2>
        {endedOn !== null && (
          <p className="text-sm text-pos-muted">
            {t('customerStatement.balanceOn', { date: statementDay(endedOn, i18n.language) })}
          </p>
        )}
        <p className="text-xl font-bold tabular-nums text-pos-text">
          {balanceText(statement.closing, currency, t, 'till')}
        </p>
        {statement.owed !== 0 && statement.storeCredit !== 0 && (
          <p className="text-sm text-pos-muted">
            {t('customerStatement.breakdown', {
              owed: formatExactCurrency(statement.owed, currency),
              credit: formatExactCurrency(statement.storeCredit, currency),
            })}
          </p>
        )}
      </header>
      <ol className="divide-y divide-pos-border">
        <li className="flex items-baseline justify-between gap-3 px-4 py-3 text-sm text-pos-muted">
          <span>{t('customerStatement.opening')}</span>
          <span className="text-end tabular-nums">
            {balanceText(statement.opening, currency, t, 'till')}
          </span>
        </li>
        {statement.lines.map((line, index) => (
          <li
            key={`${index}-${line.date}-${line.kind}`}
            className="flex items-baseline justify-between gap-3 px-4 py-3"
          >
            <span className="min-w-0">
              <span className="block break-words text-sm font-semibold text-pos-text">
                {lineTitle(line, t)}
              </span>
              <time dateTime={line.date} className="text-xs text-pos-muted">
                {lineDay(line.date, i18n.language, t)}
              </time>
            </span>
            <span className="shrink-0 text-end">
              <span className="block text-sm font-semibold tabular-nums text-pos-text">
                <bdi dir="ltr">{signedAmount(line.amount, currency)}</bdi>
              </span>
              <span className="text-xs tabular-nums text-pos-muted">
                {balanceText(line.balance, currency, t, 'till')}
              </span>
            </span>
          </li>
        ))}
      </ol>
    </section>
  );
};

const StatementView: React.FC<{ customerId: string }> = ({ customerId }) => {
  const { t, i18n } = useTranslation();
  const [period, setPeriod] = useState<StatementPeriod>(defaultStatementPeriod);
  const businessName = useSettingsStore((s) => s.business.name.trim());
  const { statement, loading, error, tooLong, mismatch, hasRegister, reload } = useCustomerStatement(
    customerId,
    period
  );
  const today = localDate();
  const endedOn = period.to !== '' && period.to < today ? period.to : null;
  const hasLines = statement !== null && statement.statements.length > 0;
  const message = hasLines
    ? statementMessage(
        {
          statement,
          businessName,
          from: period.from,
          to: period.to || today,
          today,
          language: i18n.language,
        },
        t
      )
    : '';

  const copy = async (): Promise<void> => {
    try {
      await navigator.clipboard.writeText(message);
      toast.success(t('customerStatement.copied'));
    } catch {
      toast.error(t('customerStatement.copyFailed'));
    }
  };

  return (
    <ScreenLayout title={t('customerStatement.title')} subtitle={statement?.name}>
      <div className="max-w-3xl space-y-4 p-4 md:p-5">
        <div className="grid grid-cols-2 gap-3 sm:flex sm:flex-wrap sm:items-end">
          <label className="flex min-w-0 flex-col gap-1 text-xs text-pos-muted">
            {t('customerStatement.from')}
            <input
              type="date"
              value={period.from}
              max={period.to || today}
              onChange={(e) => {
                const from = e.target.value;
                if (from) setPeriod((current) => ({ ...current, from }));
              }}
              className={fieldClass}
            />
          </label>
          <label className="flex min-w-0 flex-col gap-1 text-xs text-pos-muted">
            {t('customerStatement.to')}
            <input
              type="date"
              value={period.to || today}
              min={period.from}
              max={today}
              onChange={(e) => {
                // Today means up to now, whatever day the server is on.
                const to = e.target.value === today ? '' : e.target.value;
                setPeriod((current) => ({ ...current, to }));
              }}
              className={fieldClass}
            />
          </label>
          {hasLines && (
            <div className="col-span-2 flex flex-wrap gap-2 sm:ms-auto">
              {/* The desktop shell opens no outside links, so there the message is copied. */}
              {!isTauri() && (
                <a
                  href={whatsAppLink(statement.phone, message)}
                  target="_blank"
                  rel="noopener noreferrer"
                  className={`${actionClass} flex-auto bg-pos-text text-pos-bg`}
                >
                  <MessageCircle className="h-4 w-4" aria-hidden="true" />
                  {t('customerStatement.sendWhatsApp')}
                </a>
              )}
              <button
                type="button"
                onClick={() => void copy()}
                className={`${actionClass} flex-auto bg-white/10 text-pos-text hover:bg-white/20`}
              >
                <Copy className="h-4 w-4" aria-hidden="true" />
                {t('customerStatement.copy')}
              </button>
            </div>
          )}
        </div>

        {loading ? (
          <Skeleton rows={5} />
        ) : !hasRegister ? (
          <EmptyState icon={AlertTriangle} title={t('customerStatement.noRegister')} />
        ) : tooLong ? (
          <EmptyState
            icon={AlertTriangle}
            title={t('customerStatement.tooLong')}
            message={t('customerStatement.tooLongHint')}
          />
        ) : error !== null ? (
          <div className="space-y-3">
            <EmptyState
              icon={AlertTriangle}
              title={t(mismatch ? 'customerStatement.mismatch' : 'customerStatement.loadFailed')}
              message={mismatch ? t('customerStatement.mismatchHint') : error || undefined}
            />
            <div className="flex justify-center">
              <button
                type="button"
                onClick={reload}
                className={`${actionClass} bg-white/10 text-pos-text hover:bg-white/20`}
              >
                {t('customerStatement.retry')}
              </button>
            </div>
          </div>
        ) : !hasLines ? (
          <EmptyState icon={ReceiptText} title={t('customerStatement.empty')} />
        ) : (
          statement.statements.map((one) => (
            <CurrencySection key={one.currency} statement={one} endedOn={endedOn} />
          ))
        )}
      </div>
    </ScreenLayout>
  );
};

// Statements ship dark behind the POS Register flag; nothing is read while it
// is off.
const CustomerStatementScreen: React.FC = () => {
  const enabled = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  const { customerId = '' } = useParams();
  if (!enabled || !/^[1-9]\d*$/.test(customerId)) return <Navigate to="/" replace />;
  return <StatementView key={customerId} customerId={customerId} />;
};

export default CustomerStatementScreen;

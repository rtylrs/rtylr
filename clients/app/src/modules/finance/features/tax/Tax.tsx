import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { pageTitle } from '../../shared/lib/pageTitle';
import { HelmetContainer } from '@voxire/components';
import { motion } from 'motion/react';
import { Check, Plus } from 'lucide-react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { getOneKitErrorMessage } from '@voxire/api';
import {
  useTaxConfig,
  useCreateTaxConfig,
  useSetDefaultTaxConfig,
} from '../../shared/hooks/useTax';
import { canFinancePermission } from '../../shared/lib/financePermissions';
import PageHeader from '../../shared/components/PageHeader';
import { SkeletonRow } from '../../shared/components/Skeleton';
import { cardStyle, ghostBtn, inputStyle, labelStyle, primaryBtn } from '../../shared/lib/tokens';

/**
 * Tax rates the business charges on invoices and quotes. The service can
 * add a rate and choose the default, but not edit or remove one. The default
 * is the rate new invoice lines start with (Finance settings reads it); a
 * business has at most one, and once it has one it always has one.
 */
const Tax: React.FC = () => {
  const { t } = useTranslation('financeCommon');
  const { data: rates = [], isLoading, isError, refetch } = useTaxConfig();
  const createRate = useCreateTaxConfig();
  const setDefault = useSetDefaultTaxConfig();
  const canManageTax = canFinancePermission('finance:tax:configure');
  const [name, setName] = useState('');
  const [rate, setRate] = useState('');
  const [asDefault, setAsDefault] = useState(false);
  const hasDefault = rates.some((r) => r.isDefault);

  const makeDefault = async (id: string): Promise<void> => {
    try {
      await setDefault.mutateAsync(id);
      toast.success(t('financeTax.defaultChanged'));
    } catch (error) {
      toast.error(getOneKitErrorMessage(error, t('financeErrors.generic')));
    }
  };

  const addRate = async (): Promise<void> => {
    const parsed = Number(rate);
    if (
      !name.trim() ||
      rate.trim() === '' ||
      !Number.isFinite(parsed) ||
      parsed < 0 ||
      parsed > 100
    ) {
      toast.error(t('financeTax.ratesInvalid'));
      return;
    }
    try {
      await createRate.mutateAsync({ name: name.trim(), rate: parsed, isDefault: asDefault });
      toast.success(t('financeTax.rateAdded'));
      setName('');
      setRate('');
      setAsDefault(false);
    } catch (error) {
      toast.error(getOneKitErrorMessage(error, t('financeErrors.generic')));
    }
  };

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      transition={{ duration: 0.25 }}
      style={{ display: 'flex', flexDirection: 'column', gap: 20 }}
    >
      <HelmetContainer title={pageTitle(t('financeTax.ratesTitle'))} />
      <PageHeader
        guide="finance.tax"
        title={t('financeTax.ratesTitle')}
        subtitle={t('financeTax.ratesSubtitle')}
      />

      {!isLoading && !isError && rates.length > 0 && !hasDefault && (
        <div
          role="status"
          style={{
            ...cardStyle,
            padding: '12px 16px',
            fontSize: 13,
            color: 'var(--hub-text)',
            background: 'var(--finance-warning-soft)',
            borderColor: 'var(--finance-warning)',
          }}
        >
          {t(canManageTax ? 'financeTax.noDefault' : 'financeTax.noDefaultReadOnly')}
        </div>
      )}

      <div style={{ ...cardStyle, overflow: 'hidden' }}>
        {isLoading ? (
          <div style={{ padding: 20 }}>
            <SkeletonRow />
          </div>
        ) : isError ? (
          <div
            role="alert"
            style={{ padding: 20, display: 'flex', flexDirection: 'column', gap: 12 }}
          >
            <p style={{ margin: 0, fontSize: 13, color: 'var(--hub-text)' }}>
              {t('financeErrors.generic')}
            </p>
            <button
              type="button"
              style={{ ...ghostBtn, alignSelf: 'flex-start' }}
              onClick={() => void refetch()}
            >
              {t('financeCommon.refresh')}
            </button>
          </div>
        ) : rates.length === 0 ? (
          <div style={{ padding: 20 }}>
            <h3 style={{ margin: 0, fontSize: 14, fontWeight: 600, color: 'var(--hub-text)' }}>
              {t('financeTax.ratesEmptyTitle')}
            </h3>
            <p style={{ margin: '6px 0 0', fontSize: 13, color: 'var(--hub-text-muted)' }}>
              {t('financeTax.ratesEmptyDescription')}
            </p>
          </div>
        ) : (
          <table style={{ width: '100%', borderCollapse: 'collapse' }}>
            <thead>
              <tr style={{ borderBottom: '1px solid var(--hub-border)' }}>
                <th style={th}>{t('financeTax.rateName')}</th>
                <th style={{ ...th, textAlign: 'end' }}>{t('financeTax.rateValue')}</th>
                {/* As narrow as its badge or button, so the rate stays at the end. */}
                <th style={{ ...th, width: '1%' }}>
                  <span style={visuallyHidden}>{t('financeTax.defaultColumn')}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {rates.map((r, i) => (
                <tr
                  key={r.id ?? `${r.name}-${i}`}
                  style={{
                    borderBottom: i < rates.length - 1 ? '1px solid var(--hub-border)' : 'none',
                  }}
                >
                  <td style={{ padding: '12px 16px', fontSize: 13, color: 'var(--hub-text)' }}>
                    {r.name}
                  </td>
                  <td
                    style={{
                      padding: '12px 16px',
                      fontSize: 13,
                      fontWeight: 600,
                      textAlign: 'end',
                      color: 'var(--hub-text)',
                      fontVariantNumeric: 'tabular-nums',
                    }}
                  >
                    {r.rate}%
                  </td>
                  <td style={{ padding: '8px 16px', whiteSpace: 'nowrap' }}>
                    {r.isDefault ? (
                      <span style={defaultBadge}>
                        <Check size={12} aria-hidden /> {t('financeTax.defaultBadge')}
                      </span>
                    ) : canManageTax && r.id ? (
                      <button
                        type="button"
                        style={{ ...ghostBtn, padding: '4px 10px', fontSize: 12 }}
                        disabled={setDefault.isPending}
                        aria-label={t('financeTax.makeDefaultFor', { name: r.name })}
                        onClick={() => void makeDefault(r.id as string)}
                      >
                        {t('financeTax.makeDefault')}
                      </button>
                    ) : null}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {canManageTax && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void addRate();
          }}
          style={{
            ...cardStyle,
            padding: 20,
            display: 'flex',
            alignItems: 'flex-end',
            gap: 12,
            flexWrap: 'wrap',
          }}
        >
          <div style={{ flex: '1 1 220px' }}>
            <label style={labelStyle} htmlFor="tax-rate-name">
              {t('financeTax.rateName')}
            </label>
            <input
              id="tax-rate-name"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t('financeTax.rateNamePlaceholder')}
              style={{ ...inputStyle, marginTop: 6 }}
            />
          </div>
          <div style={{ width: 120 }}>
            <GuideBeside guide="finance.tax.rate" className="gap-4 pe-5 min-h-11">
              <label style={labelStyle} htmlFor="tax-rate-value">
                {t('financeTax.rateValue')}
              </label>
            </GuideBeside>
            <input
              id="tax-rate-value"
              type="number"
              min={0}
              max={100}
              step={0.01}
              value={rate}
              onChange={(e) => setRate(e.target.value)}
              placeholder="11"
              style={{ ...inputStyle, marginTop: 6, textAlign: 'end' }}
            />
          </div>
          <GuideBeside guide="finance.tax.default" className="gap-4 pe-5 min-h-11">
            <label
              htmlFor="tax-rate-default"
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 8,
                minHeight: 36,
                fontSize: 13,
                color: 'var(--hub-text)',
                cursor: 'pointer',
              }}
            >
              <input
                id="tax-rate-default"
                type="checkbox"
                checked={asDefault}
                onChange={(e) => setAsDefault(e.target.checked)}
              />
              {t('financeTax.addAsDefault')}
            </label>
          </GuideBeside>
          <button type="submit" style={primaryBtn} disabled={createRate.isPending}>
            <Plus size={13} /> {t('financeTax.ratesEmptyCta')}
          </button>
        </form>
      )}
    </motion.div>
  );
};

const th: React.CSSProperties = {
  padding: '10px 16px',
  textAlign: 'start',
  fontSize: 11,
  fontWeight: 600,
  textTransform: 'uppercase',
  letterSpacing: '0.07em',
  color: 'var(--hub-text-dim)',
};

const defaultBadge: React.CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  gap: 4,
  padding: '2px 8px',
  borderRadius: 999,
  fontSize: 11,
  fontWeight: 600,
  color: 'var(--finance-success)',
  background: 'var(--finance-success-soft)',
};

const visuallyHidden: React.CSSProperties = {
  position: 'absolute',
  width: 1,
  height: 1,
  overflow: 'hidden',
  clip: 'rect(0 0 0 0)',
  whiteSpace: 'nowrap',
};

export default Tax;

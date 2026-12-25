import React from 'react';
import { Trans, useTranslation } from 'react-i18next';
import MoneyDisplay from './MoneyDisplay';
import type { LineItem } from './LineItemRow';
import { priceInvoice, roundCents, type InvoiceTotals } from '../lib/invoiceTotals';

interface TaxBreakdownProps {
  items: LineItem[];
  discount?: number;
  discountType?: string | null;
}

interface TaxBucket {
  rate: number;
  taxable: number;
  tax: number;
}

function bucketize(items: LineItem[], totals: InvoiceTotals): TaxBucket[] {
  const map = new Map<number, TaxBucket>();
  items.forEach((it, i) => {
    const b = map.get(it.taxRate) ?? { rate: it.taxRate, taxable: 0, tax: 0 };
    b.taxable = roundCents(b.taxable + totals.lineTaxable[i]);
    b.tax = roundCents(b.tax + totals.lineTax[i]);
    map.set(it.taxRate, b);
  });
  return Array.from(map.values()).sort((a, b) => a.rate - b.rate);
}

const TaxBreakdown: React.FC<TaxBreakdownProps> = ({
  items,
  discount = 0,
  discountType = 'fixed',
}) => {
  const { t } = useTranslation('financeCommon');
  const totals = priceInvoice({
    items,
    discountType: discountType === 'percentage' ? 'percentage' : 'fixed',
    discountValue: Math.max(discount, 0),
    taxRate: 0,
  });
  const buckets = bucketize(items, totals);
  const { subtotal, discount: appliedDiscount, total } = totals;

  return (
    <div
      style={{
        background: 'var(--hub-card)',
        border: '1px solid var(--hub-border)',
        borderRadius: 10,
        padding: 14,
        display: 'flex',
        flexDirection: 'column',
        gap: 8,
      }}
    >
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          fontSize: 13,
          color: 'var(--hub-text-muted)',
        }}
      >
        <span>{t('financeCommon.subtotal')}</span>
        <MoneyDisplay amount={subtotal} />
      </div>
      {appliedDiscount > 0 && (
        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            fontSize: 13,
            color: 'var(--finance-warning)',
          }}
        >
          <span>{t('financeCommon.discount')}</span>
          <span>
            -<MoneyDisplay amount={appliedDiscount} />
          </span>
        </div>
      )}
      {buckets.map((b) => (
        <div
          key={b.rate}
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            fontSize: 12,
            color: 'var(--hub-text-dim)',
          }}
        >
          <span>
            <Trans
              t={t}
              i18nKey="financeCommon.taxOfAmount"
              values={{ rate: b.rate.toFixed(1) }}
              // Isolated, so a currency sign keeps its place in a right to left line.
              components={{
                amount: <MoneyDisplay amount={b.taxable} style={{ unicodeBidi: 'isolate' }} />,
              }}
            />
          </span>
          <MoneyDisplay amount={b.tax} />
        </div>
      ))}
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          paddingTop: 8,
          borderTop: '1px solid var(--hub-border)',
          fontSize: 15,
          fontWeight: 700,
          color: 'var(--hub-text)',
        }}
      >
        <span>{t('financeCommon.total')}</span>
        <MoneyDisplay amount={total} />
      </div>
    </div>
  );
};

export default TaxBreakdown;

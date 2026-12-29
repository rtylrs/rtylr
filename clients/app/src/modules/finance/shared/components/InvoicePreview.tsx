import React from 'react';
import { useTranslation } from 'react-i18next';
import MoneyDisplay from './MoneyDisplay';
import type { Currency } from '../lib/money';
import type { LineItem } from './LineItemRow';
import type { Client } from './ClientSelect';
import { useSettings } from '../lib/settings';
import { priceInvoice } from '../lib/invoiceTotals';

interface InvoicePreviewProps {
  /** Absent before the invoice is saved: the server assigns the number. */
  invoiceNumber?: string;
  client: Client | null;
  issuedDate: string;
  dueDate: string;
  items: LineItem[];
  notes?: string;
  discount?: number;
  discountType?: string | null;
  discountAmount?: number | null;
  subtotal?: number | null;
  tax?: number | null;
  total?: number | null;
  /** The invoice's own currency; the business base currency when absent. */
  currency?: Currency;
}

const InvoicePreview: React.FC<InvoicePreviewProps> = ({
  invoiceNumber,
  client,
  issuedDate,
  dueDate,
  items,
  notes,
  discount = 0,
  discountType,
  discountAmount,
  subtotal: persistedSubtotal,
  tax: persistedTax,
  total: persistedTotal,
  currency,
}) => {
  const { t } = useTranslation('financeCommon');
  const settings = useSettings();
  const calculated = priceInvoice({
    items,
    discountType: discountType === 'percentage' ? 'percentage' : 'fixed',
    discountValue: Math.max(discount, 0),
    taxRate: 0,
  });
  const subtotal = persistedSubtotal ?? calculated.subtotal;
  const tax = persistedTax ?? calculated.tax;
  const appliedDiscount = Math.max(discountAmount ?? calculated.discount, 0);
  const total = persistedTotal ?? calculated.total;

  return (
    <div
      className="min-w-0 p-3 sm:p-8 [overflow-wrap:anywhere]"
      style={{
        background: 'var(--finance-invoice-surface)',
        color: 'var(--finance-invoice-text)',
        borderRadius: 12,
        fontFamily: 'system-ui, sans-serif',
        boxShadow: '0 8px 30px var(--finance-overlay-subtle)',
      }}
    >
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'flex-start',
          flexWrap: 'wrap',
          marginBottom: 28,
        }}
      >
        <div>
          <div style={{ fontSize: 20, fontWeight: 800, color: settings.brandColor }}>
            {settings.companyName}
          </div>
          <div style={{ fontSize: 11, color: 'var(--finance-invoice-muted)' }}>
            {settings.companyEmail}
          </div>
        </div>
        <div style={{ textAlign: 'end' }}>
          <div
            style={{
              fontSize: 24,
              fontWeight: 800,
              letterSpacing: '0.04em',
              color: 'var(--finance-invoice-text)',
            }}
          >
            {t('financeInvoices.preview.heading')}
          </div>
          <div style={{ fontSize: 12, color: 'var(--finance-invoice-muted)' }}>
            {invoiceNumber ? `#${invoiceNumber}` : t('financeInvoices.preview.numberOnSave')}
          </div>
        </div>
      </div>

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 140px), 1fr))',
          gap: 24,
          marginBottom: 24,
        }}
      >
        <div>
          <div
            style={{
              fontSize: 10,
              textTransform: 'uppercase',
              color: 'var(--finance-invoice-label)',
              fontWeight: 600,
              marginBottom: 4,
            }}
          >
            {t('financeInvoices.preview.billTo')}
          </div>
          <div style={{ fontSize: 13, fontWeight: 600 }}>
            {client?.name ?? 'No client selected'}
          </div>
          <div style={{ fontSize: 11, color: 'var(--finance-invoice-muted)' }}>{client?.email}</div>
        </div>
        <div style={{ textAlign: 'end' }}>
          <div style={{ fontSize: 11, color: 'var(--finance-invoice-muted)' }}>
            Issued: <strong>{issuedDate || '-'}</strong>
          </div>
          <div style={{ fontSize: 11, color: 'var(--finance-invoice-muted)' }}>
            Due: <strong>{dueDate || '-'}</strong>
          </div>
        </div>
      </div>

      <div className="overflow-x-auto">
        <table style={{ width: '100%', borderCollapse: 'collapse', marginBottom: 20 }}>
          <thead>
            <tr style={{ borderBottom: `2px solid ${settings.brandColor}` }}>
              <th
                style={{
                  textAlign: 'start',
                  padding: '8px 4px',
                  fontSize: 10,
                  textTransform: 'uppercase',
                  color: 'var(--finance-invoice-muted)',
                }}
              >
                {t('financeInvoices.preview.description')}
              </th>
              <th
                style={{
                  textAlign: 'end',
                  padding: '8px 4px',
                  fontSize: 10,
                  textTransform: 'uppercase',
                  color: 'var(--finance-invoice-muted)',
                }}
              >
                {t('financeInvoices.preview.qty')}
              </th>
              <th
                style={{
                  textAlign: 'end',
                  padding: '8px 4px',
                  fontSize: 10,
                  textTransform: 'uppercase',
                  color: 'var(--finance-invoice-muted)',
                }}
              >
                {t('financeInvoices.preview.price')}
              </th>
              <th
                style={{
                  textAlign: 'end',
                  padding: '8px 4px',
                  fontSize: 10,
                  textTransform: 'uppercase',
                  color: 'var(--finance-invoice-muted)',
                }}
              >
                {t('financeInvoices.preview.total')}
              </th>
            </tr>
          </thead>
          <tbody>
            {items.map((it) => (
              <tr key={it.id} style={{ borderBottom: '1px solid var(--finance-invoice-border)' }}>
                <td style={{ padding: '10px 4px', fontSize: 12 }}>{it.description || 'Item'}</td>
                <td style={{ padding: '10px 4px', fontSize: 12, textAlign: 'end' }}>
                  {it.quantity}
                </td>
                <td style={{ padding: '10px 4px', fontSize: 12, textAlign: 'end' }}>
                  <MoneyDisplay amount={it.unitPrice} currency={currency} />
                </td>
                <td
                  style={{ padding: '10px 4px', fontSize: 12, textAlign: 'end', fontWeight: 600 }}
                >
                  <MoneyDisplay amount={it.quantity * it.unitPrice} currency={currency} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
        <div style={{ width: 'min(100%, 260px)' }}>
          <div
            style={{
              display: 'flex',
              justifyContent: 'space-between',
              padding: '4px 0',
              fontSize: 12,
            }}
          >
            <span style={{ color: 'var(--finance-invoice-muted)' }}>
              {t('financeInvoices.preview.subtotal')}
            </span>
            <MoneyDisplay amount={subtotal} currency={currency} />
          </div>
          {appliedDiscount > 0 && (
            <div
              style={{
                display: 'flex',
                justifyContent: 'space-between',
                padding: '4px 0',
                fontSize: 12,
                color: 'var(--finance-invoice-tax)',
              }}
            >
              <span>{t('financeInvoices.preview.discount')}</span>
              <span>
                -<MoneyDisplay amount={appliedDiscount} currency={currency} />
              </span>
            </div>
          )}
          <div
            style={{
              display: 'flex',
              justifyContent: 'space-between',
              padding: '4px 0',
              fontSize: 12,
            }}
          >
            <span style={{ color: 'var(--finance-invoice-muted)' }}>
              {t('financeInvoices.preview.tax')}
            </span>
            <MoneyDisplay amount={tax} currency={currency} />
          </div>
          <div
            style={{
              display: 'flex',
              justifyContent: 'space-between',
              padding: '10px 0 4px',
              borderTop: `2px solid ${settings.brandColor}`,
              fontSize: 15,
              fontWeight: 800,
              marginTop: 6,
            }}
          >
            <span>{t('financeInvoices.preview.total')}</span>
            <MoneyDisplay amount={total} currency={currency} />
          </div>
        </div>
      </div>

      {notes && (
        <div
          style={{
            marginTop: 24,
            padding: 12,
            background: 'var(--finance-invoice-footer)',
            borderRadius: 8,
            fontSize: 11,
            color: 'var(--finance-invoice-footer-text)',
          }}
        >
          <strong>{t('financeInvoices.preview.notes')}</strong> {notes}
        </div>
      )}
    </div>
  );
};

export default InvoicePreview;

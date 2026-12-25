import React from 'react';
import { useTranslation } from 'react-i18next';
import type { Invoice } from '../services/financeApi';

type InvoiceStatus = Invoice['status'];

const STYLE: Record<InvoiceStatus, React.CSSProperties> = {
  Draft: { background: 'var(--finance-neutral-soft)', color: 'var(--finance-text-dim)' },
  Sent: { background: 'var(--finance-info-soft)', color: 'var(--finance-info)' },
  Paid: { background: 'var(--finance-success-soft)', color: 'var(--finance-success)' },
  Overdue: { background: 'var(--finance-danger-soft)', color: 'var(--finance-danger)' },
  Cancelled: { background: 'var(--finance-neutral-soft)', color: 'var(--finance-text-dim)' },
};

/**
 * An invoice's status as the invoice list shows it, so the list and the
 * invoice's own page always read the same.
 */
const InvoiceStatusBadge: React.FC<{ status: InvoiceStatus }> = ({ status }) => {
  const { t } = useTranslation('financeCommon');
  return (
    <span
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        padding: '3px 10px',
        borderRadius: 20,
        fontSize: 11,
        fontWeight: 600,
        ...STYLE[status],
      }}
    >
      {t(`financeInvoices.status.${status.toLowerCase()}`)}
    </span>
  );
};

export default InvoiceStatusBadge;

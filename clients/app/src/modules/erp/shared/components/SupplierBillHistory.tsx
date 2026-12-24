import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronDown, ChevronRight, Receipt } from 'lucide-react';

import { SUPPLIER_BILLS_PAGE_SIZE, useSupplierBills } from '../hooks/queries/useSupplierBills';
import {
  SUPPLIER_EXPENSES_PAGE_SIZE,
  useSupplierExpenses,
} from '../hooks/queries/useSupplierExpenses';
import { formatCurrency, formatDate } from '../lib/format';
import { useErpCurrency } from '../hooks/useErpCurrency';

interface SupplierBillHistoryProps {
  supplier: { id?: string };
}

interface HistoryRow {
  key: string;
  kind: 'bill' | 'expense';
  date: string;
  label: string;
  status: string;
  amount: number;
  currency: string;
}

const SHOWN = 10;

/** What a supplier was billed and paid: its Finance bills and expenses, newest
 *  first. Nothing is read until the panel is opened, since the Suppliers page
 *  shows one per supplier. Each part is left out when Finance is absent or
 *  unreachable, so the panel never claims nothing was billed or paid. Only the
 *  newest page of each is read, so a full page is labelled as the latest. */
const SupplierBillHistory: React.FC<SupplierBillHistoryProps> = ({ supplier }) => {
  const { t } = useTranslation();
  const currency = useErpCurrency();
  const [open, setOpen] = useState(false);
  const billsQuery = useSupplierBills(supplier.id, open);
  const expensesQuery = useSupplierExpenses(supplier.id, open);
  const bills = billsQuery.data;
  const expenses = expensesQuery.data;
  const loading = open && (billsQuery.isPending || expensesQuery.isPending);
  // A full page may not be every row: say these are the latest, not the total.
  const capped =
    (bills?.length ?? 0) >= SUPPLIER_BILLS_PAGE_SIZE ||
    (expenses?.length ?? 0) >= SUPPLIER_EXPENSES_PAGE_SIZE;

  const rows: HistoryRow[] = [
    ...(bills ?? []).map((b, i) => ({
      key: `bill-${b.id ?? i}`,
      kind: 'bill' as const,
      date: b.dueDate ?? '',
      label: t('erp.supplierHistory.bill'),
      status: b.status ?? '',
      amount: b.amount ?? 0,
      currency: b.currency || currency,
    })),
    ...(expenses ?? []).map((e) => ({
      key: `expense-${e.id}`,
      kind: 'expense' as const,
      date: e.expenseDate,
      label: e.description || t('erp.supplierHistory.expense'),
      status: e.status,
      amount: e.amount,
      currency: e.currency || currency,
    })),
  ].sort((a, b) => (a.date === b.date ? 0 : a.date < b.date ? 1 : -1));

  if (!supplier.id) return null;

  let title = t('erp.supplierHistory.label');
  if (open && !loading && rows.length > 0) {
    title = capped
      ? t('erp.supplierHistory.titleLatest', { count: rows.length })
      : t('erp.supplierHistory.title', { count: rows.length });
  }

  return (
    <div style={{ marginTop: 8 }}>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 4,
          background: 'none',
          border: 'none',
          cursor: 'pointer',
          color: 'var(--hub-text-muted)',
          fontSize: 12,
          padding: '2px 0',
        }}
      >
        {open ? <ChevronDown size={13} /> : <ChevronRight size={13} className="rtl:rotate-180" />}
        <Receipt size={13} />
        {title}
      </button>
      {open && loading && (
        <p
          style={{
            margin: 0,
            paddingInlineStart: 20,
            paddingTop: 4,
            fontSize: 12,
            color: 'var(--hub-text-dim)',
          }}
        >
          {t('erp.supplierHistory.loading')}
        </p>
      )}
      {open && !loading && rows.length === 0 && (
        <p
          style={{
            margin: 0,
            paddingInlineStart: 20,
            paddingTop: 4,
            fontSize: 12,
            color: 'var(--hub-text-dim)',
          }}
        >
          {bills === null && expenses === null
            ? t('erp.supplierHistory.unavailable')
            : t('erp.supplierHistory.empty')}
        </p>
      )}
      {open && !loading && rows.length > 0 && (
        <ul style={{ listStyle: 'none', margin: 0, paddingInlineStart: 20, paddingTop: 4 }}>
          {rows.slice(0, SHOWN).map((row) => (
            <li
              key={row.key}
              style={{
                display: 'flex',
                justifyContent: 'space-between',
                alignItems: 'baseline',
                gap: 8,
                fontSize: 12,
                padding: '3px 0',
              }}
            >
              <span style={{ minWidth: 0, overflowWrap: 'anywhere' }}>
                <span style={{ color: 'var(--hub-text)' }}>{row.label}</span>
                <span style={{ color: 'var(--hub-text-dim)' }}>
                  {' · '}
                  {row.kind === 'bill'
                    ? t('erp.supplierHistory.due', { date: row.date ? formatDate(row.date) : '' })
                    : row.date
                      ? formatDate(row.date)
                      : ''}
                  {' · '}
                </span>
                <span
                  style={{
                    fontWeight: row.status === 'overdue' ? 600 : 400,
                    color: row.status === 'overdue' ? 'var(--erp-danger)' : 'var(--hub-text-muted)',
                  }}
                >
                  {t(`erp.supplierHistory.status.${row.status}`, { defaultValue: row.status })}
                </span>
              </span>
              <span style={{ whiteSpace: 'nowrap', fontVariantNumeric: 'tabular-nums' }}>
                {formatCurrency(row.amount, row.currency)}
              </span>
            </li>
          ))}
          {rows.length > SHOWN && (
            <li style={{ fontSize: 11, color: 'var(--hub-text-dim)' }}>
              {t('erp.supplierHistory.more', { count: rows.length - SHOWN })}
            </li>
          )}
          {capped && (
            <li style={{ fontSize: 11, color: 'var(--hub-text-dim)' }}>
              {t('erp.supplierHistory.latest', { count: SUPPLIER_EXPENSES_PAGE_SIZE })}
            </li>
          )}
        </ul>
      )}
    </div>
  );
};

export default SupplierBillHistory;

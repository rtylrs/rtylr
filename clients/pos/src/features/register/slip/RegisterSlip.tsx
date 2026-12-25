import React from 'react';
import { useTranslation } from 'react-i18next';
import type { RegisterEntryDetails } from '../../../shared/stores/cashDrawerStore';
import { formatCurrency, formatDate } from '../../../shared/utils/format';

/** Everything one Register entry's slip prints, all of it held on the till. */
export interface RegisterSlipData {
  clientEntryId: string;
  /** The server's id once the till knows it; the till's own id stands in until then. */
  serverId?: string;
  kind: RegisterEntryDetails['kind'];
  amount: number;
  currency: string | null;
  method: string;
  supplierName?: string;
  billNumber?: string;
  purchaseOrderNumber?: string;
  referenceNumber?: string;
  receiptName?: string;
  description?: string;
  cashierName?: string;
  occurredAt: string;
  businessName?: string;
  locationName?: string;
}

const KIND_LABEL: Record<RegisterSlipData['kind'], string> = {
  supplier_payment: 'register.types.supplierPayment',
  expense: 'register.types.expense',
  paid_out: 'register.types.paidOut',
  cash_in: 'register.types.cashIn',
  top_up: 'register.types.topUp',
  drop: 'register.types.drop',
};

const KNOWN_METHODS = new Set(['cash', 'card', 'whish', 'omt']);

interface Row {
  label: string;
  value: string;
  /** Numbers and ids read left to right in every language. */
  ltr?: boolean;
}

/** The paper slip of one Register entry, for the cashier and whoever took or gave the cash. */
const RegisterSlip: React.FC<{ slip: RegisterSlipData }> = ({ slip }) => {
  const { t, i18n } = useTranslation();
  const method = KNOWN_METHODS.has(slip.method)
    ? t(`register.slip.methods.${slip.method}`)
    : slip.method;
  const rows: Row[] = [
    { label: t('register.slip.type'), value: t(KIND_LABEL[slip.kind]) },
    {
      label: t('register.slip.amount'),
      value: slip.currency
        ? formatCurrency(slip.amount, slip.currency)
        : formatCurrency(slip.amount),
      ltr: true,
    },
    { label: t('register.slip.method'), value: method },
  ];
  const optional: [string, string | undefined, boolean?][] = [
    [t('register.slip.supplier'), slip.supplierName],
    [t('register.slip.bill'), slip.billNumber, true],
    [t('register.slip.purchaseOrder'), slip.purchaseOrderNumber, true],
    [t('register.slip.reference'), slip.referenceNumber, true],
    [t('register.slip.issuedBy'), slip.receiptName],
    [t('register.slip.description'), slip.description],
    [t('register.slip.cashier'), slip.cashierName],
  ];
  for (const [label, value, ltr] of optional) {
    if (value?.trim()) rows.push({ label, value: value.trim(), ltr });
  }
  rows.push({ label: t('register.slip.time'), value: formatDate(slip.occurredAt, i18n.language) });

  return (
    <article
      dir={i18n.dir()}
      lang={i18n.language}
      aria-label={t('register.slip.title')}
      className="register-slip mx-auto w-full max-w-[320px] bg-white p-4 text-xs text-black"
    >
      <header className="text-center">
        {slip.businessName && <p className="text-sm font-bold">{slip.businessName}</p>}
        {slip.locationName && <p>{slip.locationName}</p>}
        <p className="mt-1 font-bold uppercase">{t('register.slip.title')}</p>
      </header>
      <div className="my-2 border-t border-dashed border-black" />
      <dl className="space-y-1">
        {rows.map((row) => (
          <div key={row.label} className="flex items-start justify-between gap-3">
            <dt className="shrink-0">{row.label}</dt>
            <dd className="min-w-0 break-words text-end font-semibold" dir={row.ltr ? 'ltr' : undefined}>
              {row.value}
            </dd>
          </div>
        ))}
        <div className="pt-1">
          <dt>{t('register.slip.entryNumber')}</dt>
          <dd className="break-all font-mono" dir="ltr">
            {slip.serverId ?? slip.clientEntryId}
          </dd>
        </div>
      </dl>
      <div className="mt-8 space-y-8">
        <div>
          <div className="h-6 border-b border-black" />
          <p className="mt-1">{t('register.slip.cashierSignature')}</p>
        </div>
        <div>
          <div className="h-6 border-b border-black" />
          <p className="mt-1">{t('register.slip.receiverSignature')}</p>
        </div>
      </div>
    </article>
  );
};

export default RegisterSlip;

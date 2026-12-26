import { useTranslation } from 'react-i18next';
import type { MovementTotal } from '../../shared/types/pos';

// Group the exact digits returned by MySQL without rounding through a JS number.
function displayAmount(amount: string) {
  const [whole, fraction = ''] = amount.split('.');
  const decimals = fraction.replace(/0+$/, '');
  return whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',') + (decimals ? `.${decimals}` : '');
}

export default function MovementTotals({ rows, device }: { rows?: MovementTotal[]; device?: boolean }) {
  const { t } = useTranslation();
  if (!rows?.length) return null;
  return (
    <details className="col-span-full min-w-0 rounded-xl border border-pos-border bg-pos-card px-3 text-sm text-pos-text" open>
      <summary className="cursor-pointer py-3 font-semibold">
        {t(device ? 'closeSession.deviceTotals' : 'closeSession.movementTotals')}
      </summary>
      <dl className="divide-y divide-pos-border">
        {rows.map(({ currency, kind, paymentMethod, amount }) => {
          const label = kind === 'supplier_payment' ? t('register.types.supplierPayment')
            : kind === 'top_up' ? t('register.types.topUp')
            : t(`history.values.type.${kind}`, { defaultValue: kind.replace(/_/g, ' ') });
          return (
            <div key={`${currency}:${kind}:${paymentMethod}`} className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1 py-2">
              <dt className="min-w-0 break-words text-pos-muted">
                {label}
                {paymentMethod !== 'cash' && ` · ${t(`register.slip.methods.${paymentMethod}`, { defaultValue: paymentMethod })}`}
              </dt>
              <dd className="ms-auto tabular-nums"><bdi dir="ltr">{currency} {displayAmount(amount)}</bdi></dd>
            </div>
          );
        })}
      </dl>
    </details>
  );
}

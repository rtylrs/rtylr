import { useTranslation } from 'react-i18next';
import { useCartStore } from '../../shared/stores/cartStore';
import type { PaidCart } from './paidCart';

/** For a cart that was changed after its order was paid. */
export function PaidCartNotice({ paid }: { paid: PaidCart | null }): React.JSX.Element | null {
  const { t } = useTranslation();
  const serverOrderId = useCartStore((state) => state.serverOrderId);
  const newOrder = useCartStore((state) => state.newOrder);
  if (!paid || paid.closed || paid.orderId !== serverOrderId) return null;
  return (
    <div
      role="alert"
      className="rounded-xl border border-pos-border bg-pos-bg p-3.5 space-y-2.5 text-pos-text"
    >
      <p className="text-sm font-semibold">
        {t('payment.alreadyPaid.changedTitle', { number: paid.number })}
      </p>
      <p className="text-xs text-pos-muted">{t('payment.alreadyPaid.changedText')}</p>
      <button
        type="button"
        onClick={newOrder}
        className="min-h-11 w-full rounded-lg bg-pos-text px-3 text-sm font-semibold text-pos-bg"
      >
        {t('payment.alreadyPaid.startNew')}
      </button>
    </div>
  );
}

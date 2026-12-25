import { useTranslation } from 'react-i18next';
import type {
  CashMovementPayload,
  QueuedCashMovementAction,
} from '../../shared/stores/cashMovementQueueStore';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { formatCurrency } from '../../shared/utils/format';

/** What a queued cash entry is called, and its amount in its own currency. */
export function useQueuedCashText() {
  const { t } = useTranslation();
  const drawerCurrency = useTillCurrencyStore((s) => s.drawerCurrency) ?? undefined;

  const actionLabel = (action: QueuedCashMovementAction): string => {
    switch (action) {
      case 'drop':
        return t('offlineQueue.cashAction.drop');
      case 'paid_out':
        return t('offlineQueue.cashAction.paidOut');
      case 'paid_in':
        return t('offlineQueue.cashAction.paidIn');
      case 'expense':
        return t('offlineQueue.cashAction.expense');
      case 'swap':
        return t('offlineQueue.cashAction.swap');
      case 'void':
        return t('offlineQueue.cashAction.void');
    }
  };

  const amountText = ({ amount, currency, swap }: CashMovementPayload): string =>
    swap
      ? t('offlineQueue.swapAmounts', {
          out: formatCurrency(swap.out_amount, swap.out_currency),
          in: formatCurrency(swap.in_amount, swap.in_currency),
        })
      : formatCurrency(amount ?? 0, currency ?? drawerCurrency);

  return { actionLabel, amountText };
}

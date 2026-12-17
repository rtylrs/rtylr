import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { useSessionCloseQueueStore, type CountDifference } from '../../shared/stores/sessionCloseQueueStore';
import { formatCurrency } from '../../shared/utils/format';

/** Keeps an amount in one piece inside Arabic text. */
const isolated = (text: string): string => `\u2068${text}\u2069`;

/**
 * Shows every close the server had recorded with another count, on whatever
 * screen the till is, until the cashier dismisses it. It comes back after a
 * reload.
 */
export function useCloseCountNotices(): void {
  const { t } = useTranslation();
  const notices = useSessionCloseQueueStore((s) => s.countNotices);
  const dismiss = useSessionCloseQueueStore((s) => s.dismissCountNotice);

  useEffect(() => {
    const list = (differences: CountDifference[], which: 'sent' | 'recorded'): string =>
      differences
        .map(({ currency, [which]: amount }) =>
          amount === null ? t('closeSession.notCounted', { currency }) : isolated(formatCurrency(amount, currency))
        )
        .join(' · ');
    for (const { id, differences } of notices) {
      toast.warning(t('closeSession.otherCountTitle'), {
        id,
        description: t('closeSession.otherCount', {
          recorded: list(differences, 'recorded'),
          sent: list(differences, 'sent'),
        }),
        duration: Infinity,
        // Only the button, so a swipe or a change of business never counts as read.
        dismissible: false,
        action: { label: t('closeSession.otherCountSeen'), onClick: () => dismiss(id) },
      });
    }
    // Another business's notices leave with its queue.
    return () => {
      const kept = useSessionCloseQueueStore.getState().countNotices;
      notices.filter(({ id }) => !kept.some((notice) => notice.id === id)).forEach(({ id }) => toast.dismiss(id));
    };
  }, [notices, dismiss, t]);
}

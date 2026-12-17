import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { useQueueWarningStore } from '../../shared/stores/queueWarningStore';

const NOT_STORED = 'queue-not-stored';
const OTHER_TAB = 'queue-waits-for-tab';

/**
 * Tells the cashier, on whatever screen the till is, that the browser did not
 * store a waiting entry, or that another tab keeps this one from sending. Each
 * leaves by itself once it is over.
 */
export function useQueueWarnings(): void {
  const { t } = useTranslation();
  const notStored = useQueueWarningStore((s) => Object.values(s.notStored).reduce((sum, count) => sum + count, 0));
  const waitsForTab = useQueueWarningStore((s) => s.waitsForTab);

  useEffect(() => {
    if (notStored === 0) return;
    toast.warning(t('offlineQueue.notStoredTitle'), {
      id: NOT_STORED,
      description: t('offlineQueue.notStored'),
      duration: Infinity,
      action: { label: t('offlineQueue.warningSeen'), onClick: () => undefined },
    });
  }, [notStored, t]);

  useEffect(() => {
    if (!waitsForTab) return;
    toast.warning(t('offlineQueue.otherTabTitle'), {
      id: OTHER_TAB,
      description: t('offlineQueue.otherTab'),
      duration: Infinity,
      action: { label: t('offlineQueue.warningSeen'), onClick: () => undefined },
    });
  }, [waitsForTab, t]);

  const anyNotStored = notStored > 0;
  useEffect(() => (anyNotStored ? () => void toast.dismiss(NOT_STORED) : undefined), [anyNotStored]);
  useEffect(() => (waitsForTab ? () => void toast.dismiss(OTHER_TAB) : undefined), [waitsForTab]);
}

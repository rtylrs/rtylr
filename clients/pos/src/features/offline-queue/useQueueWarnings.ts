import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { countNotStored, useQueueWarningStore } from '../../shared/stores/queueWarningStore';

const OTHER_TAB = 'queue-waits-for-tab';

const ask = (event: BeforeUnloadEvent): void => {
  if (!useQueueWarningStore.getState().mayLose) event.preventDefault();
};

/**
 * On whatever screen the till is: the browser asks before it reloads or closes
 * a tab with entries it did not store, and the cashier is told when another tab
 * keeps this one from sending. `NotStoredBanner` shows the first of the two.
 */
export function useQueueWarnings(): void {
  const { t } = useTranslation();
  const losesEntries = useQueueWarningStore((s) => countNotStored(s) > 0);
  const waitsForTab = useQueueWarningStore((s) => s.waitsForTab);

  useEffect(() => {
    if (!losesEntries) return;
    window.addEventListener('beforeunload', ask);
    return () => window.removeEventListener('beforeunload', ask);
  }, [losesEntries]);

  useEffect(() => {
    if (!waitsForTab) return;
    toast.warning(t('offlineQueue.otherTabTitle'), {
      id: OTHER_TAB,
      description: t('offlineQueue.otherTab'),
      duration: Infinity,
      action: { label: t('offlineQueue.warningSeen'), onClick: () => undefined },
    });
  }, [waitsForTab, t]);

  useEffect(() => (waitsForTab ? () => void toast.dismiss(OTHER_TAB) : undefined), [waitsForTab]);
}

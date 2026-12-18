import React from 'react';
import { AlertTriangle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { countNotStored, useQueueWarningStore } from '../../shared/stores/queueWarningStore';

/** Stays until everything that waits is stored or sent: until then a reload loses it. */
const NotStoredBanner: React.FC = () => {
  const { t } = useTranslation();
  const isShown = useQueueWarningStore((s) => countNotStored(s) > 0);
  if (!isShown) return null;
  return (
    <div
      role="alert"
      className="shrink-0 px-4 py-2.5 bg-amber-500/15 border-b border-amber-500/40 text-pos-text flex items-start gap-2.5"
    >
      <AlertTriangle className="h-4 w-4 shrink-0 mt-0.5 text-amber-500" aria-hidden="true" />
      <div className="text-xs leading-relaxed">
        <div className="font-semibold">{t('offlineQueue.notStoredTitle')}</div>
        <div>{t('offlineQueue.notStored')}</div>
      </div>
    </div>
  );
};

export default NotStoredBanner;

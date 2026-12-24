import React from 'react';
import { AlertTriangle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useIsNotStored } from '../../shared/stores/queueWarningStore';

/** Marks an entry of the queue that only this tab has. */
const NotStoredMark: React.FC<{ id: string }> = ({ id }) => {
  const { t } = useTranslation();
  if (!useIsNotStored(id)) return null;
  return (
    <div className="flex items-center gap-1 text-xs font-semibold text-pos-text mt-1">
      <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-amber-500" aria-hidden="true" />
      {t('offlineQueue.notStoredTitle')}
    </div>
  );
};

export default NotStoredMark;

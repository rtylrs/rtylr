import React from 'react';
import { useLiveQuery } from 'dexie-react-hooks';
import { useTranslation } from 'react-i18next';
import { db } from '../services/db';
import { useOfflineQueueStore } from '../stores/offlineQueueStore';
import { useSessionCloseQueueStore } from '../stores/sessionCloseQueueStore';
import { useCashMovementQueueStore } from '../stores/cashMovementQueueStore';
import { useStockUseQueueStore } from '../stores/stockUseQueueStore';
import { withoutDismissed } from '../stores/undoneEntries';

const OfflineBadge: React.FC = () => {
  const { t } = useTranslation();
  const online = useOfflineQueueStore((s) => s.online);
  const orderQueueSize = useOfflineQueueStore((s) => s.queue.length);
  const sessionCloseQueueSize = useSessionCloseQueueStore((s) => s.queue.length);
  const cashMovementQueueSize = useCashMovementQueueStore((s) => withoutDismissed(s.queue).length);
  const stockUseQueueSize = useStockUseQueueStore((s) => s.queue.length);
  const apiMutationQueueSize =
    useLiveQuery(
      () => db.apiMutations.where('status').anyOf('pending', 'syncing', 'failed').count(),
      [],
      0
    ) ?? 0;
  const queueSize =
    orderQueueSize +
    sessionCloseQueueSize +
    cashMovementQueueSize +
    stockUseQueueSize +
    apiMutationQueueSize;
  if (online && queueSize === 0) return null;
  return (
    <div
      className={`inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[11px] font-semibold ${
        online
          ? 'bg-amber-500/15 text-amber-300 border border-amber-500/30'
          : 'bg-red-500/15 text-red-300 border border-red-500/30'
      }`}
    >
      <span className={`w-2 h-2 rounded-full ${online ? 'bg-amber-400' : 'bg-red-400'}`} />
      {online
        ? t('shared.offlineBadge.pendingSync', { total: queueSize })
        : t('shared.offlineBadge.offline')}
    </div>
  );
};

export default OfflineBadge;

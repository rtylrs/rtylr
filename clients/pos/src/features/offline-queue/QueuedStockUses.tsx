import React, { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import ConfirmModal from '../../shared/components/ConfirmModal';
import { builtInReasonKey } from '../../shared/services/reasons/reasonChoice';
import { useEmployeeSessionStore, type Employee } from '../../shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useStockUseQueueStore, type QueuedStockUse } from '../../shared/stores/stockUseQueueStore';
import { formatDate } from '../../shared/utils/format';
import type { StockUseKind } from '../register/registerTypes';
import { syncPendingStockDiscards } from '../register/stock-use/stockDiscardSync';
import { USE_REASONS } from '../register/stock-use/stockUseEntry';
import NotStoredMark from './NotStoredMark';
import { oldestFirst } from './queueOrder';
import { sendOneStockUse } from './sendQueues';

const KIND_LABEL: Record<StockUseKind, string> = {
  waste: 'register.types.waste',
  staff_meal: 'register.types.staffMeal',
  used_in_service: 'register.types.usedInService',
};

const stateKey = ({ status, unanswered }: QueuedStockUse): string => {
  if (status !== 'failed') return 'offlineQueue.stockUseWaiting';
  return unanswered ? 'offlineQueue.stockUseUnanswered' : 'offlineQueue.stockUseRefused';
};

const isKind = (kind: string | undefined): kind is StockUseKind => kind !== undefined && kind in KIND_LABEL;

/**
 * Whether this employee may discard the entry: their own, or anyone's for a
 * manager. The role is the PIN employee's, not that of the till's account.
 */
const mayDiscard = (entry: QueuedStockUse, employee: Employee | null): boolean =>
  employee !== null && (employee.role === 'manager' || employee.id === entry.employeeId);

/** Waste, staff meals and stock used in service that the server does not have yet. */
const QueuedStockUses: React.FC<{ entries: QueuedStockUse[] }> = ({ entries }) => {
  const { t, i18n } = useTranslation();
  const online = useOfflineQueueStore((s) => s.online);
  const [sendingId, setSendingId] = useState<string | null>(null);
  const [removingId, setRemovingId] = useState<string | null>(null);
  const employee = useEmployeeSessionStore((s) => s.employee);
  const canRemove = (id: string | null, among: QueuedStockUse[], by: Employee | null): boolean =>
    among.some((entry) => entry.id === id && entry.status === 'failed' && mayDiscard(entry, by));
  const removing = canRemove(removingId, entries, employee);
  // The question goes when the entry is sent again or somebody else signs in, and does not come back by itself.
  useEffect(() => {
    if (!removing) setRemovingId(null);
  }, [removing]);
  if (entries.length === 0) return null;

  const reasonText = ({ useKind, reason }: QueuedStockUse['request']): string | null => {
    if (!reason) return null;
    const list = isKind(useKind) ? USE_REASONS[useKind] : null;
    const key = list && builtInReasonKey(list, reason);
    return key ? t(key) : reason;
  };

  const send = async (id: string): Promise<void> => {
    if (sendingId) return;
    setSendingId(id);
    try {
      const synced = await sendOneStockUse(id);
      if (synced) toast.success(t('offlineQueue.entrySynced'));
      else if (synced === false) toast.error(t('offlineQueue.retryFailed'));
    } finally {
      setSendingId(null);
    }
  };

  const removeEntry = (): void => {
    const { latest, discard } = useStockUseQueueStore.getState();
    const by = useEmployeeSessionStore.getState().employee;
    // Another tab may be sending it again by now.
    if (removingId && canRemove(removingId, latest(), by)) {
      discard(removingId, by?.operatorToken ?? null);
      void syncPendingStockDiscards().catch(() => undefined);
    }
    setRemovingId(null);
  };

  return (
    <>
      <ul aria-label={t('offlineQueue.stockUses')} className="space-y-2">
        {oldestFirst(entries).map((entry) => {
          const kind = entry.request.useKind;
          const details = [
            formatDate(entry.request.occurredAt ?? entry.queuedAt, i18n.language),
            entry.cashierName,
            entry.staffName && t('offlineQueue.stockUseFor', { name: entry.staffName }),
            reasonText(entry.request),
            entry.request.note,
          ].filter((detail): detail is string => Boolean(detail));
          return (
            <li
              key={entry.id}
              className="p-4 rounded-xl bg-pos-card border border-pos-border flex items-center justify-between gap-3"
            >
              <div className="min-w-0">
                <div className="text-sm font-semibold text-pos-text">
                  {isKind(kind) ? t(KIND_LABEL[kind]) : kind}
                </div>
                <div className="text-sm text-pos-text break-words">
                  <bdi>{[entry.request.quantity, entry.unit, entry.productName].filter(Boolean).join(' ')}</bdi>
                </div>
                <div className="text-xs text-pos-muted mt-1 break-words">
                  {details.map((detail, index) => (
                    <React.Fragment key={index}>
                      {index > 0 && ' · '}
                      <bdi>{detail}</bdi>
                    </React.Fragment>
                  ))}
                </div>
                <div className="text-xs font-semibold text-pos-text mt-1">
                  {t(stateKey(entry))}
                </div>
                <NotStoredMark id={entry.id} />
                {entry.status === 'failed' && entry.lastError && (
                  <div className="text-xs text-destructive mt-1 break-words">
                    <bdi>{entry.lastError}</bdi>
                  </div>
                )}
                {entry.status === 'failed' && !mayDiscard(entry, employee) && (
                  <p className="text-xs text-pos-muted mt-1">{t('offlineQueue.stockUseDiscardBy')}</p>
                )}
              </div>
              <div className="flex shrink-0 flex-col gap-2 sm:flex-row">
                {entry.status === 'failed' && mayDiscard(entry, employee) && (
                  <button
                    type="button"
                    onClick={() => setRemovingId(entry.id)}
                    disabled={sendingId !== null}
                    className="h-11 px-3 rounded-lg border border-pos-border text-pos-text text-xs font-semibold disabled:opacity-50"
                  >
                    {t('offlineQueue.discard')}
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void send(entry.id)}
                  disabled={!online || sendingId !== null}
                  aria-busy={sendingId === entry.id || undefined}
                  className="h-11 px-3 rounded-lg bg-white/10 text-pos-text text-xs font-semibold disabled:opacity-50"
                >
                  {t('offlineQueue.retry')}
                </button>
              </div>
            </li>
          );
        })}
      </ul>
      <ConfirmModal
        open={removing}
        title={t('offlineQueue.stockUseDiscardTitle')}
        message={t('offlineQueue.stockUseDiscardMessage')}
        confirmText={t('offlineQueue.discard')}
        danger
        onConfirm={removeEntry}
        onCancel={() => setRemovingId(null)}
      />
    </>
  );
};

export default QueuedStockUses;

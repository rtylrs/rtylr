import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { AlertTriangle } from 'lucide-react';
import { toast } from 'sonner';
import { canSendTwice, useCashMovementQueueStore, type QueuedCashMovement } from '../../shared/stores/cashMovementQueueStore';
import { finalUndoRefusal, queuedOriginal } from '../../shared/stores/undoneEntries';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { formatDate } from '../../shared/utils/format';
import NotStoredMark from './NotStoredMark';
import { sendOneEntry } from './sendQueues';
import { useQueuedCashText } from './useQueuedCashText';

/**
 * Cash entries the server does not have and the till does not send by itself:
 * the cashier may have typed one again, and sending both would count it twice.
 * An undo the server refused for good can only be dismissed.
 */
const FailedCashEntries: React.FC<{ entries: QueuedCashMovement[] }> = ({ entries }) => {
  const { t, i18n } = useTranslation();
  const { actionLabel, amountText } = useQueuedCashText();
  const employee = useEmployeeSessionStore((s) => s.employee);
  const online = useOfflineQueueStore((s) => s.online);
  const dismissUndo = useCashMovementQueueStore((s) => s.dismissUndo);
  const [sendingId, setSendingId] = useState<string | null>(null);

  const retryable = entries
    .filter(canSendTwice)
    .map((entry) => ({ entry, refusal: finalUndoRefusal(entry) }));
  if (retryable.length === 0) return null;

  const cashier = (entry: QueuedCashMovement): string => {
    if (entry.cashierName) return entry.cashierName;
    if (employee && employee.id === entry.userId) return employee.name;
    return t('history.unknownPerson', { id: entry.userId ?? entry.payload.employee_id });
  };

  const send = async (id: string): Promise<void> => {
    if (sendingId) return;
    setSendingId(id);
    try {
      if (await sendOneEntry(id)) {
        toast.success(t('offlineQueue.entrySynced'));
      } else {
        toast.error(t('offlineQueue.retryFailed'));
      }
    } finally {
      setSendingId(null);
    }
  };

  return (
    <section
      aria-label={t('offlineQueue.failedTitle')}
      className="rounded-xl border border-amber-500/40 bg-amber-500/10 p-4 space-y-3"
    >
      <div className="flex gap-2">
        <AlertTriangle className="h-5 w-5 shrink-0 text-amber-300" aria-hidden="true" />
        <div>
          <h2 className="text-sm font-semibold text-pos-text">{t('offlineQueue.failedTitle')}</h2>
          <p className="text-xs text-pos-muted mt-1">{t('offlineQueue.failedHint')}</p>
        </div>
      </div>
      <ul className="space-y-2">
        {retryable.map(({ entry, refusal }) => (
          <li
            key={entry.id}
            className="rounded-lg bg-pos-card border border-pos-border p-3 flex items-center justify-between gap-3"
          >
            <div className="min-w-0">
              <div className="text-sm font-semibold text-pos-text">
                {t('offlineQueue.cashMovementEntry', { action: actionLabel(entry.action) })}
              </div>
              <div className="text-sm font-bold text-pos-text">{amountText(entry.payload)}</div>
              <div className="text-xs text-pos-muted mt-1 break-words">
                <bdi>{formatDate(entry.payload.occurred_at ?? entry.queuedAt, i18n.language)}</bdi>
                {' · '}
                <bdi>{cashier(entry)}</bdi>
              </div>
              <NotStoredMark id={entry.id} />
              {entry.lastError && (
                <div className="text-xs text-destructive mt-1 break-words">
                  {t(refusal ? 'register.undo.state.refused' : 'offlineQueue.status.failed')}
                </div>
              )}
              {entry.action === 'void' && !entry.staged && (
                <p className="text-xs text-pos-text mt-1">{t(refusal ?? (queuedOriginal(entry.payload.undoes, entries) ? 'offlineQueue.undoAfterEntry' : 'offlineQueue.undoFailed'))}</p>
              )}
            </div>
            <button
              type="button"
              onClick={() => (refusal ? dismissUndo(entry.id) : void send(entry.id))}
              disabled={sendingId !== null || (!online && !refusal)}
              aria-busy={sendingId === entry.id || undefined}
              className="h-11 shrink-0 px-4 rounded-lg bg-pos-text text-pos-bg text-sm font-semibold disabled:opacity-50"
            >
              {t(refusal ? 'offlineQueue.dismiss' : 'offlineQueue.send')}
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
};

export default FailedCashEntries;

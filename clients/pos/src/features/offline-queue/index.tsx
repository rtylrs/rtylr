import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CreateOrderRequest } from '@voxire/voxie/pos/orders/v1/types';
import { WifiOff } from 'lucide-react';
import { toast } from 'sonner';
import ScreenLayout from '../../layouts/ScreenLayout';
import EmptyState from '../../shared/components/EmptyState';
import ConfirmModal from '../../shared/components/ConfirmModal';
import { useOfflineQueue } from './useOfflineQueue';
import { formatCurrency, formatDate } from '../../shared/utils/format';
import { builtInReasonKey } from '../../shared/services/reasons/reasonChoice';
import FailedCashEntries from './FailedCashEntries';
import NotStoredMark from './NotStoredMark';
import { oldestFirst } from './queueOrder';
import { countUnanswered, countWaiting } from './sessionQueue';
import { useQueuedCashText } from './useQueuedCashText';

type QueueStatus = 'pending' | 'syncing' | 'failed';

const OfflineQueueScreen: React.FC = () => {
  const { t, i18n } = useTranslation();
  const { actionLabel, amountText } = useQueuedCashText();
  const {
    queue,
    sessionCloseQueue,
    cashMovementQueue,
    totalQueued,
    online,
    retry,
    retrySessionClose,
    retryCashMovement,
    flush,
    clear,
  } = useOfflineQueue();

  const statusLabel = (status: QueueStatus): string => {
    switch (status) {
      case 'pending':
        return t('offlineQueue.status.pending');
      case 'syncing':
        return t('offlineQueue.status.syncing');
      case 'failed':
        return t('offlineQueue.status.failed');
    }
  };

  /** A built-in reason in words; anything else is shown as written. */
  const cashReason = (reason: string): string => {
    const key = builtInReasonKey('cash', reason);
    return key ? t(key) : reason;
  };

  const failedEntries = oldestFirst(cashMovementQueue.filter((q) => q.status === 'failed'));
  const waitingEntries = oldestFirst(cashMovementQueue.filter((q) => q.status !== 'failed'));
  const orderTotal = (order: CreateOrderRequest): number =>
    (order.items ?? []).reduce((sum, it) => sum + (it.unitPrice ?? 0) * (it.quantity ?? 0), 0);
  // Failed cash entries and closes are only sent by their own button.
  const canSyncAll =
    queue.length > 0 ||
    waitingEntries.length > 0 ||
    sessionCloseQueue.some((q) => q.status !== 'failed');

  const [confirmingClear, setConfirmingClear] = useState(false);
  const [closingWithout, setClosingWithout] = useState<{ id: string; left: number } | null>(null);
  const [flushing, setFlushing] = useState(false);

  const doFlush = async () => {
    if (flushing) return;
    setFlushing(true);
    try {
      const result = await flush();
      if (result.left > 0) {
        toast.warning(t('offlineQueue.syncLeft', { synced: result.synced, left: result.left }));
      } else {
        toast.success(t('offlineQueue.synced'));
      }
    } catch (error) {
      toast.error(
        error instanceof Error
          ? t('offlineQueue.syncFailedWith', { message: error.message })
          : t('offlineQueue.syncFailed'),
      );
    } finally {
      setFlushing(false);
    }
  };

  const retryWithFeedback = async (id: string, retryFn: (id: string) => Promise<boolean>) => {
    try {
      if (await retryFn(id)) {
        toast.success(t('offlineQueue.entrySynced'));
      } else {
        toast.error(t('offlineQueue.retryFailed'));
      }
    } catch (error) {
      toast.error(error instanceof Error ? error.message : t('offlineQueue.retryFailed'));
    }
  };

  const retryClose = async (id: string, anyway = false) => {
    const result = await retrySessionClose(id, anyway);
    if (result.sent) {
      toast.success(t('offlineQueue.entrySynced'));
    } else if (result.left > 0) {
      setClosingWithout({ id, left: result.left });
    } else {
      toast.error(t('offlineQueue.retryFailed'));
    }
  };

  return (
    <ScreenLayout
      title={t('offlineQueue.title')}
      subtitle={online ? t('offlineQueue.online') : t('shared.offlineBadge.offline')}
      actions={
        <div className="flex gap-2">
          <button
            onClick={doFlush}
            disabled={!online || !canSyncAll || flushing}
            className="h-10 px-4 rounded-lg bg-pos-text text-pos-bg font-semibold text-sm disabled:opacity-50"
          >
            {t('offlineQueue.syncAll')}
          </button>
          <button
            onClick={() => setConfirmingClear(true)}
            disabled={totalQueued === 0}
            className="h-10 px-4 rounded-lg bg-destructive text-white font-semibold text-sm disabled:opacity-50"
          >
            {t('offlineQueue.clear')}
          </button>
        </div>
      }
    >
      <div className="p-5 max-w-4xl space-y-4">
        <FailedCashEntries entries={failedEntries} />
        {totalQueued === 0 ? (
          <EmptyState
            icon={WifiOff}
            title={t('offlineQueue.emptyTitle')}
            message={t('offlineQueue.emptyMessage')}
          />
        ) : (
          <ul className="space-y-2">
            {oldestFirst(queue).map((q) => (
              <li
                key={q.id}
                className="p-4 rounded-xl bg-pos-card border border-pos-border flex items-center justify-between"
              >
                <div>
                  <div className="text-sm font-semibold text-pos-text">
                    {t('offlineQueue.orderEntry', { count: (q.order.items ?? []).length })}
                  </div>
                  <div className="text-xs text-pos-muted">
                    {t('offlineQueue.entryMeta', {
                      date: formatDate(q.queuedAt, i18n.language),
                      retries: q.retries,
                      status: statusLabel(q.status),
                    })}
                  </div>
                  <NotStoredMark id={q.id} />
                  {q.lastError && (
                    <div className="text-xs text-destructive mt-1">{q.lastError}</div>
                  )}
                </div>
                <div className="flex items-center gap-3">
                  <div className="text-sm font-bold text-pos-text">
                    {formatCurrency(orderTotal(q.order))}
                  </div>
                  <button
                    onClick={() => void retryWithFeedback(q.id, retry)}
                    disabled={!online}
                    className="h-10 px-3 rounded-lg bg-white/10 text-pos-text text-xs font-semibold disabled:opacity-50"
                  >
                    {t('offlineQueue.retry')}
                  </button>
                </div>
              </li>
            ))}
            {oldestFirst(sessionCloseQueue).map((q) => {
              const waiting = q.payload.sessionId ? countWaiting(q.payload.sessionId) : 0;
              const unanswered = q.payload.sessionId ? countUnanswered(q.payload.sessionId) : 0;
              return (
                <li
                  key={q.id}
                  className="p-4 rounded-xl bg-pos-card border border-pos-border flex items-center justify-between gap-3"
                >
                  <div>
                    <div className="text-sm font-semibold text-pos-text">{t('offlineQueue.sessionCloseEntry')}</div>
                    <div className="text-xs text-pos-muted">
                      {t('offlineQueue.entryMeta', {
                        date: formatDate(q.queuedAt, i18n.language),
                        retries: q.retries,
                        status: statusLabel(q.status),
                      })}
                    </div>
                    <NotStoredMark id={q.id} />
                    {q.lastError && (
                      <div className="text-xs text-destructive mt-1">{q.lastError}</div>
                    )}
                    {waiting > 0 && (
                      <p className="text-xs text-pos-text mt-1">
                        {t('offlineQueue.closeWaits', { count: waiting })}
                      </p>
                    )}
                    {unanswered > 0 && (
                      <p className="text-xs text-pos-text mt-1">
                        {t('offlineQueue.closeNeedsYou', { count: unanswered })}
                      </p>
                    )}
                  </div>
                  <div className="flex items-center gap-3">
                    <div className="text-sm font-bold text-pos-text">
                      {t('offlineQueue.variance', {
                        amount: formatCurrency(Number(q.payload.variance ?? 0)),
                      })}
                    </div>
                    <button
                      onClick={() => void retryClose(q.id)}
                      disabled={!online}
                      className="h-10 px-3 rounded-lg bg-white/10 text-pos-text text-xs font-semibold disabled:opacity-50"
                    >
                      {t('offlineQueue.retry')}
                    </button>
                  </div>
                </li>
              );
            })}
            {waitingEntries.map((q) => (
              <li
                key={q.id}
                className="p-4 rounded-xl bg-pos-card border border-pos-border flex items-center justify-between"
              >
                <div>
                  <div className="text-sm font-semibold text-pos-text">
                    {t('offlineQueue.cashMovementEntry', { action: actionLabel(q.action) })}
                  </div>
                  <div className="text-xs text-pos-muted">
                    {t('offlineQueue.entryMeta', {
                      date: formatDate(q.queuedAt, i18n.language),
                      retries: q.retries,
                      status: statusLabel(q.status),
                    })}
                  </div>
                  {q.payload.reason && (
                    <div className="text-xs text-pos-muted mt-1 break-words">
                      <bdi>{cashReason(q.payload.reason)}</bdi>
                    </div>
                  )}
                  {q.payload.note && (
                    <div className="text-xs text-pos-muted mt-1 break-words">
                      <bdi>{q.payload.note}</bdi>
                    </div>
                  )}
                  <NotStoredMark id={q.id} />
                  {q.lastError && (
                    <div className="text-xs text-destructive mt-1">{q.lastError}</div>
                  )}
                </div>
                <div className="flex items-center gap-3">
                  <div className="text-sm font-bold text-pos-text">
                    {amountText(q.payload)}
                  </div>
                  <button
                    onClick={() => void retryWithFeedback(q.id, retryCashMovement)}
                    disabled={!online}
                    className="h-10 px-3 rounded-lg bg-white/10 text-pos-text text-xs font-semibold disabled:opacity-50"
                  >
                    {t('offlineQueue.retry')}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>

      <ConfirmModal
        open={closingWithout !== null}
        title={t('closeSession.unsentTitle', { count: closingWithout?.left ?? 0 })}
        message={t('closeSession.unsentMessage')}
        confirmText={t('closeSession.closeAnyway')}
        danger
        onConfirm={() => {
          if (closingWithout) void retryClose(closingWithout.id, true);
          setClosingWithout(null);
        }}
        onCancel={() => setClosingWithout(null)}
      />

      <ConfirmModal
        open={confirmingClear}
        title={t('offlineQueue.confirmTitle')}
        message={t('offlineQueue.confirmMessage')}
        danger
        confirmText={t('offlineQueue.discard')}
        onConfirm={() => {
          clear();
          setConfirmingClear(false);
        }}
        onCancel={() => setConfirmingClear(false)}
      >
        <ul className="space-y-1 text-sm text-pos-text">
          {queue.length > 0 && (
            <li>
              {t('offlineQueue.clearOrders', {
                count: queue.length,
                amount: formatCurrency(queue.reduce((sum, q) => sum + orderTotal(q.order), 0)),
              })}
            </li>
          )}
          {oldestFirst(cashMovementQueue).map((q) => (
            <li key={q.id} className="flex justify-between gap-3">
              <span>{t('offlineQueue.cashMovementEntry', { action: actionLabel(q.action) })}</span>
              <bdi className="shrink-0 font-semibold">{amountText(q.payload)}</bdi>
            </li>
          ))}
          {sessionCloseQueue.length > 0 && (
            <li>{t('offlineQueue.clearCloses', { count: sessionCloseQueue.length })}</li>
          )}
        </ul>
      </ConfirmModal>
    </ScreenLayout>
  );
};

export default OfflineQueueScreen;

import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { WifiOff } from 'lucide-react';
import { toast } from 'sonner';
import ScreenLayout from '../../layouts/ScreenLayout';
import EmptyState from '../../shared/components/EmptyState';
import ConfirmModal from '../../shared/components/ConfirmModal';
import { useOfflineQueue } from './useOfflineQueue';
import { formatCurrency, formatDate } from '../../shared/utils/format';
import { builtInReasonKey } from '../../shared/services/reasons/reasonChoice';
import type { QueuedCashMovementAction } from '../../shared/stores/cashMovementQueueStore';

type QueueStatus = 'pending' | 'syncing' | 'failed';

const OfflineQueueScreen: React.FC = () => {
  const { t, i18n } = useTranslation();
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

  const cashActionLabel = (action: QueuedCashMovementAction): string => {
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
    }
  };

  const [confirmingClear, setConfirmingClear] = useState(false);
  const [flushing, setFlushing] = useState(false);

  const doFlush = async () => {
    if (flushing) return;
    setFlushing(true);
    try {
      const result = await flush();
      const failed = result.failed;
      if (failed > 0) {
        toast.warning(t('offlineQueue.syncPartial', { synced: result.synced, failed }));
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

  return (
    <ScreenLayout
      title={t('offlineQueue.title')}
      subtitle={online ? t('offlineQueue.online') : t('shared.offlineBadge.offline')}
      actions={
        <div className="flex gap-2">
          <button
            onClick={doFlush}
            disabled={!online || totalQueued === 0}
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
      <div className="p-5 max-w-4xl">
        {totalQueued === 0 ? (
          <EmptyState
            icon={WifiOff}
            title={t('offlineQueue.emptyTitle')}
            message={t('offlineQueue.emptyMessage')}
          />
        ) : (
          <ul className="space-y-2">
            {queue.map((q) => (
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
                  {q.lastError && (
                    <div className="text-xs text-destructive mt-1">{q.lastError}</div>
                  )}
                </div>
                <div className="flex items-center gap-3">
                  <div className="text-sm font-bold text-pos-text">
                    {formatCurrency(
                      (q.order.items ?? []).reduce(
                        (sum, it) => sum + (it.unitPrice ?? 0) * (it.quantity ?? 0),
                        0
                      )
                    )}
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
            {sessionCloseQueue.map((q) => (
              <li
                key={q.id}
                className="p-4 rounded-xl bg-pos-card border border-pos-border flex items-center justify-between"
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
                  {q.lastError && (
                    <div className="text-xs text-destructive mt-1">{q.lastError}</div>
                  )}
                </div>
                <div className="flex items-center gap-3">
                  <div className="text-sm font-bold text-pos-text">
                    {t('offlineQueue.variance', {
                      amount: formatCurrency(Number(q.payload.variance ?? 0)),
                    })}
                  </div>
                  <button
                    onClick={() => void retryWithFeedback(q.id, retrySessionClose)}
                    disabled={!online}
                    className="h-10 px-3 rounded-lg bg-white/10 text-pos-text text-xs font-semibold disabled:opacity-50"
                  >
                    {t('offlineQueue.retry')}
                  </button>
                </div>
              </li>
            ))}
            {cashMovementQueue.map((q) => (
              <li
                key={q.id}
                className="p-4 rounded-xl bg-pos-card border border-pos-border flex items-center justify-between"
              >
                <div>
                  <div className="text-sm font-semibold text-pos-text">
                    {t('offlineQueue.cashMovementEntry', { action: cashActionLabel(q.action) })}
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
                  {q.lastError && (
                    <div className="text-xs text-destructive mt-1">{q.lastError}</div>
                  )}
                </div>
                <div className="flex items-center gap-3">
                  <div className="text-sm font-bold text-pos-text">
                    {q.payload.swap
                      ? t('offlineQueue.swapAmounts', {
                          out: formatCurrency(q.payload.swap.out_amount, q.payload.swap.out_currency),
                          in: formatCurrency(q.payload.swap.in_amount, q.payload.swap.in_currency),
                        })
                      : formatCurrency(q.payload.amount ?? 0)}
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
      />
    </ScreenLayout>
  );
};

export default OfflineQueueScreen;

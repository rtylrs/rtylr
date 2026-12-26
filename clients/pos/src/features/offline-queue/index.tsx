import React, { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CreateOrderRequest } from '@voxire/voxie/pos/orders/v1/types';
import { WifiOff } from 'lucide-react';
import { toast } from 'sonner';
import ScreenLayout from '../../layouts/ScreenLayout';
import EmptyState from '../../shared/components/EmptyState';
import ConfirmModal from '../../shared/components/ConfirmModal';
import { canSendClose } from '../../shared/stores/sessionCloseQueueStore';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import {
  canSendTwice,
  useCashMovementQueueStore,
  type QueuedCashMovementAction,
} from '../../shared/stores/cashMovementQueueStore';
import { withoutDismissed } from '../../shared/stores/undoneEntries';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { activeCloseScope, closeIdentity, ownsCashEntry, ownsRefusedUndo, trustedSessionId } from '../close-session/closeIdentity';
import { readSessionCount } from '../close-session/sessionCount';
import { readableCurrency } from '../open-session/drawerAccess';
import { useCloseIdentity } from '../close-session/useCloseIdentity';
import { useOfflineQueue } from './useOfflineQueue';
import { formatCurrency, formatDate } from '../../shared/utils/format';
import { builtInReasonKey } from '../../shared/services/reasons/reasonChoice';
import FailedCashEntries from './FailedCashEntries';
import QueuedStockUses from './QueuedStockUses';
import LegacyCashReviewPanel from './LegacyCashReviewPanel';
import NotStoredMark from './NotStoredMark';
import { oldestFirst } from './queueOrder';
import { countUnanswered, countWaiting, unresolvedLegacyCash } from './sessionQueue';
import { useQueuedCashText } from './useQueuedCashText';

type QueueStatus = 'pending' | 'syncing' | 'failed';

function cashProof() {
  const drawer = useCashDrawerStore.getState();
  return drawer.opened && drawer.cashReadable && drawer.scope &&
    drawer.scope.sessionId === drawer.sessionId && drawer.sessionId === trustedSessionId() &&
    readableCurrency(drawer.scope);
}

function useQueueCashAccess(origin: string, online: boolean, needed: boolean) {
  const active = useRegisterSessionStore(s => s.activeSession);
  const revision = useRegisterSessionStore(s => s.cashRevision);
  const readable = useCashDrawerStore(s => s.cashReadable);
  const [verified, setVerified] = useState<{ generation: string; active: typeof active } | null>(null);
  const generation = JSON.stringify([origin, revision, online]);
  useEffect(() => {
    let request = 0;
    const refresh = async () => {
      const id = ++request;
      setVerified(null);
      if (!needed || !active || !trustedSessionId() || origin !== closeIdentity()) return;
      const result = online ? await readSessionCount(origin) : null;
      const allowed = !result || result.kind === 'cash' ||
        (result.kind === 'blocked' && result.reason === 'offline');
      if (id === request && allowed && cashProof() && origin === closeIdentity() &&
          active === useRegisterSessionStore.getState().activeSession) setVerified({ generation, active });
    };
    const storage = (event: StorageEvent) => {
      if ((!event.key || event.key.startsWith('pos-drawer-')) && !cashProof()) {
        request++;
        setVerified(null);
      }
    };
    void refresh();
    window.addEventListener('focus', refresh);
    window.addEventListener('online', refresh);
    window.addEventListener('storage', storage);
    return () => {
      request++;
      window.removeEventListener('focus', refresh);
      window.removeEventListener('online', refresh);
      window.removeEventListener('storage', storage);
    };
  }, [online, needed, active, origin, generation]);
  return verified?.generation === generation && verified.active === active && readable && cashProof()
    ? activeCloseScope() : null;
}

const OfflineQueueScreen: React.FC = () => {
  const { t, i18n } = useTranslation();
  const origin = useCloseIdentity();
  const { actionLabel, amountText } = useQueuedCashText();
  const {
    queue,
    sessionCloseQueue,
    cashMovementQueue,
    stockUseQueue,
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
  const cashReason = (reason: string, action: QueuedCashMovementAction): string => {
    const key = builtInReasonKey(action === 'void' ? 'correction' : 'cash', reason);
    return key ? t(key) : reason;
  };

  const held = cashMovementQueue.filter(entry => !canSendTwice(entry));
  const operator = useQueueCashAccess(origin, online, cashMovementQueue.length > held.length);
  const visible = operator ? cashMovementQueue.filter(entry => canSendTwice(entry) &&
    (ownsCashEntry(operator, entry) || ownsRefusedUndo(operator, entry))) : [];
  const hidden = cashMovementQueue.length - held.length - visible.length;
  const unchangedQueues = () => {
    if (origin !== closeIdentity()) return false;
    const latest = withoutDismissed(useCashMovementQueueStore.getState().latest());
    // The store can receive a different tab's rows before the screen re-renders.
    return JSON.stringify(latest) === JSON.stringify(cashMovementQueue) &&
      JSON.stringify(useOfflineQueueStore.getState().latest()) === JSON.stringify(queue);
  };
  const failedEntries = oldestFirst(visible.filter((q) => q.status === 'failed'));
  const waitingEntries = oldestFirst(visible.filter((q) => q.status !== 'failed'));
  const orderTotal = (order: CreateOrderRequest): number =>
    (order.items ?? []).reduce((sum, it) => sum + (it.unitPrice ?? 0) * (it.quantity ?? 0), 0);
  // Failed cash entries and closes are only sent by their own button.
  const canSyncAll =
    queue.length > 0 ||
    waitingEntries.length > 0 ||
    stockUseQueue.some((q) => q.status !== 'failed') ||
    sessionCloseQueue.some((q) => q.status !== 'failed' && canSendClose(q));

  const [confirmingClear, setConfirmingClear] = useState<{
    origin: string; cash: typeof cashMovementQueue; orders: typeof queue;
  } | null>(null);
  const canClear = queue.length > 0;
  const reviewed = canClear && confirmingClear?.origin === origin &&
    confirmingClear.cash === cashMovementQueue && confirmingClear.orders === queue;
  useEffect(() => {
    if (!reviewed) setConfirmingClear(null);
  }, [reviewed]);
  const [closingWithout, setClosingWithout] = useState<{ id: string; left: number } | null>(null);
  const [flushing, setFlushing] = useState(false);

  const doFlush = async () => {
    if (flushing || hidden || (visible.length && !cashProof()) || !unchangedQueues()) return;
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

  const heldForClose = (id: string) => {
    const session = sessionCloseQueue.find(row => row.id === id)?.payload.sessionId;
    return !!session && unresolvedLegacyCash(session) > 0;
  };

  const retryClose = async (id: string, anyway = false) => {
    const result = await retrySessionClose(id, anyway);
    if (result.sent) {
      toast.success(t('offlineQueue.entrySynced'));
    } else if (heldForClose(id)) {
      toast.error(t('offlineQueue.held.hold'));
    } else if (result.left > 0) {
      setClosingWithout({ id, left: result.left });
    } else {
      toast.error(t('offlineQueue.retryFailed'));
    }
  };

  return (
    <ScreenLayout
      title={<span className="block whitespace-normal">{t('offlineQueue.title')}</span>}
      subtitle={online ? t('offlineQueue.online') : t('shared.offlineBadge.offline')}
    >
      <div className="p-5 max-w-4xl space-y-4">
        <div className="flex flex-wrap justify-end gap-2">
          <button
            onClick={doFlush}
            disabled={!online || !canSyncAll || flushing || hidden > 0}
            className="min-h-11 min-w-11 px-4 rounded-lg bg-pos-text text-pos-bg font-semibold text-sm disabled:opacity-50"
          >
            {t('offlineQueue.syncAll')}
          </button>
          <button
            onClick={() => setConfirmingClear({ origin, cash: cashMovementQueue, orders: queue })}
            disabled={!canClear}
            className="min-h-11 min-w-11 px-4 rounded-lg bg-destructive text-white font-semibold text-sm disabled:opacity-50"
          >
            {t('offlineQueue.clear')}
          </button>
        </div>
        {hidden > 0 && (
          <p role="status" className="text-sm text-pos-muted">
            {t('offlineQueue.hiddenCash', { total: hidden })}
          </p>
        )}
        <LegacyCashReviewPanel key={origin} entries={held} online={online} />
        <FailedCashEntries entries={failedEntries} />
        <QueuedStockUses entries={stockUseQueue} />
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
              const heldCash = q.payload.sessionId ? unresolvedLegacyCash(q.payload.sessionId) : 0;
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
                    {heldCash > 0 && <p className="text-xs text-pos-text mt-1">{t('offlineQueue.held.hold')}</p>}
                    {waiting > heldCash && (
                      <p className="text-xs text-pos-text mt-1">
                        {t('offlineQueue.closeWaits', { count: waiting - heldCash })}
                      </p>
                    )}
                    {unanswered > 0 && !heldCash && (
                      <p className="text-xs text-pos-text mt-1">
                        {t('offlineQueue.closeNeedsYou', { count: unanswered })}
                      </p>
                    )}
                  </div>
                  <div className="flex items-center gap-3">
                    <button
                      onClick={() => void retryClose(q.id)}
                      disabled={!online || !canSendClose(q)}
                      className="min-h-11 min-w-11 px-3 rounded-lg bg-white/10 text-pos-text text-xs font-semibold disabled:opacity-50"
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
                      <bdi>{cashReason(q.payload.reason, q.action)}</bdi>
                    </div>
                  )}
                  {q.payload.note && (
                    <div className="text-xs text-pos-muted mt-1 break-words">
                      <bdi>{q.payload.note}</bdi>
                    </div>
                  )}
                  <NotStoredMark id={q.id} />
                  {q.lastError && (
                    <div className="text-xs text-destructive mt-1">{t('offlineQueue.retryFailed')}</div>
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
        open={closingWithout !== null && !heldForClose(closingWithout.id)}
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
        open={reviewed}
        title={t('offlineQueue.confirmTitle')}
        message={t('offlineQueue.confirmMessage')}
        danger
        confirmText={t('offlineQueue.discard')}
        onConfirm={() => {
          if (reviewed && unchangedQueues()) clear();
          setConfirmingClear(null);
        }}
        onCancel={() => setConfirmingClear(null)}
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
        </ul>
      </ConfirmModal>
    </ScreenLayout>
  );
};

export default OfflineQueueScreen;

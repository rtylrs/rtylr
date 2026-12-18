import { createOneKitClient } from '@voxire/api';
import { SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { toast } from 'sonner';
import ScreenLayout from '../../layouts/ScreenLayout';
import ConfirmModal from '../../shared/components/ConfirmModal';
import { formatCurrency } from '../../shared/utils/format';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useDaySummary } from '../day-summary/useDaySummary';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import {
  buildCloseSessionPayload,
  closeSessionWithFallback,
  InvalidCountedCashError,
  NoOpenRegisterSessionError,
} from './closeSessionWorkflow';
import type { SessionCashFigures } from './sessionCash';
import {
  figuresKey,
  hasSomethingToSend,
  readCloseFigures,
  unsentInOpenSession,
  type CloseFigures,
} from './prepareClose';
import { noteOtherCount } from './closeCounts';
import FailedCashEntries from '../offline-queue/FailedCashEntries';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { isoMinorUnits, useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { localDate } from '../day-summary/cashDrawerSummary';

const sessionClient = createOneKitClient(SessionServiceClient, 'pos');

const CloseSessionScreen: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { summary } = useDaySummary();
  const movements = useCashDrawerStore((s) => s.movements);
  const openingFloat = useCashDrawerStore((s) => s.openingFloat);
  const expectedCashFn = useCashDrawerStore((s) => s.expectedCash);
  const deviceExpectedCash = useMemo(
    () => expectedCashFn(),
    [expectedCashFn, movements, openingFloat]
  );
  // The server's figure for this session is the one Day Summary shows and the
  // one the close records. The device's own count is only a fallback offline.
  const [sessionCash, setSessionCash] = useState<SessionCashFigures | null>(null);
  const [unsent, setUnsent] = useState(unsentInOpenSession);
  // What waits is sent before any figure is shown: the server's count leaves
  // it out, and refuses a cash entry once the session is closed.
  const [sending, setSending] = useState(hasSomethingToSend);
  const mountedRef = useRef(true);
  const readFigures = useCallback(async (): Promise<CloseFigures> => {
    setSending(hasSomethingToSend());
    const figures = await readCloseFigures();
    if (mountedRef.current) {
      setSessionCash(figures.cash);
      setUnsent(figures.unsent);
      setSending(false);
    }
    return figures;
  }, []);
  useEffect(() => {
    mountedRef.current = true;
    void readFigures();
    return () => {
      mountedRef.current = false;
    };
  }, [readFigures]);
  const expectedCash = sessionCash ? sessionCash.expectedCash : deviceExpectedCash;
  const tillCurrencies = useTillCurrencyStore((s) => s.currencies);
  const tillDrawerCurrency = useTillCurrencyStore((s) => s.drawerCurrency);
  // Every amount of the session's own is in its currency, never assumed to
  // be dollars.
  const drawerCurrency = sessionCash?.currency ?? tillDrawerCurrency ?? undefined;
  const money = (amount: number): string => formatCurrency(amount, drawerCurrency);
  const [otherCounts, setOtherCounts] = useState<Record<string, string>>({});
  const otherCurrencies = sessionCash?.otherCurrencies ?? [];
  const minorUnitsOf = (code: string): number =>
    tillCurrencies.find((c) => c.code === code)?.minorUnits ?? isoMinorUnits(code);
  const countInputs = otherCurrencies.map((other) => ({
    currency: other.currency,
    minorUnits: minorUnitsOf(other.currency),
    input: otherCounts[other.currency] ?? '',
  }));
  const closeDrawer = useCashDrawerStore((s) => s.closeDrawer);
  const activeSession = useRegisterSessionStore((s) => s.activeSession);
  const enqueueSessionClose = useSessionCloseQueueStore((s) => s.enqueue);
  const openedAt = activeSession?.openedAt ? new Date(activeSession.openedAt) : null;
  const openedDate =
    openedAt && !Number.isNaN(openedAt.getTime()) ? localDate(openedAt) : undefined;
  const [actualCash, setActualCash] = useState('');
  const [busy, setBusy] = useState(false);
  const [confirmZero, setConfirmZero] = useState(false);
  const [confirmUnsent, setConfirmUnsent] = useState(false);
  // The count cannot change between the press and the close it leads to.
  const [checking, setChecking] = useState(false);
  const cashQueue = useCashMovementQueueStore((s) => s.queue);
  const orderQueue = useOfflineQueueStore((s) => s.queue);
  const failedEntries = cashQueue.filter(
    (entry) => entry.status === 'failed' && entry.payload.session_id === activeSession?.id
  );
  // Closing twice would open a second register session; a disabled button does
  // not cover two clicks inside one tick, so the latch flips before the await.
  const closingRef = useRef(false);

  let variance = 0;
  try {
    variance = buildCloseSessionPayload({
      expected: expectedCash,
      actualInput: actualCash || '0',
    }).variance;
  } catch {
    variance = -expectedCash;
  }

  const close = async () => {
    if (closingRef.current) return;
    closingRef.current = true;
    setBusy(true);
    try {
      const result = await closeSessionWithFallback({
        payload: buildCloseSessionPayload({
          expected: expectedCash,
          actualInput: actualCash || '0',
          counts: countInputs,
        }),
        closeSession: async (payload) => {
          const response = await sessionClient.closeSession(payload);
          const { employee } = useEmployeeSessionStore.getState();
          noteOtherCount(payload, response?.counts, {
            userId: employee?.id,
            cashierName: employee?.name,
            countedAt: new Date().toISOString(),
          });
        },
        enqueue: enqueueSessionClose,
      });
      closeDrawer();
      setConfirmZero(false);
      if (result.status === 'queued') {
        toast.warning(t('closeSession.queuedToast'));
      } else {
        // Leaving the summary now asks for a new opening float.
        useRegisterSessionStore.getState().setStatus('none');
        toast.success(t('closeSession.closedToast'));
      }
      navigate('/day-summary');
    } catch (error) {
      // Our own errors are translated; a server's message is shown as sent.
      if (error instanceof InvalidCountedCashError) {
        toast.error(t('closeSession.invalidAmount'));
      } else if (error instanceof NoOpenRegisterSessionError) {
        toast.error(t('closeSession.noOpenSession'));
      } else {
        toast.error(error instanceof Error ? error.message : t('closeSession.closeError'));
      }
    } finally {
      // Released on failure too, so the cashier can retry from a still-open
      // dialog rather than being stuck on a permanently disabled till.
      closingRef.current = false;
      setBusy(false);
    }
  };

  // Something left behind was sent meanwhile, by its button or by the till
  // itself: the figures on the screen no longer hold.
  useEffect(() => {
    if (!activeSession || busy || sending || unsentInOpenSession() >= unsent) return;
    setConfirmUnsent(false);
    setConfirmZero(false);
    void readFigures().then(() => toast.info(t('closeSession.figuresChanged')));
  }, [activeSession, cashQueue, orderQueue, busy, sending, unsent, readFigures, t]);

  // An empty input coerces to $0, so it must be an explicit confirmation —
  // never a silent default.
  const confirmCount = () => {
    if (Number(actualCash) === 0) {
      setConfirmZero(true);
      return;
    }
    void close();
  };

  // Tries once more to send what is left. New figures are shown before
  // anything is closed, so the cashier always confirms what is on the screen.
  const sendLeftBehind = async () => {
    const shown = figuresKey(expectedCash, otherCurrencies);
    setChecking(true);
    const { cash, unsent: left } = await readFigures();
    if (!mountedRef.current) return;
    setChecking(false);
    if (figuresKey(cash?.expectedCash ?? deviceExpectedCash, cash?.otherCurrencies) !== shown) {
      toast.info(t('closeSession.figuresChanged'));
    } else if (left > 0) {
      setConfirmUnsent(true);
    } else {
      confirmCount();
    }
  };

  const requestClose = () => {
    const counted = Number(actualCash);
    if (!Number.isFinite(counted) || counted < 0) {
      toast.error(t('closeSession.invalidAmount'));
      return;
    }
    if (unsent > 0 || unsentInOpenSession() > 0 || hasSomethingToSend()) {
      void sendLeftBehind();
      return;
    }
    confirmCount();
  };

  return (
    <ScreenLayout
      title={t('closeSession.title')}
      subtitle={openedDate ? t('closeSession.openedOn', { date: openedDate }) : undefined}
    >
      <div className="p-5 max-w-xl space-y-5">
        <div className="rounded-xl bg-pos-card border border-pos-border p-4 space-y-2">
          {sending ? (
            <p role="status" className="text-sm text-pos-text">
              {t('closeSession.sendingWaiting')}
            </p>
          ) : (
            <div className="flex justify-between text-sm">
              <span className="text-pos-muted">
                {sessionCash
                  ? t('closeSession.expectedCash')
                  : t('closeSession.expectedCashOffline')}
              </span>
              <span className="text-pos-text font-semibold">{money(expectedCash)}</span>
            </div>
          )}
          {!sending && sessionCash && (
            <>
              <div className="flex justify-between text-sm">
                <span className="text-pos-muted">{t('closeSession.cashSales')}</span>
                <span className="text-pos-text">{money(sessionCash.cashSales)}</span>
              </div>
              <div className="flex justify-between text-sm">
                <span className="text-pos-muted">{t('closeSession.cashRefunds')}</span>
                <span className="text-pos-text">{money(sessionCash.cashRefunds)}</span>
              </div>
              {sessionCash.otherCurrencies.map((other) => (
                <div key={other.currency} className="flex justify-between text-sm">
                  <span className="text-pos-muted">
                    {t('closeSession.expectedInCurrency', { currency: other.currency })}
                  </span>
                  <span className="text-pos-text font-semibold">
                    {formatCurrency(other.expectedCash, other.currency)}
                  </span>
                </div>
              ))}
            </>
          )}
          {summary && (
            <>
              <div className="flex justify-between text-sm">
                <span className="text-pos-muted">{t('closeSession.grossSales')}</span>
                <span className="text-pos-text">{money(summary.grossSales)}</span>
              </div>
              <div className="flex justify-between text-sm">
                <span className="text-pos-muted">{t('closeSession.tips')}</span>
                <span className="text-pos-text">{money(summary.tips)}</span>
              </div>
            </>
          )}
        </div>
        {!sending && unsent > 0 && (
          <p className="rounded-lg bg-amber-500/15 p-3 text-sm text-pos-text">
            {t('closeSession.unsent', { count: unsent })}
          </p>
        )}
        <FailedCashEntries entries={failedEntries} />
        <div>
          <label className="text-xs text-pos-muted">{t('closeSession.actualCash')}</label>
          <input
            type="number"
            inputMode="decimal"
            value={actualCash}
            onChange={(e) => setActualCash(e.target.value)}
            disabled={busy || checking}
            placeholder="0.00"
            className="w-full h-14 mt-1 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text text-xl outline-none focus:border-white/25 disabled:opacity-50"
          />
        </div>
        {otherCurrencies.length > 0 && (
          <div className="space-y-3">
            <p className="text-xs text-pos-muted">{t('closeSession.countOthersHint')}</p>
            {otherCurrencies.map((other) => {
              const typed = otherCounts[other.currency] ?? '';
              const counted = Number(typed);
              const hasCount = typed.trim() !== '' && Number.isFinite(counted) && counted >= 0;
              return (
                <div key={other.currency}>
                  <label
                    htmlFor={`count-${other.currency}`}
                    className="text-xs text-pos-muted"
                  >
                    {t('closeSession.countedInCurrency', { currency: other.currency })}
                  </label>
                  <input
                    id={`count-${other.currency}`}
                    type="number"
                    inputMode="decimal"
                    step={10 ** -minorUnitsOf(other.currency)}
                    value={typed}
                    disabled={busy || checking}
                    onChange={(e) =>
                      setOtherCounts((prev) => ({ ...prev, [other.currency]: e.target.value }))
                    }
                    className="w-full h-12 mt-1 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-white/25 disabled:opacity-50"
                  />
                  {hasCount && (
                    <p className="mt-1 text-xs text-pos-muted">
                      {t('closeSession.varianceInCurrency', {
                        currency: other.currency,
                        amount: formatCurrency(counted - other.expectedCash, other.currency),
                      })}
                    </p>
                  )}
                </div>
              );
            })}
          </div>
        )}
        {!sending && (
          <div
            className={`rounded-lg p-3 text-sm font-semibold ${
              variance === 0
                ? 'bg-emerald-500/15 text-emerald-300'
                : variance > 0
                  ? 'bg-amber-500/15 text-amber-300'
                  : 'bg-red-500/15 text-red-300'
            }`}
          >
            {t('closeSession.variance', { amount: money(variance) })}
          </div>
        )}
        <button
          onClick={requestClose}
          disabled={busy || sending || checking}
          className="w-full h-14 rounded-xl bg-pos-text text-pos-bg font-bold disabled:opacity-50"
        >
          {busy ? t('closeSession.closing') : t('closeSession.submit')}
        </button>
      </div>
      <ConfirmModal
        open={confirmUnsent}
        title={t('closeSession.unsentTitle', { count: unsent })}
        message={t('closeSession.unsentMessage')}
        confirmText={t('closeSession.closeAnyway')}
        danger
        onCancel={() => setConfirmUnsent(false)}
        onConfirm={() => {
          setConfirmUnsent(false);
          confirmCount();
        }}
      />
      <ConfirmModal
        open={confirmZero}
        title={t('closeSession.zeroTitle', { amount: money(0) })}
        message={t('closeSession.zeroMessage', {
          zero: money(0),
          expected: money(expectedCash),
        })}
        confirmText={busy ? t('closeSession.closing') : t('closeSession.closeAnyway')}
        pending={busy}
        danger
        onCancel={() => {
          if (closingRef.current) return;
          setConfirmZero(false);
        }}
        onConfirm={() => {
          // The dialog stays open (disabled) until the request settles, so a
          // failure leaves it in place to retry from.
          void close();
        }}
      />
    </ScreenLayout>
  );
};

export default CloseSessionScreen;

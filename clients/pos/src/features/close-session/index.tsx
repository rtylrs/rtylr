import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import React, { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { toast } from 'sonner';
import ScreenLayout from '../../layouts/ScreenLayout';
import ConfirmModal from '../../shared/components/ConfirmModal';
import { formatCurrency } from '../../shared/utils/format';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useDaySummary } from '../day-summary/useDaySummary';
import { errorText } from '../../shared/utils/translatableError';
import {
  buildCloseSessionPayload,
  closeSessionWithFallback,
  CloseIdentityError,
  InvalidCountedCashError,
  InvalidCurrentSessionError,
  isCloseAccessError,
  NoOpenRegisterSessionError,
} from './closeSessionWorkflow';
import { useCloseIdentity } from './useCloseIdentity';
import { closeIdentity } from './closeIdentity';
import type { SessionCashFigures } from './sessionCash';
import {
  figuresKey,
  hasSomethingToSend,
  readCloseFigures,
  unsentInOpenSession,
  type CloseFigures,
} from './prepareClose';
import FailedCashEntries from '../offline-queue/FailedCashEntries';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { isoMinorUnits, useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { localDate } from '../day-summary/cashDrawerSummary';

const sessionClient = createOneKitClient(SessionServiceClient, 'pos');

const CloseSessionScreen: React.FC = () => <CloseSessionForm key={useCloseIdentity()} />;

const CloseSessionForm: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { summary } = useDaySummary(undefined, false);
  const latest = useRef(0);
  const [reading, setReading] = useState(true);
  const revision = useRegisterSessionStore((s) => s.cashRevision);
  const [readingRevision, setReadingRevision] = useState(revision);
  const [cashReading, setSessionCash] = useState<SessionCashFigures | null>(null);
  const sessionCash = readingRevision === revision ? cashReading : null;
  const [unsent, setUnsent] = useState(unsentInOpenSession);
  // What waits is sent before any figure is shown: the server's count leaves
  // it out, and refuses a cash entry once the session is closed.
  const [sending, setSending] = useState(hasSomethingToSend);
  const mountedRef = useRef(true);
  const readFigures = useCallback(async (): Promise<CloseFigures> => {
    const request = ++latest.current;
    const { cashRevision } = useRegisterSessionStore.getState();
    const origin = closeIdentity();
    setReading(true);
    setSending(hasSomethingToSend());
    const figures = await readCloseFigures();
    if (!mountedRef.current || request !== latest.current || origin !== closeIdentity()) {
      return { cash: null, unsent: 0 };
    }
    setReading(false);
    if (useRegisterSessionStore.getState().cashRevision !== cashRevision) {
      setSending(false);
      return { cash: null, unsent: 0 };
    }
    setReadingRevision(cashRevision);
    if (!figures.cash) {
      setConfirmZero(false);
      setConfirmUnsent(false);
    }
    setSessionCash(figures.cash);
    setUnsent(figures.unsent);
    setSending(false);
    return figures;
  }, []);
  useEffect(() => {
    mountedRef.current = true;
    void readFigures();
    return () => {
      mountedRef.current = false;
      if (closingRef.current) useRegisterSessionStore.setState({ submittingOrigin: undefined });
    };
  }, [readFigures]);
  const expectedCash = sessionCash?.expectedCash;
  const tillCurrencies = useTillCurrencyStore((s) => s.currencies);
  const tillDrawerCurrency = useTillCurrencyStore((s) => s.drawerCurrency);
  // Every amount of the session's own is in its currency, never assumed to
  // be dollars.
  const drawerCurrency = sessionCash?.currency ?? summary?.currency ?? tillDrawerCurrency ?? undefined;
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

  useEffect(() => {
    if (revision === readingRevision) return;
    setConfirmZero(false);
    setConfirmUnsent(false);
    setSessionCash(null);
  }, [revision, readingRevision]);

  const variance = expectedCash == null ? null : Number(actualCash) - expectedCash;

  const close = async () => {
    if (closingRef.current || expectedCash == null ||
        revision !== useRegisterSessionStore.getState().cashRevision) return;
    const origin = closeIdentity();
    closingRef.current = true;
    useRegisterSessionStore.setState({ submittingOrigin: origin });
    setBusy(true);
    try {
      const result = await closeSessionWithFallback({
        payload: buildCloseSessionPayload({
          expected: expectedCash,
          actualInput: actualCash || '0',
          counts: countInputs,
        }),
        isFormMounted: () =>
          mountedRef.current && revision === useRegisterSessionStore.getState().cashRevision,
        closeSession: (request, businessId) =>
          sessionClient.closeSession(request, { headers: { [BUSINESS_ID_HEADER]: businessId } }),
      });
      if (!mountedRef.current || closeIdentity() !== origin) return;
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
      if (!mountedRef.current || closeIdentity() !== origin) return;
      if (error instanceof CloseIdentityError || error instanceof InvalidCurrentSessionError ||
          error instanceof NoOpenRegisterSessionError || isCloseAccessError(error)) {
        setSessionCash(null);
        setConfirmZero(false);
        setConfirmUnsent(false);
      }
      // Our own errors are translated; a server's message is shown as sent.
      if (error instanceof InvalidCountedCashError) {
        toast.error(t('closeSession.invalidAmount'));
      } else if (error instanceof NoOpenRegisterSessionError) {
        toast.error(t('closeSession.noOpenSession'));
      } else {
        toast.error(errorText(error, t, 'closeSession.closeError'));
      }
    } finally {
      // Released on failure too, so the cashier can retry from a still-open
      // dialog rather than being stuck on a permanently disabled till.
      if (useRegisterSessionStore.getState().submittingOrigin === origin) {
        useRegisterSessionStore.setState({ submittingOrigin: undefined });
      }
      closingRef.current = false;
      setBusy(false);
    }
  };

  useEffect(() => {
    const recheck = () => {
      if (closingRef.current || checking || reading) return;
      setConfirmUnsent(false);
      setConfirmZero(false);
      void readFigures();
    };
    window.addEventListener('focus', recheck);
    window.addEventListener('online', recheck);
    return () => {
      window.removeEventListener('focus', recheck);
      window.removeEventListener('online', recheck);
    };
  }, [checking, reading, readFigures]);

  // Something left behind was sent meanwhile, by its button or by the till
  // itself: the figures on the screen no longer hold.
  useEffect(() => {
    if (!activeSession || busy || checking || reading || unsentInOpenSession() >= unsent) return;
    setConfirmUnsent(false);
    setConfirmZero(false);
    void readFigures().then(() => toast.info(t('closeSession.figuresChanged')));
  }, [activeSession, cashQueue, orderQueue, busy, checking, reading, unsent, readFigures, t]);

  const verifying = useRef(false);
  const requestClose = async (confirmed?: 'unsent' | 'zero') => {
    if (verifying.current || closingRef.current || expectedCash == null) return;
    const counted = Number(actualCash);
    if (!Number.isFinite(counted) || counted < 0) {
      toast.error(t('closeSession.invalidAmount'));
      return;
    }
    verifying.current = true;
    setChecking(true);
    try {
      const { cash, unsent: left } = await readFigures();
      if (!mountedRef.current || !cash) return;
      if (cash.currency !== sessionCash?.currency ||
          figuresKey(cash.expectedCash, cash.otherCurrencies) !== figuresKey(expectedCash, otherCurrencies)) {
        setConfirmZero(false);
        setConfirmUnsent(false);
        toast.info(t('closeSession.figuresChanged'));
      } else if (left > 0 && (!confirmed || left !== unsent)) {
        setConfirmZero(false);
        setConfirmUnsent(true);
      } else if (counted === 0 && confirmed !== 'zero') {
        setConfirmZero(true);
      } else {
        await close();
      }
    } finally {
      verifying.current = false;
      setChecking(false);
    }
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
          ) : expectedCash != null ? (
            <div className="flex justify-between text-sm">
              <span className="text-pos-muted">{t('closeSession.expectedCash')}</span>
              <span className="text-pos-text font-semibold">{money(expectedCash)}</span>
            </div>
          ) : !reading && (
            <div role="alert" className="flex items-center justify-between gap-3 text-pos-text">
              {t('daySummary.loadError')}
              <button className="min-h-11 px-3" type="button" onClick={() => void readFigures()}>
                {t('offlineQueue.retry')}
              </button>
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
        {!sending && variance != null && Number.isFinite(variance) && (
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
          onClick={() => void requestClose()}
          disabled={busy || reading || checking || expectedCash == null}
          className="w-full h-14 rounded-xl bg-pos-text text-pos-bg font-bold disabled:opacity-50"
        >
          {busy ? t('closeSession.closing') : t('closeSession.submit')}
        </button>
      </div>
      <ConfirmModal
        open={confirmUnsent && expectedCash != null}
        title={t('closeSession.unsentTitle', { count: unsent })}
        message={t('closeSession.unsentMessage')}
        confirmText={t('closeSession.closeAnyway')}
        danger
        onCancel={() => setConfirmUnsent(false)}
        onConfirm={() => {
          setConfirmUnsent(false);
          void requestClose('unsent');
        }}
      />
      {expectedCash != null && <ConfirmModal
        open={confirmZero}
        title={t('closeSession.zeroTitle', { amount: money(0) })}
        message={t('closeSession.zeroMessage', {
          zero: money(0),
          expected: money(expectedCash),
        })}
        confirmText={busy ? t('closeSession.closing') : t('closeSession.closeAnyway')}
        pending={busy || checking}
        danger
        onCancel={() => {
          if (closingRef.current || verifying.current) return;
          setConfirmZero(false);
        }}
        onConfirm={() => {
          // The dialog stays open (disabled) until the request settles, so a
          // failure leaves it in place to retry from.
          void requestClose('zero');
        }}
      />}
    </ScreenLayout>
  );
};

export default CloseSessionScreen;

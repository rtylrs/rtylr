import { observeDrawerMovement } from './drawerMovement';
import { canCloseWithoutDraft } from './closeDraft';
import { useDraftCount } from './useDraftCount';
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
import { activeCloseScope, closeIdentity, ownsCashEntry } from './closeIdentity';
import CountReview from './CountReview';
import MovementTotals from './MovementTotals';
import {
  countKey,
  hasSomethingToSend,
  readCloseFigures,
  unsentInOpenSession,
  type PreparedClose,
} from './prepareClose';
import FailedCashEntries from '../offline-queue/FailedCashEntries';
import { unresolvedLegacyCash } from '../offline-queue/sessionQueue';
import { canSendTwice, useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { localDate } from '../day-summary/cashDrawerSummary';

const CloseSessionScreen: React.FC = () => <CloseSessionForm key={useCloseIdentity()} />;

const CloseSessionForm: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { summary } = useDaySummary(undefined, false);
  const latest = useRef(0);
  const [reading, setReading] = useState(true);
  const revision = useRegisterSessionStore((s) => s.cashRevision);
  const [lastBase, setLastBase] = useState<string>();
  const [readingRevision, setReadingRevision] = useState(revision);
  const [prepared, setPrepared] = useState<PreparedClose | null>(null);
  const invalidate = useCallback(() => {
    latest.current++;
    setReading(false);
    setSending(false);
    setPrepared(null);
    setReview(false);
    setConfirmZero(false);
    setConfirmUnsent(false);
  }, []);
  const { context, inputs, setInputs, reset, load, review: draftReview, error, actOnDraft } = useDraftCount(invalidate);
  const count = readingRevision === revision && prepared?.count.kind !== 'blocked' ? prepared?.count : null;
  const offline = readingRevision === revision && prepared?.count.kind === 'blocked' &&
    prepared.count.reason === 'offline' && context?.offline;
  const available = !!count || offline;
  const draft = available ? context?.draft : null;
  const sessionCash = count?.kind === 'cash' ? count.cash : null;
  const blind = count?.kind === 'blind';
  const [review, setReview] = useState(false);
  const [unsent, setUnsent] = useState(unsentInOpenSession);
  // What waits is sent before any figure is shown: the server's count leaves
  // it out, and refuses a cash entry once the session is closed.
  const [sending, setSending] = useState(hasSomethingToSend);
  const mountedRef = useRef(true);
  const readFigures = useCallback(async (drain = true): Promise<PreparedClose | null> => {
    const request = ++latest.current;
    const { cashRevision } = useRegisterSessionStore.getState();
    const origin = closeIdentity();
    setReading(true);
    reset();
    setSending(hasSomethingToSend());
    const figures = await readCloseFigures(drain);
    if (!mountedRef.current || request !== latest.current || origin !== closeIdentity()) {
      return null;
    }
    setReading(false);
    if (useRegisterSessionStore.getState().cashRevision !== cashRevision) {
      setSending(false);
      return null;
    }
    setReadingRevision(cashRevision);
    if (figures.count.kind === 'blocked') {
      setReview(false);
      setConfirmZero(false);
      setConfirmUnsent(false);
    }
    if (figures.count.kind !== 'blocked') setLastBase(figures.count.baseCurrency.currency);
    if (!load(figures.count)) {
      invalidate();
      return null;
    }
    setPrepared(figures);
    setUnsent(figures.unsent);
    setSending(false);
    return figures;
  }, [load, reset, invalidate]);
  useEffect(() => {
    mountedRef.current = true;
    void readFigures();
    return () => {
      mountedRef.current = false;
      if (closingRef.current) useRegisterSessionStore.setState({ submittingOrigin: undefined });
    };
  }, [readFigures]);
  const expectedCash = sessionCash?.expectedCash;
  const baseCurrency = count?.baseCurrency ?? (offline ? context?.currencies[0] : undefined);
  const drawerCurrency = baseCurrency?.currency;
  const money = (amount: number): string => formatCurrency(amount, drawerCurrency);
  const base = drawerCurrency ?? lastBase;
  const actualCash = base && (available || !context?.draft) ? inputs[base] ?? '' : '';
  const edit = (currency: string, value: string) => {
    reset();
    setInputs((prev) => ({ ...prev, [currency]: value }));
    setReview(false);
    setConfirmUnsent(false);
    setConfirmZero(false);
  };
  const others = count?.otherCurrencies ?? (offline ? context?.currencies.slice(1) : []);
  const countInputs = (others ?? []).map(other => ({
    ...other,
    input: inputs[other.currency] ?? '',
  }));
  const lines = baseCurrency ? [{ ...baseCurrency, input: actualCash }, ...countInputs] : [];
  const dirty = !!draft && JSON.stringify(lines) !== JSON.stringify(draft.counts);
  const closeDrawer = useCashDrawerStore((s) => s.closeDrawer);
  const activeSession = useRegisterSessionStore((s) => s.activeSession);
  const openedAt = activeSession?.openedAt ? new Date(activeSession.openedAt) : null;
  const openedDate =
    openedAt && !Number.isNaN(openedAt.getTime()) ? localDate(openedAt) : undefined;
  const openedEarlier = openedDate !== undefined && openedDate !== localDate(new Date());
  const [busy, setBusy] = useState(false);
  const [confirmZero, setConfirmZero] = useState(false);
  const [confirmUnsent, setConfirmUnsent] = useState(false);
  // The count cannot change between the press and the close it leads to.
  const [checking, setChecking] = useState(false);
  const cashQueue = useCashMovementQueueStore((s) => s.queue);
  const orderQueue = useOfflineQueueStore((s) => s.queue);
  const heldCash = !!activeSession && unresolvedLegacyCash(activeSession.id) > 0;
  const blocksSubmission = heldCash && !offline && !dirty;
  const operator = activeCloseScope();
  const failedEntries = operator ? cashQueue.filter((entry) =>
    entry.status === 'failed' && !entry.dismissed && canSendTwice(entry) && ownsCashEntry(operator, entry)
  ) : [];
  // Closing twice would open a second register session; a disabled button does
  // not cover two clicks inside one tick, so the latch flips before the await.
  const closingRef = useRef(false);

  useEffect(() => {
    if (revision === readingRevision) return;
    reset();
    invalidate();
  }, [revision, readingRevision, reset, invalidate]);

  useEffect(() => {
    if (!activeSession?.scope) return;
    return observeDrawerMovement(activeSession.id, () => {
      if (reading || closingRef.current) return;
      reset();
      invalidate();
    });
  }, [activeSession, reset, invalidate, reading]);

  useEffect(() => {
    if (draftReview && !busy && unsentInOpenSession() > 0) {
      reset();
      void readFigures();
    }
  }, [draftReview, cashQueue, orderQueue, busy, reset, readFigures]);

  const variance = expectedCash == null ? null : Number(actualCash) - expectedCash;

  const close = async (send: (mounted: () => boolean) => ReturnType<typeof closeSessionWithFallback>) => {
    if (closingRef.current || !count ||
        revision !== useRegisterSessionStore.getState().cashRevision) return;
    const origin = closeIdentity();
    closingRef.current = true;
    useRegisterSessionStore.setState({ submittingOrigin: origin });
    setBusy(true);
    try {
      const result = await send(() =>
        mountedRef.current && revision === useRegisterSessionStore.getState().cashRevision);
      if (!mountedRef.current || closeIdentity() !== origin) return;
      closeDrawer();
      setConfirmZero(false);
      setReview(false);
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
      reset();
      if (draftReview || error instanceof CloseIdentityError || error instanceof InvalidCurrentSessionError ||
          error instanceof NoOpenRegisterSessionError || isCloseAccessError(error)) {
        setPrepared(null);
        setReview(false);
        setConfirmZero(false);
        setConfirmUnsent(false);
      }
      // Our own errors are translated; a server's message is shown as sent.
      if (error instanceof InvalidCountedCashError) {
        toast.error(t('closeSession.invalidAmount'));
      } else if (error instanceof NoOpenRegisterSessionError) {
        toast.error(t('closeSession.noOpenSession'));
      } else {
        toast.error(blind || draftReview ? t('closeSession.closeError') : errorText(error, t, 'closeSession.closeError'));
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

  // A connection change can arrive while the count waits for the send turn.
  const [refreshQueued, setRefreshQueued] = useState(false);
  useEffect(() => {
    const recheck = () => {
      if (!closingRef.current) setRefreshQueued(true);
    };
    window.addEventListener('focus', recheck);
    window.addEventListener('online', recheck);
    window.addEventListener('offline', recheck);
    return () => {
      window.removeEventListener('focus', recheck);
      window.removeEventListener('online', recheck);
      window.removeEventListener('offline', recheck);
    };
  }, []);

  useEffect(() => {
    if (!refreshQueued || busy || checking || reading) return;
    setRefreshQueued(false);
    setConfirmUnsent(false);
    setConfirmZero(false);
    setReview(false);
    void readFigures();
  }, [refreshQueued, busy, checking, reading, readFigures]);

  // Something left behind was sent meanwhile, by its button or by the till
  // itself: the figures on the screen no longer hold.
  useEffect(() => {
    if (!activeSession || busy || checking || reading || unsentInOpenSession() >= unsent) return;
    setConfirmUnsent(false);
    setConfirmZero(false);
    setReview(false);
    void readFigures().then((fresh) => {
      if (fresh?.cash && sessionCash) toast.info(t('closeSession.figuresChanged'));
    });
  }, [activeSession, cashQueue, orderQueue, busy, checking, reading, unsent, readFigures, t]);

  const verifying = useRef(false);
  const requestClose = async (confirmed?: 'unsent' | 'zero' | 'review') => {
    if (verifying.current || closingRef.current || !prepared || reading) return;
    if (blocksSubmission) return;
    if (offline || draft) {
      verifying.current = true;
      setChecking(true);
      try {
        await actOnDraft(lines, prepared);
      } finally {
        verifying.current = false;
        setChecking(false);
      }
      return;
    }
    if (!count) return;
    let payload: ReturnType<typeof buildCloseSessionPayload>;
    try {
      payload = buildCloseSessionPayload({
        expected: expectedCash,
        actualInput: !blind && !actualCash ? '0' : actualCash,
        minorUnits: count.baseCurrency.minorUnits,
        counts: countInputs,
      });
    } catch {
      toast.error(t('closeSession.invalidAmount'));
      return;
    }
    verifying.current = true;
    setChecking(true);
    try {
      // The confirmation covers the exact rows left by the first drain.
      // Retrying those rows now would replace the snapshot being approved.
      const fresh = await readFigures(!confirmed || unsent === 0);
      if (!mountedRef.current || !fresh || fresh.count.kind === 'blocked') return;
      if (fresh.movement !== prepared.movement || countKey(fresh.count) !== countKey(count) ||
          !canCloseWithoutDraft(activeSession?.scope) ||
          (confirmed && fresh.money !== prepared.money)) {
        setReview(false);
        setConfirmZero(false);
        setConfirmUnsent(false);
        if (fresh.cash && sessionCash) toast.info(t('closeSession.figuresChanged'));
        else toast.error(t('closeSession.closeError'));
      } else if (fresh.unsent > 0 && (!confirmed || fresh.unsent !== unsent)) {
        setConfirmZero(false);
        setReview(false);
        setConfirmUnsent(true);
      } else if (blind && confirmed !== 'review') {
        setReview(true);
      } else if (!blind && payload.closingFloat === 0 && confirmed !== 'zero') {
        setConfirmZero(true);
      } else {
        await close(isFormMounted => closeSessionWithFallback({
          payload,
          isFormMounted,
          verifyCount: async () => {
            const final = await readCloseFigures(false);
            return final.money === fresh.money && final.movement === fresh.movement &&
              final.count.kind !== 'blocked' && countKey(final.count) === countKey(count) &&
              canCloseWithoutDraft(activeSession?.scope);
          },
        }));
      }
    } finally {
      verifying.current = false;
      setChecking(false);
    }
  };

  const reviewing = !!draftReview || review;
  const showCash = !reading && !busy && !checking && !!sessionCash;

  return (
    <ScreenLayout
      title={<span className="whitespace-normal break-words">{t('closeSession.title')}</span>}
      subtitle={openedDate ? t('closeSession.openedOn', { date: openedDate }) : undefined}
    >
      <div className="p-5 max-w-xl space-y-5">
        {error && <p role="alert" className="text-sm text-destructive">{t(error)}</p>}
        {openedEarlier && (
          <p role="status" className="rounded-lg bg-amber-500/15 p-3 text-sm text-pos-text">
            {t('closeSession.openedEarlier', { date: openedDate })}
          </p>
        )}
        {(offline || draft) && (
          <div className="rounded-xl bg-pos-card border border-pos-border p-4 text-sm text-pos-text space-y-2">
            <p role="status">
              {context?.changed ? t('closeSession.draftCurrenciesChanged') :
                offline ? t(draft && !dirty ? 'closeSession.draftSaved' : 'closeSession.draftOffline') :
                t('closeSession.draftRestored')}
            </p>
            {offline && <button type="button" disabled={reading || checking} className="min-h-11 underline"
              onClick={() => void readFigures()}>{t('offlineQueue.retry')}</button>}
          </div>
        )}
        {((!blind && !offline) || sending) && <div className="rounded-xl bg-pos-card border border-pos-border p-4 space-y-2">
          {sending ? (
            <p role="status" className="text-sm text-pos-text">
              {t('closeSession.sendingWaiting')}
            </p>
          ) : showCash && expectedCash != null ? (
            <div className="flex justify-between text-sm">
              <span className="text-pos-muted">{t('closeSession.expectedCash')}</span>
              <span className="text-pos-text font-semibold">{money(expectedCash)}</span>
            </div>
          ) : !reading && !available && (
            <div role={error ? undefined : "alert"} className="flex items-center justify-between gap-3 text-pos-text">
              {t('closeSession.verifyDrawer')}
              <button className="min-h-11 px-3" type="button" onClick={() => void readFigures()}>
                {t('offlineQueue.retry')}
              </button>
            </div>
          )}
          {showCash && sessionCash && (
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
              <MovementTotals rows={sessionCash.movementTotals} />
            </>
          )}
          {showCash && summary?.currency && (
            <>
              <div className="flex justify-between text-sm">
                <span className="text-pos-muted">{t('closeSession.grossSales')}</span>
                <span className="text-pos-text">{formatCurrency(summary.grossSales, summary.currency)}</span>
              </div>
              <div className="flex justify-between text-sm">
                <span className="text-pos-muted">{t('closeSession.tips')}</span>
                <span className="text-pos-text">{formatCurrency(summary.tips, summary.currency)}</span>
              </div>
            </>
          )}
        </div>}
        {heldCash && (
          <div className="rounded-lg border border-pos-border bg-pos-card p-3 text-sm text-pos-text">
            <p role="status">{t('offlineQueue.held.hold')}</p>
            <button type="button" className="min-h-11 min-w-11 px-3 underline" onClick={() => navigate('/offline')}>
              {t('offlineQueue.title')}
            </button>
          </div>
        )}
        {!heldCash && !sending && unsent > 0 && (
          <div className="rounded-lg bg-amber-500/15 p-3 text-sm text-pos-text">
            <p>{showCash
              ? t('closeSession.unsent', { count: unsent })
              : t('shared.offlineBadge.pendingSync', { total: unsent })}</p>
            <button type="button" className="min-h-11 px-3 underline" onClick={() => navigate('/offline')}>
              {t('offlineQueue.title')}
            </button>
          </div>
        )}
        {showCash && <FailedCashEntries entries={failedEntries} />}
        <div>
          <label htmlFor="count-base" className="text-xs text-pos-muted">
            {blind || offline || draft ? t('closeSession.countedInCurrency', { currency: base }) : t('closeSession.actualCash')}
          </label>
          <input
            id="count-base"
            type="number"
            inputMode="decimal"
            step={baseCurrency ? 10 ** -baseCurrency.minorUnits : undefined}
            value={actualCash}
            onChange={(e) => base && edit(base, e.target.value)}
            disabled={!available || busy || reading || checking || reviewing}
            className="w-full h-14 mt-1 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text text-xl outline-none focus:border-white/25 disabled:opacity-50"
          />
        </div>
        {countInputs.length > 0 && (
          <div className="space-y-3">
            <p className="text-xs text-pos-muted">{t('closeSession.countOthersHint')}</p>
            {countInputs.map((other, index) => {
              const typed = other.input;
              const expected = sessionCash?.otherCurrencies[index]?.expectedCash;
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
                    step={10 ** -other.minorUnits}
                    value={typed}
                    disabled={busy || reading || checking || reviewing}
                    onChange={(e) =>
                      edit(other.currency, e.target.value)
                    }
                    className="w-full h-12 mt-1 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-white/25 disabled:opacity-50"
                  />
                  {showCash && expected != null && hasCount && (
                    <p className="mt-1 text-xs text-pos-muted">
                      {t('closeSession.varianceInCurrency', {
                        currency: other.currency,
                        amount: formatCurrency(counted - expected, other.currency),
                      })}
                    </p>
                  )}
                </div>
              );
            })}
          </div>
        )}
        {showCash && variance != null && Number.isFinite(variance) && (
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
          disabled={busy || reading || checking || !available || reviewing || blocksSubmission || (!!draft && !dirty && (offline || unsent > 0))}
          className="w-full h-14 rounded-xl bg-pos-text text-pos-bg font-bold disabled:opacity-50"
        >
          {busy ? t('closeSession.closing') : dirty ? t('closeSession.draftReplace') :
            offline ? t('closeSession.draftSave') : draft ? t('closeSession.draftReview') : t('closeSession.submit')}
        </button>
      </div>
      <ConfirmModal
        open={confirmUnsent && !!count && !heldCash}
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
      {!heldCash && draftReview && draft && count && (
        <CountReview counts={draftReview.counts} pending={busy || checking}
          message={t('closeSession.draftConfirm')}
          onCancel={reset}
          onConfirm={() => void close(draftReview.confirm)}
        />
      )}
      {!heldCash && blind && review && (
        <CountReview
          counts={[{ ...count.baseCurrency, input: actualCash }, ...countInputs]}
          pending={busy || checking}
          onCancel={() => setReview(false)}
          onConfirm={() => void requestClose('review')}
        />
      )}
      {expectedCash != null && <ConfirmModal
        open={confirmZero && !heldCash}
        title={t('closeSession.zeroTitle', { amount: money(0) })}
        message={showCash ? t('closeSession.zeroMessage', {
          zero: money(0),
          expected: money(expectedCash),
        }) : undefined}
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

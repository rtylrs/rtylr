import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { onHydratedBusinessChange } from '../../shared/services/storage/tenantHydration';
import type { QueuedCashMovement } from '../../shared/stores/cashMovementQueueStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useUserStore } from '../../shared/stores/userStore';
import { formatDate } from '../../shared/utils/format';
import {
  canCheckSavedCashLink,
  canRequestCashReview,
  confirmSavedCashLink,
  linkLegacyCashMovement,
  reviewLegacyCash,
  validLegacyProof,
  type CashLinkEvidence,
  type CashLinkResult,
  type LegacyCashReview,
} from './legacyCashLink';
import { useQueuedCashText } from './useQueuedCashText';

const action = 'min-h-11 min-w-11 rounded-lg bg-pos-text text-pos-bg px-4 py-2 text-sm font-semibold disabled:opacity-50';
const field = 'block mt-1 w-full min-w-0 min-h-11 rounded-lg border border-pos-border bg-pos-bg p-2 text-base text-pos-text';

function MovementProof({ review, cancel, link }: {
  review: LegacyCashReview;
  cancel: () => void;
  link: (evidence?: CashLinkEvidence) => void;
}) {
  const { t, i18n } = useTranslation();
  const { actionLabel } = useQueuedCashText();
  const { entry } = review;
  const { payload, queuedAt, legacyLink } = entry;
  const previous = legacyLink?.request;
  const [proof, setProof] = useState<CashLinkEvidence>({
    movementId: previous?.movementId ?? '',
    currency: previous?.currency ?? payload.currency ?? '',
    evidence: previous?.evidence ?? '',
  });
  const [confirmed, setConfirmed] = useState(false);
  const update = (change: Partial<CashLinkEvidence>) => {
    if (previous) return;
    setConfirmed(false);
    setProof(current => ({ ...current, ...change }));
  };
  const ready = confirmed && validLegacyProof(entry, proof);
  return (
    <form className="grid min-w-0 gap-3 text-sm" autoComplete="off" onSubmit={event => {
      event.preventDefault();
      if (ready) link(previous ? undefined : proof);
    }}>
      <div className="space-y-1 rounded-lg bg-pos-bg p-3 [overflow-wrap:anywhere]">
        <p className="font-semibold">{actionLabel(entry.action)} · <bdi>{payload.amount} {payload.currency}</bdi></p>
        <p><bdi>{payload.reason}</bdi></p>
        {payload.note && <p><bdi>{payload.note}</bdi></p>}
        <p>{t('offlineQueue.held.origin', {
          cashier: entry.userId, branch: entry.locationId, terminal: payload.terminal_id, session: entry.sessionId,
        })}</p>
        <p>{t('offlineQueue.held.queued')} <bdi>{formatDate(queuedAt, i18n.language)}</bdi></p>
        {payload.occurred_at && <p>{t('offlineQueue.held.occurred')} <bdi>{formatDate(payload.occurred_at, i18n.language)}</bdi></p>}
      </div>
      <p>{t(previous ? 'offlineQueue.held.uncertain' : 'offlineQueue.held.instructions')}</p>
      <div className="grid gap-3 sm:grid-cols-2">
        <label className="min-w-0">{t('offlineQueue.held.movement')}
          <input className={field} dir="ltr" inputMode="numeric" maxLength={19} readOnly={!!previous}
            value={proof.movementId} onChange={event => update({ movementId: event.target.value })} />
        </label>
        <label className="min-w-0">{t('offlineQueue.held.currency')}
          <input className={field} dir="ltr" maxLength={3} readOnly={!!previous || !!payload.currency}
            value={proof.currency} onChange={event => update({ currency: event.target.value.toUpperCase() })} />
        </label>
      </div>
      <label>{t('offlineQueue.held.evidence')}
        <textarea className={field} dir="auto" maxLength={255} rows={2} readOnly={!!previous}
          value={proof.evidence} onChange={event => update({ evidence: event.target.value })} />
      </label>
      <label className="flex min-h-11 items-center gap-3">
        <input type="checkbox" className="size-5 shrink-0" checked={confirmed}
          onChange={event => setConfirmed(event.target.checked)} />
        {t('offlineQueue.held.confirm')}
      </label>
      <div className="flex flex-wrap gap-2">
        <button type="submit" disabled={!ready} className={action}>
          {t(previous ? 'offlineQueue.held.retry' : 'offlineQueue.held.link')}
        </button>
        <button type="button" onClick={cancel} className="min-h-11 min-w-11 px-3 underline">{t('common.cancel')}</button>
      </div>
    </form>
  );
}

export default function LegacyCashReviewPanel({ entries, online }: {
  entries: QueuedCashMovement[];
  online: boolean;
}) {
  const { t } = useTranslation();
  const [review, setReview] = useState<LegacyCashReview | null>(null);
  const [error, setError] = useState<Exclude<CashLinkResult, 'linked'> | 'unchecked' | null>(null);
  const [busy, setBusy] = useState(false);
  const sequence = useRef(0);
  const pending = useRef(false);
  const clear = useCallback(() => {
    sequence.current++;
    setReview(null);
    setError(null);
  }, []);
  useEffect(() => {
    const stopAccount = useUserStore.subscribe(clear);
    const stopManager = useEmployeeSessionStore.subscribe(clear);
    const stopBusiness = onHydratedBusinessChange(clear);
    window.addEventListener('offline', clear);
    window.addEventListener('focus', clear);
    window.addEventListener('blur', clear);
    window.addEventListener('pagehide', clear);
    window.addEventListener('storage', clear);
    document.addEventListener('visibilitychange', clear);
    return () => {
      sequence.current++;
      stopAccount();
      stopManager();
      stopBusiness();
      window.removeEventListener('offline', clear);
      window.removeEventListener('focus', clear);
      window.removeEventListener('blur', clear);
      window.removeEventListener('pagehide', clear);
      window.removeEventListener('storage', clear);
      document.removeEventListener('visibilitychange', clear);
    };
  }, [clear]);
  useEffect(() => {
    if (!online) clear();
    if (!review) return;
    const timer = setTimeout(clear, Math.max(0, review.expiresAt - Date.now()));
    return () => clearTimeout(timer);
  }, [clear, online, review]);

  if (!entries.length) return null;
  const selectable = entries.filter(canRequestCashReview);
  const saved = entries.filter(canCheckSavedCashLink);
  const check = async (entry: QueuedCashMovement) => {
    if (pending.current || !online) return;
    pending.current = true;
    setBusy(true);
    clear();
    const id = sequence.current;
    try {
      const confirmed = await confirmSavedCashLink(entry);
      if (sequence.current !== id) return;
      if (confirmed) toast.success(t('offlineQueue.held.confirmed'));
      else setError('unchecked');
    } finally {
      pending.current = false;
      setBusy(false);
    }
  };
  const inspect = async (entry: QueuedCashMovement) => {
    if (pending.current || !online) return;
    pending.current = true;
    setBusy(true);
    clear();
    const id = sequence.current;
    try {
      const grant = await reviewLegacyCash(entry);
      if (sequence.current !== id) return;
      if (grant?.valid()) setReview(grant);
      else setError('denied');
    } finally {
      pending.current = false;
      setBusy(false);
    }
  };
  const link = async (proof?: CashLinkEvidence) => {
    if (pending.current || !review) return;
    pending.current = true;
    setBusy(true);
    setReview(null);
    const id = sequence.current;
    try {
      const result = await linkLegacyCashMovement(review.entry, proof, () => id === sequence.current && review.valid());
      if (id !== sequence.current) return;
      if (result === 'linked') toast.success(t('offlineQueue.held.linked'));
      else setError(result);
    } finally {
      pending.current = false;
      setBusy(false);
    }
  };

  return (
    <section className="min-w-0 space-y-3 rounded-xl border border-pos-border bg-pos-card p-4 text-pos-text"
      aria-label={t('offlineQueue.held.title')}>
      <h2 className="font-semibold">{t('offlineQueue.held.title')}</h2>
      <p className="text-sm">{t('offlineQueue.held.hold')}</p>
      {!online && <p role="status">{t('offlineQueue.held.offline')}</p>}
      {busy && <p role="status">{t('offlineQueue.held.wait')}</p>}
      {error && <p role="alert" className="text-sm">{t(`offlineQueue.held.${error}`)}</p>}
      {online && review?.valid() ? (
        <MovementProof review={review} cancel={clear} link={link} />
      ) : (
        <div className="flex flex-wrap gap-2">
          {saved.map((entry, index) => (
            <button key={'check-' + entry.id} type="button" className={action} disabled={busy || !online}
              onClick={() => void check(entry)}>
              {t('offlineQueue.held.check', { number: index + 1 })}
            </button>
          ))}
          {selectable.map((entry, index) => (
            <button key={entry.id} type="button" className={action} disabled={busy || !online}
              onClick={() => void inspect(entry)}>
              {t('offlineQueue.held.review', { number: index + 1 })}
            </button>
          ))}
        </div>
      )}
    </section>
  );
}

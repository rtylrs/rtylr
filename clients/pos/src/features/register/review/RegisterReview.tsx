import React, { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { isRetryableTransportError, refusalCode } from '../../../shared/utils/errorClassify';
import { formatCurrency, formatDate } from '../../../shared/utils/format';
import { refusalText } from '../../../shared/utils/translatableError';
import { closeIdentity } from '../../close-session/closeIdentity';
import { useCloseIdentity } from '../../close-session/useCloseIdentity';
import RejectEntryDialog from './RejectEntryDialog';
import { NOT_ASSIGNED, type ReviewDecision, type ReviewEntry } from './reviewApi';
import type { RegisterReviews } from './useRegisterReviews';

/** The server's refusals that mean the list shown is out of date. */
const OUTDATED: Record<string, string> = {
  register_review_decided: 'register.review.errors.decided',
  register_entry_undone: 'register.review.errors.undone',
  register_review_needs_rate: 'register.review.errors.needsRate',
  register_entry_own: 'register.review.errors.own',
  register_entry_not_reviewable: 'register.review.errors.failed',
  [NOT_ASSIGNED]: 'register.review.errors.notAssigned',
};

const buttonClass =
  'inline-flex h-11 items-center justify-center rounded-lg px-4 text-sm font-semibold transition disabled:opacity-50';

/** What an entry is called in the list and in messages. */
function useEntryName(): (entry: ReviewEntry) => string {
  const { t } = useTranslation();
  return (entry) => entry.category ?? t('register.types.expense');
}

/** The entries of this location a manager has not decided on, each with its decision. */
const RegisterReview: React.FC<{ reviews: RegisterReviews }> = ({ reviews }) => {
  const { t } = useTranslation();
  const nameOf = useEntryName();
  const { online, entries, hasMore, loading, error, reload, loadMore, decide } = reviews;
  const [rejecting, setRejecting] = useState<ReviewEntry | null>(null);
  const [deciding, setDeciding] = useState<string | null>(null);
  const sending = useRef(false);
  const origin = useCloseIdentity();

  const send = useCallback(
    async (entry: ReviewEntry, decision: ReviewDecision) => {
      if (sending.current) return;
      sending.current = true;
      setDeciding(entry.id);
      const about = { what: nameOf(entry), amount: formatCurrency(entry.amount, entry.currency) };
      try {
        const status = await decide(entry, decision);
        // Told on the other tab too, but never to whoever signs in next.
        if (origin !== closeIdentity()) return;
        setRejecting(null);
        if (status === 'voided') toast.warning(t('register.review.errors.undone'));
        else if (decision.action === 'reject') toast.success(t('register.review.rejected', about));
        else toast.success(t('register.review.confirmed', about));
      } catch (failure) {
        if (origin !== closeIdentity()) return;
        const outdated = OUTDATED[refusalCode(failure) ?? ''];
        toast.error(
          outdated ? t(outdated) : (refusalText(failure, t) ?? t('register.review.errors.failed'))
        );
        // Without an answer the same decision can be sent again. A refusal
        // stays one, so the list is read again instead.
        if (!isRetryableTransportError(failure)) {
          setRejecting(null);
          void reload();
        }
      } finally {
        sending.current = false;
        setDeciding(null);
      }
    },
    [decide, nameOf, origin, reload, t]
  );

  useEffect(() => {
    // The last one of a page is decided and more follow: show them.
    if (entries.length === 0 && hasMore && !loading && !error && online) void loadMore();
  }, [entries.length, hasMore, loading, error, online, loadMore]);

  return (
    <div className="space-y-4">
      <p className="text-sm text-pos-muted">{t('register.review.hint')}</p>
      {!online && (
        <p role="status" className="rounded-lg bg-amber-500/10 px-3 py-2 text-sm text-amber-300">
          {t('register.review.offline')}
        </p>
      )}
      {error !== null && online && (
        <div role="alert" className="flex flex-wrap items-center gap-3">
          <p className="text-sm text-pos-muted">
            {refusalCode(error) === NOT_ASSIGNED
              ? t('register.review.errors.notAssigned')
              : (refusalText(error, t) ?? t('register.review.errors.unread'))}
          </p>
          <button
            type="button"
            onClick={() => void reload()}
            className={`${buttonClass} border border-pos-border bg-pos-card text-pos-text hover:border-white/25`}
          >
            {t('register.retryTypes')}
          </button>
        </div>
      )}
      {entries.length > 0 ? (
        <ul className="space-y-2">
          {entries.map((entry) => (
            <ReviewRow
              key={entry.id}
              entry={entry}
              disabled={!online || deciding !== null}
              onConfirm={() => void send(entry, { action: 'confirm' })}
              onReject={() => setRejecting(entry)}
            />
          ))}
        </ul>
      ) : loading ? (
        <p role="status" className="text-sm text-pos-muted">
          {t('register.review.loading')}
        </p>
      ) : error === null ? (
        <p className="text-sm text-pos-muted">{t('register.review.empty')}</p>
      ) : null}
      {hasMore && entries.length > 0 && (
        <button
          type="button"
          onClick={() => void loadMore()}
          disabled={loading || !online}
          className={`${buttonClass} border border-pos-border bg-pos-card text-pos-text hover:border-white/25`}
        >
          {loading ? t('register.review.loading') : t('register.review.more')}
        </button>
      )}
      {rejecting && (
        <RejectEntryDialog
          what={nameOf(rejecting)}
          amount={formatCurrency(rejecting.amount, rejecting.currency)}
          hasGoods={rejecting.hasGoods}
          online={online}
          pending={deciding !== null}
          onReject={(reason) => void send(rejecting, { action: 'reject', reason })}
          onClose={() => setRejecting(null)}
        />
      )}
    </div>
  );
};

interface ReviewRowProps {
  entry: ReviewEntry;
  disabled: boolean;
  onConfirm: () => void;
  onReject: () => void;
}

const ReviewRow: React.FC<ReviewRowProps> = ({ entry, disabled, onConfirm, onReject }) => {
  const { t, i18n } = useTranslation();
  const name = useEntryName()(entry);
  const amount = formatCurrency(entry.amount, entry.currency);
  const details = [entry.payee, entry.description, entry.note].filter(
    (text, index, all): text is string => text !== null && all.indexOf(text) === index
  );
  const about = { what: name, amount };
  return (
    <li className="space-y-3 rounded-xl border border-pos-border bg-pos-card p-4">
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0 space-y-1">
          <p className="break-words text-sm font-semibold text-pos-text">
            <bdi>{name}</bdi>
          </p>
          {details.map((text) => (
            <p key={text} className="break-words text-sm text-pos-muted">
              <bdi>{text}</bdi>
            </p>
          ))}
        </div>
        <div className="shrink-0 text-end">
          <p dir="ltr" className="text-base font-bold tabular-nums text-pos-text">
            {amount}
          </p>
          {entry.base && (
            <p dir="ltr" className="text-xs tabular-nums text-pos-muted">
              {formatCurrency(entry.base.amount, entry.base.currency)}
            </p>
          )}
        </div>
      </div>
      <p className="text-xs text-pos-muted">
        <bdi>
          {entry.withoutPin
            ? t('register.review.withoutPin')
            : entry.recordedBy && t('register.review.recordedBy', { name: entry.recordedBy })}
        </bdi>
        {entry.at && <bdi className="ms-2">{formatDate(entry.at, i18n.language)}</bdi>}
      </p>
      {entry.photoUrl && (
        <a
          href={entry.photoUrl}
          target="_blank"
          rel="noopener noreferrer"
          className="inline-flex min-h-11 items-center text-sm font-semibold text-pos-text underline"
        >
          {t('register.review.photo')}
        </a>
      )}
      {entry.own ? (
        <p className="text-sm text-pos-muted">{t('register.review.own')}</p>
      ) : (
        <div className="flex flex-wrap items-center gap-2">
          {entry.needsRate ? (
            <p className="w-full text-sm text-amber-300">{t('register.review.needsRate')}</p>
          ) : (
            <button
              type="button"
              disabled={disabled}
              onClick={onConfirm}
              aria-label={t('register.review.confirmFor', about)}
              className={`${buttonClass} flex-1 bg-pos-text text-pos-bg hover:opacity-90 sm:flex-none`}
            >
              {t('register.review.confirm')}
            </button>
          )}
          <button
            type="button"
            disabled={disabled}
            onClick={onReject}
            aria-label={t('register.review.rejectFor', about)}
            className={`${buttonClass} flex-1 border border-pos-border bg-pos-card text-pos-text hover:border-white/25 sm:flex-none`}
          >
            {t('register.review.reject')}
          </button>
        </div>
      )}
    </li>
  );
};

export default RegisterReview;

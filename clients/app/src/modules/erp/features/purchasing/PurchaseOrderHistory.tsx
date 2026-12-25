import React from 'react';
import { useTranslation } from 'react-i18next';
import { usePurchaseOrderHistory } from './usePurchaseOrders';
import { Skeleton } from '../../shared/components/Skeleton';
import { formatDateTime } from '../../shared/lib/format';

const KINDS = [
  'created',
  'edited',
  'sent',
  'approved',
  'cancelled',
  'partially_received',
  'received',
] as const;

type Kind = (typeof KINDS)[number] | 'other';

const kindOf = (kind: string | undefined): Kind => KINDS.find((known) => known === kind) ?? 'other';

const PurchaseOrderHistory: React.FC<{ orderId: string }> = ({ orderId }) => {
  const { t } = useTranslation();
  const historyQuery = usePurchaseOrderHistory(orderId);
  const events = historyQuery.data?.events ?? [];

  let body: React.ReactNode;
  if (historyQuery.isLoading) {
    body = (
      <div role="status" aria-live="polite" className="space-y-2">
        <span className="sr-only">{t('erp.purchasing.detail.history')}</span>
        <Skeleton className="h-4 w-64 max-w-full" />
        <Skeleton className="h-4 w-48 max-w-full" />
      </div>
    );
  } else if (historyQuery.isError) {
    body = (
      <div role="alert" className="flex flex-wrap items-center gap-3 text-sm">
        <span style={{ color: 'var(--hub-text-muted)' }}>
          {t('erp.purchasing.detail.historyFailed')}
        </span>
        <button
          type="button"
          onClick={() => void historyQuery.refetch()}
          className="rounded-lg px-3 py-1 text-xs font-medium focus-visible:outline focus-visible:outline-2"
          style={{ background: 'var(--hub-hover)', color: 'var(--hub-text)' }}
        >
          {t('erp.purchasing.detail.retry')}
        </button>
      </div>
    );
  } else if (events.length === 0) {
    body = (
      <p className="text-sm" style={{ color: 'var(--hub-text-muted)' }}>
        {t('erp.purchasing.detail.historyEmpty')}
      </p>
    );
  } else {
    body = (
      <ol className="space-y-3">
        {events.map((event, index) => {
          const who = event.actorName
            ? t('erp.purchasing.detail.historyBy', { name: `\u2068${event.actorName}\u2069` })
            : event.hasActor
              ? t('erp.purchasing.detail.historyBy', {
                  name: t('erp.purchasing.detail.unknownMember'),
                })
              : null;
          return (
            <li
              key={`${event.occurredAt ?? ''}-${index}`}
              data-testid="purchase-order-event"
              className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5 text-sm"
            >
              <span className="min-w-0 break-words" style={{ color: 'var(--hub-text)' }}>
                <span className="font-medium">
                  {t(`erp.purchasing.detail.historyEvent.${kindOf(event.kind)}`)}
                </span>
                {who ? <span style={{ color: 'var(--hub-text-muted)' }}> {who}</span> : null}
              </span>
              {event.occurredAt ? (
                <time
                  dateTime={event.occurredAt}
                  className="text-xs tabular-nums"
                  style={{ color: 'var(--hub-text-dim)' }}
                >
                  {formatDateTime(event.occurredAt)}
                </time>
              ) : null}
            </li>
          );
        })}
      </ol>
    );
  }

  return (
    <section
      className="rounded-xl p-4"
      style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
      aria-labelledby="po-detail-history"
    >
      <h3
        id="po-detail-history"
        className="text-sm font-semibold"
        style={{ color: 'var(--hub-text)' }}
      >
        {t('erp.purchasing.detail.history')}
      </h3>
      <div className="mt-2">{body}</div>
      <p className="mt-3 text-[11px]" style={{ color: 'var(--hub-text-dim)' }}>
        {t('erp.purchasing.detail.historyLag')}
      </p>
    </section>
  );
};

export default PurchaseOrderHistory;

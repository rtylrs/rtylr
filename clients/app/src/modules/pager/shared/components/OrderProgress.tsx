import React from 'react';
import { Trans, useTranslation } from 'react-i18next';
import {
  ORDER_STEPS,
  etaRange,
  isCancelledOrder,
  orderStep,
  type OrderTicket,
} from '../lib/orderSteps';

interface OrderProgressProps {
  ticket: OrderTicket & { cancelReason?: string | undefined };
  venue: string;
  /** The filled steps' colour: Rennili's green, or the menu's accent. */
  accent?: string;
}

const ESTIMATED_STEPS = new Set(['received', 'accepted', 'preparing']);

/**
 * The steps of a menu or counter order, its estimate, or why it was cancelled.
 * Shared by the menu order page and the Rennili ticket page.
 */
export function OrderProgress({
  ticket,
  venue,
  accent = 'var(--pager-accent, #0e4d3b)',
}: OrderProgressProps): React.JSX.Element | null {
  const { t } = useTranslation('pager');

  if (isCancelledOrder(ticket)) {
    const reason = ticket.cancelReason?.trim();
    return (
      <div className="w-full text-center" role="alert">
        <p className="m-0 text-lg font-bold text-red-600">{t('pager.order.cancelled')}</p>
        <p className="mt-1 mb-0 text-sm opacity-80">
          {reason ? (
            // Isolated: staff type the reason in any language, and an English
            // one would otherwise jumble its punctuation on an Arabic page.
            <Trans
              t={t}
              i18nKey="pager.order.cancelReason"
              values={{ reason }}
              components={{ reason: <bdi /> }}
              tOptions={{ interpolation: { escapeValue: false } }}
              shouldUnescape
            />
          ) : (
            t('pager.order.cancelledHint', { venue })
          )}
        </p>
      </div>
    );
  }

  const step = orderStep(ticket);
  if (!step) return null;
  const current = ORDER_STEPS.indexOf(step);
  const eta = ESTIMATED_STEPS.has(step)
    ? etaRange(ticket.expectedReadyAt, ticket.serverTime)
    : null;

  return (
    <div className="w-full">
      <ol className="m-0 flex list-none gap-1.5 p-0" aria-label={t('pager.order.stepsLabel')}>
        {ORDER_STEPS.map((name, index) => (
          <li
            key={name}
            className="flex min-w-0 flex-1 flex-col items-center gap-1.5"
            aria-current={index === current ? 'step' : undefined}
          >
            <span
              aria-hidden="true"
              className="block h-1.5 w-full rounded-full"
              style={{ background: index <= current ? accent : 'rgba(0,0,0,0.1)' }}
            />
            <span
              className={`max-w-full truncate text-[11px] leading-tight ${
                index === current ? 'font-bold' : index < current ? '' : 'opacity-50'
              }`}
            >
              {t(`pager.order.steps.${name}`)}
            </span>
          </li>
        ))}
      </ol>
      <p className="mt-3 mb-0 text-center text-lg font-bold" role="status">
        {t(`pager.order.headline.${step}`, { venue })}
      </p>
      {eta && (
        <p className="mt-1 mb-0 text-center text-sm font-semibold opacity-80">
          {eta === 'soon'
            ? t('pager.ticket.etaSoon')
            : t('pager.order.eta', { from: eta.from, to: eta.to })}
        </p>
      )}
    </div>
  );
}

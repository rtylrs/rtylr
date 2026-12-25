import React, { useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, CheckCheck } from 'lucide-react';
import type { Notification } from '../schemas/notifications';

interface FailedRowProps {
  /** The notification that could not be drawn. Only its identity is read here. */
  notification: Notification;
  waiting: boolean;
  unread: boolean;
  /** The keyboard is on this row. */
  active: boolean;
  /** Draws the real row again. */
  retry: () => void;
  onDone: () => void;
  onMarkRead: () => void;
}

/**
 * Stands in for a row that could not be drawn, so the rows around it stay.
 * It reads nothing from the notification, because that is what failed: the
 * reader can still clear it, and the keyboard can still land on it.
 */
export function FailedRow({
  notification,
  waiting,
  unread,
  active,
  retry,
  onDone,
  onMarkRead,
}: FailedRowProps): React.ReactElement {
  const { t, i18n } = useTranslation();
  const rowRef = useRef<HTMLDivElement>(null);

  // New data or another language may draw: try the real row again. Never on
  // the first render, which would try the same failure over and over.
  const seen = useRef({ notification, language: i18n.language });
  useEffect(() => {
    if (seen.current.notification === notification && seen.current.language === i18n.language)
      return;
    seen.current = { notification, language: i18n.language };
    retry();
  }, [notification, i18n.language, retry]);

  // The keyboard moved here: bring the row into view and give it focus. A row
  // that fails while it is the active one appears already active: it takes
  // focus only when nothing else holds it, so that another try, which can
  // fail again, never pulls focus away from where the reader is typing.
  const wasActive = useRef<boolean | null>(null);
  useEffect(() => {
    const appeared = wasActive.current === null;
    wasActive.current = active;
    const row = rowRef.current;
    if (!active || !row) return;
    const held = document.activeElement;
    const elsewhere = held !== null && held !== document.body && !row.contains(held);
    if (appeared && elsewhere) return;
    row.scrollIntoView?.({ block: 'nearest' });
    if (!row.contains(held)) row.focus({ preventScroll: true });
  }, [active]);

  return (
    <div
      ref={rowRef}
      role="listitem"
      tabIndex={active ? 0 : -1}
      aria-current={active || undefined}
      className={`notif-row-failed${active ? ' is-active' : ''}`}
    >
      <p className="notif-row-failed-text">{t('notifications.rowFailed')}</p>
      {waiting ? (
        <button type="button" className="notif-done notif-done-inline" onClick={onDone}>
          <Check size={14} aria-hidden="true" />
          {t('notifications.done')}
        </button>
      ) : unread ? (
        <button type="button" className="notif-done notif-done-inline" onClick={onMarkRead}>
          <CheckCheck size={14} aria-hidden="true" />
          {t('notifications.markRead')}
        </button>
      ) : null}
    </div>
  );
}

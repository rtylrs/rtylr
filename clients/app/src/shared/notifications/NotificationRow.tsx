import React, { useRef, useState } from 'react';
import { Trans, useTranslation } from 'react-i18next';
import {
  ArrowRight,
  AtSign,
  Bell,
  BellOff,
  Check,
  CheckCheck,
  CheckCircle2,
  Clock,
  MessageSquare,
  MoreHorizontal,
} from 'lucide-react';
import type { Notification } from '../schemas/notifications';
import { avatarTone, initialsOf, kindOf, type NotificationKind } from './present';
import { exactTime, friendlyTime } from './time';

const KIND_ICON: Record<
  NotificationKind,
  { icon: React.ComponentType<{ size?: number; color?: string }>; color: string }
> = {
  assigned: { icon: CheckCircle2, color: '#d93d42' },
  mentioned: { icon: AtSign, color: '#b7791f' },
  commented: { icon: MessageSquare, color: '#2b6cb0' },
  status_changed: { icon: ArrowRight, color: '#16a34a' },
  due_soon: { icon: Clock, color: '#c2410c' },
  other: { icon: Bell, color: 'var(--dash-text-dim)' },
};

const APP_DOT: Record<string, string> = {
  flow: '#d93d42',
  finance: '#16a34a',
  crm: '#2b6cb0',
  hr: '#7c3aed',
  erp: '#b45309',
  pos: '#0e7490',
};

const SWIPE_TO_READ = 80;

export type NotificationRowProps = {
  notification: Notification;
  /** Older updates about the same record, folded into this row. */
  folded?: Notification[];
  waiting: boolean;
  unread: boolean;
  touch: boolean;
  onOpen: (notification: Notification) => void;
  onDone: (notification: Notification) => void;
  onMarkRead: (ids: string[]) => void;
  /** Puts the notification off until tomorrow morning. */
  onSnooze?: (notification: Notification) => void;
  /** Stops notifications about the record this one is about. */
  onMute?: (notification: Notification) => void;
};

function Sentence({ notification }: { notification: Notification }) {
  const { t } = useTranslation();
  const kind = kindOf(notification);
  const subject = notification.subjectTitle || notification.body || notification.title;
  if (kind === 'other' || !notification.subjectTitle) {
    return <strong>{notification.title}</strong>;
  }
  const actor = notification.actorName || t('notifications.someone');
  const key =
    kind === 'assigned' && !notification.actorId
      ? 'notifications.sentence.assignedNoActor'
      : `notifications.sentence.${kind}`;
  const status =
    kind === 'status_changed'
      ? t(`notifications.status.${notification.body}`, { defaultValue: notification.body })
      : '';
  return (
    <Trans
      i18nKey={key}
      values={{ actor, subject, status }}
      components={{ actor: <strong />, subject: <strong />, status: <strong /> }}
      tOptions={{ interpolation: { escapeValue: false } }}
      shouldUnescape
    />
  );
}

function quoteOf(notification: Notification): string {
  const kind = kindOf(notification);
  if (kind === 'mentioned' || kind === 'commented') return notification.body;
  if (kind === 'other' && notification.body !== notification.title) return notification.body;
  return '';
}

export const NotificationRow: React.FC<NotificationRowProps> = ({
  notification,
  folded = [],
  waiting,
  unread,
  touch,
  onOpen,
  onDone,
  onMarkRead,
  onSnooze,
  onMute,
}) => {
  const { t, i18n } = useTranslation();
  const [offset, setOffset] = useState(0);
  const [moreOpen, setMoreOpen] = useState(false);
  const swipe = useRef<{ x: number; moved: boolean } | null>(null);
  const kind = kindOf(notification);
  const { icon: KindIcon, color } = KIND_ICON[kind];
  const name = notification.actorName;
  const quote = quoteOf(notification);
  const ids = [notification.id, ...folded.map((n) => n.id)];
  const rtl = i18n.dir?.() === 'rtl';
  const canSwipe = touch && !waiting && unread;
  const canMute = Boolean(onMute && notification.subjectType && notification.subjectId);
  const hasMore = Boolean(onSnooze || canMute);

  const moreButton = (className: string) => (
    <button
      type="button"
      className={className}
      title={t('notifications.more')}
      aria-label={t('notifications.more')}
      aria-expanded={moreOpen}
      onClick={(event) => {
        event.stopPropagation();
        setMoreOpen((open) => !open);
      }}
    >
      <MoreHorizontal size={16} aria-hidden="true" />
    </button>
  );

  const act = (event: React.MouseEvent, run: () => void) => {
    event.stopPropagation();
    setMoreOpen(false);
    run();
  };

  const doneButton = (className: string) => (
    <button
      type="button"
      className={`notif-done ${className}`}
      onClick={(event) => {
        event.stopPropagation();
        onDone(notification);
      }}
    >
      <Check size={14} aria-hidden="true" />
      {t('notifications.done')}
    </button>
  );

  const row = (
    <div
      role="listitem"
      className={`notif-row${unread ? ' is-unread' : ''}`}
      style={offset ? { transform: `translateX(${offset}px)` } : undefined}
      onClick={() => {
        if (swipe.current?.moved) return;
        onOpen(notification);
      }}
      onPointerDown={(event) => {
        if (canSwipe && event.pointerType === 'touch')
          swipe.current = { x: event.clientX, moved: false };
      }}
      onPointerMove={(event) => {
        if (!swipe.current) return;
        const dx = event.clientX - swipe.current.x;
        // Swipe toward the start edge: left in English, right in Arabic.
        const toward = rtl ? Math.max(0, dx) : Math.min(0, dx);
        if (Math.abs(toward) > 6) swipe.current.moved = true;
        setOffset(toward);
      }}
      onPointerUp={() => {
        if (swipe.current && Math.abs(offset) >= SWIPE_TO_READ) onMarkRead(ids);
        setOffset(0);
        window.setTimeout(() => {
          swipe.current = null;
        }, 0);
      }}
      onPointerCancel={() => {
        swipe.current = null;
        setOffset(0);
      }}
    >
      {name ? (
        <span
          className="notif-avatar"
          style={{ background: avatarTone(notification.actorId ?? name) }}
          aria-hidden="true"
        >
          {initialsOf(name)}
          <span className="notif-avatar-badge">
            <KindIcon size={13} color={color} />
          </span>
        </span>
      ) : (
        <span className="notif-avatar is-system" aria-hidden="true">
          <KindIcon size={18} color={color} />
        </span>
      )}
      <div className="min-w-0">
        <button
          type="button"
          className="notif-sentence text-start w-full bg-transparent border-0 p-0 cursor-pointer"
          onClick={(event) => {
            event.stopPropagation();
            onOpen(notification);
          }}
        >
          <Sentence notification={notification} />
        </button>
        {quote && (
          <div className="notif-quote" dir="auto">
            {quote}
          </div>
        )}
        <div className="notif-meta">
          <span>
            <i
              className="notif-meta-dot"
              style={{ background: APP_DOT[notification.app] ?? 'var(--dash-text-muted)' }}
            />
            {t(`appNames.short.${notification.app}`, { defaultValue: notification.app })}
          </span>
          {notification.contextLabel && (
            <>
              <span aria-hidden="true">·</span>
              <span>
                {notification.contextColor && (
                  <i className="notif-meta-dot" style={{ background: notification.contextColor }} />
                )}
                <bdi>{notification.contextLabel}</bdi>
              </span>
            </>
          )}
          <span aria-hidden="true">·</span>
          <time
            dateTime={notification.createdAt}
            title={exactTime(notification.createdAt, i18n.language)}
          >
            {friendlyTime(notification.createdAt, i18n.language, t)}
          </time>
        </div>
        {folded.length > 0 && (
          <div className="notif-fold">
            {t('notifications.moreUpdates', { count: folded.length })}
          </div>
        )}
        {waiting && touch && doneButton('notif-done-inline')}
        {moreOpen && (
          <div className="notif-more-strip">
            {unread && (
              <button type="button" onClick={(event) => act(event, () => onMarkRead(ids))}>
                <CheckCheck size={14} aria-hidden="true" />
                {t('notifications.markRead')}
              </button>
            )}
            {onSnooze && (
              <button type="button" onClick={(event) => act(event, () => onSnooze(notification))}>
                <Clock size={14} aria-hidden="true" />
                {t('notifications.remindTomorrow')}
              </button>
            )}
            {canMute && onMute && (
              <button type="button" onClick={(event) => act(event, () => onMute(notification))}>
                <BellOff size={14} aria-hidden="true" />
                {t(`notifications.mute.${notification.subjectType}`, {
                  defaultValue: t('notifications.mute.other'),
                })}
              </button>
            )}
          </div>
        )}
      </div>
      <div className="notif-end">
        {unread && (
          <span
            className="notif-unread-dot"
            role="img"
            aria-label={t('common.management.unreadNotifications')}
          />
        )}
        {waiting && !touch && doneButton('')}
        {hasMore && (touch || waiting) && moreButton('notif-more-touch')}
      </div>
      {!waiting && !touch && (unread || hasMore) && (
        <div className="notif-hover-actions">
          {unread && (
            <button
              type="button"
              title={t('notifications.markRead')}
              aria-label={t('notifications.markRead')}
              onClick={(event) => {
                event.stopPropagation();
                onMarkRead(ids);
              }}
            >
              <CheckCheck size={16} aria-hidden="true" />
            </button>
          )}
          {hasMore && moreButton('')}
        </div>
      )}
    </div>
  );

  if (!canSwipe) return row;
  return (
    <div className="notif-swipe">
      <div
        className="notif-swipe-behind"
        style={rtl ? { justifyContent: 'flex-start' } : undefined}
        aria-hidden="true"
      >
        <CheckCheck size={16} />
        {t('notifications.swipeRead')}
      </div>
      {row}
    </div>
  );
};

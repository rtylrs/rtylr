import React, { useEffect, useRef, useState } from 'react';
import { Trans, useTranslation } from 'react-i18next';
import {
  AlertCircle,
  ArrowRight,
  AtSign,
  Bell,
  BellOff,
  CalendarCheck,
  CalendarClock,
  CalendarPlus,
  CalendarX,
  FileInput,
  Flag,
  Inbox,
  Check,
  CheckCheck,
  CheckCircle2,
  Clock,
  Hash,
  MessageSquare,
  MoreHorizontal,
  Reply,
  UserPlus,
  UserRoundCheck,
  Wallet,
} from 'lucide-react';
import type { Notification } from '../schemas/notifications';
import { avatarTone, initialsOf, kindOf, type NotificationKind } from './present';
import { MAX_REPLY } from './reply';
import { exactTime, friendlyTime, numberingLocale } from './time';
import { TimeMenu, type TimeOption } from './TimeMenu';

const KIND_ICON: Record<
  NotificationKind,
  { icon: React.ComponentType<{ size?: number; color?: string }>; color: string }
> = {
  team_assigned: { icon: UserRoundCheck, color: '#2b6cb0' },
  assigned: { icon: CheckCircle2, color: '#d93d42' },
  mentioned: { icon: AtSign, color: '#b7791f' },
  commented: { icon: MessageSquare, color: '#2b6cb0' },
  keyword: { icon: Hash, color: '#7c3aed' },
  status_changed: { icon: ArrowRight, color: '#16a34a' },
  reassigned: { icon: UserRoundCheck, color: '#0e7490' },
  due_changed: { icon: CalendarClock, color: '#c2410c' },
  due_soon: { icon: Clock, color: '#c2410c' },
  stage_changed: { icon: ArrowRight, color: '#2b6cb0' },
  requested: { icon: CalendarPlus, color: '#7c3aed' },
  approved: { icon: CalendarCheck, color: '#16a34a' },
  rejected: { icon: CalendarX, color: '#d93d42' },
  overdue: { icon: AlertCircle, color: '#c2410c' },
  payment_received: { icon: Wallet, color: '#16a34a' },
  imported: { icon: FileInput, color: '#2b6cb0' },
  captured: { icon: Inbox, color: '#2b6cb0' },
  received: { icon: UserPlus, color: '#0d9488' },
  voids_flagged: { icon: Flag, color: '#b7791f' },
  short_close_flagged: { icon: Flag, color: '#b7791f' },
  edit_flagged: { icon: Flag, color: '#b7791f' },
  other: { icon: Bell, color: 'var(--dash-text-dim)' },
};

const APP_DOT: Record<string, string> = {
  flow: '#d93d42',
  finance: '#16a34a',
  crm: '#2b6cb0',
  hr: '#7c3aed',
  erp: '#b45309',
  pos: '#0e7490',
  recruit: '#0d9488',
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
  /** Puts the notification off until a time. */
  onSnooze?: (notification: Notification, until: Date) => void;
  /** Snooze choices for right now, and the zone custom times are read in. */
  snoozeOptions?: () => TimeOption[];
  zone?: string;
  /** Stops notifications about the record this one is about. */
  onMute?: (notification: Notification) => void;
  /** Answers it in place; given only when this notification can be answered. */
  onReply?: (notification: Notification, text: string) => Promise<void>;
  /** The open menu or reply box for this row, controlled by the list. */
  panel?: 'snooze' | 'reply' | null;
  onPanel?: (panel: 'snooze' | 'reply' | null) => void;
  /** The row the keyboard is on. */
  active?: boolean;
  /** Shows a checkbox for bulk actions. */
  selectable?: boolean;
  selected?: boolean;
  onToggleSelect?: () => void;
};

const ISO_DAY = /^(\d{4})-(\d{2})-(\d{2})$/;

/** "Dec 4" for a 2026-12-04 due date, in the reader's language. */
export function dueDay(value: string, language: string): string | null {
  const m = ISO_DAY.exec(value);
  if (!m) return null;
  const at = Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  return new Intl.DateTimeFormat(numberingLocale(language), {
    day: 'numeric',
    month: 'short',
    timeZone: 'UTC',
  }).format(at);
}

/** "Dec 4 – Dec 6" for a leave's 2026-12-04/2026-12-06, or one day. */
export function dayRange(value: string, language: string): string | null {
  const [from, to = from] = value.split('/');
  const start = dueDay(from, language);
  const end = dueDay(to, language);
  if (!start || !end) return null;
  return from === to ? start : `${start} – ${end}`;
}

/** The longest fraction every number formatter accepts. */
const MAX_DECIMALS = 20;

/** "$1,250.50" for "1250.5 USD", in the reader's language with Western digits. */
export function amountOf(value: string, language: string): string | null {
  const [amount, currency] = value.trim().split(/\s+/);
  const number = Number(amount);
  // Two decimals, or more when the amount has them, such as 5.001 KWD. Capped,
  // because the formatters refuse a longer fraction.
  const digits = Math.min(MAX_DECIMALS, Math.max(2, amount.split('.')[1]?.length ?? 0));
  if (!amount || !Number.isFinite(number)) return null;
  try {
    return new Intl.NumberFormat(numberingLocale(language), {
      style: currency ? 'currency' : 'decimal',
      currency: currency || undefined,
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    }).format(number);
  } catch {
    return `${number.toFixed(digits)} ${currency ?? ''}`.trim();
  }
}

/** The task statuses that have a translated name. Any other text is shown as it came. */
const TASK_STATUSES = ['backlog', 'todo', 'in_progress', 'in_review', 'done', 'cancelled'] as const;

function isTaskStatus(value: string): value is (typeof TASK_STATUSES)[number] {
  return (TASK_STATUSES as readonly string[]).includes(value);
}

/** The record an event is about: lead in crm.lead.assigned. */
const objectOf = (eventType: string) => eventType.split('.').slice(-2, -1)[0] ?? '';

/** The leave's days, before any reason on the next line. */
const firstLine = (body: string) => body.split('\n')[0].trim();

function sentenceKey(notification: Notification, kind: NotificationKind, day: string | null) {
  if (kind === 'assigned') {
    const object = objectOf(notification.eventType);
    if (object === 'lead' || object === 'deal') return `notifications.sentence.${object}_assigned`;
    if (!notification.actorId) return 'notifications.sentence.assignedNoActor';
  }
  if (kind === 'due_changed' && !day) return 'notifications.sentence.due_cleared';
  return `notifications.sentence.${kind}`;
}

function Sentence({ notification }: { notification: Notification }) {
  const { t, i18n } = useTranslation();
  const kind = kindOf(notification);
  const subject = notification.subjectTitle || notification.body || notification.title;
  if (kind === 'other' || !notification.subjectTitle) {
    return <strong dir="auto">{notification.title}</strong>;
  }
  const actor = notification.actorName || t('notifications.someone');
  const day = kind === 'due_changed' ? dueDay(notification.body, i18n.language) : null;
  const key = sentenceKey(notification, kind, day);
  // The third value: a status, a keyword, who has it now, a date, an amount,
  // how many leads or where one came from.
  let status = day ?? '';
  if (kind === 'status_changed') {
    status = isTaskStatus(notification.body)
      ? t(`notifications.status.${notification.body}`)
      : notification.body;
  } else if (kind === 'keyword') {
    status = notification.title;
  } else if (
    kind === 'reassigned' ||
    kind === 'stage_changed' ||
    kind === 'captured' ||
    kind === 'received' ||
    kind === 'voids_flagged'
  ) {
    status = notification.body;
  } else if (kind === 'imported') {
    const count = Number(notification.body);
    status = Number.isFinite(count)
      ? new Intl.NumberFormat(numberingLocale(i18n.language)).format(count)
      : notification.body;
  } else if (kind === 'requested' || kind === 'approved' || kind === 'rejected') {
    const days = firstLine(notification.body);
    status = dayRange(days, i18n.language) ?? days;
  } else if (kind === 'overdue' || kind === 'payment_received' || kind === 'short_close_flagged') {
    status = amountOf(notification.body, i18n.language) ?? notification.body;
  }
  // The translation only places the three values: their text is handed to
  // React directly, so text that looks like a tag is shown as typed.
  return (
    <Trans
      i18nKey={key}
      values={{ actor: '', subject: '', status: '' }}
      components={{
        actor: <Value text={actor} />,
        subject: <Value text={subject} />,
        status: <Value text={status} />,
      }}
    />
  );
}

/**
 * One value of the sentence. Whatever the translation put inside the tag is dropped.
 * Each value takes its direction from its own text, so an English title in an
 * Arabic sentence keeps its brackets and full stops where they were typed.
 */
function Value({ text }: { text: string }) {
  return <strong dir="auto">{text}</strong>;
}

function quoteOf(notification: Notification): string {
  const kind = kindOf(notification);
  // A keyword found in the task's own title is already in the sentence.
  if (kind === 'keyword' && notification.body === notification.subjectTitle) return '';
  // A declined leave quotes the reason under its dates.
  if (kind === 'rejected') return notification.body.split('\n').slice(1).join('\n').trim();
  if (kind === 'mentioned' || kind === 'commented' || kind === 'keyword') return notification.body;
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
  snoozeOptions,
  zone = 'UTC',
  onMute,
  onReply,
  panel = null,
  onPanel,
  active = false,
  selectable = false,
  selected = false,
  onToggleSelect,
}) => {
  const { t, i18n } = useTranslation();
  const [offset, setOffset] = useState(0);
  const [moreOpen, setMoreOpen] = useState(false);
  const [draft, setDraft] = useState('');
  const [sending, setSending] = useState(false);
  const swipe = useRef<{ x: number; moved: boolean } | null>(null);
  const rowRef = useRef<HTMLDivElement>(null);
  const snoozeAnchor = useRef<HTMLButtonElement>(null);

  // The keyboard moved here: bring the row into view and give it focus.
  useEffect(() => {
    if (!active || !rowRef.current) return;
    rowRef.current.scrollIntoView?.({ block: 'nearest' });
    if (!rowRef.current.contains(document.activeElement))
      rowRef.current.focus({ preventScroll: true });
  }, [active]);
  const kind = kindOf(notification);
  const { icon: KindIcon, color } = KIND_ICON[kind];
  const name = notification.actorName;
  const quote = quoteOf(notification);
  const ids = [notification.id, ...folded.map((n) => n.id)];
  const rtl = i18n.dir?.() === 'rtl';
  const canSwipe = touch && !waiting && unread;
  const canMute = Boolean(onMute && notification.subjectType && notification.subjectId);
  const canSnooze = Boolean(onSnooze && snoozeOptions);
  const hasMore = Boolean(canSnooze || canMute || onReply);
  const snoozing = panel === 'snooze';
  const replying = panel === 'reply';

  const send = async () => {
    if (!onReply || !draft.trim() || sending) return;
    setSending(true);
    try {
      await onReply(notification, draft);
      setDraft('');
      onPanel?.(null);
    } catch {
      // The list said what went wrong; the draft stays for another try.
    } finally {
      setSending(false);
    }
  };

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
      ref={rowRef}
      role="listitem"
      tabIndex={active ? 0 : -1}
      aria-current={active || undefined}
      data-notification-id={notification.id}
      className={`notif-row${unread ? ' is-unread' : ''}${active ? ' is-active' : ''}${
        selectable ? ' is-selectable' : ''
      }${selected ? ' is-selected' : ''}`}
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
      {selectable && (
        <input
          type="checkbox"
          className="notif-select"
          checked={selected}
          aria-label={t('notifications.bulk.select')}
          onClick={(event) => event.stopPropagation()}
          onChange={() => onToggleSelect?.()}
        />
      )}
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
        {replying && onReply && (
          <form
            className="notif-reply"
            onClick={(event) => event.stopPropagation()}
            onSubmit={(event) => {
              event.preventDefault();
              void send();
            }}
          >
            <label className="sr-only" htmlFor={`notif-reply-${notification.id}`}>
              {t('notifications.reply.label', {
                name: notification.actorName || t('notifications.someone'),
              })}
            </label>
            <textarea
              id={`notif-reply-${notification.id}`}
              dir="auto"
              rows={2}
              maxLength={MAX_REPLY}
              value={draft}
              autoFocus
              placeholder={t('notifications.reply.placeholder')}
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={(event) => {
                event.stopPropagation();
                if (event.key === 'Escape') {
                  event.preventDefault();
                  onPanel?.(null);
                  rowRef.current?.focus();
                } else if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
                  event.preventDefault();
                  void send();
                }
              }}
            />
            <div className="notif-reply-actions">
              <span className="notif-reply-hint">{t('notifications.reply.hint')}</span>
              <button type="button" className="notif-reply-cancel" onClick={() => onPanel?.(null)}>
                {t('notifications.reply.cancel')}
              </button>
              <button
                type="submit"
                className="notif-reply-send"
                disabled={!draft.trim() || sending}
              >
                {t('notifications.reply.send')}
              </button>
            </div>
          </form>
        )}
        {moreOpen && (
          <div className="notif-more-strip">
            {unread && (
              <button type="button" onClick={(event) => act(event, () => onMarkRead(ids))}>
                <CheckCheck size={14} aria-hidden="true" />
                {t('notifications.markRead')}
              </button>
            )}
            {onReply && (
              <button type="button" onClick={(event) => act(event, () => onPanel?.('reply'))}>
                <Reply size={14} aria-hidden="true" />
                {t('notifications.reply.button')}
              </button>
            )}
            {canSnooze && (
              <button
                ref={snoozeAnchor}
                type="button"
                aria-haspopup="dialog"
                aria-expanded={snoozing}
                onClick={(event) => {
                  event.stopPropagation();
                  onPanel?.(snoozing ? null : 'snooze');
                }}
              >
                <Clock size={14} aria-hidden="true" />
                {t('notifications.snooze')}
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
      {canSnooze && onSnooze && snoozeOptions && (
        <TimeMenu
          open={snoozing}
          anchorRef={moreOpen && snoozeAnchor.current ? snoozeAnchor : rowRef}
          onClose={() => onPanel?.(null)}
          title={t('notifications.snoozeUntil')}
          options={snoozing ? snoozeOptions() : []}
          zone={zone}
          confirmLabel={t('notifications.snooze')}
          onPick={(at) => {
            setMoreOpen(false);
            onSnooze(notification, at);
          }}
        />
      )}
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

import { GuideBeside } from '../components/GuideBeside';
import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { Bell, CheckCheck, Check, Clock, Mail, X } from 'lucide-react';
import { toast } from 'sonner';
import { ErrorBoundary } from '@voxire/ui';
import { EmptyState } from '../components/dash/EmptyState';
import { SkeletonList } from '../components/dash/SkeletonList';
import { Button } from '../components/ui';
import {
  useBulkNotifications,
  useMarkNotificationDone,
  useMarkNotificationRead,
  useMarkNotificationsRead,
  useNotificationPages,
  type NotificationFilter,
} from '../hooks/queries/useNotifications';
import {
  useMuteNotification,
  useSnoozeNotification,
  useUnmute,
} from '../hooks/queries/useNotificationPreferences';
import type { Notification } from '../schemas/notifications';
import { buildSections, needsYou, waitingCount } from './present';
import { FailedRow } from './FailedRow';
import { NotificationRow } from './NotificationRow';
import { canReply, sendReply } from './reply';
import { reportFailedRow } from './reportFailedRow';
import { resolveNotificationTarget } from './target';
import { TimeMenu } from './TimeMenu';
import { useReaderZone, useSnoozeOptions } from './timeOptions';
import { shortWhen } from './when';
// Self-hosted, Arabic glyphs only; the browser fetches it only for Arabic text.
import '@fontsource/ibm-plex-sans-arabic/arabic-400.css';
import '@fontsource/ibm-plex-sans-arabic/arabic-500.css';
import '@fontsource/ibm-plex-sans-arabic/arabic-600.css';
import '@fontsource/ibm-plex-sans-arabic/arabic-700.css';
import './notifications.css';

export type NotificationListProps = {
  /** Only this app's notifications; every app when omitted. */
  app?: string;
  /** Kind, unread, what needs the reader, or the Done history. */
  filter?: NotificationFilter;
  /** Phone layout: bigger targets, Done under the text, swipe to mark read. */
  touch?: boolean;
  /** Caps each section, for the bell panel. */
  limit?: number;
  /**
   * The full page: keyboard shortcuts, checkboxes and bulk actions. Only one
   * list on a page should have it.
   */
  triage?: boolean;
  /** "?" was pressed: show the shortcuts. */
  onHelp?: () => void;
  /**
   * Opens a notification. Return true when handled; otherwise its link is
   * followed.
   */
  onOpen?: (notification: Notification) => boolean | void;
  /** Called after a notification was opened, e.g. to close the panel. */
  onOpened?: () => void;
};

type Row = {
  notification: Notification;
  folded: Notification[];
  waiting: boolean;
  unread: boolean;
  ids: string[];
};

type Panel = { id: string; panel: 'snooze' | 'reply' } | null;

// Inputs that only take a click keep the shortcuts working.
const CLICK_INPUTS = new Set(['checkbox', 'radio', 'button', 'submit', 'reset']);

/** Keeps typed text apart from the sentence around it, whichever way either one reads. */
function isolated(text: string): string {
  return `\u2068${text}\u2069`;
}

function typing(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target instanceof HTMLInputElement) return !CLICK_INPUTS.has(target.type);
  return target.isContentEditable || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT';
}

export const NotificationList: React.FC<NotificationListProps> = ({
  app,
  filter = {},
  touch = false,
  limit,
  triage = false,
  onHelp,
  onOpen,
  onOpened,
}) => {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const main = useNotificationPages(app, filter);
  // "Needs you" at the top asks the server as the filter does, so an old item
  // shows there however many newer updates sit in front of it.
  const sectioned = !filter.done && !filter.needsYou;
  const top = useNotificationPages(app, { ...filter, needsYou: true }, sectioned);
  const waiting = filter.needsYou ? main : top;
  const isLoading = main.isLoading || (sectioned && top.isLoading);
  const refetch = () => {
    void main.refetch();
    if (sectioned) void top.refetch();
  };
  const markRead = useMarkNotificationRead();
  const markManyRead = useMarkNotificationsRead();
  const markDone = useMarkNotificationDone();
  const bulk = useBulkNotifications();
  const snooze = useSnoozeNotification();
  const mute = useMuteNotification();
  const unmute = useUnmute();
  const zone = useReaderZone();
  const snoozeOptions = useSnoozeOptions(zone);

  const [activeId, setActiveId] = useState<string | null>(null);
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const [panel, setPanel] = useState<Panel>(null);
  const [bulkSnoozing, setBulkSnoozing] = useState(false);
  const bulkSnoozeAnchor = useRef<HTMLButtonElement>(null);
  // A row can fail again after another try: one report for each notification.
  const reported = useRef(new Set<string>());

  const notifications = useMemo(
    () => main.data?.pages.flatMap((page) => page.notifications) ?? [],
    [main.data]
  );
  const waitingItems = useMemo(
    () =>
      filter.done
        ? []
        : (waiting.data?.pages.flatMap((page) => page.notifications) ?? []).filter(needsYou),
    [waiting.data, filter.done]
  );
  const needsTotal = waitingCount(waiting.data?.pages);

  // The rows in the order they show: what needs the reader, then updates. The
  // Done history is one plain list.
  const { needsRows, updateRows, rows } = useMemo(() => {
    if (filter.done) {
      const flat: Row[] = notifications.map((n) => ({
        notification: n,
        folded: [],
        waiting: false,
        unread: !n.read,
        ids: [n.id],
      }));
      return { needsRows: [] as Row[], updateRows: flat, rows: flat };
    }
    const needs: Row[] = waitingItems.map((n) => ({
      notification: n,
      folded: [],
      waiting: true,
      unread: !n.read,
      ids: [n.id],
    }));
    const listed = filter.needsYou ? [] : buildSections(notifications).updates;
    const updates: Row[] = listed.map((u) => ({
      notification: u.notification,
      folded: u.folded,
      waiting: false,
      unread: u.unread,
      ids: [u.notification.id, ...u.folded.map((n) => n.id)],
    }));
    const shownNeeds = limit ? needs.slice(0, limit) : needs;
    const shownUpdates = limit ? updates.slice(0, limit) : updates;
    return {
      needsRows: shownNeeds,
      updateRows: shownUpdates,
      rows: [...shownNeeds, ...shownUpdates],
    };
  }, [notifications, waitingItems, filter.done, filter.needsYou, limit]);

  // Forget selections and the cursor for rows that left the list.
  useEffect(() => {
    const present = new Set(rows.map((r) => r.notification.id));
    setSelected((old) => {
      const next = new Set([...old].filter((id) => present.has(id)));
      return next.size === old.size ? old : next;
    });
    if (activeId && !present.has(activeId)) setActiveId(rows[0]?.notification.id ?? null);
  }, [rows, activeId]);

  // A new filter starts fresh.
  const filterKey = `${app ?? ''}|${filter.kind ?? ''}|${filter.unread ?? ''}|${filter.done ?? ''}|${filter.needsYou ?? ''}`;
  useEffect(() => {
    setSelected(new Set());
    setActiveId(null);
    setPanel(null);
  }, [filterKey]);

  const open = useCallback(
    (notification: Notification) => {
      if (!notification.read) markRead.mutate(notification.id);
      if (onOpen?.(notification) !== true) {
        const target = resolveNotificationTarget(notification.link ?? notification.href);
        if (target?.isCurrentOrigin) void navigate({ to: target.path });
        else if (target) window.location.assign(target.href);
      }
      onOpened?.();
    },
    [markRead, navigate, onOpen, onOpened]
  );

  const failed = () => toast.error(t('notifications.actionFailed'));

  const snoozeOne = (n: Notification, until: Date) =>
    snooze.mutate(
      { id: n.id, until },
      {
        onSuccess: () =>
          toast.success(
            t('notifications.snoozedUntil', { time: shortWhen(until, zone, i18n.language) }),
            {
              action: {
                label: t('notifications.undo'),
                onClick: () => snooze.mutate({ id: n.id, until: null }),
              },
            }
          ),
        onError: failed,
      }
    );

  const reply = async (n: Notification, text: string) => {
    try {
      await sendReply(n, text);
    } catch (error) {
      toast.error(t('notifications.reply.failed'));
      throw error;
    }
    if (needsYou(n)) markDone.mutate(n.id);
    else if (!n.read) markRead.mutate(n.id);
    toast.success(t('notifications.reply.sent'));
  };

  const runBulk = (action: 'read' | 'unread' | 'done' | 'snooze', ids: string[], until?: Date) => {
    if (ids.length === 0) return;
    bulk.mutate(
      { action, ids: ids.slice(0, 200), until },
      {
        onSuccess: () => {
          if (action === 'snooze' && until) {
            toast.success(
              t('notifications.bulk.snoozed', {
                count: ids.length,
                time: shortWhen(until, zone, i18n.language),
              }),
              {
                action: {
                  label: t('notifications.undo'),
                  onClick: () => ids.forEach((id) => snooze.mutate({ id, until: null })),
                },
              }
            );
          }
        },
        onError: failed,
      }
    );
  };

  const selectedIds = rows.filter((r) => selected.has(r.notification.id)).flatMap((r) => r.ids);
  const toggleSelect = (id: string) =>
    setSelected((old) => {
      const next = new Set(old);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  const clearSelection = () => setSelected(new Set());

  // Gmail and Linear style keys, on the full page only, never while typing.
  const keyState = useRef({ rows, activeId, panel, selected });
  keyState.current = { rows, activeId, panel, selected };
  useEffect(() => {
    if (!triage || touch) return;
    let chordAt = 0;
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
      if (typing(event.target)) return;
      // "g" starts the app's go-to chords (g s for settings, g n for this
      // page); the key after it belongs to them.
      if (event.key === 'g') {
        chordAt = Date.now();
        return;
      }
      if (Date.now() - chordAt < 1500) {
        chordAt = 0;
        return;
      }
      // A dialog the reader is in (a modal, the bell panel) or an open time
      // menu has the keyboard. A banner that only sits on the page, like the
      // cookie notice, does not.
      if (document.querySelector('.notif-time-menu')) return;
      if (document.activeElement?.closest('[role="dialog"], [role="alertdialog"]')) return;
      const { rows: list, activeId: current, selected: chosen } = keyState.current;
      if (list.length === 0 && event.key !== '?') return;
      const index = Math.max(
        0,
        list.findIndex((r) => r.notification.id === current)
      );
      const row = list.find((r) => r.notification.id === current) ?? null;
      const move = (to: number) => {
        const next = list[Math.min(list.length - 1, Math.max(0, to))];
        if (next) setActiveId(next.notification.id);
      };
      const handled = () => event.preventDefault();
      switch (event.key) {
        case 'j':
        case 'ArrowDown':
          handled();
          move(current ? index + 1 : 0);
          return;
        case 'k':
        case 'ArrowUp':
          handled();
          move(current ? index - 1 : 0);
          return;
        case '?':
          handled();
          onHelp?.();
          return;
        case 'Escape':
          if (chosen.size > 0) {
            handled();
            clearSelection();
          }
          return;
      }
      if (!row) return;
      // Enter on a button inside the row belongs to that button.
      if (event.key === 'Enter') {
        if (event.target instanceof HTMLElement && event.target.closest('button, a')) return;
        handled();
        open(row.notification);
        return;
      }
      switch (event.key) {
        case 'e':
          handled();
          if (row.waiting) markDone.mutate(row.notification.id);
          else if (row.unread) markManyRead.mutate(row.ids);
          move(index + 1);
          return;
        case 'u':
          handled();
          runBulk(row.unread ? 'read' : 'unread', row.ids);
          return;
        case 's':
          handled();
          setPanel({ id: row.notification.id, panel: 'snooze' });
          return;
        case 'r':
          if (!canReply(row.notification)) return;
          handled();
          setPanel({ id: row.notification.id, panel: 'reply' });
          return;
        case 'x':
          handled();
          toggleSelect(row.notification.id);
          return;
      }
    };
    // Capture runs before the app-wide shortcuts, so "?" lists these keys here
    // instead of opening search; handled keys are marked so they act once.
    document.addEventListener('keydown', onKey, true);
    return () => document.removeEventListener('keydown', onKey, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- keyState carries the latest rows.
  }, [triage, touch, onHelp, open]);

  if (isLoading) {
    return (
      <div className="p-2" aria-busy="true">
        <SkeletonList rows={4} withAvatar />
      </div>
    );
  }

  // A failed load is said as such: an empty list would claim there is nothing.
  if (
    (main.isError && notifications.length === 0) ||
    (sectioned && top.isError && top.data === undefined)
  ) {
    return (
      <div className="notif-ui">
        <div className="notif-error" role="alert">
          <div>
            <strong>{t('notifications.loadFailedTitle')}</strong>
            <p>{t('notifications.loadFailedDescription')}</p>
          </div>
          <Button variant="outline" size="sm" onClick={refetch}>
            {t('notifications.retry')}
          </Button>
        </div>
      </div>
    );
  }

  const moreWaiting = !limit && !filter.done && waiting.hasNextPage;
  const moreUpdates = !limit && !filter.needsYou && main.hasNextPage;

  if (rows.length === 0 && !moreWaiting && !moreUpdates) {
    // With a second filter on top, the plain text would claim too much.
    const narrowed = Boolean((filter.kind || filter.needsYou) && (filter.unread || app));
    const description = filter.done
      ? t('notifications.empty.done')
      : narrowed
        ? t('notifications.empty.filtered')
        : filter.needsYou
          ? t('notifications.empty.needsYou')
          : filter.kind
            ? t(`notifications.empty.kind.${filter.kind}`, {
                defaultValue: t('notifications.empty.filtered'),
              })
            : filter.unread
              ? t('notifications.emptyNoUnreadDescription')
              : t('notifications.emptyNoneDescription');
    return (
      <div className="p-4">
        <EmptyState
          icon={Bell}
          title={t('notifications.emptyAllCaughtUpTitle')}
          description={description}
          action={{ label: t('common.refresh'), onClick: refetch }}
        />
      </div>
    );
  }

  const loadMore = (list: typeof main) => (
    <div className="px-2 py-3 flex justify-center">
      <Button
        variant="secondary"
        size="sm"
        onClick={() => void list.fetchNextPage()}
        disabled={list.isFetchingNextPage}
      >
        {t('notifications.loadMore')}
      </Button>
    </div>
  );

  const reportOnce = (error: Error, notification: Notification) => {
    if (reported.current.has(notification.id)) return;
    reported.current.add(notification.id);
    reportFailedRow(error, notification);
  };

  const renderRow = (row: Row) => {
    const id = row.notification.id;
    const replyable = canReply(row.notification);
    return (
      <ErrorBoundary
        key={id}
        onError={(error) => reportOnce(error, row.notification)}
        fallback={({ reset }) => (
          <FailedRow
            notification={row.notification}
            waiting={row.waiting}
            unread={row.unread}
            active={triage && activeId === id}
            retry={reset}
            onDone={() => markDone.mutate(id)}
            onMarkRead={() => markManyRead.mutate(row.ids)}
          />
        )}
      >
        <NotificationRow
          notification={row.notification}
          folded={row.folded}
          waiting={row.waiting}
          unread={row.unread}
          touch={touch}
          onOpen={open}
          onDone={(n) => markDone.mutate(n.id)}
          onMarkRead={(ids) => markManyRead.mutate(ids)}
          onSnooze={filter.done ? undefined : snoozeOne}
          snoozeOptions={snoozeOptions}
          zone={zone}
          onMute={(n) =>
            mute.mutate(n.id, {
              onSuccess: () =>
                toast.success(
                  t('notifications.muted', { subject: isolated(n.subjectTitle || n.title) }),
                  {
                    action: {
                      label: t('notifications.undo'),
                      onClick: () =>
                        unmute.mutate({
                          app: n.app,
                          subjectType: n.subjectType ?? '',
                          subjectId: n.subjectId ?? '',
                        }),
                    },
                  }
                ),
              onError: failed,
            })
          }
          onReply={replyable ? reply : undefined}
          panel={panel?.id === id ? panel.panel : null}
          onPanel={(next) => setPanel(next ? { id, panel: next } : null)}
          active={triage && activeId === id}
          selectable={triage && !touch}
          selected={selected.has(id)}
          onToggleSelect={() => toggleSelect(id)}
        />
      </ErrorBoundary>
    );
  };

  return (
    <div className={`notif-ui${touch ? ' is-compact-touch' : ''}`}>
      {triage && selected.size > 0 && (
        <div className="notif-bulk" role="toolbar" aria-label={t('notifications.bulk.label')}>
          <GuideBeside guide="hub.notifications.selection" className="min-h-11 pe-3.5">
            <span className="notif-bulk-count">
              {t('notifications.bulk.selected', { count: selected.size })}
            </span>
          </GuideBeside>
          <button
            type="button"
            onClick={() => runBulk('read', selectedIds)}
            disabled={bulk.isPending}
          >
            <CheckCheck size={14} aria-hidden="true" />
            {t('notifications.markRead')}
          </button>
          <button
            type="button"
            onClick={() => runBulk('unread', selectedIds)}
            disabled={bulk.isPending}
          >
            <Mail size={14} aria-hidden="true" />
            {t('notifications.bulk.markUnread')}
          </button>
          {!filter.done && (
            <button
              type="button"
              onClick={() => runBulk('done', selectedIds)}
              disabled={bulk.isPending}
            >
              <Check size={14} aria-hidden="true" />
              {t('notifications.done')}
            </button>
          )}
          {!filter.done && (
            <button
              ref={bulkSnoozeAnchor}
              type="button"
              aria-haspopup="dialog"
              aria-expanded={bulkSnoozing}
              onClick={() => setBulkSnoozing((v) => !v)}
              disabled={bulk.isPending}
            >
              <Clock size={14} aria-hidden="true" />
              {t('notifications.snooze')}
            </button>
          )}
          <span className="notif-bulk-spacer" />
          {selected.size < rows.length && (
            <button
              type="button"
              onClick={() => setSelected(new Set(rows.map((r) => r.notification.id)))}
            >
              {t('notifications.bulk.selectAll', { n: rows.length })}
            </button>
          )}
          <button type="button" onClick={clearSelection} aria-label={t('notifications.bulk.clear')}>
            <X size={14} aria-hidden="true" />
          </button>
          <TimeMenu
            open={bulkSnoozing}
            anchorRef={bulkSnoozeAnchor}
            onClose={() => setBulkSnoozing(false)}
            title={t('notifications.snoozeUntil')}
            options={bulkSnoozing ? snoozeOptions() : []}
            zone={zone}
            confirmLabel={t('notifications.snooze')}
            onPick={(at) => {
              runBulk('snooze', selectedIds, at);
              clearSelection();
            }}
          />
        </div>
      )}
      {filter.done ? (
        <section aria-labelledby="notif-done-history">
          <h3 id="notif-done-history" className="notif-section">
            {t('notifications.doneHistory')}
          </h3>
          <div role="list">{updateRows.map(renderRow)}</div>
        </section>
      ) : (
        <>
          {(needsRows.length > 0 || moreWaiting) && (
            <section aria-labelledby="notif-needs-you">
              <h3 id="notif-needs-you" className="notif-section">
                {t('notifications.needsYou')}
                <span className="notif-section-count">{needsTotal}</span>
              </h3>
              <div role="list">{needsRows.map(renderRow)}</div>
              {moreWaiting && loadMore(waiting)}
            </section>
          )}
          {updateRows.length > 0 && (
            <section aria-labelledby="notif-updates">
              <h3 id="notif-updates" className="notif-section">
                {t('notifications.updates')}
              </h3>
              <div role="list">{updateRows.map(renderRow)}</div>
            </section>
          )}
        </>
      )}
      {moreUpdates && loadMore(main)}
    </div>
  );
};

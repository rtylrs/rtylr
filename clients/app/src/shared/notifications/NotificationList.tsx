import React from 'react';
import { useNavigate } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { Bell } from 'lucide-react';
import { toast } from 'sonner';
import { EmptyState } from '../components/dash/EmptyState';
import { SkeletonList } from '../components/dash/SkeletonList';
import { Button } from '../components/ui';
import {
  useMarkNotificationDone,
  useMarkNotificationRead,
  useMarkNotificationsRead,
  useNotificationPages,
} from '../hooks/queries/useNotifications';
import {
  tomorrowMorning,
  useMuteNotification,
  useSnoozeNotification,
  useUnmute,
} from '../hooks/queries/useNotificationPreferences';
import type { Notification } from '../schemas/notifications';
import { buildSections } from './present';
import { NotificationRow } from './NotificationRow';
import { resolveNotificationTarget } from './target';
// Self-hosted, Arabic glyphs only; the browser fetches it only for Arabic text.
import '@fontsource/ibm-plex-sans-arabic/arabic-400.css';
import '@fontsource/ibm-plex-sans-arabic/arabic-500.css';
import '@fontsource/ibm-plex-sans-arabic/arabic-600.css';
import '@fontsource/ibm-plex-sans-arabic/arabic-700.css';
import './notifications.css';

export type NotificationListProps = {
  /** Only this app's notifications; every app when omitted. */
  app?: string;
  /** Phone layout: bigger targets, Done under the text, swipe to mark read. */
  touch?: boolean;
  /** Caps each section, for the bell panel. */
  limit?: number;
  /**
   * Opens a notification. Return true when handled; otherwise its link is
   * followed.
   */
  onOpen?: (notification: Notification) => boolean | void;
  /** Called after a notification was opened, e.g. to close the panel. */
  onOpened?: () => void;
};

export const NotificationList: React.FC<NotificationListProps> = ({
  app,
  touch = false,
  limit,
  onOpen,
  onOpened,
}) => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { data, isLoading, isError, refetch, hasNextPage, fetchNextPage, isFetchingNextPage } =
    useNotificationPages(app);
  const markRead = useMarkNotificationRead();
  const markManyRead = useMarkNotificationsRead();
  const markDone = useMarkNotificationDone();
  const snooze = useSnoozeNotification();
  const mute = useMuteNotification();
  const unmute = useUnmute();

  const notifications = data?.pages.flatMap((page) => page.notifications) ?? [];
  const { needsYou, updates } = buildSections(notifications);
  const shownNeeds = limit ? needsYou.slice(0, limit) : needsYou;
  const shownUpdates = limit ? updates.slice(0, limit) : updates;

  const open = (notification: Notification) => {
    if (!notification.read) markRead.mutate(notification.id);
    if (onOpen?.(notification) !== true) {
      const target = resolveNotificationTarget(notification.link ?? notification.href);
      if (target?.isCurrentOrigin) void navigate({ to: target.path });
      else if (target) window.location.assign(target.href);
    }
    onOpened?.();
  };

  if (isLoading) {
    return (
      <div className="p-2" aria-busy="true">
        <SkeletonList rows={4} withAvatar />
      </div>
    );
  }

  // A failed load is said as such: an empty list would claim there is nothing.
  if (isError && notifications.length === 0) {
    return (
      <div className="notif-ui">
        <div className="notif-error" role="alert">
          <div>
            <strong>{t('notifications.loadFailedTitle')}</strong>
            <p>{t('notifications.loadFailedDescription')}</p>
          </div>
          <Button variant="outline" size="sm" onClick={() => void refetch()}>
            {t('notifications.retry')}
          </Button>
        </div>
      </div>
    );
  }

  if (notifications.length === 0) {
    return (
      <div className="p-4">
        <EmptyState
          icon={Bell}
          title={t('notifications.emptyAllCaughtUpTitle')}
          description={t('notifications.emptyNoneDescription')}
          action={{ label: t('common.refresh'), onClick: () => void refetch() }}
        />
      </div>
    );
  }

  const rowProps = {
    touch,
    onOpen: open,
    onDone: (n: Notification) => markDone.mutate(n.id),
    onMarkRead: (ids: string[]) => markManyRead.mutate(ids),
    onSnooze: (n: Notification) =>
      snooze.mutate(
        { id: n.id, until: tomorrowMorning() },
        {
          onSuccess: () =>
            toast.success(t('notifications.snoozed'), {
              action: {
                label: t('notifications.undo'),
                onClick: () => snooze.mutate({ id: n.id, until: null }),
              },
            }),
          onError: () => toast.error(t('notifications.actionFailed')),
        }
      ),
    onMute: (n: Notification) =>
      mute.mutate(n.id, {
        onSuccess: () =>
          toast.success(t('notifications.muted', { subject: n.subjectTitle || n.title }), {
            action: {
              label: t('notifications.undo'),
              onClick: () =>
                unmute.mutate({
                  app: n.app,
                  subjectType: n.subjectType ?? '',
                  subjectId: n.subjectId ?? '',
                }),
            },
          }),
        onError: () => toast.error(t('notifications.actionFailed')),
      }),
  };

  return (
    <div className={`notif-ui${touch ? ' is-compact-touch' : ''}`}>
      {shownNeeds.length > 0 && (
        <section aria-labelledby="notif-needs-you">
          <h3 id="notif-needs-you" className="notif-section">
            {t('notifications.needsYou')}
            <span className="notif-section-count">{needsYou.length}</span>
          </h3>
          <div role="list">
            {shownNeeds.map((n) => (
              <NotificationRow key={n.id} notification={n} waiting unread={!n.read} {...rowProps} />
            ))}
          </div>
        </section>
      )}
      {shownUpdates.length > 0 && (
        <section aria-labelledby="notif-updates">
          <h3 id="notif-updates" className="notif-section">
            {t('notifications.updates')}
          </h3>
          <div role="list">
            {shownUpdates.map((row) => (
              <NotificationRow
                key={row.notification.id}
                notification={row.notification}
                folded={row.folded}
                waiting={false}
                unread={row.unread}
                {...rowProps}
              />
            ))}
          </div>
        </section>
      )}
      {!limit && hasNextPage && (
        <div className="px-2 py-3 flex justify-center">
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void fetchNextPage()}
            disabled={isFetchingNextPage}
          >
            {t('notifications.loadMore')}
          </Button>
        </div>
      )}
    </div>
  );
};

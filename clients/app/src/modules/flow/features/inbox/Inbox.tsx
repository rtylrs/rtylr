import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React from 'react';
import { CheckCheck, Loader2 } from 'lucide-react';
import { HelmetContainer } from '@voxire/components';
import { useTranslation } from '@voxire/i18n';
import { useMediaQuery } from '@voxire/utils';
import { useMarkAllNotificationsRead, useNotifications } from './useNotifications';
import { useOpenTask } from '../../shared/lib/useOpenTask';
import { NotificationList } from '../../../../shared/notifications/NotificationList';
import type { Notification } from '../../../../shared/schemas/notifications';

/** Flow's inbox: the shared notification rows, narrowed to Flow. */
const Inbox: React.FC = () => {
  const { t } = useTranslation();
  const touch = useMediaQuery('(max-width: 900px)');
  const { data: notifications = [] } = useNotifications();
  const markAll = useMarkAllNotificationsRead();
  const openTask = useOpenTask();
  const unreadCount = notifications.filter((n) => !n.read).length;

  // A task opens in the drawer over the current page rather than navigating.
  const open = (notification: Notification) => {
    if (notification.subjectType === 'task' && notification.subjectId) {
      openTask(notification.subjectId);
      return true;
    }
    return false;
  };

  return (
    <div className="flex flex-col h-full max-w-3xl mx-auto">
      <HelmetContainer title={`${t('flowInbox.title')} · Flow`} />
      <div
        className="flex items-center justify-between px-6 py-5 shrink-0"
        style={{ borderBottom: '1px solid var(--flow-border)' }}
      >
        <div>
          <GuideBeside guide="flow.inbox" className="gap-4 pe-3.5">
            <h1 className="text-flow-title font-bold" style={{ color: 'var(--flow-text)' }}>
              {t('flowInbox.title')}
            </h1>
          </GuideBeside>
          {unreadCount > 0 && (
            <p className="text-flow-meta mt-0.5" style={{ color: 'var(--flow-text-muted)' }}>
              {t('flowInbox.unreadCount', { count: unreadCount })}
            </p>
          )}
        </div>
        <GuideBeside guide="flow.inbox.read" className="gap-4 pe-3.5">
          <button
            type="button"
            onClick={() => markAll.mutate()}
            disabled={markAll.isPending || unreadCount === 0}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-flow-meta font-medium transition-colors hover:bg-[var(--flow-hover)] disabled:opacity-40"
            style={{ color: 'var(--flow-text-muted)' }}
          >
            {markAll.isPending ? (
              <Loader2 size={13} className="animate-spin" />
            ) : (
              <CheckCheck size={13} />
            )}
            {t('flowInbox.markAllRead')}
          </button>
        </GuideBeside>
      </div>
      <div className="flex-1 overflow-y-auto">
        <NotificationList app="flow" touch={touch} onOpen={open} />
      </div>
    </div>
  );
};

export default Inbox;

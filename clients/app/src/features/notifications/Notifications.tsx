import { PageHeader } from '../../shared/components/dash/PageHeader';
import React from 'react';
import { HelmetContainer } from '@voxire/components';
import { useTranslation } from 'react-i18next';
import { CheckCheck } from 'lucide-react';
import { Button } from '../../shared/components/ui';
import {
  useMarkAllNotificationsRead,
  useNotificationPages,
} from '../../shared/hooks/queries/useNotifications';
import { NotificationList } from '../../shared/notifications/NotificationList';
import { needsYou } from '../../shared/notifications/present';
import { useMediaQuery } from '@voxire/utils';

export { resolveNotificationTarget } from '../../shared/notifications/target';

const Notifications: React.FC = () => {
  const { t } = useTranslation();
  const touch = useMediaQuery('(max-width: 900px)');
  const { data } = useNotificationPages();
  const markAll = useMarkAllNotificationsRead();

  const notifications = data?.pages.flatMap((page) => page.notifications) ?? [];
  const unreadCount = notifications.filter((n) => !n.read).length;
  const waitingCount = notifications.filter(needsYou).length;

  return (
    <>
      <HelmetContainer title="Notifications · rtylr" />
      <div className="portal-management-page space-y-5 max-w-3xl">
        <PageHeader
          title={t('common.nav.notifications')}
          description={t('notifications.summary', { unread: unreadCount, waiting: waitingCount })}
          actions={
            unreadCount > 0 && (
              <Button variant="outline" onClick={() => markAll.mutate()}>
                <CheckCheck />
                {t('notifications.markAllRead')}
              </Button>
            )
          }
        />
        <div
          className="rounded-xl overflow-hidden"
          style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
        >
          <NotificationList touch={touch} />
        </div>
      </div>
    </>
  );
};

export default Notifications;

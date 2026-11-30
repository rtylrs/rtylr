import { PageHeader } from '../../shared/components/dash/PageHeader';
import React, { useMemo, useState } from 'react';
import { HelmetContainer } from '@voxire/components';
import { useTranslation } from 'react-i18next';
import { CheckCheck, Keyboard } from 'lucide-react';
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '../../shared/components/ui';
import {
  useMarkAllNotificationsRead,
  useNotificationPages,
  type NotificationFilter,
} from '../../shared/hooks/queries/useNotifications';
import { NotificationList } from '../../shared/notifications/NotificationList';
import { PauseControl } from '../../shared/notifications/PauseControl';
import { needsYou } from '../../shared/notifications/present';
import { useMediaQuery } from '@voxire/utils';
import '../../shared/notifications/notifications.css';
import { SHORTCUTS, VIEWS, type View } from './views';

export { resolveNotificationTarget } from '../../shared/notifications/target';

const Notifications: React.FC = () => {
  const { t } = useTranslation();
  const touch = useMediaQuery('(max-width: 900px)');
  const { data } = useNotificationPages();
  const markAll = useMarkAllNotificationsRead();
  const [view, setView] = useState<View>('all');
  const [unreadOnly, setUnreadOnly] = useState(false);
  const [app, setApp] = useState('');
  const [help, setHelp] = useState(false);

  const notifications = useMemo(
    () => data?.pages.flatMap((page) => page.notifications) ?? [],
    [data]
  );
  const unreadCount = notifications.filter((n) => !n.read).length;
  const waitingCount = notifications.filter(needsYou).length;
  // Only offer an app filter once there is more than one app to choose from.
  const apps = useMemo(() => [...new Set(notifications.map((n) => n.app))].sort(), [notifications]);

  const filter: NotificationFilter =
    view === 'done'
      ? { done: true }
      : { kind: view === 'all' ? undefined : view, unread: unreadOnly || undefined };

  return (
    <>
      <HelmetContainer title="Notifications · rtylr" />
      <div className="portal-management-page notif-ui space-y-4 max-w-3xl">
        <PageHeader
          title={t('common.nav.notifications')}
          // Counts only once the list has loaded, so it never claims zero first.
          description={
            data
              ? t('notifications.summary', { unread: unreadCount, waiting: waitingCount })
              : undefined
          }
          actions={
            <div className="flex flex-wrap items-center gap-2">
              <PauseControl />
              {unreadCount > 0 && (
                <Button variant="outline" onClick={() => markAll.mutate()}>
                  <CheckCheck />
                  {t('notifications.markAllRead')}
                </Button>
              )}
            </div>
          }
        />

        <div className="notif-filters">
          <div
            className="notif-segment"
            role="tablist"
            aria-label={t('notifications.filters.label')}
          >
            {VIEWS.map((value) => (
              <button
                key={value}
                type="button"
                role="tab"
                aria-selected={view === value}
                className={view === value ? 'is-on' : ''}
                onClick={() => setView(value)}
              >
                {t(`notifications.filters.${value}`)}
              </button>
            ))}
          </div>
          {view !== 'done' && (
            <label className="notif-filter-toggle">
              <input
                type="checkbox"
                checked={unreadOnly}
                onChange={(event) => setUnreadOnly(event.target.checked)}
              />
              {t('notifications.filters.unreadOnly')}
            </label>
          )}
          {(apps.length > 1 || app) && (
            <>
              <label className="sr-only" htmlFor="notif-app-filter">
                {t('notifications.filters.app')}
              </label>
              <select
                id="notif-app-filter"
                className="notif-filter-select"
                value={app}
                onChange={(event) => setApp(event.target.value)}
              >
                <option value="">{t('notifications.filters.allApps')}</option>
                {apps.map((value) => (
                  <option key={value} value={value}>
                    {t(`appNames.short.${value}`, { defaultValue: value })}
                  </option>
                ))}
              </select>
            </>
          )}
          {!touch && (
            <button
              type="button"
              className="notif-help-button"
              onClick={() => setHelp(true)}
              aria-label={t('notifications.keys.title')}
              title={t('notifications.keys.title')}
            >
              <Keyboard size={16} aria-hidden="true" />
            </button>
          )}
        </div>

        <div
          className="rounded-xl overflow-hidden"
          style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
        >
          <NotificationList
            touch={touch}
            app={app || undefined}
            filter={filter}
            triage
            onHelp={() => setHelp(true)}
          />
        </div>
      </div>

      <Dialog open={help} onOpenChange={setHelp}>
        <DialogContent className="notif-ui">
          <DialogHeader>
            <DialogTitle>{t('notifications.keys.title')}</DialogTitle>
            <DialogDescription>{t('notifications.keys.description')}</DialogDescription>
          </DialogHeader>
          <dl className="notif-keys">
            {SHORTCUTS.map((shortcut) => (
              <div key={shortcut.label}>
                <dt>
                  {shortcut.keys.map((key) => (
                    <kbd key={key}>{key}</kbd>
                  ))}
                </dt>
                <dd>{t(`notifications.keys.${shortcut.label}`)}</dd>
              </div>
            ))}
          </dl>
        </DialogContent>
      </Dialog>
    </>
  );
};

export default Notifications;

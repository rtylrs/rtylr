import { GuideBeside } from '../../shared/components/GuideBeside';
import { PageHeader } from '../../shared/components/dash/PageHeader';
import React, { useMemo, useState } from 'react';
import { useNavigate, useSearch } from '@tanstack/react-router';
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
} from '../../shared/hooks/queries/useNotifications';
import { NotificationList } from '../../shared/notifications/NotificationList';
import { PauseControl } from '../../shared/notifications/PauseControl';
import { waitingCount } from '../../shared/notifications/present';
import { useMediaQuery } from '@voxire/utils';
import '../../shared/notifications/notifications.css';
import { filterFor, SHORTCUTS, VIEWS, type NotificationsSearch } from './views';

export { resolveNotificationTarget } from '../../shared/notifications/target';

const Notifications: React.FC = () => {
  const { t } = useTranslation();
  const touch = useMediaQuery('(max-width: 900px)');
  const navigate = useNavigate();
  const search = useSearch({ from: '/business/notifications' });
  // The header sums up everything, whatever filter is on. The list below counts what it shows.
  const { data } = useNotificationPages();
  const { data: waiting } = useNotificationPages(undefined, { needsYou: true });
  const markAll = useMarkAllNotificationsRead();
  const [help, setHelp] = useState(false);

  const view = search.view ?? 'all';
  const unreadOnly = search.unread ?? false;
  const app = search.app ?? '';
  const show = (change: NotificationsSearch) =>
    void navigate({ to: '/notifications', search: { ...search, ...change } });

  const notifications = useMemo(
    () => data?.pages.flatMap((page) => page.notifications) ?? [],
    [data]
  );
  const unreadCount = notifications.filter((n) => !n.read).length;
  // Only offer an app filter once there is more than one app to choose from.
  // What waits can be older than the loaded updates, so its apps count too.
  const apps = useMemo(() => {
    const items = [...notifications, ...(waiting?.pages.flatMap((p) => p.notifications) ?? [])];
    return [...new Set<string>([...items.map((n) => n.app), ...(app ? [app] : [])])].sort();
  }, [notifications, waiting, app]);

  const filter = filterFor(view, unreadOnly);

  return (
    <>
      <HelmetContainer title="Notifications · rtylr" />
      <div className="portal-management-page notif-ui space-y-4 max-w-3xl">
        <PageHeader
          guide="hub.notifications"
          title={t('common.nav.notifications')}
          // Counts only once the list has loaded, so it never claims zero first.
          description={
            data && waiting
              ? t('notifications.summary', {
                  unread: unreadCount,
                  waiting: waitingCount(waiting.pages),
                })
              : undefined
          }
          actions={
            <div className="flex flex-wrap items-center gap-2">
              <GuideBeside guide="hub.notifications.pause" className="gap-4 pe-3.5">
                <PauseControl />
              </GuideBeside>
              {unreadCount > 0 && (
                <GuideBeside guide="hub.notifications.read" className="gap-4 pe-3.5">
                  <Button variant="outline" onClick={() => markAll.mutate()}>
                    <CheckCheck />
                    {t('notifications.markAllRead')}
                  </Button>
                </GuideBeside>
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
                onClick={() => show({ view: value === 'all' ? undefined : value })}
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
                onChange={(event) => show({ unread: event.target.checked || undefined })}
              />
              {t('notifications.filters.unreadOnly')}
            </label>
          )}
          {(apps.length > 1 || app !== '') && (
            <>
              <label className="sr-only" htmlFor="notif-app-filter">
                {t('notifications.filters.app')}
              </label>
              <select
                id="notif-app-filter"
                className="notif-filter-select"
                value={app}
                onChange={(event) => show({ app: event.target.value || undefined })}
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

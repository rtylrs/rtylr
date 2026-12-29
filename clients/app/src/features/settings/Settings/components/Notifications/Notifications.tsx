import { GuideBeside } from '../../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { toast } from 'sonner';
import { PageHeader } from '../../../../../shared/components/dash/PageHeader';
import {
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Skeleton,
} from '../../../../../shared/components/ui';
import {
  type Delivery,
  type PreferenceChoice,
  useNotificationMutes,
  useNotificationPreferences,
  useResetNotificationPreferences,
  useSnoozeNotification,
  useUnmute,
  useUpdateNotificationPreferences,
  useUpdateWorkspaceDefaults,
} from '../../../../../shared/hooks/queries/useNotificationPreferences';
import {
  PreferenceGrid,
  PreferenceSwitch,
} from '../../../../../shared/notifications/settings/PreferenceGrid';
import { PushCard } from '../../../../../shared/notifications/settings/PushCard';
import {
  ImportantPeopleCard,
  KeywordsCard,
} from '../../../../../shared/notifications/settings/TargetingCards';
import { exactTime } from '../../../../../shared/notifications/time';
import '../../../../../shared/notifications/notifications.css';

type Scope = 'me' | 'workspace';

// Sunday first, matching the bit order the API stores.
const DAY_KEYS = ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat'] as const;

function DeliveryCards({ delivery }: { delivery: Delivery }) {
  const { t } = useTranslation();
  const update = useUpdateNotificationPreferences();
  const save = (change: Partial<Delivery>) =>
    update.mutate(
      { choices: [], delivery: { ...delivery, ...change } },
      { onError: () => toast.error(t('notifications.settings.saveFailed')) }
    );

  return (
    <>
      <Card>
        <CardHeader>
          <GuideBeside guide="hub.notification-settings.email">
            <CardTitle>{t('notifications.settings.email.title')}</CardTitle>
          </GuideBeside>
          <CardDescription>{t('notifications.settings.email.description')}</CardDescription>
        </CardHeader>
        <CardContent className="pt-0">
          <div className="notif-setting-row">
            <div>
              <span className="notif-grid-label">{t('notifications.settings.email.send')}</span>
              <span className="notif-grid-desc">{t('notifications.settings.email.sendHint')}</span>
            </div>
            <div
              className="notif-segment"
              role="radiogroup"
              aria-label={t('notifications.settings.email.send')}
            >
              {(['instant', 'digest'] as const).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  role="radio"
                  aria-checked={delivery.emailMode === mode}
                  className={delivery.emailMode === mode ? 'is-on' : ''}
                  onClick={() => save({ emailMode: mode })}
                >
                  {t(`notifications.settings.email.${mode}`)}
                </button>
              ))}
            </div>
          </div>
          {delivery.emailMode === 'digest' && (
            <div className="notif-setting-row">
              <div>
                <label className="notif-grid-label" htmlFor="notif-digest-time">
                  {t('notifications.settings.email.digestAt')}
                </label>
                <span className="notif-grid-desc">
                  {t('notifications.settings.timezone', { zone: delivery.timezone })}
                </span>
              </div>
              <input
                id="notif-digest-time"
                type="time"
                className="notif-time"
                value={delivery.digestTime}
                onChange={(event) => event.target.value && save({ digestTime: event.target.value })}
              />
            </div>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <div className="flex items-start justify-between gap-4">
            <div>
              <GuideBeside guide="hub.notification-settings.quiet">
                <CardTitle>{t('notifications.settings.quiet.title')}</CardTitle>
              </GuideBeside>
              <CardDescription>{t('notifications.settings.quiet.description')}</CardDescription>
            </div>
            <PreferenceSwitch
              checked={delivery.quietEnabled}
              label={t('notifications.settings.quiet.title')}
              onChange={(quietEnabled) => save({ quietEnabled })}
            />
          </div>
        </CardHeader>
        {delivery.quietEnabled && (
          <CardContent className="pt-0">
            <div className="notif-setting-row">
              <div className="flex flex-wrap items-center gap-2">
                <label htmlFor="notif-quiet-start">{t('notifications.settings.quiet.from')}</label>
                <input
                  id="notif-quiet-start"
                  type="time"
                  className="notif-time"
                  value={delivery.quietStart}
                  onChange={(event) =>
                    event.target.value && save({ quietStart: event.target.value })
                  }
                />
                <label htmlFor="notif-quiet-end">{t('notifications.settings.quiet.to')}</label>
                <input
                  id="notif-quiet-end"
                  type="time"
                  className="notif-time"
                  value={delivery.quietEnd}
                  onChange={(event) => event.target.value && save({ quietEnd: event.target.value })}
                />
              </div>
            </div>
            <div className="notif-setting-row">
              <span className="notif-grid-label">{t('notifications.settings.quiet.on')}</span>
              <div
                className="notif-days"
                role="group"
                aria-label={t('notifications.settings.quiet.on')}
              >
                {DAY_KEYS.map((day, index) => {
                  const on = (delivery.quietDays & (1 << index)) !== 0;
                  return (
                    <button
                      key={day}
                      type="button"
                      aria-pressed={on}
                      aria-label={t(`notifications.settings.days.${day}`)}
                      className={on ? 'is-on' : ''}
                      onClick={() => save({ quietDays: delivery.quietDays ^ (1 << index) })}
                    >
                      {t(`notifications.settings.days.${day}Short`)}
                    </button>
                  );
                })}
              </div>
            </div>
            <p className="notif-grid-desc">
              {t('notifications.settings.timezone', { zone: delivery.timezone })}
            </p>
          </CardContent>
        )}
      </Card>
    </>
  );
}

function MutedCard() {
  const { t, i18n } = useTranslation();
  const { data } = useNotificationMutes();
  const unmute = useUnmute();
  const snooze = useSnoozeNotification();
  const mutes = data?.mutes ?? [];
  const snoozed = data?.snoozed ?? [];

  return (
    <Card>
      <CardHeader>
        <GuideBeside guide="hub.notification-settings.muted">
          <CardTitle>{t('notifications.settings.muted.title')}</CardTitle>
        </GuideBeside>
        <CardDescription>{t('notifications.settings.muted.description')}</CardDescription>
      </CardHeader>
      <CardContent className="pt-0">
        {mutes.length === 0 && snoozed.length === 0 ? (
          <p className="notif-grid-desc">{t('notifications.settings.muted.empty')}</p>
        ) : (
          <ul className="notif-muted-list">
            {mutes.map((m) => (
              <li key={`${m.app}:${m.subjectType}:${m.subjectId}`}>
                <div className="min-w-0">
                  <bdi className="notif-grid-label">{m.subjectTitle || m.subjectId}</bdi>
                  <span className="notif-grid-desc">
                    {t('notifications.settings.muted.mutedIn', {
                      app: t(`appNames.short.${m.app}`, { defaultValue: m.app }),
                    })}
                    {m.contextLabel && (
                      <>
                        {' · '}
                        <bdi>{m.contextLabel}</bdi>
                      </>
                    )}
                  </span>
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={unmute.isPending}
                  onClick={() =>
                    unmute.mutate(m, {
                      onError: () => toast.error(t('notifications.settings.saveFailed')),
                    })
                  }
                >
                  {t('notifications.settings.muted.unmute')}
                </Button>
              </li>
            ))}
            {snoozed.map((s) => (
              <li key={s.id}>
                <div className="min-w-0">
                  <bdi className="notif-grid-label">{s.subjectTitle || s.title}</bdi>
                  <span className="notif-grid-desc">
                    {t('notifications.settings.muted.snoozedUntil', {
                      time: exactTime(s.until, i18n.language),
                    })}
                  </span>
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={snooze.isPending}
                  onClick={() =>
                    snooze.mutate(
                      { id: s.id, until: null },
                      { onError: () => toast.error(t('notifications.settings.saveFailed')) }
                    )
                  }
                >
                  {t('notifications.settings.muted.showNow')}
                </Button>
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  );
}

export default function NotificationSettings() {
  const { t } = useTranslation();
  const { data, isLoading, isError, refetch } = useNotificationPreferences();
  const updateMine = useUpdateNotificationPreferences();
  const updateWorkspace = useUpdateWorkspaceDefaults();
  const reset = useResetNotificationPreferences();
  const [scope, setScope] = useState<Scope>('me');

  const onError = () => toast.error(t('notifications.settings.saveFailed'));
  const change = (choice: PreferenceChoice) =>
    scope === 'me'
      ? updateMine.mutate({ choices: [choice] }, { onError })
      : updateWorkspace.mutate([choice], { onError });
  const ownChoices = data?.mine.some((p) => p.source === 'user') ?? false;
  const showWorkspace = scope === 'workspace' && data?.canManageWorkspace;

  return (
    <>
      <HelmetContainer title={t('notifications.settings.pageTitle')} />
      <div className="portal-management-page notif-ui notif-settings space-y-6">
        <PageHeader
          guide="hub.notification-settings"
          title={t('common.nav.notifications')}
          description={t('notifications.settings.description')}
        />

        {data?.canManageWorkspace && (
          <GuideBeside guide="hub.notification-settings.scope" className="gap-4 pe-3.5">
            <div
              className="notif-segment"
              role="tablist"
              aria-label={t('notifications.settings.scope')}
            >
              {(['me', 'workspace'] as const).map((value) => (
                <button
                  key={value}
                  type="button"
                  role="tab"
                  aria-selected={scope === value}
                  className={scope === value ? 'is-on' : ''}
                  onClick={() => setScope(value)}
                >
                  {t(`notifications.settings.scopes.${value}`)}
                </button>
              ))}
            </div>
          </GuideBeside>
        )}

        {isLoading && <Skeleton className="h-64 w-full" />}
        {isError && !data && (
          <div className="notif-error" role="alert">
            <div>
              <strong>{t('notifications.settings.loadFailed')}</strong>
              <p>{t('notifications.loadFailedDescription')}</p>
            </div>
            <Button variant="outline" size="sm" onClick={() => void refetch()}>
              {t('notifications.retry')}
            </Button>
          </div>
        )}

        {data && (
          <>
            {showWorkspace && (
              <p className="notif-note">{t('notifications.settings.workspaceNote')}</p>
            )}
            <Card>
              <CardHeader>
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div>
                    <CardTitle>{t('notifications.settings.gridTitle')}</CardTitle>
                    <CardDescription>{t('notifications.settings.gridDescription')}</CardDescription>
                  </div>
                  {!showWorkspace && (
                    <GuideBeside guide="hub.notification-settings.reset" className="gap-4 pe-3.5">
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={!ownChoices || reset.isPending}
                        onClick={() => reset.mutate(undefined, { onError })}
                      >
                        {t('notifications.settings.reset')}
                      </Button>
                    </GuideBeside>
                  )}
                </div>
              </CardHeader>
              <CardContent className="pt-0 notif-grid-wrap">
                <PreferenceGrid
                  preferences={showWorkspace ? data.workspace : data.mine}
                  onChange={change}
                />
              </CardContent>
            </Card>
            {!showWorkspace && (
              <>
                <DeliveryCards delivery={data.delivery} />
                <PushCard />
                <KeywordsCard />
                <ImportantPeopleCard />
                <MutedCard />
              </>
            )}
          </>
        )}
      </div>
    </>
  );
}

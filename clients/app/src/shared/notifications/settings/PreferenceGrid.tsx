import React from 'react';
import { useTranslation } from 'react-i18next';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import {
  canEffectiveAccessBusinessWide,
  hasEffectiveAppAccess,
  type TenantAppId,
} from '@voxire/permissions';
import { useUserStore } from '../../stores/userStore';
import {
  usePushConfig,
  type Channel,
  type Preference,
  type PreferenceChoice,
} from '../../hooks/queries/useNotificationPreferences';
import { CHANNELS, NOTIFICATION_APPS, SOON_CHANNELS, eventKey } from './catalog';

type SwitchProps = {
  checked: boolean;
  label: string;
  disabled?: boolean;
  soon?: boolean;
  onChange: (next: boolean) => void;
};

export const PreferenceSwitch: React.FC<SwitchProps> = ({
  checked,
  label,
  disabled,
  soon,
  onChange,
}) => (
  <button
    type="button"
    role="switch"
    aria-checked={checked}
    aria-label={label}
    disabled={disabled}
    className={`notif-switch${checked ? ' is-on' : ''}${soon ? ' is-soon' : ''}`}
    onClick={() => onChange(!checked)}
  >
    <span aria-hidden="true" />
  </button>
);

type PreferenceGridProps = {
  preferences: Preference[];
  onChange: (choice: PreferenceChoice) => void;
  /** Only these apps, for an app's own settings tab. */
  apps?: string[];
  disabled?: boolean;
};

/**
 * One row per event, one switch per channel, grouped by app. Email and push
 * are saved now and marked Soon until those channels send.
 */
export const PreferenceGrid: React.FC<PreferenceGridProps> = ({
  preferences,
  onChange,
  apps,
  disabled,
}) => {
  const { t } = useTranslation();
  const { data: push } = usePushConfig();
  // Push is "Soon" until this server has Web Push keys.
  const soon = (channel: Channel) =>
    SOON_CHANNELS.has(channel) && !(channel === 'push' && push?.enabled);
  const lookup = (eventType: string, channel: Channel) =>
    preferences.find((p) => p.eventType === eventType && p.channel === channel);
  const access = useUserStore((state) => state.user?.effectiveAccess);
  // Only apps the person can open; before access is known, every app.
  const canUse = (app: string) => !access || hasEffectiveAppAccess(access, app as TenantAppId);
  const teamCRM =
    access?.apps.find((a) => a.appId === 'crm')?.permissionScopes !== undefined ||
    access?.isOwner ||
    access?.isAdmin;
  const canManageCRM =
    teamCRM &&
    canEffectiveAccessBusinessWide(access, 'crm:customers:view') &&
    canEffectiveAccessBusinessWide(access, 'crm:customers:edit');
  const register = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  const shown = NOTIFICATION_APPS.filter(
    ({ app, alsoFor, flag }) =>
      (!apps || apps.includes(app)) &&
      (canUse(app) || (alsoFor !== undefined && canUse(alsoFor))) &&
      (flag !== FLAG_KEYS.APP_POS_REGISTER || register)
  );

  return (
    <table className="notif-grid">
      <thead>
        <tr>
          <th scope="col">{t('notifications.settings.event')}</th>
          {CHANNELS.map((channel) => (
            <th scope="col" key={channel}>
              {t(`notifications.settings.channels.${channel}`)}
              {soon(channel) && (
                <span className="notif-soon">{t('notifications.settings.soon')}</span>
              )}
            </th>
          ))}
        </tr>
      </thead>
      {shown.map((group) => (
        <tbody key={group.app}>
          <tr className="notif-grid-app">
            <th scope="rowgroup" colSpan={CHANNELS.length + 1}>
              <i className="notif-meta-dot" style={{ background: group.color }} />
              {t(`appNames.short.${group.app}`, { defaultValue: group.app })}
            </th>
          </tr>
          {group.events.map((eventType) => {
            if (eventType.startsWith('crm.') && eventType.includes('.team_') && !canManageCRM)
              return null;
            const label = t(`notifications.settings.events.${eventKey(eventType)}.label`);
            return (
              <tr key={eventType}>
                <th scope="row">
                  <span className="notif-grid-label">{label}</span>
                  <span className="notif-grid-desc">
                    {t(`notifications.settings.events.${eventKey(eventType)}.description`)}
                  </span>
                </th>
                {CHANNELS.map((channel) => {
                  const pref = lookup(eventType, channel);
                  return (
                    <td key={channel}>
                      <PreferenceSwitch
                        checked={pref?.enabled ?? false}
                        soon={soon(channel)}
                        disabled={disabled || !pref}
                        label={t('notifications.settings.switchLabel', {
                          event: label,
                          channel: t(`notifications.settings.channels.${channel}`),
                        })}
                        onChange={(enabled) => onChange({ eventType, channel, enabled })}
                      />
                    </td>
                  );
                })}
              </tr>
            );
          })}
        </tbody>
      ))}
    </table>
  );
};

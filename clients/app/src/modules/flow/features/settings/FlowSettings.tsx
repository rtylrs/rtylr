import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React from 'react';
import { getFlowSettingsSections } from '../../settingsNavigation';
import { HelmetContainer } from '@voxire/components';

import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { useFeatureFlag, FLAG_KEYS } from '@voxire/config';
import ModeToggle from '../../shared/components/ModeToggle';
import { useLifePreferences } from '../../shared/lib/lifePreferences';
import { useUserStore as useAuthUserStore } from '../../../../shared/stores/userStore';
import { getRouteApi, Link } from '@tanstack/react-router';
import TimeSection from './sections/TimeSection';
import BinSection from './sections/BinSection';
import SidebarSettingsSection from './sections/SidebarSettingsSection';
import StatusTemplateSection from './sections/StatusTemplateSection';
import AccountsSection from './sections/AccountsSection';
import LabelsSection from './sections/LabelsSection';
import ProjectLevels from './ProjectLevels';
import { ListLoadFailed } from '../../shared/components/ListLoadFailed';
import {
  useNotificationPreferences,
  useUpdateNotificationPreferences,
} from '../../../../shared/hooks/queries/useNotificationPreferences';
import { PreferenceGrid } from '../../../../shared/notifications/settings/PreferenceGrid';
import '../../../../shared/notifications/notifications.css';

/**
 * Work's rows of the shared notification settings. Choices live in one place
 * for every app, so this and Settings › Notifications show the same switches.
 */
export const NotificationsSection: React.FC = () => {
  const { t } = useTranslation();
  const { data, isLoading, isError, refetch } = useNotificationPreferences();
  const update = useUpdateNotificationPreferences();

  return (
    <div className="space-y-6">
      <div>
        <GuideBeside guide="flow.settings.notifications" className="gap-4 pe-3.5">
          <h2 className="text-flow-title font-semibold mb-1" style={{ color: 'var(--flow-text)' }}>
            {t('flowCommon.settings.notifications')}
          </h2>
        </GuideBeside>
        <p className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
          {t('flow.settings.notifications.shared')}{' '}
          <Link to="/settings/notifications" className="underline underline-offset-2">
            {t('flow.settings.notifications.openAll')}
          </Link>
        </p>
      </div>

      {isLoading && <div className="h-40 rounded-lg bg-[var(--flow-hover)]" aria-busy="true" />}
      {isError && !data && <ListLoadFailed onRetry={() => void refetch()} />}
      {data && (
        <div className="notif-ui notif-grid-wrap">
          <PreferenceGrid
            apps={['flow']}
            preferences={data.mine}
            onChange={(choice) =>
              update.mutate(
                { choices: [choice] },
                { onError: () => toast.error(t('flowToasts.notification.savePreferencesFailed')) }
              )
            }
          />
        </div>
      )}
      <ProjectLevels />
    </div>
  );
};

const LifeRhythmSection: React.FC = () => {
  const { t } = useTranslation();
  const { prefs, setPrefs } = useLifePreferences();

  return (
    <div className="space-y-6">
      <div>
        <GuideBeside guide="flow.settings.life" className="gap-4 pe-3.5">
          <h2 className="text-flow-title font-semibold mb-1" style={{ color: 'var(--flow-text)' }}>
            {t('flowCommon.settings.life')}
          </h2>
        </GuideBeside>
        <p className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
          {t('flowCommon.settings.quietHoursNote')}
        </p>
      </div>

      <div className="grid grid-cols-2 gap-4">
        <div>
          <label
            className="block text-flow-meta font-medium mb-1.5"
            style={{ color: 'var(--flow-text-muted)' }}
          >
            {t('flow.settings.life.quietStart')}
          </label>
          <input
            type="time"
            value={prefs.quietStart}
            onChange={(e) => setPrefs({ quietStart: e.target.value })}
            className="w-full rounded-lg px-3 py-2 text-flow-body"
            style={{
              background: 'var(--flow-input-bg)',
              border: '1px solid var(--flow-border-control)',
              color: 'var(--flow-text)',
            }}
          />
        </div>
        <div>
          <label
            className="block text-flow-meta font-medium mb-1.5"
            style={{ color: 'var(--flow-text-muted)' }}
          >
            {t('flow.settings.life.quietEnd')}
          </label>
          <input
            type="time"
            value={prefs.quietEnd}
            onChange={(e) => setPrefs({ quietEnd: e.target.value })}
            className="w-full rounded-lg px-3 py-2 text-flow-body"
            style={{
              background: 'var(--flow-input-bg)',
              border: '1px solid var(--flow-border-control)',
              color: 'var(--flow-text)',
            }}
          />
        </div>
      </div>

      <div>
        <label
          className="block text-flow-meta font-medium mb-1.5"
          style={{ color: 'var(--flow-text-muted)' }}
        >
          {t('flow.settings.life.digestHour')}
        </label>
        <select
          value={prefs.digestHour}
          onChange={(e) => setPrefs({ digestHour: Number(e.target.value) })}
          className="w-full max-w-[200px] rounded-lg px-3 py-2 text-flow-body"
          style={{
            background: 'var(--flow-input-bg)',
            border: '1px solid var(--flow-border-control)',
            color: 'var(--flow-text)',
          }}
        >
          {Array.from({ length: 24 }, (_, i) => (
            <option key={i} value={i}>
              {String(i).padStart(2, '0')}:00
            </option>
          ))}
        </select>
      </div>
    </div>
  );
};

export const AppearanceSection = (): React.JSX.Element => {
  const { t } = useTranslation();
  return (
    <section className="space-y-3">
      <GuideBeside guide="flow.settings" className="gap-4 pe-3.5">
        <h2 className="text-flow-title font-semibold">{t('flowCommon.settings.appearance')}</h2>
      </GuideBeside>
      <ModeToggle />
    </section>
  );
};

const ShortcutsSection: React.FC = () => {
  const { t } = useTranslation();
  const showPreviewRoutes = useFeatureFlag(FLAG_KEYS.APP_FLOW_PREVIEW_ROUTES);
  const shortcuts = [
    { keys: ['C'], desc: t('flow.settings.shortcuts.items.createTask') },
    { keys: ['/'], desc: t('flow.settings.shortcuts.items.openSearch') },
    { keys: ['⌘', 'K'], desc: t('flow.settings.shortcuts.items.openCommandBar') },
    { keys: ['G', 'I'], desc: t('flow.settings.shortcuts.items.goToInbox') },
    { keys: ['G', 'M'], desc: t('flow.settings.shortcuts.items.goToMyIssues') },
    { keys: ['G', 'F'], desc: t('flow.settings.shortcuts.items.goToToday') },
    { keys: ['G', 'C'], desc: t('flow.settings.shortcuts.items.goToCalendar') },
    // Timeline/Roadmap/Insights are gated behind the same preview-routes flag
    // as their sidebar links and routes (see FlowLayout.tsx, router.tsx) - the
    // key presses still fire, but land on PreviewRouteUnavailable when the
    // flag is off, so the reference list should only claim them when the
    // sidebar itself does.
    ...(showPreviewRoutes
      ? [
          { keys: ['G', 'T'], desc: t('flow.settings.shortcuts.items.goToTimeline') },
          { keys: ['G', 'R'], desc: t('flow.settings.shortcuts.items.goToRoadmap') },
          { keys: ['G', 'S'], desc: t('flow.settings.shortcuts.items.goToInsights') },
        ]
      : []),
    { keys: ['G', 'Y'], desc: t('flow.settings.shortcuts.items.goToCycles') },
    { keys: ['G', 'X'], desc: t('flow.settings.shortcuts.items.goToTriage') },
    { keys: ['Esc'], desc: t('flow.settings.shortcuts.items.closeModal') },
    { keys: ['⌘', '↵'], desc: t('flow.settings.shortcuts.items.submitComment') },
  ];
  return (
    <div className="space-y-6">
      <div>
        <GuideBeside guide="flow.settings" className="gap-4 pe-3.5">
          <h2 className="text-flow-title font-semibold mb-1" style={{ color: 'var(--flow-text)' }}>
            {t('flowCommon.settings.shortcuts')}
          </h2>
        </GuideBeside>
        <p className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
          {t('flow.settings.shortcuts.subtitle')}
        </p>
      </div>
      <div className="space-y-1">
        {shortcuts.map((s, i) => (
          <div
            key={i}
            className="flex items-center justify-between py-2 px-3 rounded-sm hover:bg-[var(--flow-hover)]"
          >
            <span className="text-flow-meta" style={{ color: 'var(--flow-text)' }}>
              {s.desc}
            </span>
            <div className="flex items-center gap-1">
              {s.keys.map((k, j) => (
                <kbd
                  key={j}
                  className="px-1.5 py-0.5 rounded-sm text-flow-meta font-mono font-semibold"
                  style={{
                    background: 'var(--flow-hover)',
                    color: 'var(--flow-text)',
                    border: '1px solid var(--flow-border)',
                    minWidth: 22,
                    textAlign: 'center',
                  }}
                >
                  {k}
                </kbd>
              ))}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
};

const SECTION_CONTENT: Record<string, React.FC> = {
  bin: BinSection,
  notifications: NotificationsSection,
  accounts: AccountsSection,
  appearance: AppearanceSection,
  labels: LabelsSection,
  statuses: StatusTemplateSection,
  time: TimeSection,
  life: LifeRhythmSection,
  shortcuts: ShortcutsSection,
  sidebar: SidebarSettingsSection,
};

const settingsRouteApi = getRouteApi('/business/settings/flow');

const FlowSettings: React.FC = () => {
  const { t } = useTranslation();
  const effectiveAccess = useAuthUserStore((s) => s.user?.effectiveAccess);
  const sections = getFlowSettingsSections(effectiveAccess);
  const { section } = settingsRouteApi.useSearch();
  const activeSection = sections.some((item) => item.id === section) ? section! : 'notifications';
  const ActiveComponent = SECTION_CONTENT[activeSection];

  return (
    <div className="portal-flow-settings portal-app-settings">
      <HelmetContainer title={`${t('flowNav.settings')} · Flow`} />
      <div className="max-w-2xl">
        <ActiveComponent />
      </div>
    </div>
  );
};

export default FlowSettings;

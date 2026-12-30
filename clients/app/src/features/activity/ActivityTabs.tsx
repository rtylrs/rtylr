import React from 'react';
import { Link } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import { useUserStore } from '../../shared/stores/userStore';
import { canAccessPortalPath } from '../../shared/utils/canAccessPortalPath';
import { canManageDash } from '../../shared/utils/canManageDash';
import { cn } from '../../shared/lib/utils';

/** Moves between the logs the person may read. With only one there is nothing to choose. */
export const ActivityTabs: React.FC<{ current: '/audit' | '/audit/till' }> = ({ current }) => {
  const { t } = useTranslation();
  const user = useUserStore((state) => state.user);
  const register = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  const tabs = [
    { path: '/audit', label: t('posHistory.tabs.audit'), shown: canManageDash(user) },
    { path: '/audit/till', label: t('posHistory.tabs.till'), shown: register },
  ].filter((tab) => tab.shown && canAccessPortalPath(user, tab.path));
  if (tabs.length < 2) return null;
  return (
    <nav
      aria-label={t('posHistory.tabs.label')}
      className="inline-flex max-w-full items-center gap-0.5 rounded-lg bg-[var(--dash-hover)] p-1"
    >
      {tabs.map(({ path, label }) => {
        const active = current === path;
        return (
          <Link
            key={path}
            to={path}
            aria-current={active ? 'page' : undefined}
            className={cn(
              'inline-flex min-h-10 items-center rounded-md px-3 text-[13px] font-medium',
              active
                ? 'bg-[var(--dash-card)] text-[var(--dash-text)] shadow-sm'
                : 'text-[var(--dash-text-dim)] hover:text-[var(--dash-text)]'
            )}
          >
            {label}
          </Link>
        );
      })}
    </nav>
  );
};

import React from 'react';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { canEffectiveAccess } from '@voxire/permissions';
import { PageHeader } from '../../../../../shared/components/dash/PageHeader';
import { useUserStore } from '../../../../../shared/stores/userStore';
import { LimitsCard } from './LimitsCard';
import { ReviewersCard } from './ReviewersCard';

const HistoryFlags: React.FC = () => {
  const { t } = useTranslation();
  const access = useUserStore((state) => state.user?.effectiveAccess);
  // The business settings permissions, as the API checks them.
  const canManage = canEffectiveAccess(access, 'hub:business:settings:manage');
  const canView = canManage || canEffectiveAccess(access, 'hub:business:settings:view');
  const businessId = access?.businessId;
  const card = { businessId: businessId ?? '', canManage };
  const key = `${businessId}:${canManage}`;

  return (
    <>
      <HelmetContainer title={`${t('common.nav.historyFlags')} · rtylr`} />
      <div className="portal-management-page space-y-6">
        <PageHeader
          title={t('common.nav.historyFlags')}
          description={t('settings.historyFlags.description')}
        />
        {businessId && canView ? (
          <>
            <LimitsCard key={`limits:${key}`} {...card} />
            <ReviewersCard key={`reviewers:${key}`} {...card} />
          </>
        ) : (
          <p className="text-sm" style={{ color: 'var(--dash-text-dim)' }}>
            {t('settings.historyFlags.noAccess')}
          </p>
        )}
      </div>
    </>
  );
};

export default HistoryFlags;

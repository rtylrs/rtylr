import React from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { Building2 } from 'lucide-react';
import { EmptyState } from '../../../../shared/components/dash/EmptyState';
import { useSwitchBusiness } from '../../../../shared/hooks/queries/useBusinesses';
import { switchPortalWorkspace } from '../../../../shared/services/workspaceSession';
import { hasQueryFailed } from '../lib/queryFailureUtils';
import { useOtherBusiness, type LinkedItem } from '../lib/useOtherBusiness';
import { useUserStore } from '../stores/userStore';
import { ListLoadFailed } from './ListLoadFailed';

// Keeps a name in its own direction inside a sentence of the other one.
const isolate = (name: string): string => `\u2068${name}\u2069`;

interface ItemNotHereProps {
  item: LinkedItem;
  id: string;
}

/**
 * For a project or task the active business does not have. If it is in another
 * business where this person may open it, offers to switch there and open the
 * same link. Otherwise says it was not found, whatever the reason.
 */
export const ItemNotHere: React.FC<ItemNotHereProps> = ({ item, id }) => {
  const { t } = useTranslation();
  const currentName = useUserStore((state) => state.user?.businessName);
  const other = useOtherBusiness(item, id);
  const switchBusiness = useSwitchBusiness();

  if (hasQueryFailed(other)) return <ListLoadFailed onRetry={() => void other.refetch()} />;

  if (other.isPending) {
    return (
      <div role="status" className="p-6" style={{ color: 'var(--flow-text-muted)' }}>
        {t('flow.shell.loading')}
      </div>
    );
  }

  const business = other.data;
  if (!business) {
    return (
      <div className="p-6" style={{ color: 'var(--flow-text-muted)' }}>
        {t(item === 'project' ? 'flow.project.notFound' : 'flow.taskDetail.notFound')}
      </div>
    );
  }

  const failed = (): void => {
    toast.error(t('businesses.switchError'));
  };
  // The switch reloads the page, so the same link opens in the new business.
  const onSwitch = (): void => {
    if (switchBusiness.isPending) return;
    switchBusiness.mutate(business.id, {
      onSuccess: ({ token }) => (token ? void switchPortalWorkspace(token) : failed()),
      onError: failed,
    });
  };

  return (
    <EmptyState
      icon={Building2}
      className="[&>button]:h-auto [&>button]:min-h-11 [&>button]:whitespace-normal"
      title={t(`flow.otherBusiness.${item}`, { business: isolate(business.name) })}
      description={
        currentName
          ? t('flow.otherBusiness.current', { business: isolate(currentName) })
          : undefined
      }
      action={{
        label: t('flow.otherBusiness.switch', { business: isolate(business.name) }),
        onClick: onSwitch,
      }}
    />
  );
};

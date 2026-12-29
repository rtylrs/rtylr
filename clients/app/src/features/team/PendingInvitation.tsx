import { GuideBeside } from '../../shared/components/GuideBeside';
import React from 'react';
import { Send } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { SettingSection } from '../../shared/components/dash';
import { Button } from '../../shared/components/ui';
import { useResendInvitation } from '../../shared/hooks/queries/useTeam';
import { useUserStore } from '../../shared/stores/userStore';

interface PendingInvitationProps {
  userId: string;
}

export const PendingInvitation: React.FC<PendingInvitationProps> = ({ userId }) => {
  const { t } = useTranslation();
  const resend = useResendInvitation();
  const permissions = useUserStore((state) => state.user?.effectiveAccess?.dashPermissions);
  const canResend =
    permissions?.includes('hub:team:invite') === true && permissions.includes('hub:team:edit');

  return (
    <SettingSection
      title={t('team.memberDetail.invitationPendingTitle')}
      description={t('team.memberDetail.invitationPendingDescription')}
    >
      {canResend && (
        <div className="space-y-3">
          <p className="text-sm" style={{ color: 'var(--dash-text-muted)' }}>
            {t('team.memberDetail.resendInvitationNote')}
          </p>
          <GuideBeside guide="hub.member.resend" className="gap-4 pe-3.5">
            <Button
              variant="outline"
              className="min-h-11"
              disabled={resend.isPending || resend.isSuccess}
              onClick={() => resend.mutate(userId)}
            >
              <Send size={14} />
              {t(
                resend.isSuccess
                  ? 'common.toasts.invitationSent'
                  : 'team.memberDetail.resendInvitation'
              )}
            </Button>
          </GuideBeside>
        </div>
      )}
    </SettingSection>
  );
};

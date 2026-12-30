import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { securityClient } from '../../lib/clients';
import { securityStateSchema } from '../../schemas/security';
import { toast } from 'sonner';
import i18next from 'i18next';

export type { SecurityState, Session } from '../../schemas/security';

export const useSecurity = () => {
  return useQuery({
    queryKey: ['security'],
    queryFn: async () => {
      const res = await securityClient.getSecurityState({});
      return securityStateSchema.parse(res.state ?? res);
    },
  });
};

export const useToggleTwoFactor = () => {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (enabled: boolean) => {
      await securityClient.update2FA({ enabled });
      return enabled;
    },
    onSuccess: (enabled) => {
      toast.success(
        enabled
          ? i18next.t('common.toasts.twoFactorEnabled', 'Two-factor enabled')
          : i18next.t('common.toasts.twoFactorDisabled', 'Two-factor disabled')
      );
      qc.invalidateQueries({ queryKey: ['security'] });
    },
    onError: () =>
      toast.error(
        i18next.t('common.toasts.failedTwoFactorUpdate', 'Failed to update two-factor settings')
      ),
  });
};

export const useUpdateOrganizationMFAEnforcement = () => {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (enabled: boolean) => {
      const response = await securityClient.updateOrganizationMFAEnforcement({ enabled });
      return response.enforced ?? enabled;
    },
    onSuccess: (enforced) => {
      toast.success(
        i18next.t(
          enforced
            ? 'common.toasts.organizationMfaEnabled'
            : 'common.toasts.organizationMfaDisabled'
        )
      );
      qc.invalidateQueries({ queryKey: ['security'] });
    },
    onError: () => toast.error(i18next.t('common.toasts.failedOrganizationMfaUpdate')),
  });
};

export const useBeginMFAEnrollment = () => {
  return useMutation({
    mutationFn: async () => {
      const response = await securityClient.beginMFAEnrollment({});
      return {
        secret: response.secret ?? '',
        otpauthUri: response.otpauthUri ?? '',
      };
    },
  });
};

export const useCompleteMFAEnrollment = () => {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (code: string) => {
      const response = await securityClient.completeMFAEnrollment({ code });
      return response.recoveryCodes ?? [];
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['security'] });
    },
  });
};

export const useVerifyMFA = () => {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (code: string) => {
      await securityClient.verifyMFA({ code });
    },
    // The signed in devices are sent only once the code is accepted.
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['security'] });
    },
  });
};

export const useMFARecoveryCode = () => {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (code: string) => {
      await securityClient.useMFARecoveryCode({ code });
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['security'] });
    },
  });
};

export const useRevokeAllSessions = () => {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async () => {
      await securityClient.invalidateSessions({});
    },
    onSuccess: () => {
      toast.success(i18next.t('common.toasts.signedOutSessions', 'Signed out of all sessions'));
      qc.invalidateQueries({ queryKey: ['security'] });
    },
    onError: () =>
      toast.error(i18next.t('common.toasts.failedSignOutSessions', 'Failed to sign out sessions')),
  });
};

import {
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
  type UseQueryResult,
} from '@tanstack/react-query';
import i18next from 'i18next';
import type { RegisterTypes } from '@voxire/voxie/hub/business/v1/types';
import { businessClient } from '../../lib/clients';
import { isCurrentBusiness } from '../../utils/isCurrentBusiness';

const registerTypesKey = (businessId: string) => ['register-types', businessId] as const;

/**
 * The ids an answer carries. An empty list means every type is off, so an
 * answer without the list is broken, never read as "none".
 */
function enabledOf(answer: RegisterTypes): string[] {
  if (!Array.isArray(answer.enabledTypes)) {
    throw new Error('The Register types were missing from the answer');
  }
  return answer.enabledTypes;
}

/** The Register types the business turned on for its tills. */
export function useRegisterTypes(businessId: string): UseQueryResult<string[]> {
  return useQuery({
    queryKey: registerTypesKey(businessId),
    queryFn: async ({ signal }) => {
      if (!isCurrentBusiness(businessId)) {
        throw new Error(i18next.t('settings.registerTypes.loadFailed'));
      }
      return enabledOf(await businessClient.getRegisterTypes({}, { signal }));
    },
  });
}

/** Replaces the whole selection. A save that ends after a business switch is not shown. */
export function useSetRegisterTypes(
  businessId: string
): UseMutationResult<string[], Error, string[]> {
  const queryClient = useQueryClient();
  const queryKey = registerTypesKey(businessId);
  return useMutation({
    mutationFn: async (enabledTypes: string[]) => {
      if (!isCurrentBusiness(businessId)) {
        throw new Error(i18next.t('settings.registerTypes.saveFailed'));
      }
      return enabledOf(await businessClient.setRegisterTypes({ enabledTypes }));
    },
    onSuccess: async (enabled) => {
      if (!isCurrentBusiness(businessId)) {
        await queryClient.invalidateQueries({ queryKey, refetchType: 'none' });
        return;
      }
      await queryClient.cancelQueries({ queryKey });
      queryClient.setQueryData(queryKey, enabled);
    },
  });
}

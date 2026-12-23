import { createOneKitClient } from '@voxire/api';
import { useQuery } from '@tanstack/react-query';
import { SettingsServiceClient } from '@voxire/voxie/pos/settings/v1/client';
import { usePosQueryScope } from '../../shared/hooks/usePosQueryScope';
import { operatorTokenHeader } from '../../shared/services/api/operatorToken';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterTypeStore } from '../../shared/stores/registerTypeStore';

const settingsClient = createOneKitClient(SettingsServiceClient, 'pos');

export interface RegisterTypeSelection {
  /** The types the owner turned on; undefined while the till has never read them. */
  enabled: readonly string[] | undefined;
  /** True only while the first read is on its way and nothing was kept before. */
  loading: boolean;
}

/**
 * The Register types the owner turned on in Dash. The server answers only for
 * a PIN employee at this location. The till keeps the last answer for its
 * business, so a till that starts again offline still offers the same types.
 */
export function useRegisterTypeSelection(): RegisterTypeSelection {
  const { businessId, locationId } = usePosQueryScope();
  const signedIn = useEmployeeSessionStore((s) => Boolean(s.employee?.operatorToken));
  const kept = useRegisterTypeStore((s) =>
    s.businessId === businessId && s.enabled ? s.enabled : undefined
  );
  const query = useQuery({
    queryKey: ['pos-register-types', businessId, locationId],
    queryFn: async (): Promise<string[]> => {
      const answer = await settingsClient.getRegisterTypes(
        { locationId: String(locationId) },
        { headers: operatorTokenHeader() }
      );
      if (!Array.isArray(answer.enabledTypes)) {
        throw new Error('The Register types were missing from the answer');
      }
      if (businessId) useRegisterTypeStore.getState().keep(businessId, answer.enabledTypes);
      return answer.enabledTypes;
    },
    enabled: Boolean(businessId && locationId && signedIn),
    staleTime: 5 * 60 * 1000,
  });
  const enabled = query.data ?? kept;
  return { enabled, loading: query.isLoading && !enabled };
}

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
  /**
   * The server answered but refused, failed or left the list out, and the till
   * kept nothing before. The till then offers no type, so a type the owner
   * turned off never comes back.
   */
  failed: boolean;
  /** Reads the owner's choice again. */
  retry: () => void;
}

/** An answer that came back without the list of types. */
class MissingTypesError extends Error {
  constructor() {
    super('The Register types were missing from the answer');
  }
}

function statusOf(error: unknown): number | undefined {
  if (!error || typeof error !== 'object' || !('statusCode' in error)) return undefined;
  const status = (error as { statusCode?: unknown }).statusCode;
  return typeof status === 'number' ? status : undefined;
}

/**
 * True when a server answered and the answer cannot be used. No answer at all
 * (offline, a network error) is not a failure: the till then offers every type
 * it knows, as it does on its first run.
 */
function isServerFailure(error: unknown): boolean {
  return error instanceof MissingTypesError || statusOf(error) !== undefined;
}

/**
 * The Register types the owner turned on in Dash. The server answers only for
 * a PIN employee at this location. The till keeps the last answer for its
 * business, so a till that starts again offline still offers the same types.
 * A server without the setting yet (404) leaves every type on.
 */
export function useRegisterTypeSelection(): RegisterTypeSelection {
  const { businessId, locationId } = usePosQueryScope();
  const signedIn = useEmployeeSessionStore((s) => Boolean(s.employee?.operatorToken));
  const kept = useRegisterTypeStore((s) =>
    s.businessId === businessId && s.enabled ? s.enabled : undefined
  );
  const query = useQuery({
    queryKey: ['pos-register-types', businessId, locationId],
    queryFn: async (): Promise<string[] | null> => {
      let answer: Awaited<ReturnType<typeof settingsClient.getRegisterTypes>>;
      try {
        answer = await settingsClient.getRegisterTypes(
          { locationId: String(locationId) },
          { headers: operatorTokenHeader() }
        );
      } catch (error) {
        if (statusOf(error) === 404) return null;
        throw error;
      }
      if (!Array.isArray(answer.enabledTypes)) throw new MissingTypesError();
      if (businessId) useRegisterTypeStore.getState().keep(businessId, answer.enabledTypes);
      return answer.enabledTypes;
    },
    enabled: Boolean(businessId && locationId && signedIn),
    staleTime: 5 * 60 * 1000,
  });
  const enabled = query.data ?? kept;
  const failed = !enabled && query.isError && isServerFailure(query.error);
  return {
    enabled,
    loading: query.isLoading && !enabled,
    failed,
    retry: () => {
      void query.refetch();
    },
  };
}

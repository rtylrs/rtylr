import {
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
  type UseQueryResult,
} from '@tanstack/react-query';
import type { Location } from '@voxire/voxie/pos/location/v1/types';
import { posLocationClient } from '../../lib/clients';

const businessLocationsKey = ['business-locations'] as const;

/** What Settings lets an owner or admin type for a location. */
export interface LocationFields {
  name: string;
  address: string;
  phone: string;
}

export interface UpdateLocationInput {
  id: string;
  fields: LocationFields;
  isActive: boolean;
}

/** Every location of the business, active or not, as the server lists them. */
export const useBusinessLocations = (): UseQueryResult<Location[]> =>
  useQuery({
    queryKey: businessLocationsKey,
    queryFn: async (): Promise<Location[]> =>
      (await posLocationClient.listLocations({})).locations ?? [],
  });

function useRefreshLocations(): () => void {
  const queryClient = useQueryClient();
  return () => {
    void queryClient.invalidateQueries({ queryKey: businessLocationsKey });
    // The menu builder offers locations as branches when HR has none.
    void queryClient.invalidateQueries({ queryKey: ['menu-builder', 'branches'] });
  };
}

export const useCreateLocation = (): UseMutationResult<unknown, unknown, LocationFields> => {
  const refresh = useRefreshLocations();
  return useMutation({
    mutationFn: (fields: LocationFields) =>
      posLocationClient.createLocation({ ...fields, isActive: true }),
    onSuccess: refresh,
  });
};

export const useUpdateLocation = (): UseMutationResult<unknown, unknown, UpdateLocationInput> => {
  const refresh = useRefreshLocations();
  return useMutation({
    mutationFn: ({ id, fields, isActive }: UpdateLocationInput) =>
      posLocationClient.updateLocation({ id, body: { ...fields, isActive } }),
    onSuccess: refresh,
  });
};

/** The HTTP status a failed location request answered with (the client's `ApiError`). */
export function locationErrorStatus(error: unknown): number | undefined {
  if (typeof error === 'object' && error !== null && 'statusCode' in error) {
    const { statusCode } = error;
    if (typeof statusCode === 'number') return statusCode;
  }
  return undefined;
}

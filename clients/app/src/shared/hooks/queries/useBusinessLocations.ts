import {
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
  type UseQueryResult,
} from '@tanstack/react-query';
import type { Warehouse } from '@voxire/voxie/erp/warehouse/v1/types';
import type { Location } from '@voxire/voxie/pos/location/v1/types';
import { erpWarehouseClient, posLocationClient } from '../../lib/clients';

const businessLocationsKey = ['business-locations'] as const;

/** What Settings lets an owner or admin type for a location. */
export interface LocationFields {
  name: string;
  address: string;
  phone: string;
  /** The warehouse POS sales take stock from, '0' for automatic. Left out, it stays as it was. */
  warehouseId?: string;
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

/**
 * The business's warehouses, for choosing where a location's stock comes from. Fails without
 * ERP access, and the choice is then not offered.
 */
export const useStockWarehouses = (enabled: boolean): UseQueryResult<Warehouse[]> =>
  useQuery({
    queryKey: [...businessLocationsKey, 'warehouses'],
    queryFn: async (): Promise<Warehouse[]> =>
      (await erpWarehouseClient.listWarehouses({ limit: 100, offset: 0 })).warehouses ?? [],
    enabled,
    retry: false,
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

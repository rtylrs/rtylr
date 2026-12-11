import { resolveTenantBusinessId } from '@voxire/api';
import { useUserStore } from '../stores/userStore';
import { useTerminalContextStore } from '../stores/terminalContextStore';

export interface PosQueryScope {
  businessId: string | null;
  locationId: number | null;
}

/**
 * Returns the active `(businessId, locationId)` tuple to include in React Query
 * keys so cached catalogue, modifier, combo, and held-order data never cross
 * business or location boundaries.
 */
export function usePosQueryScope(): PosQueryScope {
  const storeBusinessId = useUserStore((s) => s.businessId);
  const locationId = useTerminalContextStore((s) => s.locationId);
  const businessId = resolveTenantBusinessId() ?? storeBusinessId ?? null;
  return { businessId, locationId };
}

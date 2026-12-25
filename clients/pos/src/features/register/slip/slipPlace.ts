import { createOneKitClient } from '@voxire/api';
import { AccessServiceClient } from '@voxire/voxie/pos/access/v1/client';
import { useRegisterSlipStore } from '../../../shared/stores/registerSlipStore';
import { mapBranchLocations } from '../../login/locationSelection';

const accessClient = createOneKitClient(AccessServiceClient, 'pos');

/**
 * Reads the till's location name when the Register opens and keeps it, so a
 * slip printed offline later still names its location.
 */
export async function refreshSlipPlace(locationId: number): Promise<void> {
  const data = await accessClient.getMyLocations({});
  const place = mapBranchLocations(data.locations ?? []).find((loc) => loc.locationId === locationId);
  if (place) useRegisterSlipStore.getState().keepPlace(locationId, place.name);
}

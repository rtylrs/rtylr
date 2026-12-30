import { z } from 'zod';
import type { EffectiveAccess } from '@voxire/permissions';
import { historyLocations } from './access';
import { defaultFilters, type TillHistoryFilters } from './filters';

const day = z.iso.date().optional().catch(undefined);

/** What a link to the till History may set: both days, and a location id. */
export const tillHistorySearchSchema = z.object({
  from: day,
  to: day,
  location: z.coerce.number().int().positive().optional().catch(undefined),
});
export type TillHistorySearch = z.infer<typeof tillHistorySearchSchema>;

/** The filters a link opens with. A location the person may not read is left out. */
export function filtersFromSearch(
  { from, to, location }: TillHistorySearch,
  granted: 'all' | string[]
): TillHistoryFilters {
  const locationId = location ? String(location) : '';
  return {
    ...defaultFilters(),
    ...(from && to && from <= to && { fromDay: from, toDay: to }),
    ...((granted === 'all' || granted.includes(locationId)) && { locationId }),
  };
}

/** The link for a report's days and location, or null when the person may not read those lines. */
export function tillHistoryLink(
  access: EffectiveAccess | null | undefined,
  { from, to, locationId }: { from: string; to: string; locationId: string }
): TillHistorySearch | null {
  const granted = historyLocations(access);
  if (!granted || (locationId && granted !== 'all' && !granted.includes(locationId))) return null;
  return { from, to, ...(locationId && { location: Number(locationId) }) };
}

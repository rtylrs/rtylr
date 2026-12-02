import type {
  BranchMenuItemConfig,
  UpsertBranchMenuItemRequest,
} from '@voxire/voxie/hub/menu/v1/types';

export type BranchOverrideChanges = Partial<
  Pick<BranchMenuItemConfig, 'isVisible' | 'hasPriceOverride' | 'priceOverride'>
> & { prepMinutes?: number | null };

export const MAX_PREP_MINUTES = 120;

/** Empty clears the prep time; anything but a whole number from 0 to 120 is invalid. */
export function parsePrepMinutes(raw: string): number | null | 'invalid' {
  const trimmed = raw.trim();
  if (trimmed === '') return null;
  const value = Number(trimmed);
  return Number.isInteger(value) && value >= 0 && value <= MAX_PREP_MINUTES ? value : 'invalid';
}

/**
 * The upsert replaces the whole branch row, so fields this screen does not edit
 * are carried over from the stored row. `prepMinutes: null` clears it.
 */
export function buildBranchOverrideUpsert(
  locationId: number,
  menuItemId: string,
  existing: BranchMenuItemConfig | undefined,
  changes: BranchOverrideChanges
): UpsertBranchMenuItemRequest {
  const merged = { ...existing, ...changes };
  return {
    ...(locationId > 0 ? { locationId: String(locationId) } : {}),
    menuItemId,
    isVisible: merged.isVisible ?? true,
    hasPriceOverride: merged.hasPriceOverride ?? false,
    priceOverride: merged.hasPriceOverride ? (merged.priceOverride ?? 0) : 0,
    displayOrder: existing?.displayOrder ?? 0,
    featuredBadge: existing?.featuredBadge ?? '',
    dietaryTags: existing?.dietaryTags ?? [],
    allergens: existing?.allergens ?? [],
    calories: existing?.calories ?? 0,
    mediaUrls: existing?.mediaUrls ?? [],
    upsellItemIds: existing?.upsellItemIds ?? [],
    ...(merged.prepMinutes != null ? { prepMinutes: merged.prepMinutes } : {}),
  };
}

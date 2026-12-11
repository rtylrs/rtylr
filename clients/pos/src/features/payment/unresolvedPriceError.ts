import type { CartItem } from '../../shared/stores/cartStore';

export interface UnresolvedPricedItemIds {
  menuItemIds: number[];
  comboIds: number[];
  modifierIds: number[];
}

export class UnresolvedPriceError extends Error {
  readonly ids: UnresolvedPricedItemIds;

  constructor(ids: UnresolvedPricedItemIds, message = 'Item price could not be resolved') {
    super(message);
    this.name = 'UnresolvedPriceError';
    this.ids = ids;
  }
}

function toPositiveIntList(value: unknown): number[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<number>();
  const out: number[] = [];
  for (const entry of value) {
    const num = typeof entry === 'string' ? Number(entry.trim()) : Number(entry);
    if (Number.isInteger(num) && num > 0 && !seen.has(num)) {
      seen.add(num);
      out.push(num);
    }
  }
  return out;
}

function readIdsFromRecord(record: Record<string, unknown>): UnresolvedPricedItemIds | null {
  const menuItemIds = toPositiveIntList(
    record.failing_menu_item_ids ?? record.failingMenuItemIds,
  );
  const comboIds = toPositiveIntList(record.failing_combo_ids ?? record.failingComboIds);
  const modifierIds = toPositiveIntList(
    record.failing_modifier_ids ?? record.failingModifierIds,
  );
  if (menuItemIds.length === 0 && comboIds.length === 0 && modifierIds.length === 0) {
    return null;
  }
  return { menuItemIds, comboIds, modifierIds };
}

function tryParseJsonRecord(raw: unknown): Record<string, unknown> | null {
  if (typeof raw !== 'string' || !raw.trim()) return null;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
      return parsed as Record<string, unknown>;
    }
  } catch {
    return null;
  }
  return null;
}

/**
 * Extracts structured failing item IDs from an API error payload.
 * Never parses human-readable message text.
 */
export function extractUnresolvedPricedItemIds(
  error: unknown,
  depth = 0,
): UnresolvedPricedItemIds | null {
  if (depth > 4 || !error || typeof error !== 'object') return null;
  if (error instanceof UnresolvedPriceError) return error.ids;

  const obj = error as Record<string, unknown>;

  const direct = readIdsFromRecord(obj);
  if (direct) return direct;

  if (obj.json && typeof obj.json === 'object' && !Array.isArray(obj.json)) {
    const fromJson = readIdsFromRecord(obj.json as Record<string, unknown>);
    if (fromJson) return fromJson;
  }

  const fromBody = tryParseJsonRecord(obj.body);
  if (fromBody) {
    const parsed = readIdsFromRecord(fromBody);
    if (parsed) return parsed;
  }

  if (obj.response && typeof obj.response === 'object') {
    const response = obj.response as Record<string, unknown>;
    if (response.data && typeof response.data === 'object' && !Array.isArray(response.data)) {
      const fromData = readIdsFromRecord(response.data as Record<string, unknown>);
      if (fromData) return fromData;
    }
    const fromResponseText = tryParseJsonRecord(response.data);
    if (fromResponseText) {
      const parsed = readIdsFromRecord(fromResponseText);
      if (parsed) return parsed;
    }
  }

  if (obj.cause) {
    return extractUnresolvedPricedItemIds(obj.cause, depth + 1);
  }

  return null;
}

export function findFailingCartItems(
  items: CartItem[],
  ids: UnresolvedPricedItemIds,
): CartItem[] {
  const menuSet = new Set(ids.menuItemIds);
  const comboSet = new Set(ids.comboIds);
  const modSet = new Set(ids.modifierIds);

  return items.filter((item) => {
    const comboId = item.comboId == null ? null : Number(item.comboId);
    if (comboId != null && Number.isInteger(comboId) && comboId > 0) {
      if (comboSet.has(comboId)) return true;
    } else if (menuSet.has(Number(item.productId))) {
      return true;
    }
    return (item.modifiers ?? []).some((mod) => modSet.has(Number(mod.id)));
  });
}

export function formatFailingItemNames(items: CartItem[]): string {
  const names = items.map((item) => item.name.trim()).filter(Boolean);
  if (names.length === 0) return '';
  return names.join(', ');
}

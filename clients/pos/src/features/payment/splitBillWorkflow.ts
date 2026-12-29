import type {
  SplitOrderRequest,
  SplitOrderResponse,
} from '@voxire/voxie/pos/orders/splits/v1/types';
import type {
  CreateOrderResponse,
  GetOrderDetailResponse,
  OrderItem,
} from '@voxire/voxie/pos/orders/v1/types';
import type { CartItem } from '../../shared/stores/cartStore';
import { TranslatableError } from '../../shared/utils/translatableError';
import {
  extractUnresolvedPricedItemIds,
  UnresolvedPriceError,
} from './unresolvedPriceError';

/** The server does not carry an order's own discount over to the orders it splits into. */
export class DiscountedSplitError extends TranslatableError {
  constructor() {
    super('A discounted order cannot be split by items.', 'payment.split.discounted');
  }
}

export const SPLIT_UNSYNCED_ITEM_ERROR = 'Sync this order before splitting by item.';
export const SPLIT_GROUP_ERROR = 'Assign items to at least two splits before confirming.';
export const SPLIT_SAVE_ORDER_ERROR = 'Could not save this order before splitting.';
export const SPLIT_NO_TICKETS_ERROR = 'The server did not return the split ticket IDs.';

interface BuildSplitBillRequestInput {
  routeOrderId?: string;
  serverOrderId: number | null;
  seats: number;
  items: CartItem[];
  assignments: Record<string, number>;
}

type SplitBillRequest =
  | { localOnly: true }
  | { localOnly: false; payload: SplitOrderRequest };

export interface SplitTicketsRouteState {
  splitTickets: string[];
  splitIndex: number;
}

const cents = (amount: number): number => Math.round(amount * 100);

/**
 * The typed parts as sent to the payment screen, or null unless every part has
 * an amount and together they make the exact total. An order keeps two decimals
 * in every currency, so the parts are compared in hundredths.
 */
export function exactAmountParts(total: number, typed: readonly number[]): string[] | null {
  const parts = typed.map(cents);
  const exact = typed.every((amount, i) => parts[i] > 0 && Math.abs(amount * 100 - parts[i]) < 0.0001);
  if (parts.length < 2 || !exact || parts.reduce((sum, part) => sum + part, 0) !== cents(total)) return null;
  return parts.map((part) => (part / 100).toFixed(2));
}

/** The parts an order was split into by amount, when the route carries them. */
export function parseAmountParts(state: unknown): number[] | null {
  if (!state || typeof state !== 'object' || !('amountParts' in state) || !Array.isArray(state.amountParts)) return null;
  const parts = state.amountParts.map((part: unknown) =>
    typeof part === 'string' && /^\d+\.\d{2}$/.test(part) ? Number(part) : 0);
  return parts.length >= 2 && parts.every((part) => part > 0) ? parts : null;
}

/** Whether the parts still make the total of the order as the server has it. */
export function partsMakeTotal(parts: readonly number[], total: number): boolean {
  return parts.reduce((sum, part) => sum + cents(part), 0) === cents(total);
}

/** The next part to take after the payments already added. The last one takes all that remains. */
export function nextAmountPart(
  parts: readonly number[],
  paid: readonly number[],
  remaining: number,
): { n: number; amount: number } | null {
  if (remaining <= 0.001) return null;
  const open = parts.map((part, i) => ({ n: i + 1, amount: part }));
  for (const amount of paid) {
    const taken = open.findIndex((part) => cents(part.amount) === cents(amount));
    if (taken !== -1) open.splice(taken, 1);
  }
  if (open.length === 0) return null;
  const [next] = open;
  return { n: next.n, amount: open.length === 1 ? remaining : Math.min(next.amount, remaining) };
}

function positiveInteger(value: unknown): number | undefined {
  const numeric = typeof value === 'string' ? Number(value.trim()) : Number(value);
  if (!Number.isInteger(numeric) || numeric <= 0) return undefined;
  return numeric;
}

export function validateSplitAssignments(
  seatsInput: number,
  items: CartItem[],
  assignments: Record<string, number>,
): CartItem[][] {
  const seats = positiveInteger(seatsInput);
  if (seats == null || seats < 2) {
    throw new Error(SPLIT_GROUP_ERROR);
  }
  const groups = Array.from({ length: seats }, (_, seatIdx) =>
    items.filter((item) => (assignments[item.id] ?? 0) === seatIdx),
  ).filter((group) => group.length > 0);
  if (groups.length < 2) {
    throw new Error(SPLIT_GROUP_ERROR);
  }
  return groups;
}

export function buildSplitBillRequest(input: BuildSplitBillRequestInput): SplitBillRequest {
  const orderId = positiveInteger(input.serverOrderId) ?? positiveInteger(input.routeOrderId);
  if (orderId == null) {
    return { localOnly: true };
  }

  const groups = validateSplitAssignments(input.seats, input.items, input.assignments);
  const splitGroups: number[][] = groups.map((group) =>
    group.map((item) => {
      const itemId = positiveInteger(item.id);
      if (itemId == null) {
        throw new Error(SPLIT_UNSYNCED_ITEM_ERROR);
      }
      return itemId;
    }),
  );

  return {
    localOnly: false,
    payload: {
      orderId: String(orderId),
      splits: splitGroups.map((itemIds) => ({ itemIds: itemIds.map(String) })),
    },
  };
}

/**
 * Maps each cart item to its authoritative server order item ID after the
 * order is persisted on the server. Each server item ID is consumed at most
 * once so duplicate products on different seats map to distinct order lines.
 */
export function mapCartLinesToServerItemIds(
  cartItems: CartItem[],
  serverItems: OrderItem[],
): Map<string, string> {
  const validServer = serverItems
    .map((item) => ({ item, serverId: positiveInteger(item.id) }))
    .filter((entry): entry is { item: OrderItem; serverId: number } => entry.serverId != null);

  const used = new Set<number>();
  const mapping = new Map<string, string>();

  const claim = (cartItem: CartItem, predicate: (s: OrderItem) => boolean): boolean => {
    for (let i = 0; i < validServer.length; i++) {
      if (used.has(i)) continue;
      if (predicate(validServer[i].item)) {
        used.add(i);
        mapping.set(cartItem.id, String(validServer[i].serverId));
        return true;
      }
    }
    return false;
  };

  for (const cartItem of cartItems) {
    const isCombo = positiveInteger(cartItem.comboId) != null;
    const expectedMenuId = isCombo ? undefined : positiveInteger(cartItem.productId);
    const normalizedName = cartItem.name.trim().toLowerCase();

    const matched =
      (expectedMenuId != null &&
        claim(
          cartItem,
          (s) =>
            positiveInteger(s.menuItemId) === expectedMenuId &&
            (s.quantity ?? 1) === cartItem.quantity,
        )) ||
      (expectedMenuId != null &&
        claim(cartItem, (s) => positiveInteger(s.menuItemId) === expectedMenuId)) ||
      claim(
        cartItem,
        (s) =>
          (s.name ?? '').trim().toLowerCase() === normalizedName &&
          (s.quantity ?? 1) === cartItem.quantity,
      ) ||
      claim(cartItem, (s) => (s.name ?? '').trim().toLowerCase() === normalizedName);

    if (!matched && validServer.length === cartItems.length) {
      claim(cartItem, () => true);
    }
  }

  if (mapping.size !== cartItems.length) {
    throw new Error(SPLIT_UNSYNCED_ITEM_ERROR);
  }
  return mapping;
}

export interface ConfirmSplitBillParams {
  routeOrderId?: string;
  serverOrderId: number | null;
  seats: number;
  items: CartItem[];
  assignments: Record<string, number>;
  createOrder: () => Promise<CreateOrderResponse>;
  persistExistingOrder?: (orderId: number) => Promise<void>;
  getOrderDetail: (orderId: number) => Promise<GetOrderDetailResponse>;
  splitOrder: (payload: SplitOrderRequest) => Promise<SplitOrderResponse>;
  onOrderCreated?: (orderId: number) => void;
}

type SaveOrderParams = Pick<
  ConfirmSplitBillParams,
  'routeOrderId' | 'serverOrderId' | 'createOrder' | 'persistExistingOrder' | 'onOrderCreated'
>;

/** Saves the ticket as one order, an existing one with the changes made to it since. */
export async function saveOrderToSplit(params: SaveOrderParams): Promise<number> {
  const existingId = positiveInteger(params.serverOrderId) ?? positiveInteger(params.routeOrderId);
  try {
    if (existingId != null) {
      await params.persistExistingOrder?.(existingId);
      return existingId;
    }
    const createdId = positiveInteger((await params.createOrder()).orderId);
    if (createdId == null) throw new Error(SPLIT_SAVE_ORDER_ERROR);
    params.onOrderCreated?.(createdId);
    return createdId;
  } catch (error) {
    const unresolved = extractUnresolvedPricedItemIds(error);
    if (unresolved) throw new UnresolvedPriceError(unresolved);
    throw new Error(SPLIT_SAVE_ORDER_ERROR);
  }
}

export interface ConfirmSplitBillResult {
  sourceOrderId: number;
  splitOrderIds: string[];
}

export async function confirmSplitBillOrder(
  params: ConfirmSplitBillParams,
): Promise<ConfirmSplitBillResult> {
  // Always validate the seat split before persisting anything to the server so
  // an invalid assignment never leaves an orphan order behind.
  const seatGroups = validateSplitAssignments(params.seats, params.items, params.assignments);

  let persistedOrderId =
    positiveInteger(params.serverOrderId) ?? positiveInteger(params.routeOrderId);
  let payload: SplitOrderRequest | null = null;

  if (persistedOrderId != null) {
    try {
      const built = buildSplitBillRequest({
        routeOrderId: params.routeOrderId,
        serverOrderId: persistedOrderId,
        seats: params.seats,
        items: params.items,
        assignments: params.assignments,
      });
      if (!built.localOnly) {
        payload = built.payload;
      }
    } catch (error) {
      // Unsynced local item IDs on an existing order: re-save the order below
      // and reload its server item IDs instead of aborting.
      if (!(error instanceof Error) || error.message !== SPLIT_UNSYNCED_ITEM_ERROR) {
        throw error;
      }
    }
  }

  if (!payload) {
    persistedOrderId = await saveOrderToSplit(params);
    const detail = await params.getOrderDetail(persistedOrderId);
    const serverItems = detail.order?.items ?? [];
    const idMap = mapCartLinesToServerItemIds(params.items, serverItems);

    payload = {
      orderId: String(persistedOrderId),
      splits: seatGroups.map((group) => ({
        itemIds: group.map((item) => idMap.get(item.id)!),
      })),
    };
  }

  const splitRes = await params.splitOrder(payload);
  const splitOrderIds = (splitRes.orderIds ?? [])
    .map((id) => positiveInteger(id))
    .filter((id): id is number => id != null)
    .map(String);

  if (splitOrderIds.length === 0 || persistedOrderId == null) {
    throw new Error(SPLIT_NO_TICKETS_ERROR);
  }

  return {
    sourceOrderId: persistedOrderId,
    splitOrderIds,
  };
}

export function parseSplitTicketsRouteState(state: unknown): SplitTicketsRouteState | null {
  if (!state || typeof state !== 'object') return null;
  const record = state as Record<string, unknown>;
  if (!Array.isArray(record.splitTickets)) return null;
  const splitTickets = record.splitTickets
    .map((id) => positiveInteger(id))
    .filter((id): id is number => id != null)
    .map(String);
  if (splitTickets.length < 2) return null;
  const rawIdx = typeof record.splitIndex === 'number' ? record.splitIndex : 0;
  const splitIndex = Math.max(0, Math.min(splitTickets.length - 1, Math.floor(rawIdx)));
  return { splitTickets, splitIndex };
}

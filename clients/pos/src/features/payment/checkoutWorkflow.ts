import type { CartItem } from "../../shared/stores/cartStore";
import type { Order, OfflineCashLine, OfflineTender } from "../../shared/types/pos";
import type {
  CreateOrderRequest,
  CreateOrderResponse,
} from "@voxire/voxie/pos/orders/v1/types";
import type { ProcessPaymentRequest } from "@voxire/voxie/pos/orders/payments/v1/types";
import { type GiftDrawer, type GiftScope, captureGiftCart, giftScope, GiftOrderUnconfirmed, pendingGiftForMutation, settleGift } from "./giftSettlement";
import { roundCents, roundTotal } from "../../shared/utils/orderCalc";
import { isServerFault, statusOf } from "../../shared/utils/errorClassify";
import { TranslatableError } from "../../shared/utils/translatableError";
import { changesNotSaved, chargeFailed, saleNotSaved } from "./paymentFailure";
import {
  extractUnresolvedPricedItemIds,
  UnresolvedPriceError,
} from "./unresolvedPriceError";

export type CheckoutPaymentMethod = "card" | "cash" | "qr" | "gift_card" | "on_account";

/**
 * Methods whose sale may be queued when the server is unreachable: the till
 * already holds the cash, or the customer owes it and nothing was taken. A
 * card or QR sale is not, because nobody can confirm the money moved.
 */
export function queuesOffline(method: CheckoutPaymentMethod): boolean {
  return method === "cash" || method === "on_account";
}

/**
 * One charge, identified by the user action that started it.
 *
 * `Idempotency-Key` is a required header on the POS payment route (the server
 * answers 428 without it) and is also what dedups a retry, so it belongs to the
 * action rather than to the request: every attempt of this checkout sends the
 * same key, and a later, different sale gets its own. It travels in the same
 * object as the request so no transport can drop it on the floor.
 */
export type ChargeOrderRequest = ProcessPaymentRequest & { idempotencyKey: string };

/**
 * The money a queued offline sale already took, captured here because
 * CreateOrderRequest carries no amount - and the drain has nothing else to
 * charge. Taken from the same figures `recordCashSale` books, so the replay
 * settles exactly what the drawer was credited with.
 */
export function buildOfflineTender(
  method: CheckoutPaymentMethod,
  order: Order,
  saleCash?: SaleCashLines,
): OfflineTender {
  return {
    paymentMethod: method,
    amountPaid: order.total,
    localOrderId: order.id,
    ...(saleCash ? saleCashFields(saleCash) : {}),
  };
}

/**
 * The cash of a sale taken in more than one currency, sent with its charge:
 * what was handed over, the change, and the till's rate for the drawer's
 * currency when it is not the base.
 */
export interface SaleCashLines {
  tendered: OfflineCashLine[];
  change: OfflineCashLine[];
  orderExchangeRate?: string;
}

function saleCashFields(saleCash: SaleCashLines): {
  cashTendered: OfflineCashLine[];
  changeGiven?: OfflineCashLine[];
  orderExchangeRate?: string;
} {
  return {
    cashTendered: saleCash.tendered,
    ...(saleCash.change.length > 0 ? { changeGiven: saleCash.change } : {}),
    ...(saleCash.orderExchangeRate ? { orderExchangeRate: saleCash.orderExchangeRate } : {}),
  };
}

interface CashTender {
  received: number;
  change: number | null;
  canCharge: boolean;
}

interface BuildCheckoutOrderParams {
  id: string;
  items: CartItem[];
  subtotal: number;
  tax: number;
  discount?: number;
  total: number;
  tip?: number;
  customerId?: string | number | null;
  createdAt: string;
}

interface BuildCreateOrderPayloadParams {
  items: CartItem[];
  method: CheckoutPaymentMethod;
  locationId?: number | null;
  tableId?: number | null;
  sessionId?: number | null;
  orderType?: string;
  customerId?: string | number | null;
  customerName?: string | null;
  notes?: string;
  kitchenNotes?: string;
}

interface ProcessCheckoutParams {
  order: Order;
  payload: CreateOrderRequest;
  method: CheckoutPaymentMethod;
  existingOrderId?: number | null;
  createOrder: (payload: CreateOrderRequest) => Promise<CreateOrderResponse>;
  giftCardCode?: string;
  verifiedScope?: GiftScope;
  giftCartItems?: CartItem[];
  giftDrawer?: GiftDrawer;
  chargeOrder: (request: ChargeOrderRequest) => Promise<void>;
  /** Saves the cart to its order and gives the total the server has for it now. */
  persistExistingOrder?: () => Promise<number>;
  enqueueOffline: (payload: CreateOrderRequest) => void;
  /** Set to false for a cart the offline queue cannot hold: combos and extras. */
  queueable?: boolean;
  settle?: (post: () => Promise<void>, mode?: 'offline') => Promise<void>;
  recordCashSale: (amount: number, orderId: string) => void;
  /**
   * Set for a cash sale taken in more than one currency. Its lines go with
   * the charge, and recordSaleCash books them in the drawer per currency in
   * place of recordCashSale.
   */
  saleCash?: SaleCashLines;
  recordSaleCash?: () => void;
  onOrderCreated?: (orderId: number) => void;
}

type ProcessCheckoutResult =
  | { status: "online"; orderId: number; orderNumber?: string }
  | { status: "queued" };

function positiveInteger(value: unknown): number | undefined {
  const numeric =
    typeof value === "string" ? Number(value.trim()) : Number(value);
  if (!Number.isInteger(numeric) || numeric <= 0) return undefined;
  return numeric;
}

function idString(value: unknown): string {
  return String(positiveInteger(value) ?? 0);
}

// True when a failure looks transport-related (no HTTP response at all, or a
// 5xx/408/429 from the server). Definitive 4xx business rejections must not be
// replayed offline - they would fail forever as poison queue entries.
export function isRetryableCheckoutFailure(error: unknown): boolean {
  return statusOf(error) === null || isServerFault(error);
}

export function buildCashTender(
  amountInput: string,
  totalDue: number,
): CashTender {
  const received = Number(amountInput);
  const normalizedReceived =
    Number.isFinite(received) && received > 0 ? received : 0;
  const normalizedTotalDue =
    Number.isFinite(totalDue) && totalDue > 0 ? totalDue : 0;
  const canCharge =
    normalizedReceived >= normalizedTotalDue && normalizedTotalDue > 0;

  return {
    received: normalizedReceived,
    change: canCharge
      ? roundCents(normalizedReceived - normalizedTotalDue)
      : null,
    canCharge,
  };
}

// Local Order object used for receipts and the receipt history screen.
export function buildCheckoutOrder({
  id,
  items,
  subtotal,
  tax,
  discount = 0,
  total,
  tip = 0,
  customerId,
  createdAt,
}: BuildCheckoutOrderParams): Order {
  return {
    id,
    status: "paid",
    items: items.map((item) => ({
      id: item.id,
      name: item.name,
      price: item.price,
      quantity: item.quantity,
      notes: item.notes ?? "",
    })),
    subtotal,
    tax,
    tip,
    discount: Math.max(0, discount),
    // The server refuses 4.995 for the 5.00 it stores.
    total: roundTotal(total),
    createdAt,
    paidAt: createdAt,
    customerId: String(customerId ?? ""),
  };
}

// API payload matching the backend CreateOrderRequest contract. The backend
// computes totals from items, so unit_price/tax_rate must be per-line.
export function buildCreateOrderPayload({
  items,
  method,
  locationId,
  tableId,
  sessionId,
  orderType,
  customerId,
  customerName,
  notes,
  kitchenNotes,
}: BuildCreateOrderPayloadParams): CreateOrderRequest {
  return {
    locationId: idString(locationId),
    tableId: idString(tableId),
    sessionId: idString(sessionId),
    type: orderType ?? "",
    customerId: idString(customerId),
    customerName: customerName ?? "",
    paymentMethod: method === "gift_card" ? "split" : method,
    notes: notes ?? "",
    kitchenNotes: kitchenNotes ?? "",
    items: items.map((item) => ({
      menuItemId: String(item.productId),
      name: item.name,
      sku: item.sku ?? "",
      quantity: item.quantity,
      unitPrice: item.unitPrice,
      discountPct: item.discountPct ?? 0,
      taxRate: item.taxRate ?? 0,
      notes: item.notes ?? "",
    })),
  };
}

export async function processCheckout({
  order,
  payload,
  method,
  existingOrderId,
  createOrder,
  giftCardCode,
  verifiedScope,
  giftCartItems,
  giftDrawer,
  chargeOrder,
  persistExistingOrder,
  enqueueOffline,
  queueable = true,
  settle = post => post(),
  recordCashSale,
  saleCash,
  recordSaleCash,
  onOrderCreated,
}: ProcessCheckoutParams): Promise<ProcessCheckoutResult> {
  const bookCash = (): void => {
    if (saleCash && recordSaleCash) {
      recordSaleCash();
    } else {
      recordCashSale(order.total, order.id);
    }
  };

  // Minted ONCE, above every retry. Generating it per attempt would give a
  // double-tap or a retried drain two keys, so both would execute and the
  // server's fingerprint check could not tell them apart from two real sales.
  const idempotencyKey = crypto.randomUUID();

  const scope = method === "gift_card" ? giftScope(verifiedScope) : undefined;
  if (scope && !giftCardCode?.trim()) throw new GiftOrderUnconfirmed();
  const sameCart = scope && giftCartItems ? captureGiftCart(giftCartItems) : undefined;
  const persistedOrderId = positiveInteger(existingOrderId);
  if (scope && existingOrderId != null && (!persistedOrderId || !Number.isSafeInteger(persistedOrderId))) throw new GiftOrderUnconfirmed();
  if (sameCart && !sameCart(persistedOrderId ?? null)) throw new GiftOrderUnconfirmed();
  let orderId = persistedOrderId;
  let orderNumber: string | undefined;

  if (!orderId) {
    try {
      const createRes = await createOrder(payload);
      if (scope && !/^[1-9]\d*$/.test(createRes.orderId ?? "")) throw new GiftOrderUnconfirmed();
      orderId = positiveInteger(createRes.orderId);
      orderNumber = createRes.orderNumber?.trim() || undefined;
    } catch (error) {
      if (error instanceof TranslatableError) throw saleNotSaved(error);
      const unresolvedIds = extractUnresolvedPricedItemIds(error);
      if (unresolvedIds) {
        throw new UnresolvedPriceError(unresolvedIds);
      }
      if (scope) throw new GiftOrderUnconfirmed();
      if (queueable && queuesOffline(method) && isRetryableCheckoutFailure(error)) {
        // The caller stores the tender with the entry, in one write, so the
        // drain can never find a queued sale it cannot charge.
        await settle(async () => { enqueueOffline(payload); }, "offline");
        if (method === "cash") {
          bookCash();
        }
        return { status: "queued" };
      }
      throw saleNotSaved(error);
    }
    if (scope && !Number.isSafeInteger(orderId)) throw new GiftOrderUnconfirmed();
    if (!orderId || orderId <= 0) {
      throw saleNotSaved(new Error("The server answered without an order."));
    }
    if (scope) giftScope(scope);
    if (sameCart && !sameCart(null)) throw new GiftOrderUnconfirmed();
    onOrderCreated?.(orderId);
  }

  // A resumed order already has a server identity. Persist the current cart
  // before charging it; otherwise edits made after resume are silently ignored
  // while the old lines are charged.
  const recovering = Boolean(persistedOrderId) && pendingGiftForMutation(orderId);
  if ((recovering && !scope) || (giftDrawer && recovering !== (giftDrawer.expectedProof !== null))) {
    throw new GiftOrderUnconfirmed();
  }
  if (!recovering && persistExistingOrder) {
    try {
      order = { ...order, total: await persistExistingOrder() };
    } catch (error) {
      const unresolvedIds = extractUnresolvedPricedItemIds(error);
      if (unresolvedIds) {
        throw new UnresolvedPriceError(unresolvedIds);
      }
      throw changesNotSaved(error);
    }
  }

  if (scope) {
    giftScope(scope);
    if (sameCart && !sameCart(orderId)) throw new GiftOrderUnconfirmed();
    await settleGift(
      String(orderId),
      [{ method: "gift_card", amount: roundCents(order.total), reference: giftCardCode }],
      { scope, items: giftCartItems, drawer: giftDrawer },
      settle,
    ).catch((error: unknown) => { throw chargeFailed(error); });
    return { status: "online", orderId, orderNumber };
  }

  const paymentOrderId = orderId;
  await settle(async () => {
    if (persistedOrderId && pendingGiftForMutation(paymentOrderId)) throw new GiftOrderUnconfirmed();
    // The order now exists server-side: a charge failure must never enqueue the
    // create payload again, or the offline replay would duplicate the order.
    try {
      await chargeOrder({
        orderId: String(paymentOrderId),
        paymentMethod: method,
        amountPaid: order.total,
        ...(method === "cash" && saleCash ? saleCashFields(saleCash) : {}),
        idempotencyKey,
      });
    } catch (error) {
      throw chargeFailed(error);
    }
  });

  if (method === "cash") {
    bookCash();
  }

  return { status: "online", orderId, orderNumber };
}

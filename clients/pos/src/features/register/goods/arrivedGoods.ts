import type { EntryGoods } from '../../cash-drop/cashDrawerWorkflow';

/** One product that arrived, as the cashier is entering it. */
export interface ArrivedLine {
  /** Keeps the row while the list changes. */
  key: string;
  productId: string;
  name: string;
  unit: string;
  /** As typed: how much arrived. */
  quantity: string;
  /** As typed: what one unit cost in the entry's currency; empty to let the server pick. */
  unitCost: string;
  /** The purchase order line this confirms, for a line taken from an order. */
  orderLineId: string | null;
}

/** The purchase order the lines confirm, as the till showed it. */
export interface ArrivedOrder {
  id: string;
  number: string;
}

export interface ArrivedGoods {
  order: ArrivedOrder | null;
  lines: ArrivedLine[];
}

export const NO_GOODS: ArrivedGoods = { order: null, lines: [] };

/** The most lines the server takes on one entry. */
export const MAX_LINES = 100;
/** The most of one product the server takes on one entry. */
const MAX_QUANTITY = 1_000_000;
/** The largest unit cost the server takes. */
const MAX_UNIT_COST = 1_000_000_000;

const ARABIC_DIGITS = /[\u0660-\u0669\u06f0-\u06f9]/g;
const DECIMAL = /^\d+(?:\.\d{1,3})?$/;

/**
 * A typed decimal in the form the server reads ("12.5"), or null when it is
 * not one. Arabic digits and a comma or Arabic decimal mark are read too, as a
 * cashier may type them.
 */
export function plainDecimal(typed: string): string | null {
  const text = typed
    .trim()
    .replace(ARABIC_DIGITS, (digit) => String(digit.charCodeAt(0) & 0xf))
    .replace(/[,\u066b]/g, '.');
  return DECIMAL.test(text) ? text : null;
}

/** Why the lines cannot be sent yet, as a translation key, or null when they can. */
export function goodsProblem(goods: ArrivedGoods): string | null {
  if (goods.lines.length > MAX_LINES) return 'register.goods.errors.tooManyLines';
  const totals = new Map<string, number>();
  for (const line of goods.lines) {
    const quantity = plainDecimal(line.quantity);
    if (quantity === null || Number(quantity) <= 0) return 'register.goods.errors.quantity';
    const total = (totals.get(line.productId) ?? 0) + Number(quantity);
    if (total > MAX_QUANTITY) return 'register.goods.errors.tooMuch';
    totals.set(line.productId, total);
    if (line.unitCost.trim() !== '') {
      const cost = plainDecimal(line.unitCost);
      if (cost === null || Number(cost) > MAX_UNIT_COST) return 'register.goods.errors.unitCost';
    }
  }
  return null;
}

/** The goods to send with the entry, or null when nothing arrived. Call after goodsProblem. */
export function entryGoods(goods: ArrivedGoods): EntryGoods | null {
  if (goods.lines.length === 0) return null;
  return {
    purchaseOrderId: goods.order?.id ?? null,
    items: goods.lines.map((line) => {
      const cost = line.unitCost.trim() === '' ? null : plainDecimal(line.unitCost);
      return {
        product_id: line.productId,
        quantity: plainDecimal(line.quantity) ?? line.quantity,
        ...(cost !== null ? { unit_cost: cost } : {}),
        ...(goods.order && line.orderLineId ? { purchase_order_item_id: line.orderLineId } : {}),
      };
    }),
  };
}

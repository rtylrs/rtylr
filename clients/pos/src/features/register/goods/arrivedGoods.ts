import type { EntryGoods } from '../../cash-drop/cashDrawerWorkflow';
import { readsTwoWays, typedDecimal } from '../../../shared/utils/amount';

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

/** Why the lines cannot be sent yet, as a translation key, or null when they can. */
export function goodsProblem(goods: ArrivedGoods, locale: string): string | null {
  if (goods.lines.length > MAX_LINES) return 'register.goods.errors.tooManyLines';
  const totals = new Map<string, number>();
  for (const line of goods.lines) {
    if (readsTwoWays(line.quantity, locale)) return 'register.goods.errors.quantityTwoWays';
    const quantity = typedDecimal(line.quantity, locale);
    if (quantity === null || Number(quantity) <= 0) return 'register.goods.errors.quantity';
    const total = (totals.get(line.productId) ?? 0) + Number(quantity);
    if (total > MAX_QUANTITY) return 'register.goods.errors.tooMuch';
    totals.set(line.productId, total);
    if (line.unitCost.trim() !== '') {
      // A wrong guess would be a thousand times out in the value of the stock.
      if (readsTwoWays(line.unitCost, locale)) return 'register.goods.errors.unitCostTwoWays';
      const cost = typedDecimal(line.unitCost, locale);
      if (cost === null || Number(cost) > MAX_UNIT_COST) return 'register.goods.errors.unitCost';
    }
  }
  return null;
}

/** The goods to send with the entry, or null when nothing arrived. Call after goodsProblem. */
export function entryGoods(goods: ArrivedGoods, locale: string): EntryGoods | null {
  if (goods.lines.length === 0) return null;
  return {
    purchaseOrderId: goods.order?.id ?? null,
    items: goods.lines.map((line) => {
      const cost = line.unitCost.trim() === '' ? null : typedDecimal(line.unitCost, locale);
      return {
        product_id: line.productId,
        quantity: typedDecimal(line.quantity, locale) ?? line.quantity,
        ...(cost !== null ? { unit_cost: cost } : {}),
        ...(goods.order && line.orderLineId ? { purchase_order_item_id: line.orderLineId } : {}),
      };
    }),
  };
}

import type { EntryGoods } from '../../cash-drop/cashDrawerWorkflow';
import { hasDecimalComma } from '../../../shared/utils/amount';
import { normalizeDigits } from '../../../shared/utils/digits';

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

const DECIMAL = /^\d+(?:\.\d{1,3})?$/;
const COMMA_THOUSANDS = /^[1-9]\d{0,2}(?:[,\u066c]\d{3})+(?:\.\d+)?$/;
const ARABIC_THOUSANDS = /^[1-9]\d{0,2}(?:\u066c\d{3})+(?:\.\d+)?$/;

/** A decimal as the server writes it ("12.500"), or null when it is not one. */
export function plainDecimal(text: string): string | null {
  return DECIMAL.test(text) ? text : null;
}

/**
 * A typed decimal in the form the server reads ("12.5"), or null when it is
 * not one. Arabic digits and decimal marks are read too. A comma before three
 * digits marks thousands ("1,500" lira), unless the language writes decimals
 * with a comma; any other comma is the decimal mark ("8,50"). A point is
 * always the decimal mark, since a quantity may have three decimals.
 */
export function typedDecimal(typed: string, locale: string): string | null {
  const text = normalizeDigits(typed.trim()).replace('\u066b', '.');
  const thousands = hasDecimalComma(locale) ? ARABIC_THOUSANDS : COMMA_THOUSANDS;
  return plainDecimal(thousands.test(text) ? text.replace(/[,\u066c]/g, '') : text.replace(',', '.'));
}

/** Whether 1,500 could be one and a half, as the language writes it, or 1500, as the till shows it. */
export function readsTwoWays(typed: string, locale: string): boolean {
  return hasDecimalComma(locale) && /^[1-9]\d{0,2},\d{3}$/.test(normalizeDigits(typed.trim()));
}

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

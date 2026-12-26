/** Where a type sits on the till's Register picker. */
export type TillGroup = 'out' | 'in' | 'drawer' | 'stock';

export interface TillType {
  /** The picker id the API stores. */
  id: string;
  group: TillGroup;
}

/**
 * The types the till can record today, in the order its picker shows them.
 * A type joins this list when its tile ships at the till, so no switch here
 * ever turns on something a cashier cannot use.
 */
export const TILL_TYPES: readonly TillType[] = [
  { id: 'supplier_payment', group: 'out' },
  { id: 'expense', group: 'out' },
  { id: 'paid_out', group: 'out' },
  { id: 'cash_in', group: 'in' },
  { id: 'drop', group: 'drawer' },
  { id: 'top_up', group: 'drawer' },
  { id: 'swap', group: 'drawer' },
  { id: 'waste', group: 'stock' },
  { id: 'staff_meal', group: 'stock' },
  { id: 'used_in_service', group: 'stock' },
];

export const TILL_GROUPS: readonly TillGroup[] = ['out', 'in', 'drawer', 'stock'];

const tillIds = new Set(TILL_TYPES.map((type) => type.id));

/**
 * The selection with one type turned on or off. The API replaces the whole
 * selection, so ids this page does not show (the opening float, customer
 * payments) are sent back exactly as they were saved.
 */
export function withType(saved: readonly string[], id: string, on: boolean): string[] {
  const enabled = new Set(saved);
  if (on) enabled.add(id);
  else enabled.delete(id);
  return [
    ...TILL_TYPES.filter((type) => enabled.has(type.id)).map((type) => type.id),
    ...saved.filter((other, index) => !tillIds.has(other) && saved.indexOf(other) === index),
  ];
}

export function sameSelection(a: readonly string[], b: readonly string[]): boolean {
  const left = new Set(a);
  const right = new Set(b);
  return left.size === right.size && [...left].every((id) => right.has(id));
}

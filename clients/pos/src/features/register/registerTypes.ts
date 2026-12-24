import type { CashDrawerAction } from '../cash-drop/cashDrawerWorkflow';

/** Where a Register type sits on the picker. */
export type RegisterGroup = 'out' | 'in' | 'drawer';

/** Every kind of event the Register records. */
export type RegisterTypeId =
  | 'supplier_payment'
  | 'expense'
  | 'paid_out'
  | 'cash_in'
  | 'drop'
  | 'top_up'
  | 'swap'
  | 'float';

export interface RegisterType {
  id: RegisterTypeId;
  group: RegisterGroup;
  /**
   * The drawer action the entry is recorded through. A swap has its own form,
   * so it has none.
   */
  action?: CashDrawerAction;
  /** Cash in from the safe rather than from outside the business. */
  source?: 'safe';
  /** The cashier must say why. The opening float is the drawer's own count. */
  needsReason: boolean;
  /** Offered only when the business takes more than one currency. */
  needsSecondCurrency?: boolean;
  /** Asks for the receipt: a photo, or its reference, issuer and what it was for. */
  receipt?: boolean;
  /**
   * Files the entry under a Finance expense category. The receipt's own
   * "what it was for" then stands in for the note.
   */
  category?: boolean;
  /**
   * Names the supplier paid, picked from the business's list or typed as a
   * new name. The supplier then says what the payment was for.
   */
  supplier?: boolean;
}

export const REGISTER_TYPES: readonly RegisterType[] = [
  // A Finance expense with its supplier, not a type of its own on the server.
  {
    id: 'supplier_payment',
    group: 'out',
    action: 'expense',
    needsReason: false,
    receipt: true,
    category: true,
    supplier: true,
  },
  { id: 'expense', group: 'out', action: 'expense', needsReason: false, receipt: true, category: true },
  { id: 'paid_out', group: 'out', action: 'paid_out', needsReason: true, receipt: true },
  { id: 'cash_in', group: 'in', action: 'paid_in', needsReason: true },
  { id: 'drop', group: 'drawer', action: 'drop', needsReason: false },
  { id: 'top_up', group: 'drawer', action: 'paid_in', source: 'safe', needsReason: false },
  { id: 'swap', group: 'drawer', needsReason: false, needsSecondCurrency: true },
];

export const REGISTER_GROUPS: readonly RegisterGroup[] = ['out', 'in', 'drawer'];

/**
 * The types the till offers, given how many currencies the business takes and
 * the types the owner turned on in Dash. Until the till has read that choice
 * it offers every type it knows; an id it does not know yet is ignored.
 */
export function availableRegisterTypes(
  currencyCount: number,
  enabled?: readonly string[]
): RegisterType[] {
  return REGISTER_TYPES.filter(
    (type) =>
      (!type.needsSecondCurrency || currencyCount > 1) && (!enabled || enabled.includes(type.id))
  );
}

export function registerType(id: RegisterTypeId): RegisterType {
  const found = REGISTER_TYPES.find((type) => type.id === id);
  if (!found) throw new Error(`Unknown Register type ${id}`);
  return found;
}

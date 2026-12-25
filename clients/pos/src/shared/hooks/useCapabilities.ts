import { useEmployeeSessionStore } from '../stores/employeeSessionStore';

export interface Capabilities {
  canVoid: boolean;
  canRefund: boolean;
  canOpenDrawer: boolean;
  /** Discounts are on and the limit is above 0: a limit of 0 allows none. */
  canApplyDiscount: boolean;
  maxDiscountPct: number;
  /** Discounts are switched on, but the limit is 0, so none can be given. */
  discountLimitZero: boolean;
  role: string;
}

const EMPTY: Capabilities = {
  canVoid: false,
  canRefund: false,
  canOpenDrawer: false,
  canApplyDiscount: false,
  maxDiscountPct: 0,
  discountLimitZero: false,
  role: '',
};

/**
 * Reads the signed-in operator's effective POS capabilities from the session.
 * These flags come from verify-pin (role-defaulted, admin-overridable) and are
 * the source of truth for gating manager-only actions. There is no separate
 * "manager PIN" — a manager simply signs in via the roster.
 */
export function useCapabilities(): Capabilities {
  const employee = useEmployeeSessionStore((s) => s.employee);
  if (!employee) return EMPTY;
  const { canApplyDiscount, maxDiscountPct } = employee.capabilities;
  const limited = maxDiscountPct > 0;
  return {
    canVoid: employee.capabilities.canVoid,
    canRefund: employee.capabilities.canRefund,
    canOpenDrawer: employee.capabilities.canOpenDrawer,
    canApplyDiscount: canApplyDiscount && limited,
    maxDiscountPct,
    discountLimitZero: canApplyDiscount && !limited,
    role: employee.role,
  };
}

import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { posLocationStorage } from '../services/storage/posTenantStorage';

export interface CashMovement {
  id: string;
  type: 'float' | 'drop' | 'paid_out' | 'paid_in' | 'sale' | 'refund' | 'swap_out' | 'swap_in';
  amount: number;
  /**
   * Set only for an entry in another currency than the drawer's. Such an
   * entry is listed but never counted in the drawer's expected cash.
   */
  currency?: string;
  reason?: string;
  employeeName?: string;
  at: string;
}

/** One side of a currency swap; currency is absent for the drawer's own. */
export interface SwapSide {
  amount: number;
  currency?: string;
}

interface CashDrawerState {
  sessionId: number | null;
  openingFloat: number;
  movements: CashMovement[];
  opened: boolean;
}

interface CashDrawerActions {
  openDrawer: (openingFloat: number) => void;
  closeDrawer: () => void;
  syncSession: (sessionId: number, openingFloat?: number) => void;
  addMovement: (partial: Omit<CashMovement, 'id' | 'at'>) => CashMovement;
  cashDrop: (amount: number, reason?: string, currency?: string) => void;
  paidOut: (amount: number, reason: string, currency?: string) => void;
  paidIn: (amount: number, reason: string, currency?: string) => void;
  /**
   * Records a currency swap as two movements: what left the drawer and what
   * came in. A side in the drawer's own currency has no currency set.
   */
  currencySwap: (out: SwapSide, into: SwapSide, reason?: string) => void;
  recordCashSale: (amount: number, orderId: string) => void;
  recordCashRefund: (amount: number, orderId: string) => void;
  expectedCash: () => number;
}

function normalizeCashAmount(amount: number): number {
  if (!Number.isFinite(amount) || amount < 0) return 0;
  return amount;
}

export const useCashDrawerStore = create<CashDrawerState & CashDrawerActions>()(
  persist(
    (set, get) => ({
      sessionId: null,
      openingFloat: 0,
      movements: [],
      opened: false,
      openDrawer: (openingFloat) =>
        set({
          sessionId: null,
          openingFloat: normalizeCashAmount(openingFloat),
          opened: true,
          movements: [],
        }),
      closeDrawer: () => set({ opened: false, sessionId: null }),
      syncSession: (sessionId, openingFloat) => {
        if (!Number.isInteger(sessionId) || sessionId <= 0) return;
        const normalizedFloat =
          openingFloat !== undefined ? normalizeCashAmount(openingFloat) : undefined;
        set((s) => {
          if (s.sessionId === sessionId) {
            return {
              opened: true,
              openingFloat:
                normalizedFloat !== undefined && s.movements.length === 0
                  ? normalizedFloat
                  : s.openingFloat,
            };
          }
          // Legacy local drawer opened before sessionId tracking: adopt the
          // active server session without wiping movements already recorded
          // during this open shift.
          if (s.sessionId === null && s.opened) {
            return {
              sessionId,
              openingFloat:
                normalizedFloat !== undefined && s.openingFloat === 0
                  ? normalizedFloat
                  : s.openingFloat,
            };
          }
          return {
            sessionId,
            openingFloat: normalizedFloat ?? 0,
            movements: [],
            opened: true,
          };
        });
      },
      addMovement: (partial) => {
        const movement: CashMovement = {
          ...partial,
          amount: normalizeCashAmount(partial.amount),
          id: 'mv_' + Math.random().toString(36).slice(2, 10),
          at: new Date().toISOString(),
        };
        set((s) => ({ movements: [movement, ...s.movements] }));
        return movement;
      },
      cashDrop: (amount, reason, currency) => {
        get().addMovement({ type: 'drop', amount, reason, ...(currency ? { currency } : {}) });
      },
      paidOut: (amount, reason, currency) => {
        get().addMovement({ type: 'paid_out', amount, reason, ...(currency ? { currency } : {}) });
      },
      paidIn: (amount, reason, currency) => {
        get().addMovement({ type: 'paid_in', amount, reason, ...(currency ? { currency } : {}) });
      },
      currencySwap: (out, into, reason) => {
        get().addMovement({
          type: 'swap_out',
          amount: out.amount,
          reason,
          ...(out.currency ? { currency: out.currency } : {}),
        });
        get().addMovement({
          type: 'swap_in',
          amount: into.amount,
          reason,
          ...(into.currency ? { currency: into.currency } : {}),
        });
      },
      recordCashSale: (amount, orderId) => {
        get().addMovement({ type: 'sale', amount, reason: orderId });
      },
      recordCashRefund: (amount, orderId) => {
        get().addMovement({ type: 'refund', amount, reason: orderId });
      },
      expectedCash: () => {
        const s = get();
        const delta = s.movements.reduce((sum, m) => {
          // Cash in another currency is kept apart from the drawer's own.
          if (m.currency) return sum;
          if (m.type === 'paid_in' || m.type === 'sale' || m.type === 'swap_in') return sum + m.amount;
          if (m.type === 'paid_out' || m.type === 'drop' || m.type === 'refund' || m.type === 'swap_out') {
            return sum - m.amount;
          }
          return sum;
        }, 0);
        return s.openingFloat + delta;
      },
    }),
    {
      name: 'pos-cash-drawer',
      storage: posLocationStorage,
      skipHydration: true,
    }
  )
);

import type { CloseScope } from '../../features/close-session/closeIdentity';
import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { posLocationStorage } from '../services/storage/posTenantStorage';
import { useCashMovementQueueStore } from './cashMovementQueueStore';
import { stillCounts } from './undoneEntries';

export interface CashMovement {
  id: string;
  type: 'float' | 'drop' | 'paid_out' | 'paid_in' | 'sale' | 'change' | 'refund' | 'swap_out' | 'swap_in';
  amount: number;
  /**
   * Set only for an entry in another currency than the drawer's. Such an
   * entry is listed but never counted in the drawer's expected cash.
   */
  currency?: string;
  reason?: string;
  employeeName?: string;
  at: string;
  /** What a Register entry's slip prints; absent on sales and older entries. */
  entry?: RegisterEntryDetails;
  /** Set on both sides of a currency swap; absent on older ones. */
  swap?: SwapDetails;
  /** The undo's own key, once the cashier undid this entry. */
  undoKey?: string;
}

/** What ties the two sides of a swap together, and who made it. */
export interface SwapDetails {
  swapKey: string;
  employeeId: number;
}

/** A Register entry as the cashier made it, kept so its slip prints offline. */
export interface RegisterEntryDetails {
  clientEntryId: string;
  kind: 'supplier_payment' | 'expense' | 'paid_out' | 'cash_in' | 'top_up' | 'drop';
  /** The entry's currency; absent means the drawer's own. */
  currency?: string;
  method: string;
  supplierName?: string;
  referenceNumber?: string;
  receiptName?: string;
  description?: string;
  cashierName?: string;
  /** Who made it; absent on older entries. */
  employeeId?: number;
  /** Goods arrived with it, so the till cannot undo it. */
  goods?: true;
  occurredAt: string;
}

/** What an undo undoes: an entry by its till id, or a swap by its key. */
export type UndoTarget = { client_entry_id: string } | { swap_key: string };

/** One side of a currency swap; currency is absent for the drawer's own. */
export interface SwapSide {
  amount: number;
  currency?: string;
}

interface CashDrawerState {
  sessionId: number | null;
  scope?: CloseScope;
  openedAt?: string;
  cashReadable?: boolean;
  openingFloat: number | null;
  movements: CashMovement[];
  opened: boolean;
}

interface CashDrawerActions {
  openDrawer: (openingFloat: number) => void;
  closeDrawer: () => void;
  syncSession: (sessionId: number, openingFloat?: number) => void;
  addMovement: (partial: Omit<CashMovement, 'id' | 'at'>) => CashMovement;
  cashDrop: (amount: number, reason?: string, currency?: string, entry?: RegisterEntryDetails) => void;
  paidOut: (amount: number, reason: string, currency?: string, entry?: RegisterEntryDetails) => void;
  paidIn: (amount: number, reason: string, currency?: string, entry?: RegisterEntryDetails) => void;
  /**
   * Records a currency swap as two movements: what left the drawer and what
   * came in. A side in the drawer's own currency has no currency set.
   */
  currencySwap: (out: SwapSide, into: SwapSide, reason?: string, swap?: SwapDetails) => void;
  /** Marks an entry, or both sides of a swap, with its undo's key; without a key the mark goes. */
  markUndone: (target: UndoTarget, undoKey?: string) => void;
  recordCashSale: (amount: number, orderId: string) => void;
  /** Records the cash part of a split payment, once per order however often it is confirmed. */
  recordSplitCash: (amount: number, orderId: string) => void;
  /**
   * Records a sale taken in more than one currency: a sale movement per
   * currency handed over and a change movement per currency given back. The
   * drawer's own currency has no currency set, and always gets its sale
   * movement, even at zero, so the day counts the sale once.
   */
  recordSaleCash: (orderId: string, tendered: SwapSide[], change: SwapSide[]) => void;
  recordCashRefund: (amount: number, orderId: string) => void;
  expectedCash: () => number | null;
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
          scope: undefined,
          openedAt: undefined,
          cashReadable: false,
          openingFloat: normalizeCashAmount(openingFloat),
          opened: true,
          movements: [],
        }),
      closeDrawer: () => set({ opened: false, sessionId: null, scope: undefined, cashReadable: false }),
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
      cashDrop: (amount, reason, currency, entry) => {
        get().addMovement({
          type: 'drop',
          amount,
          reason,
          ...(currency ? { currency } : {}),
          ...(entry ? { entry } : {}),
        });
      },
      paidOut: (amount, reason, currency, entry) => {
        get().addMovement({
          type: 'paid_out',
          amount,
          reason,
          ...(currency ? { currency } : {}),
          ...(entry ? { entry } : {}),
        });
      },
      paidIn: (amount, reason, currency, entry) => {
        get().addMovement({
          type: 'paid_in',
          amount,
          reason,
          ...(currency ? { currency } : {}),
          ...(entry ? { entry } : {}),
        });
      },
      currencySwap: (out, into, reason, swap) => {
        get().addMovement({
          type: 'swap_out',
          amount: out.amount,
          reason,
          ...(out.currency ? { currency: out.currency } : {}),
          ...(swap ? { swap } : {}),
        });
        get().addMovement({
          type: 'swap_in',
          amount: into.amount,
          reason,
          ...(into.currency ? { currency: into.currency } : {}),
          ...(swap ? { swap } : {}),
        });
      },
      markUndone: (target, undoKey) => {
        const undoes = (m: CashMovement) =>
          'swap_key' in target
            ? m.swap?.swapKey === target.swap_key
            : m.entry?.clientEntryId === target.client_entry_id;
        set((s) => ({ movements: s.movements.map((m) => (undoes(m) ? { ...m, undoKey } : m)) }));
      },
      recordCashSale: (amount, orderId) => {
        get().addMovement({ type: 'sale', amount, reason: orderId });
      },
      recordSplitCash: (amount, orderId) => {
        // Parts add up in binary, and no currency has more than three decimals.
        const cash = Math.round(amount * 1000) / 1000;
        if (!(cash > 0)) return;
        if (get().movements.some((m) => m.type === 'sale' && m.reason === orderId)) return;
        get().addMovement({ type: 'sale', amount: cash, reason: orderId });
      },
      recordSaleCash: (orderId, tendered, change) => {
        const own = tendered.find((side) => !side.currency);
        get().addMovement({ type: 'sale', amount: own?.amount ?? 0, reason: orderId });
        for (const side of tendered) {
          if (!side.currency) continue;
          get().addMovement({ type: 'sale', amount: side.amount, reason: orderId, currency: side.currency });
        }
        for (const side of change) {
          get().addMovement({
            type: 'change',
            amount: side.amount,
            reason: orderId,
            ...(side.currency ? { currency: side.currency } : {}),
          });
        }
      },
      recordCashRefund: (amount, orderId) => {
        get().addMovement({ type: 'refund', amount, reason: orderId });
      },
      expectedCash: () => {
        const s = get();
        if (s.openingFloat == null) return null;
        const { queue } = useCashMovementQueueStore.getState();
        const delta = s.movements.reduce((sum, m) => {
          if (!stillCounts(m, queue)) return sum;
          // Cash in another currency is kept apart from the drawer's own.
          if (m.currency) return sum;
          if (m.type === 'paid_in' || m.type === 'sale' || m.type === 'swap_in') return sum + m.amount;
          if (
            m.type === 'paid_out' ||
            m.type === 'drop' ||
            m.type === 'refund' ||
            m.type === 'swap_out' ||
            m.type === 'change'
          ) {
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

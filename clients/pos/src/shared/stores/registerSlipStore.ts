import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { posBusinessStorage } from '../services/storage/posTenantStorage';

/** A first print of a slip, waiting to be written to the History. */
export interface QueuedSlipPrint {
  clientEntryId: string;
  businessId: string;
  branchId: number;
  printedAt: string;
  /** The PIN sign-in the slip was printed under, so a print sent later still names who printed it. */
  operatorToken: string | null;
}

interface RegisterSlipState {
  /** Location names by id, as the server last gave them, so a slip names its location offline. */
  places: Record<string, string>;
  /** Entries whose slip was printed on this till, newest last. A reprint is not written again. */
  printed: string[];
  prints: QueuedSlipPrint[];
}

interface RegisterSlipActions {
  keepPlace: (locationId: number, name: string) => void;
  /** Notes a print. Returns false for a reprint, which is not queued. */
  notePrint: (print: QueuedSlipPrint) => boolean;
  /** Takes a print off the queue once it is written, or will never be. */
  settle: (clientEntryId: string) => void;
}

/** Enough to cover every entry a till can still show on the Register. */
const KEEP_PRINTED = 500;

export const useRegisterSlipStore = create<RegisterSlipState & RegisterSlipActions>()(
  persist(
    (set, get) => ({
      places: {},
      printed: [],
      prints: [],
      keepPlace: (locationId, name) => {
        const trimmed = name.trim();
        if (!trimmed || get().places[locationId] === trimmed) return;
        set((s) => ({ places: { ...s.places, [locationId]: trimmed } }));
      },
      notePrint: (print) => {
        if (get().printed.includes(print.clientEntryId)) return false;
        set((s) => ({
          printed: [...s.printed, print.clientEntryId].slice(-KEEP_PRINTED),
          prints: [...s.prints, print],
        }));
        return true;
      },
      settle: (clientEntryId) =>
        set((s) => ({ prints: s.prints.filter((p) => p.clientEntryId !== clientEntryId) })),
    }),
    {
      name: 'pos-register-slips',
      storage: posBusinessStorage,
      skipHydration: true,
      partialize: ({ places, printed, prints }) => ({ places, printed, prints }),
    }
  )
);

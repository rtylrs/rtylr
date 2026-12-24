import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { createOneKitClient } from '@voxire/api';
import { SupplierServiceClient } from '@voxire/voxie/pos/supplier/v1/client';
import { operatorTokenHeader } from '../services/api/operatorToken';
import { posBusinessStorage } from '../services/storage/posTenantStorage';

/** A supplier, as the Register offers it to pick. */
export interface RegisterSupplier {
  id: string;
  name: string;
  /** Tells two suppliers with similar names apart; empty when none is known. */
  phone: string;
}

interface RegisterSupplierState {
  /** The business's active suppliers by name, as the server last gave them. */
  suppliers: RegisterSupplier[];
}

interface RegisterSupplierActions {
  /** Reads every active supplier. Offline, the last ones stay. */
  refresh: (locationId: number) => Promise<void>;
}

/** The most the server returns in one page. */
const PAGE_SIZE = 100;
/** Enough for any one business; a list that never ends stops here instead. */
const MAX_PAGES = 50;

const supplierClient = createOneKitClient(SupplierServiceClient, 'pos');

function folded(text: string): string {
  return text.trim().replace(/\s+/g, ' ').toLocaleLowerCase();
}

/** Text a cashier types for a phone number: digits with spaces or the usual punctuation. */
const PHONE_LIKE = /^[\d\s+()./-]+$/;

/** The digits of typed text that reads as a phone number, so `03 111 222` and `03111222` agree; empty otherwise. */
function phoneDigits(text: string): string {
  const trimmed = text.trim();
  return PHONE_LIKE.test(trimmed) ? trimmed.replace(/\D/g, '') : '';
}

/** Suppliers whose name or phone holds the typed text, letter case and spacing ignored. A typed
 *  phone matches whatever spaces or punctuation the stored number has. */
export function matchSuppliers(suppliers: RegisterSupplier[], query: string): RegisterSupplier[] {
  const wanted = folded(query);
  if (!wanted) return suppliers;
  const digits = phoneDigits(query);
  return suppliers.filter(
    (supplier) =>
      folded(supplier.name).includes(wanted) ||
      folded(supplier.phone).includes(wanted) ||
      (digits !== '' && supplier.phone.replace(/\D/g, '').includes(digits))
  );
}

/** The supplier with exactly this name, letter case and spacing ignored, if there is one. */
export function supplierNamed(suppliers: RegisterSupplier[], name: string): RegisterSupplier | null {
  const wanted = folded(name);
  return wanted ? (suppliers.find((supplier) => folded(supplier.name) === wanted) ?? null) : null;
}

/** The supplier whose phone is exactly this number, spaces and punctuation ignored, if there is one. */
export function supplierWithPhone(suppliers: RegisterSupplier[], text: string): RegisterSupplier | null {
  const digits = phoneDigits(text);
  if (!digits) return null;
  return suppliers.find((supplier) => supplier.phone.replace(/\D/g, '') === digits) ?? null;
}

export const useRegisterSupplierStore = create<RegisterSupplierState & RegisterSupplierActions>()(
  persist(
    (set) => ({
      suppliers: [],
      refresh: async (locationId) => {
        const headers = operatorTokenHeader();
        const suppliers: RegisterSupplier[] = [];
        for (let page = 1, more = true; more && page <= MAX_PAGES; page += 1) {
          const response = await supplierClient.listRegisterSuppliers(
            { locationId: String(locationId), page, pageSize: PAGE_SIZE },
            { headers }
          );
          const rows = response.suppliers ?? [];
          for (const { id, name, phone } of rows) {
            if (id && name) suppliers.push({ id, name, phone: phone ?? '' });
          }
          more = response.hasMore === true && rows.length > 0;
        }
        set({ suppliers });
      },
    }),
    {
      name: 'pos-register-suppliers',
      storage: posBusinessStorage,
      skipHydration: true,
      partialize: (state) => ({ suppliers: state.suppliers }),
    }
  )
);

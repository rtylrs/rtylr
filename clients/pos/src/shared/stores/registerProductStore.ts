import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { createOneKitClient } from '@voxire/api';
import { ProductServiceClient } from '@voxire/voxie/pos/product/v1/client';
import { operatorTokenHeader } from '../services/api/operatorToken';
import { posBusinessStorage } from '../services/storage/posTenantStorage';

/** A product, as the Register offers it for what arrived with a supplier. */
export interface RegisterProduct {
  id: string;
  name: string;
  /** Tells two products with similar names apart; empty when it has none. */
  sku: string;
  /** How the product is counted, such as pcs, kg or l; empty when unknown. */
  unit: string;
}

interface RegisterProductState {
  /** The business's active products, supplies first, as the server last gave them. */
  products: RegisterProduct[];
}

interface RegisterProductActions {
  /** Reads every active product. Offline, the last ones stay. */
  refresh: (locationId: number) => Promise<void>;
}

/** The most the server returns in one page. */
const PAGE_SIZE = 100;
/** Enough for any one business; a list that never ends stops here instead. */
const MAX_PAGES = 50;

const productClient = createOneKitClient(ProductServiceClient, 'pos');

function folded(text: string): string {
  return text.trim().replace(/\s+/g, ' ').toLocaleLowerCase();
}

/** Products whose name or SKU holds the typed text, letter case and spacing ignored. */
export function matchProducts(products: RegisterProduct[], query: string): RegisterProduct[] {
  const wanted = folded(query);
  if (!wanted) return [];
  return products.filter(
    (product) => folded(product.name).includes(wanted) || folded(product.sku).includes(wanted)
  );
}

export const useRegisterProductStore = create<RegisterProductState & RegisterProductActions>()(
  persist(
    (set) => ({
      products: [],
      refresh: async (locationId) => {
        const headers = operatorTokenHeader();
        const products: RegisterProduct[] = [];
        for (let page = 1, more = true; more && page <= MAX_PAGES; page += 1) {
          const response = await productClient.listRegisterProducts(
            { locationId: String(locationId), page, pageSize: PAGE_SIZE },
            { headers }
          );
          const rows = response.products ?? [];
          for (const { id, name, sku, unit } of rows) {
            if (id && name) products.push({ id, name, sku: sku ?? '', unit: unit ?? '' });
          }
          more = response.hasMore === true && rows.length > 0;
        }
        set({ products });
      },
    }),
    {
      name: 'pos-register-products',
      storage: posBusinessStorage,
      skipHydration: true,
      partialize: (state) => ({ products: state.products }),
    }
  )
);

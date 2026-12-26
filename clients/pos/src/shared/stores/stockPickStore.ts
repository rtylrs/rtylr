import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { createOneKitClient, resolveTenantBusinessId } from '@voxire/api';
import { ProductServiceClient } from '@voxire/voxie/pos/product/v1/client';
import { UserServiceClient } from '@voxire/voxie/pos/user/v1/client';
import { operatorTokenHeader } from '../services/api/operatorToken';
import { posBusinessStorage } from '../services/storage/posTenantStorage';

/** A product or menu item that takes something out of stock. */
export interface StockProduct {
  id: string;
  name: string;
  sku: string;
  unit: string;
}

/** Someone who works at the till's location. */
export interface StockStaff {
  userId: string;
  name: string;
}

interface StockPickState {
  /** The location the lists were read for. */
  locationId: number | null;
  products: StockProduct[];
  staff: StockStaff[];
  /** The lists are being read. */
  loading: boolean;
  /** The last read did not finish. What was kept before stays. */
  failed: boolean;
}

interface StockPickActions {
  /** Reads both lists, so an entry made offline later can still pick from them. */
  refresh: (locationId: number) => Promise<void>;
}

const productClient = createOneKitClient(ProductServiceClient, 'pos');
const userClient = createOneKitClient(UserServiceClient, 'pos');

/** The most the server returns in one page. */
const PRODUCT_PAGE = 100;
const STAFF_PAGE = 200;
/** Kept on the till for offline use. Online, the search reads the server and reaches every product. */
const MOST_KEPT = 1000;

/** The products whose name or SKU has the words, supplies first, as the server orders them. */
export async function findStockProducts(
  locationId: number,
  query: string,
  page = 1
): Promise<{ products: StockProduct[]; hasMore: boolean }> {
  const answer = await productClient.listRegisterProducts(
    { locationId: String(locationId), query, takesStock: true, page, pageSize: PRODUCT_PAGE },
    { headers: operatorTokenHeader() }
  );
  const products = (answer.products ?? []).flatMap(({ id, name, sku, unit }) =>
    id && name ? [{ id, name, sku: sku ?? '', unit: unit ?? '' }] : []
  );
  return { products, hasMore: answer.hasMore === true && products.length > 0 };
}

async function allProducts(locationId: number): Promise<StockProduct[]> {
  const all: StockProduct[] = [];
  for (let page = 1, more = true; more && all.length < MOST_KEPT; page += 1) {
    const found = await findStockProducts(locationId, '', page);
    all.push(...found.products);
    more = found.hasMore;
  }
  return all;
}

async function allStaff(locationId: number): Promise<StockStaff[]> {
  const all: StockStaff[] = [];
  for (let page = 1, more = true; more; page += 1) {
    const answer = await userClient.listRegisterStaff(
      { locationId: String(locationId), page, pageSize: STAFF_PAGE },
      { headers: operatorTokenHeader() }
    );
    const rows = answer.staff ?? [];
    for (const { userId, name } of rows) if (userId && name) all.push({ userId, name });
    more = answer.hasMore === true && rows.length > 0;
  }
  return all;
}

export const useStockPickStore = create<StockPickState & StockPickActions>()(
  persist(
    (set) => ({
      locationId: null,
      products: [],
      staff: [],
      loading: false,
      failed: false,
      refresh: async (locationId) => {
        const businessId = resolveTenantBusinessId();
        // Another location's staff and products are never offered while this one's are on their way.
        set((s) => ({
          ...(s.locationId === locationId ? {} : { locationId, products: [], staff: [] }),
          loading: true,
          failed: false,
        }));
        const keep = (change: Partial<StockPickState>): void => {
          if (resolveTenantBusinessId() !== businessId) return;
          set((s) => (s.locationId === locationId ? change : s));
        };
        const read = await Promise.allSettled([
          allProducts(locationId).then((products) => keep({ products })),
          allStaff(locationId).then((staff) => keep({ staff })),
        ]);
        keep({ loading: false, failed: read.some((list) => list.status === 'rejected') });
      },
    }),
    {
      name: 'pos-stock-pick',
      storage: posBusinessStorage,
      skipHydration: true,
      partialize: ({ locationId, products, staff }) => ({ locationId, products, staff }),
    }
  )
);

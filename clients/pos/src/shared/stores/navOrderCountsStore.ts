import { create } from 'zustand';
import { createOneKitClient } from '@voxire/api';
import { OrderServiceClient } from '@voxire/voxie/pos/orders/v1/client';
import {
  NAV_COUNTED_STATUSES,
  computeNavOrderCounts,
  type NavCountedStatus,
  type NavOrderCounts,
} from '../utils/navOrderCounts';

const orderClient = createOneKitClient(OrderServiceClient, 'pos');

/** A refresh asked for within this window of the last one reuses its result. */
export const NAV_COUNTS_FRESH_MS = 5_000;

// Only the list total is read, so each request asks for a single row. The
// server caches every status page until an order mutation invalidates it.
async function countStatus(status: NavCountedStatus): Promise<number> {
  const page = await orderClient.listOrders({
    status,
    dateFrom: '',
    dateTo: '',
    search: '',
    page: 1,
    pageSize: 1,
  });
  return page.total ?? 0;
}

async function fetchNavOrderCounts(): Promise<NavOrderCounts> {
  const [pending, confirmed, preparing, ready] = await Promise.all(
    NAV_COUNTED_STATUSES.map(countStatus),
  );
  return computeNavOrderCounts({ pending, confirmed, preparing, ready });
}

interface NavOrderCountsState {
  businessId: number | null;
  counts: NavOrderCounts | null;
  fetchedAt: number;
  refresh: (businessId: number, options?: { force?: boolean }) => Promise<void>;
}

let inFlight: { businessId: number; promise: Promise<void> } | null = null;
let rerunAfterFlight = false;

export const useNavOrderCountsStore = create<NavOrderCountsState>((set, get) => ({
  businessId: null,
  counts: null,
  fetchedAt: 0,
  refresh: (businessId, options) => {
    if (get().businessId !== businessId) {
      set({ businessId, counts: null, fetchedAt: 0 });
    }
    if (inFlight?.businessId === businessId) {
      // An event that lands mid-request may not be in that response.
      if (options?.force) rerunAfterFlight = true;
      return inFlight.promise;
    }
    if (!options?.force && Date.now() - get().fetchedAt < NAV_COUNTS_FRESH_MS) {
      return Promise.resolve();
    }

    const flight = { businessId, promise: Promise.resolve() };
    flight.promise = (async () => {
      try {
        const counts = await fetchNavOrderCounts();
        if (get().businessId === businessId) set({ counts, fetchedAt: Date.now() });
      } catch {
        // Unknown is not zero: hide the badges rather than show stale numbers.
        if (get().businessId === businessId) set({ counts: null, fetchedAt: Date.now() });
      } finally {
        if (inFlight === flight) inFlight = null;
        if (rerunAfterFlight && get().businessId === businessId) {
          rerunAfterFlight = false;
          void get().refresh(businessId, { force: true });
        }
      }
    })();
    inFlight = flight;
    return flight.promise;
  },
}));

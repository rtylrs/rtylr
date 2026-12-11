import { createOneKitClient } from '@voxire/api';
import { PagerServiceClient } from '@voxire/voxie/pager/v1/client';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';

const pagerClient = createOneKitClient(PagerServiceClient, 'pos');

export const RENNILI_URL = 'https://rennili.rtylr.com';

/**
 * Counter orders the customer waits for at the counter: takeaway, and dine-in
 * without a table (self-service). Table, delivery and online orders are not
 * collected by someone standing at the till, so they get no QR.
 */
export function isCounterTicketOrder(orderType: string, tableId: number | null | undefined): boolean {
  if (orderType === 'takeaway') return true;
  return orderType === 'dine_in' && !tableId;
}

// One request per order. Answers that will not change (a URL, or the venue
// saying no) stay cached; a failed request is dropped so a later call retries.
const tickets = new Map<string, Promise<string | null>>();

const SETTLED_REFUSALS = new Set([403, 404, 409]);

function statusOf(error: unknown): number | undefined {
  if (error && typeof error === 'object' && 'statusCode' in error) {
    const status = (error as { statusCode?: unknown }).statusCode;
    if (typeof status === 'number') return status;
  }
  return undefined;
}

function isOnline(): boolean {
  if (typeof navigator !== 'undefined' && navigator.onLine === false) return false;
  return useOfflineQueueStore.getState().online;
}

/**
 * Opens (or returns) the Rennili ticket that follows a POS order and resolves
 * to the URL its QR opens. Resolves to null, without surfacing anything, when
 * the venue has counter order QRs off (409 counter_orders_off), the cashier
 * lacks the order permission (403), the terminal is offline, or the request
 * fails.
 */
export function openCounterTicket(orderId: string | number): Promise<string | null> {
  const key = String(orderId);
  const cached = tickets.get(key);
  if (cached) return cached;
  if (!isOnline()) return Promise.resolve(null);

  const request = pagerClient.openOrderTicket({ orderId: key }).then(
    (res) => {
      const token = res.publicToken?.trim();
      if (!token) {
        tickets.delete(key);
        return null;
      }
      return `${RENNILI_URL}/t/${encodeURIComponent(token)}`;
    },
    (error: unknown) => {
      const status = statusOf(error);
      if (status === undefined || !SETTLED_REFUSALS.has(status)) tickets.delete(key);
      return null;
    },
  );
  tickets.set(key, request);
  return request;
}

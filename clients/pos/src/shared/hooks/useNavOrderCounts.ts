import { useCallback, useEffect, useState } from 'react';
import { parsePositiveInteger } from '../../features/kds/useKDSOrders';
import { useKdsStream } from '../../features/kds/useKdsStream';
import { posRealtime } from '../services/api/realtime';
import { useNavOrderCountsStore } from '../stores/navOrderCountsStore';
import { useOfflineQueueStore } from '../stores/offlineQueueStore';
import { useUserStore } from '../stores/userStore';
import type { NavOrderCounts } from '../utils/navOrderCounts';

/** Poll interval while the realtime socket is down. */
export const NAV_COUNTS_POLL_MS = 30_000;
/**
 * Slow poll while the socket is up: a few order transitions (Paddle payment
 * webhooks, splits, item voids) still publish no event.
 */
export const NAV_COUNTS_SAFETY_POLL_MS = 120_000;

/**
 * New and live order counts for the sidebar's Orders and KDS buttons. One
 * shared store backs every caller, so remounting the sidebar on navigation
 * does not refetch inside the freshness window.
 */
export function useNavOrderCounts(enabled = true): NavOrderCounts | null {
  const businessId = parsePositiveInteger(useUserStore((s) => s.businessId));
  const online = useOfflineQueueStore((s) => s.online);
  const active = enabled && online && businessId !== undefined;
  const counts = useNavOrderCountsStore((s) =>
    businessId !== undefined && s.businessId === businessId ? s.counts : null,
  );
  const refresh = useNavOrderCountsStore((s) => s.refresh);
  const [realtimeConnected, setRealtimeConnected] = useState(false);

  useEffect(() => {
    if (!active) return undefined;
    return posRealtime.subscribeStatus((status) => setRealtimeConnected(status === 'connected'));
  }, [active]);

  useEffect(() => {
    if (!active || businessId === undefined) return undefined;
    void refresh(businessId);
    const interval = realtimeConnected ? NAV_COUNTS_SAFETY_POLL_MS : NAV_COUNTS_POLL_MS;
    const timer = setInterval(() => void refresh(businessId, { force: true }), interval);
    return () => clearInterval(timer);
  }, [active, businessId, realtimeConnected, refresh]);

  const invalidate = useCallback(() => {
    if (businessId !== undefined) void refresh(businessId, { force: true });
  }, [businessId, refresh]);
  useKdsStream(active ? businessId : undefined, invalidate);

  // Offline, the last numbers are stale and no event can correct them.
  return active ? counts : null;
}

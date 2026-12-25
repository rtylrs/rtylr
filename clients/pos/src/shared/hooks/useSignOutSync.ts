import { useEffect } from 'react';
import { sendSignOuts } from '../services/auth/signOutQueue';
import { useEmployeeSessionStore } from '../stores/employeeSessionStore';
import { useOfflineQueueStore } from '../stores/offlineQueueStore';

/**
 * Sends the PIN sign-outs that wait: at each sign-out and sign-in, and when the
 * till comes online. It belongs in the part of the app that stays mounted on the
 * PIN screen, so the last sign-out of the day does not wait for the next morning.
 */
export function useSignOutSync(hydratedBusinessId: string | null): void {
  const online = useOfflineQueueStore((s) => s.online);
  const operatorToken = useEmployeeSessionStore((s) => s.employee?.operatorToken ?? null);

  useEffect(() => {
    if (online && hydratedBusinessId) void sendSignOuts();
  }, [online, hydratedBusinessId, operatorToken]);
}

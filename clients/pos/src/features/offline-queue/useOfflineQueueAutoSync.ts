import { useEffect, useState } from 'react';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import {
  getHydratedBusinessId,
  onHydratedBusinessChange,
} from '../../shared/services/storage/tenantHydration';
import { getActiveDrainBusinessId } from './queueBusinessGuard';
import { startResending } from './resendTimer';
import { syncPendingReceiptPhotos } from '../register/receipt/receiptPhotoQueue';
import { syncPendingSlipPrints } from '../register/slip/slipPrintQueue';
import { syncPendingStockDiscards } from '../register/stock-use/stockDiscardSync';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';

export function useOfflineQueueAutoSync(): void {
  const online = useOfflineQueueStore((s) => s.online);
  const operatorToken = useEmployeeSessionStore((s) => s.employee?.operatorToken ?? null);
  const [hydratedBusinessId, setHydratedBusinessId] = useState<string | null>(() =>
    getHydratedBusinessId()
  );

  useEffect(() => {
    setHydratedBusinessId(getHydratedBusinessId());
    return onHydratedBusinessChange(setHydratedBusinessId);
  }, []);

  useEffect(() => {
    if (!online || !hydratedBusinessId) return;

    const resending = startResending();
    window.addEventListener('rtylr-offline-queue-reconnected', resending.sendNow);
    return () => {
      window.removeEventListener('rtylr-offline-queue-reconnected', resending.sendNow);
      resending.stop();
    };
  }, [online, hydratedBusinessId]);

  // A receipt photo refused for an expired or wrong sign-in waits for the next
  // one: each new PIN sign-in sends photos again, and any slip prints and
  // discards waiting.
  useEffect(() => {
    if (!online || !hydratedBusinessId || !operatorToken) return;
    if (!getActiveDrainBusinessId()) return;
    void syncPendingReceiptPhotos();
    void syncPendingSlipPrints().catch(() => undefined);
    void syncPendingStockDiscards().catch(() => undefined);
  }, [online, hydratedBusinessId, operatorToken]);
}

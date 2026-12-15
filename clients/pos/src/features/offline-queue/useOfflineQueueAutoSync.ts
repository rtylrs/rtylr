import { useEffect, useState } from 'react';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import {
  getHydratedBusinessId,
  onHydratedBusinessChange,
} from '../../shared/services/storage/tenantHydration';
import { syncPendingOfflineOrders } from './offlineQueueSync';
import { syncPendingSessionCloses } from '../close-session/sessionCloseQueueSync';
import { syncPendingCashMovements } from '../cash-drop/cashMovementQueueSync';
import { getActiveDrainBusinessId } from './queueBusinessGuard';
import { syncPendingReceiptPhotos } from '../register/receipt/receiptPhotoQueue';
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

    const drainIfReady = (): void => {
      if (!getActiveDrainBusinessId()) return;
      void syncPendingOfflineOrders();
      void syncPendingSessionCloses();
      void syncPendingCashMovements();
      void syncPendingReceiptPhotos();
    };

    drainIfReady();

    window.addEventListener('rtylr-offline-queue-reconnected', drainIfReady);
    return () => {
      window.removeEventListener('rtylr-offline-queue-reconnected', drainIfReady);
    };
  }, [online, hydratedBusinessId]);

  // A receipt photo refused for an expired or wrong sign-in waits for the next
  // one: each new PIN sign-in sends the waiting photos again.
  useEffect(() => {
    if (!online || !hydratedBusinessId || !operatorToken) return;
    if (!getActiveDrainBusinessId()) return;
    void syncPendingReceiptPhotos();
  }, [online, hydratedBusinessId, operatorToken]);
}

import {
  cashReservationKeys,
  storedCashReservation,
  useCashMovementQueueStore,
  type QueuedCashMovement,
} from '../../shared/stores/cashMovementQueueStore';
import { ownsSendTurn } from '../offline-queue/tabTurn';

// Bind an outcome to the exact original row without duplicating its operator token.
// On restart an interrupted first post is held as failed for explicit review.
async function fingerprint(claim: QueuedCashMovement) {
  const text = JSON.stringify({ ...claim, status: 'syncing' });
  const bytes = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return btoa(String.fromCharCode(...new Uint8Array(bytes)));
}

function settled(row: string, claim: QueuedCashMovement, pending: boolean) {
  const stored = localStorage.getItem(row);
  return pending
    ? stored === JSON.stringify({ ...claim, staged: undefined, status: 'pending' })
    : stored === null;
}

/** Capture the original tenant keys before any wait. Never write a late result into another queue. */
export function captureCashReservation(claim: QueuedCashMovement) {
  const keys = cashReservationKeys(claim);
  return async (pending: boolean) => {
    if (!keys) return false;
    const store = useCashMovementQueueStore.getState();
    let matched = false;
    try {
      if (ownsSendTurn() && storedCashReservation(claim)) {
        matched = store.finishReservation(claim, pending);
        if (matched && settled(keys.row, claim, pending)) return true;
      }
      const proof = await fingerprint(claim);
      const stored = localStorage.getItem(keys.row);
      if (stored === JSON.stringify(claim) || stored === JSON.stringify({ ...claim, status: 'failed' })) {
        localStorage.setItem(keys.outcome, (pending ? 'pending:' : 'retired:') + proof);
      }
    } catch {
      // Without a verified outcome the staged row requires explicit review.
      console.warn('Could not persist the original cash entry outcome');
    }
    return matched;
  };
}

export async function recoverCashReservations() {
  const store = useCashMovementQueueStore.getState();
  for (const claim of store.latest()) {
    if (!claim.staged || claim.status !== 'failed' || !ownsSendTurn()) continue;
    const keys = cashReservationKeys(claim);
    if (!keys) continue;
    try {
      const marker = localStorage.getItem(keys.outcome);
      if (!marker) continue;
      const proof = await fingerprint(claim);
      const pending = marker === 'pending:' + proof;
      if (!pending && marker !== 'retired:' + proof) continue;
      if (!ownsSendTurn() || !storedCashReservation(claim) || marker !== localStorage.getItem(keys.outcome)) continue;
      if (store.finishReservation(claim, pending) && settled(keys.row, claim, pending)) {
        localStorage.removeItem(keys.outcome);
      }
    } catch {
      console.warn('Could not verify the original cash entry outcome');
    }
  }
}

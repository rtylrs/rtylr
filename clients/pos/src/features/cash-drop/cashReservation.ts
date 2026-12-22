import {
  cashReservationKeys,
  storedCashReservation,
  useCashMovementQueueStore,
  type QueuedCashMovement,
} from '../../shared/stores/cashMovementQueueStore';
import { submitInCloseTurn } from '../offline-queue/sendQueues';
import { isRetryableTransportError } from '../../shared/utils/errorClassify';
import { ownsSendTurn } from '../offline-queue/tabTurn';

// Bind an outcome to the exact original row without duplicating its operator token.
// On restart an interrupted first post is held as failed for explicit review.
async function fingerprint(claim: QueuedCashMovement) {
  const text = JSON.stringify({ ...claim, status: 'syncing' });
  const bytes = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return btoa(String.fromCharCode(...new Uint8Array(bytes)));
}

type Outcome = 'pending' | 'failed' | 'retired';

function settled(row: string, claim: QueuedCashMovement, outcome: Outcome) {
  const stored = localStorage.getItem(row);
  return outcome === 'retired' ? stored === null : stored === JSON.stringify({ ...claim, status: outcome });
}

export function canDispatchCash(entry: QueuedCashMovement) {
  if (!entry.staged) return true;
  const keys = cashReservationKeys(entry);
  try {
    return keys && entry.status === 'pending' && entry.retries === 1 &&
      localStorage.getItem(keys.outcome) === null && storedCashReservation(entry);
  } catch {
    return false;
  }
}

/** Capture the original tenant keys before any wait. Never write a late result into another queue. */
export function captureCashReservation(claim: QueuedCashMovement) {
  const keys = cashReservationKeys(claim);
  return async (pending: boolean) => {
    if (!keys) return false;
    const store = useCashMovementQueueStore.getState();
    const next = pending ? 'pending' : 'retired';
    let matched = false;
    try {
      if (ownsSendTurn() && storedCashReservation(claim)) {
        matched = store.finishReservation(claim, next);
        if (matched && settled(keys.row, claim, next)) return true;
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
    if (!claim.staged || claim.retries !== 1 || !ownsSendTurn()) continue;
    const keys = cashReservationKeys(claim);
    if (!keys) continue;
    try {
      const marker = localStorage.getItem(keys.outcome);
      if (!marker) continue;
      const proof = await fingerprint(claim);
      const next = (['pending', 'failed', 'retired'] as const).find(value => marker === value + ':' + proof);
      if (!next) continue;
      if (!ownsSendTurn() || !storedCashReservation(claim) || marker !== localStorage.getItem(keys.outcome)) continue;
      if (store.finishReservation(claim, next) && settled(keys.row, claim, next)) {
        localStorage.removeItem(keys.outcome);
      }
    } catch {
      console.warn('Could not verify the original cash entry outcome');
    }
  }
}

// A late answer can settle only the first attempt. A retry owns its own outcome.
export function observeLateCashResult(claim: QueuedCashMovement) {
  const keys = cashReservationKeys(claim);
  return (request: Promise<void>) => {
    if (!keys) return;
    const settle = (next: 'failed' | 'retired') => submitInCloseTurn(async () => {
      const proof = await fingerprint(claim);
      const row = localStorage.getItem(keys.row);
      const marker = localStorage.getItem(keys.outcome);
      const pending = marker === null && row === JSON.stringify({ ...claim, status: 'pending' });
      const deferred = marker === 'pending:' + proof &&
        (row === JSON.stringify(claim) || row === JSON.stringify({ ...claim, status: 'failed' }));
      if (!pending && !deferred) return;
      if (ownsSendTurn() && cashReservationKeys(claim)?.row === keys.row) {
        const store = useCashMovementQueueStore.getState();
        const current = store.latest().find(entry => entry.id === claim.id);
        if (!current || JSON.stringify(current) !== row || !storedCashReservation(current)) return;
        if (store.finishReservation(current, next) && settled(keys.row, current, next)) {
          if (deferred) localStorage.removeItem(keys.outcome);
          return;
        }
      }
      localStorage.setItem(keys.outcome, next + ':' + proof);
    });
    void request.then(
      () => settle('retired'),
      error => isRetryableTransportError(error) ? undefined : settle('failed'),
    ).catch(() => console.warn('Could not persist a late cash entry result'));
  };
}

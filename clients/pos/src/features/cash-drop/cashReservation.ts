import {
  cashReservationStorage,
  storedCashReservation,
  useCashMovementQueueStore,
  type QueuedCashMovement,
} from '../../shared/stores/cashMovementQueueStore';
import { getOneKitErrorMessage } from '@voxire/api';
import { submitInCloseTurn } from '../offline-queue/sendQueues';
import { isRetryableTransportError, isSignedOutError, refusalCode } from '../../shared/utils/errorClassify';
import { ownsSendTurn } from '../offline-queue/tabTurn';

// Bind an outcome to the exact original row without duplicating its operator token.
// On restart an interrupted first post is held as failed for explicit review.
async function fingerprint(claim: QueuedCashMovement) {
  const text = JSON.stringify({ ...claim, status: 'syncing' });
  const bytes = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return btoa(String.fromCharCode(...new Uint8Array(bytes)));
}

type Outcome = 'pending' | 'failed' | 'retired';

function settled(stored: string | null, claim: QueuedCashMovement, outcome: Outcome) {
  return outcome === 'retired' ? stored === null : stored === JSON.stringify({ ...claim, status: outcome });
}

export function canDispatchCash(entry: QueuedCashMovement) {
  if (!entry.staged) return true;
  const storage = cashReservationStorage(entry);
  try {
    return storage && entry.status === 'pending' && entry.retries === 1 &&
      storage.readOutcome() === null && storedCashReservation(entry);
  } catch {
    return false;
  }
}

/** The active tenant must still match when a result arrives. */
export function captureCashReservation(claim: QueuedCashMovement) {
  return async (pending: boolean) => {
    const storage = cashReservationStorage(claim);
    if (!storage) return false;
    const store = useCashMovementQueueStore.getState();
    const next = pending ? 'pending' : 'retired';
    let matched = false;
    try {
      if (ownsSendTurn() && storedCashReservation(claim)) {
        matched = store.finishReservation(claim, next);
        if (matched && settled(storage.readRow(), claim, next)) return true;
      }
      const proof = await fingerprint(claim);
      const stored = storage.readRow();
      if (stored === JSON.stringify(claim) || stored === JSON.stringify({ ...claim, status: 'failed' })) {
        storage.writeOutcome(next + ':' + proof);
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
    const storage = cashReservationStorage(claim);
    if (!storage) continue;
    try {
      const marker = storage.readOutcome();
      if (!marker) continue;
      const proof = await fingerprint(claim);
      const next = (['pending', 'failed', 'retired'] as const).find(value => marker === value + ':' + proof);
      if (!next) continue;
      if (!ownsSendTurn() || !storedCashReservation(claim) || marker !== storage.readOutcome()) continue;
      if (store.finishReservation(claim, next) && settled(storage.readRow(), claim, next)) {
        storage.removeOutcome();
      }
    } catch {
      console.warn('Could not verify the original cash entry outcome');
    }
  }
}

/**
 * Lets go of a first undo the server refused. The server answers a repeat of an
 * undo it has, so a refusal means it has none: nothing is in doubt, and the row
 * must not hold the close. It stays as an ordinary failed one.
 */
export function releaseRefusedUndo(claim: QueuedCashMovement, error: unknown) {
  if (claim.action !== 'void' || isRetryableTransportError(error) || isSignedOutError(error)) return;
  const { retry, markFailed } = useCashMovementQueueStore.getState();
  retry(claim.id);
  markFailed(claim.id, getOneKitErrorMessage(error, 'Refused'), refusalCode(error));
}

// A live request stays on hold until it settles. Only a genuine transport failure
// can put the original claim back in the automatic queue.
export function observeLateCashResult(claim: QueuedCashMovement, request: Promise<void>) {
  const settle = (pending: boolean, refusal?: unknown) => submitInCloseTurn(async () => {
    const storage = cashReservationStorage(claim);
    if (!storage || !ownsSendTurn() || storage.readOutcome() !== null) return;
    const current = useCashMovementQueueStore.getState().latest().find(entry => entry.id === claim.id);
    if (!current || (current.status !== 'failed' && current.status !== 'syncing') ||
        JSON.stringify(current) !== JSON.stringify({ ...claim, status: current.status }) ||
        !storedCashReservation(current)) return;
    if (refusal) return releaseRefusedUndo(current, refusal);
    await captureCashReservation(current)(pending);
  });
  void request.then(
    () => settle(false),
    error => isRetryableTransportError(error) ? settle(true) : settle(false, error),
  ).catch(() => console.warn('Could not persist a late cash entry result'));
}

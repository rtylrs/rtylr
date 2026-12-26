import type { CashMovement } from './cashDrawerStore';
import type { CashMovementPayload, QueuedCashMovement } from './cashMovementQueueStore';

/**
 * Where the undo of an entry stands: still on this till, taken by the server,
 * or not taken, so the entry counts as before.
 */
export type UndoState = 'waiting' | 'done' | 'refused';

type Queue = readonly Pick<QueuedCashMovement, 'action' | 'payload' | 'status' | 'staged' | 'dismissed'>[];

/**
 * Read from the queue instead of kept on the entry: an undo can be sent, or
 * refused, long after the cashier asked for it and from another tab.
 */
export function undoState(movement: Pick<CashMovement, 'undoKey'>, queue: Queue): UndoState | null {
  const { undoKey } = movement;
  if (!undoKey) return null;
  const row = queue.find((item) => item.action === 'void' && item.payload.client_entry_id === undoKey);
  if (!row) return 'done';
  // A first send that got no answer is failed and staged: the server may have it.
  if (row.dismissed) return null;
  return row.status === 'failed' && !row.staged ? 'refused' : 'waiting';
}

/**
 * Refusals of an undo that no later send can change, with what to tell the
 * cashier. A send of an undo the server already has is accepted instead, so
 * after one of these the server does not have it.
 */
export const UNDO_REFUSALS: Partial<Record<string, string>> = {
  register_entry_not_yours: 'register.undo.errors.notYours',
  register_closed: 'register.undo.errors.closed',
  register_entry_needs_manager: 'register.undo.errors.needsManager',
  register_entry_reviewed: 'register.undo.errors.reviewed',
};

/** Why the server refused this queued undo for good; undefined while another send could still change it. */
export function finalUndoRefusal(
  row: Pick<QueuedCashMovement, 'action' | 'status' | 'staged' | 'refusal'>
): string | undefined {
  if (row.action !== 'void' || row.status !== 'failed' || row.staged) return undefined;
  return UNDO_REFUSALS[row.refusal ?? ''];
}

/** The queue as the cashier sees it. */
export function withoutDismissed<T extends Pick<QueuedCashMovement, 'dismissed'>>(queue: readonly T[]): T[] {
  return queue.filter((row) => !row.dismissed);
}

/** Whether an entry's cash still counts. An undo counts at once, as entries do. */
export function stillCounts(movement: Pick<CashMovement, 'undoKey'>, queue: Queue): boolean {
  const state = undoState(movement, queue);
  return state === null || state === 'refused';
}

/** The queued entry with this till id, or the queued swap with this swap key. */
export function queuedOriginal<T extends Queue[number]>(
  target: CashMovementPayload['undoes'],
  queue: readonly T[]
): T | undefined {
  if (!target) return undefined;
  return queue.find(({ action, payload }) => {
    if (action === 'void') return false;
    return 'swap_key' in target
      ? action === 'swap' && payload.swap?.swap_key === target.swap_key
      : action !== 'swap' && payload.client_entry_id === target.client_entry_id;
  });
}

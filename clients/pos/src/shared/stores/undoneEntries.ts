import type { CashMovement } from './cashDrawerStore';
import type { CashMovementPayload, QueuedCashMovement } from './cashMovementQueueStore';

/**
 * Where the undo of an entry stands: still on this till, taken by the server,
 * or not taken, so the entry counts as before.
 */
export type UndoState = 'waiting' | 'done' | 'refused';

type Queue = readonly Pick<QueuedCashMovement, 'action' | 'payload' | 'status' | 'staged'>[];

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
  return row.status === 'failed' && !row.staged ? 'refused' : 'waiting';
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

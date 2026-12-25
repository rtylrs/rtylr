import type { CashMovement, UndoTarget } from '../../../shared/stores/cashDrawerStore';
import { useCashDrawerStore } from '../../../shared/stores/cashDrawerStore';
import {
  useCashMovementQueueStore,
  type CashMovementPayload,
  type CurrencySwapPayload,
} from '../../../shared/stores/cashMovementQueueStore';
import { choicePayload, type ReasonChoice } from '../../../shared/services/reasons/reasonChoice';
import { queuedOriginal, undoState } from '../../../shared/stores/undoneEntries';
import { isRetryableTransportError, refusalCode } from '../../../shared/utils/errorClassify';
import { TranslatableError } from '../../../shared/utils/translatableError';
import { submitCashMovement, type MovementTransport } from '../../cash-drop/submitCashMovement';

type Queue = ReturnType<typeof useCashMovementQueueStore.getState>['queue'];

/** What the server needs to find the entry; null for a sale, a refund or an older entry. */
export function undoTarget(movement: CashMovement): UndoTarget | null {
  if (movement.swap) return { swap_key: movement.swap.swapKey };
  return movement.entry?.clientEntryId ? { client_entry_id: movement.entry.clientEntryId } : null;
}

/**
 * Whether the till offers to undo this entry: the employee's own, still
 * counted, with no goods, and not itself waiting for somebody to send it
 * again. A swap is offered once, on what left the drawer. The server decides.
 */
export function canUndo(movement: CashMovement, employeeId: number | null, queue: Queue): boolean {
  const target = undoTarget(movement);
  if (!target || !employeeId || movement.type === 'swap_in' || movement.entry?.goods) return false;
  if ((movement.swap ?? movement.entry)?.employeeId !== employeeId) return false;
  return undoState(movement, queue) === null && queuedOriginal(target, queue)?.status !== 'failed';
}

const REFUSALS: Partial<Record<string, string>> = {
  register_entry_not_yours: 'register.undo.errors.notYours',
  register_closed: 'register.undo.errors.closed',
  register_entry_needs_manager: 'register.undo.errors.needsManager',
  register_entry_reviewed: 'register.undo.errors.reviewed',
};

/** The server's refusal in the cashier's language; anything else as it came. */
function readable(error: unknown): unknown {
  const key = REFUSALS[refusalCode(error) ?? ''];
  return key ? new TranslatableError(error instanceof Error ? error.message : '', key) : error;
}

interface UndoContext {
  origin?: string;
  branchId: number | null;
  terminalId?: number | null;
  employeeId: number | null;
  operatorToken?: string | null;
  activeSessionId?: number | null;
  resolveSessionId: () => Promise<number>;
}

interface UndoEntryParams extends MovementTransport {
  movement: CashMovement;
  /** The drawer's list, where the other side of a swap is. */
  movements: CashMovement[];
  drawerCurrency: string | null;
  choice: ReasonChoice;
  context: UndoContext;
}

/** Both sides of the swap, so an undo that waits on the till says what it undoes. */
function bothSides(params: UndoEntryParams): CurrencySwapPayload | undefined {
  const { movement, movements, drawerCurrency } = params;
  const swapKey = movement.swap?.swapKey;
  const side = (type: CashMovement['type']) =>
    movements.find((item) => item.type === type && item.swap?.swapKey === swapKey);
  const [out, into] = [side('swap_out'), side('swap_in')];
  if (!swapKey || !out || !into) return undefined;
  return {
    swap_key: swapKey,
    out_currency: out.currency ?? drawerCurrency ?? '',
    out_amount: out.amount,
    in_currency: into.currency ?? drawerCurrency ?? '',
    in_amount: into.amount,
  };
}

/**
 * Undoes the cashier's own entry. The entry is marked as soon as the undo is
 * kept on the till, so what the till shows never waits for an answer that was
 * lost; a refusal takes the mark away again.
 */
export async function undoEntry(params: UndoEntryParams): Promise<{ queued: boolean }> {
  const { movement, choice, context, syncMovement, enqueueMovement } = params;
  const target = undoTarget(movement);
  const { branchId, employeeId } = context;
  if (!target || !branchId || !employeeId) {
    throw new TranslatableError('Sign in before undoing an entry.', 'cashDrop.errors.notSignedIn');
  }
  const { markUndone } = useCashDrawerStore.getState();
  const undoKey = crypto.randomUUID();
  const occurredAt = new Date().toISOString();
  const swap = bothSides(params);
  const currency = movement.entry?.currency ?? movement.currency;
  const payloadFor = (sessionId: number): CashMovementPayload => ({
    branch_id: branchId,
    terminal_id: context.terminalId ?? null,
    session_id: sessionId,
    employee_id: employeeId,
    amount: movement.amount,
    ...(currency ? { currency } : {}),
    ...(swap ? { swap } : {}),
    ...choicePayload(choice),
    client_entry_id: undoKey,
    undoes: target,
    occurred_at: occurredAt,
    operator_token: context.operatorToken ?? null,
  });
  let answering = true;
  try {
    const queued = await submitCashMovement(
      context,
      'void',
      payloadFor,
      {
        syncMovement: async (...sent) => {
          try {
            await syncMovement(...sent);
          } catch (error) {
            // The row can outlive the refusal, and once it goes the undo would read as taken.
            // A refusal that comes too late is told by the row, which can still be sent again.
            if (answering && !isRetryableTransportError(error)) markUndone(target);
            throw error;
          }
        },
        enqueueMovement: (row) => {
          const kept = enqueueMovement(row);
          if (kept) markUndone(target, undoKey);
          return kept;
        },
      },
      () => undefined
    );
    return { queued };
  } catch (error) {
    // Never sent, or still on the till, where the queue says how it stands.
    if (undoState({ undoKey }, useCashMovementQueueStore.getState().queue) === 'done') markUndone(target);
    throw readable(error);
  } finally {
    answering = false;
  }
}

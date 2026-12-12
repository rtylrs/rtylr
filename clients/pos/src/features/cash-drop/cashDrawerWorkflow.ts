import { formatCurrency } from "../../shared/utils/format";
import { isRetryableTransportError } from "../../shared/utils/errorClassify";
import type {
  CashMovementPayload,
  QueuedCashMovement,
  QueuedCashMovementAction,
} from "../../shared/stores/cashMovementQueueStore";
import { NoOpenRegisterSessionError } from "../close-session/closeSessionWorkflow";
import { TranslatableError } from '../../shared/utils/translatableError';

export type CashDrawerAction = "drop" | "paid_out" | "paid_in" | "float";

interface CashDrawerActions {
  openDrawer: (amount: number) => void;
  cashDrop: (amount: number, reason?: string) => void;
  paidOut: (amount: number, reason: string) => void;
  paidIn: (amount: number, reason: string) => void;
}

interface RecordCashDrawerActionParams {
  action: CashDrawerAction;
  amountInput: string;
  reason: string;
  drawer: CashDrawerActions;
}

interface RecordCashDrawerActionResult {
  amount: number;
  message: string;
}

interface CashMovementContext {
  branchId: number | null;
  terminalId?: number | null;
  employeeId: number | null;
  /** The signed-in employee's PIN token, when the server issued one. */
  operatorToken?: string | null;
  /** Already-known active register session id so offline queues keep the exact session. */
  activeSessionId?: number | null;
  resolveSessionId: () => Promise<number>;
}

function positiveSessionId(value: number | null | undefined): number | null {
  if (typeof value !== "number" || !Number.isInteger(value) || value <= 0) {
    return null;
  }
  return value;
}

function requireMovementContext(context: CashMovementContext): {
  branchId: number;
  employeeId: number;
} {
  if (!context.branchId || !context.employeeId) {
    throw new TranslatableError(
      "Select a terminal and sign in before recording cash movements.",
      "cashDrop.errors.notSignedIn",
    );
  }
  return { branchId: context.branchId, employeeId: context.employeeId };
}

interface ProcessCashDrawerActionParams extends RecordCashDrawerActionParams {
  context: CashMovementContext;
  syncMovement: (
    action: QueuedCashMovementAction,
    payload: CashMovementPayload,
  ) => Promise<void>;
  enqueueMovement: (
    movement: Pick<QueuedCashMovement, "action" | "payload">,
  ) => QueuedCashMovement | void;
}

interface ProcessCashDrawerActionResult extends RecordCashDrawerActionResult {
  queued: boolean;
}

interface PreparedCashDrawerAction extends RecordCashDrawerActionResult {
  reason: string;
}

function prepareCashDrawerAction({
  action,
  amountInput,
  reason,
}: Omit<RecordCashDrawerActionParams, "drawer">): PreparedCashDrawerAction {
  const amount = Number(amountInput);
  if (!Number.isFinite(amount) || amount <= 0) {
    throw new TranslatableError("Enter a valid amount greater than zero.", "cashDrop.errors.invalidAmount");
  }

  const trimmedReason = reason.trim();
  if (action !== "float" && !trimmedReason) {
    throw new TranslatableError("Enter a reason for this cash movement.", "cashDrop.errors.reasonRequired");
  }

  let message: string;
  if (action === "float") {
    message = `Opening float set to ${formatCurrency(amount)}`;
  } else if (action === "drop") {
    message = "Cash drop recorded";
  } else if (action === "paid_out") {
    message = "Paid out";
  } else {
    message = "Paid in";
  }
  return { amount, reason: trimmedReason, message };
}

function applyCashDrawerAction(
  action: CashDrawerAction,
  amount: number,
  reason: string,
  drawer: CashDrawerActions,
): void {
  if (action === "float") {
    drawer.openDrawer(amount);
  } else if (action === "drop") {
    drawer.cashDrop(amount, reason);
  } else if (action === "paid_out") {
    drawer.paidOut(amount, reason);
  } else {
    drawer.paidIn(amount, reason);
  }
}

export function recordCashDrawerAction({
  action,
  amountInput,
  reason,
  drawer,
}: RecordCashDrawerActionParams): RecordCashDrawerActionResult {
  const prepared = prepareCashDrawerAction({ action, amountInput, reason });
  applyCashDrawerAction(action, prepared.amount, prepared.reason, drawer);
  return { amount: prepared.amount, message: prepared.message };
}

export async function processCashDrawerAction({
  action,
  amountInput,
  reason,
  drawer,
  context,
  syncMovement,
  enqueueMovement,
}: ProcessCashDrawerActionParams): Promise<ProcessCashDrawerActionResult> {
  if (action === "float") {
    const floatResult = recordCashDrawerAction({
      action,
      amountInput,
      reason,
      drawer,
    });
    return { ...floatResult, queued: false };
  }

  // Validate before syncing or mutating so a rejected movement never leaves an
  // unsynced entry in the local drawer.
  const { branchId, employeeId } = requireMovementContext(context);
  const prepared = prepareCashDrawerAction({ action, amountInput, reason });
  let queued = false;

  let resolvedSessionId: number | null = positiveSessionId(
    context.activeSessionId,
  );
  // One id and timestamp per entry: the online attempt and any queued retry
  // carry the same ones, so a request that landed before timing out is not
  // recorded a second time when the queue replays it.
  const clientEntryId = crypto.randomUUID();
  const occurredAt = new Date().toISOString();
  const buildPayload = (sessionId: number): CashMovementPayload => ({
    branch_id: branchId,
    terminal_id: context.terminalId ?? null,
    session_id: sessionId,
    employee_id: employeeId,
    amount: prepared.amount,
    reason: prepared.reason || null,
    client_entry_id: clientEntryId,
    occurred_at: occurredAt,
    operator_token: context.operatorToken ?? null,
  });
  try {
    resolvedSessionId = await context.resolveSessionId();
    await syncMovement(action, buildPayload(resolvedSessionId));
  } catch (error) {
    // A missing session is a permanent local condition, not an offline signal.
    if (
      error instanceof NoOpenRegisterSessionError ||
      !isRetryableTransportError(error)
    ) {
      throw error;
    }
    // Never enqueue a cash movement without its originating register session id:
    // re-resolving on replay could attach it to another shift or business.
    if (resolvedSessionId === null) {
      throw new NoOpenRegisterSessionError();
    }
    enqueueMovement({ action, payload: buildPayload(resolvedSessionId) });
    queued = true;
  }

  applyCashDrawerAction(action, prepared.amount, prepared.reason, drawer);
  return { amount: prepared.amount, message: prepared.message, queued };
}

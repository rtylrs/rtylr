import { formatCurrency } from "../../shared/utils/format";
import { submitCashMovement, type MovementTransport } from './submitCashMovement';
import type {
  CashMovementItem,
  CashMovementPayload,
} from "../../shared/stores/cashMovementQueueStore";
import type { RegisterEntryDetails } from "../../shared/stores/cashDrawerStore";
import { useEmployeeSessionStore } from "../../shared/stores/employeeSessionStore";
import { DrawerTradeError } from '../close-session/drawerTrade';
import { TranslatableError } from '../../shared/utils/translatableError';
import { typedDecimals } from '../../shared/utils/decimals';

export type CashDrawerAction = "drop" | "paid_out" | "paid_in" | "expense" | "float";

interface CashDrawerActions {
  openDrawer: (amount: number) => void;
  cashDrop: (amount: number, reason?: string, currency?: string, entry?: RegisterEntryDetails) => void;
  paidOut: (amount: number, reason: string, currency?: string, entry?: RegisterEntryDetails) => void;
  paidIn: (amount: number, reason: string, currency?: string, entry?: RegisterEntryDetails) => void;
}

/** The currency an entry is made in, picked by the cashier. */
export interface EntryCurrency {
  code: string;
  /** Decimals its amounts carry: 2 for USD and LBP, 3 for KWD. */
  minorUnits: number;
  /** The till's rate (how much of it one unit of the base buys); absent while none is known. */
  rate?: string;
  /** True for the base currency, whose rate is always 1. */
  isBase: boolean;
  /** True when it is the drawer's own currency, the one its expected cash is counted in. */
  isDrawerCurrency: boolean;
}

interface RecordCashDrawerActionParams {
  action: CashDrawerAction;
  amountInput: string;
  reason: string;
  drawer: CashDrawerActions;
  /** Set when the business takes more than one currency; absent means the location's own. */
  currency?: EntryCurrency | null;
  /** Cash in from the safe (a top-up) instead of from outside the business. */
  source?: "safe" | null;
  /** False where the type itself says why, as a drop to the safe does. Defaults to true. */
  requireReason?: boolean;
  /** What the cashier added to the reason. */
  note?: string;
  /** The paper receipt's reference, issuer and what it was for. */
  receipt?: Pick<CashMovementPayload, "reference_number" | "receipt_name" | "description">;
  /** The Finance category of an expense. */
  categoryId?: string | null;
  /** The supplier an expense paid: picked from the list (with its id) or typed as a new name. */
  supplier?: EntrySupplier | null;
  /** Set by a caller that keeps something under the entry's id (a receipt photo) before it is sent. */
  clientEntryId?: string;
  /** What arrived with a supplier payment, and the purchase order it confirms. */
  goods?: EntryGoods | null;
}

/** What arrived with an expense: item lines, and the purchase order they confirm when one was picked. */
export interface EntryGoods {
  purchaseOrderId: string | null;
  items: CashMovementItem[];
}

function goodsFields(
  goods: EntryGoods | null | undefined,
): Pick<CashMovementPayload, "purchase_order_id" | "items"> {
  if (!goods || goods.items.length === 0) return {};
  return {
    ...(goods.purchaseOrderId ? { purchase_order_id: goods.purchaseOrderId } : {}),
    items: goods.items.map((item) => ({ ...item })),
  };
}

/** A supplier as the cashier chose it; id is null for a name typed at the till. */
export interface EntrySupplier {
  id: string | null;
  name: string;
}

function supplierFields(
  supplier: EntrySupplier | null | undefined,
): Pick<CashMovementPayload, "supplier_id" | "supplier_name"> {
  const name = supplier?.name.trim();
  if (!supplier || !name) return {};
  // Both go: an id the server no longer knows falls back to the name.
  return supplier.id ? { supplier_id: supplier.id, supplier_name: name } : { supplier_name: name };
}

interface RecordCashDrawerActionResult {
  amount: number;
  message: string;
}

interface CashMovementContext {
  origin?: string;
  branchId: number | null;
  terminalId?: number | null;
  employeeId: number | null;
  /** The signed-in employee's PIN token, when the server issued one. */
  operatorToken?: string | null;
  /** Already-known active register session id so offline queues keep the exact session. */
  activeSessionId?: number | null;
  resolveSessionId: () => Promise<number>;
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

interface ProcessCashDrawerActionParams extends RecordCashDrawerActionParams, MovementTransport {
  context: CashMovementContext;
}

interface ProcessCashDrawerActionResult extends RecordCashDrawerActionResult {
  queued: boolean;
}

interface PreparedCashDrawerAction extends RecordCashDrawerActionResult {
  reason: string;
}

export { typedDecimals };

function prepareCashDrawerAction({
  action,
  amountInput,
  reason,
  currency,
  requireReason = true,
}: Omit<RecordCashDrawerActionParams, "drawer">): PreparedCashDrawerAction {
  const amount = Number(amountInput);
  if (!Number.isFinite(amount) || amount <= 0) {
    throw new TranslatableError("Enter a valid amount greater than zero.", "cashDrop.errors.invalidAmount");
  }
  // The server refuses more decimals than the currency takes; say so before
  // the entry is queued, since a queued entry would never sync.
  if (currency && typedDecimals(amountInput) > currency.minorUnits) {
    throw new TranslatableError(
      "This currency does not take that many decimals.",
      "cashDrop.errors.tooManyDecimals",
    );
  }

  const trimmedReason = reason.trim();
  if (action !== "float" && requireReason && !trimmedReason) {
    throw new TranslatableError("Enter a reason for this cash movement.", "cashDrop.errors.reasonRequired");
  }

  let message: string;
  if (action === "float") {
    message = `Opening float set to ${formatCurrency(amount)}`;
  } else if (action === "drop") {
    message = "Cash drop recorded";
  } else if (action === "paid_out") {
    message = "Paid out";
  } else if (action === "expense") {
    message = "Expense recorded";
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
  currency?: EntryCurrency | null,
  entry?: RegisterEntryDetails,
): void {
  // Cash in another currency is listed apart and never counted in the
  // drawer's own expected cash.
  const foreign = currency && !currency.isDrawerCurrency ? currency.code : undefined;
  const record = (
    move: (amount: number, reason: string, currency?: string, entry?: RegisterEntryDetails) => void,
  ) => {
    if (entry) move(amount, reason, foreign, entry);
    else if (foreign) move(amount, reason, foreign);
    else move(amount, reason);
  };
  if (action === "float") {
    throw new DrawerTradeError();
  } else if (action === "drop") {
    record(drawer.cashDrop);
  } else if (action === "paid_out" || action === "expense") {
    record(drawer.paidOut);
  } else {
    record(drawer.paidIn);
  }
}

/** What the entry's slip prints, from the payload the till sends. */
function slipDetails(
  action: Exclude<CashDrawerAction, "float">,
  payload: CashMovementPayload,
): RegisterEntryDetails {
  const kind: RegisterEntryDetails["kind"] =
    action === "expense"
      ? payload.supplier_name
        ? "supplier_payment"
        : "expense"
      : action === "paid_in"
        ? payload.source === "safe"
          ? "top_up"
          : "cash_in"
        : action;
  const cashier = useEmployeeSessionStore.getState().employee;
  const optional = (value: string | null | undefined) => value || undefined;
  return {
    clientEntryId: payload.client_entry_id ?? "",
    kind,
    currency: optional(payload.currency),
    method: "cash",
    supplierName: optional(payload.supplier_name),
    referenceNumber: optional(payload.reference_number),
    receiptName: optional(payload.receipt_name),
    description: optional(payload.description),
    cashierName: cashier && Number(cashier.id) === payload.employee_id ? cashier.name : undefined,
    employeeId: payload.employee_id,
    ...(payload.items?.length || payload.purchase_order_id ? { goods: true as const } : {}),
    occurredAt: payload.occurred_at ?? new Date().toISOString(),
  };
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

/** The currency and the till's rate an entry carries to the server. */
export function entryCurrencyFields(
  currency: EntryCurrency | null | undefined,
): Pick<CashMovementPayload, "currency" | "exchange_rate"> {
  if (!currency) return {};
  if (currency.isBase || !currency.rate) return { currency: currency.code };
  return { currency: currency.code, exchange_rate: currency.rate };
}

function trimmedReceipt(
  receipt: ProcessCashDrawerActionParams["receipt"],
): Pick<CashMovementPayload, "reference_number" | "receipt_name" | "description"> {
  const out: Pick<CashMovementPayload, "reference_number" | "receipt_name" | "description"> = {};
  const reference = receipt?.reference_number?.trim();
  const name = receipt?.receipt_name?.trim();
  const description = receipt?.description?.trim();
  if (reference) out.reference_number = reference;
  if (name) out.receipt_name = name;
  if (description) out.description = description;
  return out;
}

export async function processCashDrawerAction({
  action,
  amountInput,
  reason,
  drawer,
  context,
  syncMovement,
  enqueueMovement,
  currency,
  source,
  requireReason,
  note,
  receipt,
  categoryId,
  supplier,
  goods,
  clientEntryId: givenClientEntryId,
}: ProcessCashDrawerActionParams): Promise<ProcessCashDrawerActionResult> {
  if (action === "float") throw new DrawerTradeError();

  // Validate before syncing or mutating so a rejected movement never leaves an
  // unsynced entry in the local drawer.
  const { branchId, employeeId } = requireMovementContext(context);
  if (source && action !== "paid_in") {
    throw new Error("Only cash in can come from the safe.");
  }
  const prepared = prepareCashDrawerAction({ action, amountInput, reason, currency, requireReason });
  // One id and timestamp per entry: the online attempt and any queued retry
  // carry the same ones, so a request that landed before timing out is not
  // recorded a second time when the queue replays it.
  const clientEntryId = givenClientEntryId ?? crypto.randomUUID();
  const occurredAt = new Date().toISOString();
  const currencyFields = entryCurrencyFields(currency);
  const buildPayload = (sessionId: number): CashMovementPayload => ({
    branch_id: branchId,
    terminal_id: context.terminalId ?? null,
    session_id: sessionId,
    employee_id: employeeId,
    amount: prepared.amount,
    reason: prepared.reason || null,
    ...(note?.trim() ? { note: note.trim() } : {}),
    client_entry_id: clientEntryId,
    occurred_at: occurredAt,
    operator_token: context.operatorToken ?? null,
    ...(source ? { source } : {}),
    ...trimmedReceipt(receipt),
    ...(categoryId ? { category_id: categoryId } : {}),
    ...supplierFields(supplier),
    ...(action === "expense" ? goodsFields(goods) : {}),
    // Fixed now: a retry from the queue keeps the rate the till had when
    // the cash moved, however long it waits offline.
    ...currencyFields,
  });
  let sent: CashMovementPayload | undefined;
  const queued = await submitCashMovement(
    context, action, (sessionId) => (sent = buildPayload(sessionId)), { syncMovement, enqueueMovement },
    () => applyCashDrawerAction(
      action, prepared.amount, prepared.reason, drawer, currency, sent && slipDetails(action, sent),
    )
  );
  return { amount: prepared.amount, message: prepared.message, queued };
}

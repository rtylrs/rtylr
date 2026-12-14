import { isRetryableTransportError } from '../../shared/utils/errorClassify';
import { TranslatableError } from '../../shared/utils/translatableError';
import { typedDecimals } from '../../shared/utils/decimals';
import type {
  CashMovementPayload,
  CurrencySwapPayload,
  QueuedCashMovement,
  QueuedCashMovementAction,
} from '../../shared/stores/cashMovementQueueStore';
import type { SwapSide } from '../../shared/stores/cashDrawerStore';
import { NoOpenRegisterSessionError } from '../close-session/closeSessionWorkflow';
import type { EntryCurrency } from './cashDrawerWorkflow';

interface SwapContext {
  branchId: number | null;
  terminalId?: number | null;
  employeeId: number | null;
  operatorToken?: string | null;
  activeSessionId?: number | null;
  resolveSessionId: () => Promise<number>;
}

export interface ProcessCurrencySwapParams {
  out: EntryCurrency;
  outAmountInput: string;
  into: EntryCurrency;
  inAmountInput: string;
  reason: string;
  drawer: { currencySwap: (out: SwapSide, into: SwapSide, reason?: string) => void };
  context: SwapContext;
  syncMovement: (action: QueuedCashMovementAction, payload: CashMovementPayload) => Promise<void>;
  enqueueMovement: (movement: Pick<QueuedCashMovement, 'action' | 'payload'>) => QueuedCashMovement | void;
}

export interface ProcessCurrencySwapResult {
  outAmount: number;
  inAmount: number;
  queued: boolean;
}

function swapAmount(input: string, currency: EntryCurrency): number {
  const amount = Number(input);
  if (!input.trim() || !Number.isFinite(amount) || amount <= 0) {
    throw new TranslatableError('Enter a valid amount greater than zero.', 'cashDrop.errors.invalidAmount');
  }
  // The server refuses more decimals than the currency takes; say so before
  // the swap is queued, since a queued swap would never sync.
  if (typedDecimals(input) > currency.minorUnits) {
    throw new TranslatableError(
      'This currency does not take that many decimals.',
      'cashDrop.errors.tooManyDecimals'
    );
  }
  return amount;
}

/** The till's rate a side carries to the server; none for the base. */
function sideRate(currency: EntryCurrency): string | null {
  return currency.isBase || !currency.rate ? null : currency.rate;
}

/**
 * What `amount` of `from` comes to in `to` at the till's rates, rounded to the
 * decimals `to` takes; null while either rate is unknown. Only a suggestion:
 * the cashier types what actually changed hands.
 */
export function suggestedSwapAmount(amount: number, from: EntryCurrency, to: EntryCurrency): number | null {
  const fromRate = Number(from.isBase ? '1' : from.rate);
  const toRate = Number(to.isBase ? '1' : to.rate);
  if (!Number.isFinite(amount) || amount <= 0 || !(fromRate > 0) || !(toRate > 0)) return null;
  const factor = 10 ** to.minorUnits;
  return Math.round(((amount / fromRate) * toRate) * factor) / factor;
}

/**
 * Records a currency swap: one currency leaves the drawer and another comes
 * in, each at the till's rate. Offline it is queued with its swap key, so a
 * retry never records it twice; the drawer shows it at once either way.
 */
export async function processCurrencySwap({
  out,
  outAmountInput,
  into,
  inAmountInput,
  reason,
  drawer,
  context,
  syncMovement,
  enqueueMovement,
}: ProcessCurrencySwapParams): Promise<ProcessCurrencySwapResult> {
  if (!context.branchId || !context.employeeId) {
    throw new TranslatableError(
      'Select a terminal and sign in before recording cash movements.',
      'cashDrop.errors.notSignedIn'
    );
  }
  if (out.code === into.code) {
    throw new TranslatableError('Pick two different currencies to swap.', 'cashDrop.errors.sameCurrency');
  }
  const outAmount = swapAmount(outAmountInput, out);
  const inAmount = swapAmount(inAmountInput, into);
  const trimmedReason = reason.trim();

  const swap: CurrencySwapPayload = {
    swap_key: crypto.randomUUID(),
    out_currency: out.code,
    out_amount: outAmount,
    out_exchange_rate: sideRate(out),
    in_currency: into.code,
    in_amount: inAmount,
    in_exchange_rate: sideRate(into),
  };
  const occurredAt = new Date().toISOString();
  const { branchId, employeeId } = context;
  const buildPayload = (sessionId: number): CashMovementPayload => ({
    branch_id: branchId,
    terminal_id: context.terminalId ?? null,
    session_id: sessionId,
    employee_id: employeeId,
    amount: outAmount,
    reason: trimmedReason || null,
    occurred_at: occurredAt,
    operator_token: context.operatorToken ?? null,
    swap,
  });

  let sessionId: number | null =
    typeof context.activeSessionId === 'number' && Number.isInteger(context.activeSessionId) && context.activeSessionId > 0
      ? context.activeSessionId
      : null;
  let queued = false;
  try {
    sessionId = await context.resolveSessionId();
    await syncMovement('swap', buildPayload(sessionId));
  } catch (error) {
    if (error instanceof NoOpenRegisterSessionError || !isRetryableTransportError(error)) {
      throw error;
    }
    // A queued swap always keeps the session it was made in.
    if (sessionId === null) throw new NoOpenRegisterSessionError();
    enqueueMovement({ action: 'swap', payload: buildPayload(sessionId) });
    queued = true;
  }

  drawer.currencySwap(
    { amount: outAmount, ...(out.isDrawerCurrency ? {} : { currency: out.code }) },
    { amount: inAmount, ...(into.isDrawerCurrency ? {} : { currency: into.code }) },
    trimmedReason || undefined
  );
  return { outAmount, inAmount, queued };
}

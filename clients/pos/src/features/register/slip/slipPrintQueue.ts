import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { RegisterSlipServiceClient } from '@voxire/voxie/pos/register_slip/v1/client';
import { useCashMovementQueueStore } from '../../../shared/stores/cashMovementQueueStore';
import { useRegisterSlipStore, type QueuedSlipPrint } from '../../../shared/stores/registerSlipStore';
import { isRetryableTransportError } from '../../../shared/utils/errorClassify';
import { runExclusiveDrain } from '../../offline-queue/drainGuard';
import { getActiveDrainBusinessId } from '../../offline-queue/queueBusinessGuard';

/**
 * The first print of an entry's slip goes to the History as "Slip printed".
 * It waits on the till like any POS write, and goes once the server has the
 * entry: the queues send cash entries first. A reprint is never sent.
 */

const slipClient = createOneKitClient(RegisterSlipServiceClient, 'pos');

export interface SlipPrintDeps {
  send: (print: QueuedSlipPrint) => Promise<void>;
  /** Whether the entry itself still waits on this till to be sent. */
  entryWaiting: (clientEntryId: string) => boolean;
}

const defaultDeps: SlipPrintDeps = {
  send: async (print) => {
    await slipClient.recordSlipPrint(
      {
        branchId: String(print.branchId),
        clientEntryId: print.clientEntryId,
        printedAt: print.printedAt,
        ...(print.operatorToken ? { operatorToken: print.operatorToken } : {}),
      },
      { headers: { [BUSINESS_ID_HEADER]: print.businessId } }
    );
  },
  entryWaiting: (clientEntryId) =>
    useCashMovementQueueStore
      .getState()
      .latest()
      .some((row) => row.payload.client_entry_id === clientEntryId),
};

export interface SlipPrintResult {
  sent: number;
  failed: number;
  /** Set when the connection failed, so the next try may go through. */
  tryAgain?: boolean;
}

function statusOf(error: unknown): number | undefined {
  if (!error || typeof error !== 'object' || !('statusCode' in error)) return undefined;
  const status = (error as { statusCode?: unknown }).statusCode;
  return typeof status === 'number' ? status : undefined;
}

/** Sends every first print of the active business that is waiting. */
export function syncPendingSlipPrints(deps: SlipPrintDeps = defaultDeps): Promise<SlipPrintResult> {
  return runExclusiveDrain('register-slips', () => drainOnce(deps));
}

async function drainOnce(deps: SlipPrintDeps): Promise<SlipPrintResult> {
  const result: SlipPrintResult = { sent: 0, failed: 0 };
  const businessId = getActiveDrainBusinessId();
  if (!businessId) return result;
  const store = useRegisterSlipStore.getState();
  for (const print of store.prints.filter((p) => p.businessId === businessId)) {
    try {
      await deps.send(print);
      store.settle(print.clientEntryId);
      result.sent += 1;
    } catch (error) {
      result.failed += 1;
      const status = statusOf(error);
      if (status === 401) break;
      // A sign-in that may not use the Register here: a later one may.
      if (status === 403) continue;
      if (status === 404) {
        // The entry has not reached the server yet; one that never will is let go.
        if (!deps.entryWaiting(print.clientEntryId)) store.settle(print.clientEntryId);
        continue;
      }
      if (isRetryableTransportError(error)) {
        result.tryAgain = true;
        continue;
      }
      // A refusal that will not change on another try.
      store.settle(print.clientEntryId);
    }
  }
  return result;
}

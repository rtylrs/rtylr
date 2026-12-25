import { BUSINESS_ID_HEADER, createOneKitClient, getOneKitErrorMessage } from '@voxire/api';
import { StockServiceClient } from '@voxire/voxie/pos/stock/v1/client';
import { OPERATOR_TOKEN_HEADER } from '../../../shared/services/api/operatorToken';
import {
  useStockUseQueueStore,
  type NewStockUse,
  type QueuedStockUse,
} from '../../../shared/stores/stockUseQueueStore';
import { isRetryableTransportError, isSignedOutError } from '../../../shared/utils/errorClassify';
import { runExclusiveDrain } from '../../offline-queue/drainGuard';
import { entryMatchesActiveBusiness, getActiveDrainBusinessId } from '../../offline-queue/queueBusinessGuard';
import { oldestFirst } from '../../offline-queue/queueOrder';
import { createRetryRule, createServerGate } from '../../offline-queue/retryRule';
import { withinLimit } from '../../offline-queue/sendLimit';
import { hasTurn } from '../../offline-queue/tabTurn';

const stockClient = createOneKitClient(StockServiceClient, 'pos');

type SendStockUse = (
  entry: Pick<QueuedStockUse, 'request' | 'businessId' | 'operatorToken'>
) => Promise<unknown>;

/** Sends one entry as the employee who made it, in the business it was made in. */
const sendStockUse: SendStockUse = ({ request, businessId, operatorToken }) =>
  withinLimit(
    stockClient.wasteStock(request, {
      headers: {
        [BUSINESS_ID_HEADER]: businessId,
        ...(operatorToken ? { [OPERATOR_TOKEN_HEADER]: operatorToken } : {}),
      },
    })
  );

/**
 * Records one entry now, or leaves it in line when no answer comes: the server
 * knows its key, so the later send moves the stock once even if this one
 * arrived. The entry is stored before it is sent. A refusal takes it out again
 * and is thrown for the cashier to read.
 */
export async function recordStockUse(entry: NewStockUse): Promise<{ queued: boolean }> {
  const { enqueue, markSynced, markWaiting, remove } = useStockUseQueueStore.getState();
  const id = entry.request.clientKey;
  enqueue(entry);
  try {
    await sendStockUse(entry);
    markSynced(id);
    return { queued: false };
  } catch (error) {
    if (!isRetryableTransportError(error)) {
      remove(id);
      throw error;
    }
    markWaiting(id, getOneKitErrorMessage(error, 'Sync failed'), { failedAttempts: 0 });
    return { queued: true };
  }
}

interface SendResult {
  attempted: number;
  synced: number;
  failed: number;
}

/** Sends entries in turn. `askFirst` leaves the rest alone while the server does not answer. */
async function sendEntries(ids: string[], askFirst: boolean): Promise<SendResult> {
  const { latest, retry, markSynced, markFailed, markWaiting } = useStockUseQueueStore.getState();
  const gate = createServerGate();
  const keepWaiting = createRetryRule<QueuedStockUse>({ canSendTwice: () => true, markWaiting, gate });
  const result: SendResult = { attempted: 0, synced: 0, failed: 0 };
  for (const id of ids) {
    if ((askFirst && !(await gate.isOpen())) || !hasTurn()) break;
    const entry = latest().find((q) => q.id === id);
    if (!entry || !entryMatchesActiveBusiness(entry.businessId, getActiveDrainBusinessId())) continue;
    result.attempted += 1;
    retry(id);
    try {
      await sendStockUse(entry);
      markSynced(id);
      result.synced += 1;
    } catch (error) {
      const message = getOneKitErrorMessage(error, 'Sync failed');
      if (isRetryableTransportError(error) || isSignedOutError(error)) gate.lost();
      if (!(await keepWaiting(entry, error, message))) {
        markFailed(id, message, isRetryableTransportError(error));
      }
      result.failed += 1;
    }
  }
  return result;
}

export function syncPendingStockUses(): Promise<SendResult> {
  return runExclusiveDrain('stock-uses', () => {
    const store = useStockUseQueueStore.getState();
    store.requeueStalled();
    const waiting = store.latest().filter((entry) => entry.status === 'pending');
    return sendEntries(oldestFirst(waiting).map((entry) => entry.id), true);
  });
}

/** Sends one entry without asking first whether the server answers: somebody pressed its button. */
export async function retryStockUse(id: string): Promise<boolean> {
  const result = await sendEntries([id], false);
  return result.synced === 1;
}

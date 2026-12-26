import { BUSINESS_ID_HEADER, createOneKitClient } from '@voxire/api';
import { StockServiceClient } from '@voxire/voxie/pos/stock/v1/client';
import { OPERATOR_TOKEN_HEADER } from '../../../shared/services/api/operatorToken';
import { useStockUseQueueStore, type DiscardedStockUse } from '../../../shared/stores/stockUseQueueStore';
import { isRetryableTransportError, isSignedOutError } from '../../../shared/utils/errorClassify';
import { runExclusiveDrain } from '../../offline-queue/drainGuard';
import { entryMatchesActiveBusiness, getActiveDrainBusinessId } from '../../offline-queue/queueBusinessGuard';
import { withinLimit } from '../../offline-queue/sendLimit';

const stockClient = createOneKitClient(StockServiceClient, 'pos');

/** After this long nobody looks for the line any more, and the till stops asking. */
const KEEP_MS = 30 * 24 * 60 * 60_000;

function sendDiscard({ id, businessId, queuedAt, operatorToken, entry }: DiscardedStockUse): Promise<unknown> {
  const { branchId, productId, quantity, useKind, reason, note, occurredAt } = entry.request;
  return withinLimit(
    stockClient.discardStockUse(
      {
        branchId,
        clientKey: id,
        productId,
        quantity,
        useKind,
        reason,
        note,
        occurredAt,
        discardedAt: queuedAt,
        ...(entry.operatorToken ? { madeByToken: entry.operatorToken } : {}),
        ...(entry.cashierName ? { madeByName: entry.cashierName } : {}),
        ...(entry.lastError ? { refusal: entry.lastError } : {}),
      },
      {
        headers: {
          [BUSINESS_ID_HEADER]: businessId,
          ...(operatorToken ? { [OPERATOR_TOKEN_HEADER]: operatorToken } : {}),
        },
      }
    )
  );
}

const isMalformed = (error: unknown): boolean =>
  error !== null && typeof error === 'object' && 'statusCode' in error && error.statusCode === 400;

export interface DiscardResult {
  sent: number;
  /** Set when the connection failed, so the next try may go through. */
  tryAgain?: boolean;
}

// Set by every caller and cleared when the list is read, so a discard made while
// the ones before it are being sent is sent right after them.
let requested = false;

/**
 * Tells the History of every discard of the active business. One refused for
 * the account, the PIN sign-in or a server that does not know the call yet
 * stays for a later pass: a line that is lost is what discarding must not cost.
 */
export function syncPendingStockDiscards(): Promise<DiscardResult> {
  requested = true;
  // Everybody who asks meanwhile shares this answer, so it covers their discards too.
  return runExclusiveDrain('stock-discards', async () => {
    let sent = 0;
    let last: DiscardResult;
    do {
      requested = false;
      last = await sendDiscards();
      sent += last.sent;
    } while (requested);
    return { ...last, sent };
  });
}

async function sendDiscards(): Promise<DiscardResult> {
  const { latest, latestDiscards, remove, settleDiscard } = useStockUseQueueStore.getState();
  const result: DiscardResult = { sent: 0 };
  for (const discard of latestDiscards()) {
    if (!entryMatchesActiveBusiness(discard.businessId, getActiveDrainBusinessId())) continue;
    const entry = latest().find((q) => q.id === discard.id);
    // Cut off by a crash before the entry was gone. Unless it was sent again since, finish that.
    if (entry && entry.status !== 'failed') {
      settleDiscard(discard.id);
      continue;
    }
    if (entry) remove(entry.id);
    try {
      await sendDiscard(discard);
      settleDiscard(discard.id);
      result.sent += 1;
    } catch (error) {
      // The till itself is signed out: nothing else can go until it signs in.
      if (isSignedOutError(error)) break;
      if (isRetryableTransportError(error)) {
        result.tryAgain = true;
        continue;
      }
      // Only a refusal counts towards giving up, however long the till was off.
      if (isMalformed(error) || Date.now() - Date.parse(discard.queuedAt) > KEEP_MS) settleDiscard(discard.id);
    }
  }
  return result;
}

import type { CloseCurrencyCount, CloseSessionRequest, CloseSessionResponse } from '@voxire/voxie/pos/session/v1/types';
import { useSessionCloseQueueStore, type CountDifference, type CountedBy } from '../../shared/stores/sessionCloseQueueStore';

/** Less than the smallest amount any currency takes. */
const SAME_AMOUNT = 0.0005;

const isSame = (sent: number | null, recorded: number | null): boolean =>
  sent === null || recorded === null ? sent === recorded : Math.abs(sent - recorded) < SAME_AMOUNT;

/** Every currency the server recorded another count for. It lists the session's own currency first. */
export function countDifferences(sent: CloseSessionRequest, recorded: CloseCurrencyCount[]): CountDifference[] {
  return recorded
    .map((count, index) => ({
      currency: count.currency ?? '',
      sent: (index === 0 ? sent.closingFloat : sent.counts?.find((c) => c.currency === count.currency)?.counted) ?? null,
      recorded: count.counted ?? null,
    }))
    .filter((count) => !isSame(count.sent, count.recorded));
}

/**
 * The server answers a close it already has with the counts it stored first,
 * so another count would disappear without a word. Keeps both, with who counted.
 */
export function noteOtherCount(
  sent: CloseSessionRequest,
  recorded: CloseCurrencyCount[] = [],
  by?: CountedBy,
  entryId?: string
): void {
  const differences = countDifferences(sent, recorded);
  if (differences.length > 0) useSessionCloseQueueStore.getState().addCountNotice(differences, by, entryId);
}

export function noteCloseReceipt(
  sent: CloseSessionRequest,
  receipt: CloseSessionResponse | undefined,
  by: CountedBy,
  entryId?: string
): void {
  if (receipt?.replayed === true && !receipt.counts?.length) {
    useSessionCloseQueueStore.getState().addReplayNotice(by, entryId);
    return;
  }
  noteOtherCount(sent, receipt?.counts, by, entryId);
}

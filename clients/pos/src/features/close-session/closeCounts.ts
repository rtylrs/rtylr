import type { CloseCurrencyCount, CloseSessionRequest, CloseSessionResponse } from '@voxire/voxie/pos/session/v1/types';
import type { CountDifference, CloseReceipt } from '../../shared/stores/sessionCloseQueueStore';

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

export function receiptKind(
  sent: CloseSessionRequest,
  receipt: CloseSessionResponse | undefined
): CloseReceipt['kind'] {
  if (receipt?.replayed === true && !receipt.counts?.length) return 'replay';
  return countDifferences(sent, receipt?.counts ?? []).length ? 'difference' : 'confirmed';
}

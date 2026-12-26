import { createOneKitClient } from '@voxire/api';
import { RegisterReviewServiceClient } from '@voxire/voxie/pos/register_review/v1/client';
import type { ListRegisterReviewsResponse } from '@voxire/voxie/pos/register_review/v1/types';
import { OPERATOR_TOKEN_HEADER } from '../../../shared/services/api/operatorToken';
import { withinLimit } from '../../offline-queue/sendLimit';

const client = createOneKitClient(RegisterReviewServiceClient, 'pos');

/** A manager waits at the screen for the answer, so the till gives up sooner than a queue does. */
export const REVIEW_LIMIT_MS = 20_000;

/** May approve cash, but Team does not assign them to this location. */
export const NOT_ASSIGNED = 'location_not_assigned';

/** An entry a manager has not decided on yet, as the review list shows it. */
export interface ReviewEntry {
  id: string;
  version: number;
  amount: number;
  currency: string;
  /** Its value in the business currency, when it was paid in another one. */
  base: { amount: number; currency: string } | null;
  category: string | null;
  /** Who was paid: the supplier, or the name on the receipt. */
  payee: string | null;
  description: string | null;
  note: string | null;
  photoUrl: string | null;
  recordedBy: string | null;
  at: string;
  own: boolean;
  withoutPin: boolean;
  needsRate: boolean;
  hasGoods: boolean;
}

export interface ReviewPage {
  entries: ReviewEntry[];
  nextCursor: string | null;
  /** How many the manager can decide on at this location, on every page. */
  waiting: number;
}

/** Who asks: the location, and the PIN sign-in of the manager. */
export interface ReviewSignIn {
  locationId: number;
  operatorToken: string;
}

const words = (value: string | undefined): string | null => value?.trim() || null;

export function toReviewPage(res: ListRegisterReviewsResponse): ReviewPage {
  const entries: ReviewEntry[] = [];
  for (const review of res.reviews ?? []) {
    const { entry } = review;
    if (!entry?.id || entry.amount === undefined || !entry.currency) continue;
    const { baseAmount, baseCurrency } = entry;
    const converted = baseAmount !== undefined && baseCurrency && baseCurrency !== entry.currency;
    entries.push({
      id: entry.id,
      version: review.reviewVersion ?? 0,
      amount: entry.amount,
      currency: entry.currency,
      base: converted ? { amount: baseAmount, currency: baseCurrency } : null,
      category: words(review.categoryName),
      payee: words(entry.supplierName) ?? words(entry.receiptName),
      description: words(entry.description),
      note: words(entry.note),
      photoUrl: words(entry.attachmentUrl),
      recordedBy: words(review.employeeName),
      at: entry.occurredAt || entry.createdAt || '',
      own: review.own ?? false,
      withoutPin: review.withoutPin ?? false,
      needsRate: review.needsRate ?? false,
      hasGoods: review.hasGoods ?? false,
    });
  }
  return { entries, nextCursor: res.nextCursor || null, waiting: res.waiting ?? 0 };
}

export async function fetchReviewPage(signIn: ReviewSignIn, cursor: string | null): Promise<ReviewPage> {
  const res = await withinLimit(
    client.listRegisterReviews(
      { locationId: String(signIn.locationId), cursor: cursor ?? undefined },
      { headers: { [OPERATOR_TOKEN_HEADER]: signIn.operatorToken } }
    ),
    REVIEW_LIMIT_MS
  );
  return toReviewPage(res);
}

export type ReviewDecision = { action: 'confirm' } | { action: 'reject'; reason: string };

/** Sends the decision and returns the status the entry has now. Sending the same one again is safe. */
export async function sendReview(
  signIn: ReviewSignIn,
  entry: Pick<ReviewEntry, 'id' | 'version'>,
  decision: ReviewDecision
): Promise<string> {
  const res = await withinLimit(
    client.decideRegisterReview({
      locationId: String(signIn.locationId),
      entryId: entry.id,
      action: decision.action,
      reason: decision.action === 'reject' ? decision.reason : undefined,
      reviewVersion: entry.version,
      operatorToken: signIn.operatorToken,
    }),
    REVIEW_LIMIT_MS
  );
  return res.reviewStatus ?? '';
}

import { createOneKitClient } from '@voxire/api';
import { SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import { isRetryableTransportError, isSignedOutError } from '../../shared/utils/errorClassify';
import { withinLimit } from './sendLimit';

/** After this many counted failures an entry is treated as refused. */
const MOST_FAILED_ATTEMPTS = 5;

const sessionClient = createOneKitClient(SessionServiceClient, 'pos');

/** Whether the server can take anything from this till right now. */
export async function serverAnswers(): Promise<boolean> {
  try {
    await withinLimit(sessionClient.listSessions({}));
    return true;
  } catch (error) {
    return !isRetryableTransportError(error) && !isSignedOutError(error);
  }
}

interface WaitingEntry {
  id: string;
  failedAttempts?: number;
}

/** Keeps a failed entry in line for another try; false when it is refused instead. */
export type KeepWaiting<T> = (entry: T, error: unknown, message: string) => Promise<boolean>;

interface RetryRuleParams<T> {
  /** Whether the server recognises a second send of this entry. */
  canSendTwice: (entry: T) => boolean;
  markWaiting: (id: string, error: string, failedAttempts: number) => void;
  answers?: () => Promise<boolean>;
}

/**
 * Only a failure while the server answers other calls counts towards giving
 * up: an outage would otherwise use up the attempts of every waiting entry.
 * A till that is signed out had nothing looked at, so any entry can go again.
 * One rule covers one pass over a queue, and asks the server at most once.
 */
export function createRetryRule<T extends WaitingEntry>({
  canSendTwice,
  markWaiting,
  answers = serverAnswers,
}: RetryRuleParams<T>): KeepWaiting<T> {
  let answering: Promise<boolean> | undefined;
  return async (entry, error, message) => {
    const canGoAgain = isSignedOutError(error) || (canSendTwice(entry) && isRetryableTransportError(error));
    if (!canGoAgain) return false;
    answering ??= answers();
    const attempts = (entry.failedAttempts ?? 0) + ((await answering) ? 1 : 0);
    if (attempts >= MOST_FAILED_ATTEMPTS) return false;
    markWaiting(entry.id, message, attempts);
    return true;
  };
}

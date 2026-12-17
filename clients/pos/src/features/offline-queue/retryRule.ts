import { createOneKitClient } from '@voxire/api';
import { SessionServiceClient } from '@voxire/voxie/pos/session/v1/client';
import type { FailedTries } from '../../shared/types/pos';
import { isRetryableTransportError, isSignedOutError } from '../../shared/utils/errorClassify';
import { withinLimit } from './sendLimit';

/** An entry is treated as refused after this many counted failures, over at least this long. */
const MOST_FAILED_ATTEMPTS = 5;
const KEEP_TRYING_MS = 30 * 60_000;

const sessionClient = createOneKitClient(SessionServiceClient, 'pos');

/** Whether the server can take anything from this till right now. */
async function serverAnswers(): Promise<boolean> {
  try {
    await withinLimit(sessionClient.listSessions({}));
    return true;
  } catch (error) {
    return !isRetryableTransportError(error) && !isSignedOutError(error);
  }
}

/** What one pass over a queue knows about the server. */
export interface ServerGate {
  /** Whether the server answers. Asks it only when that is not known. */
  isOpen: () => Promise<boolean>;
  /** A send got no answer: ask again before the next one. */
  lost: () => void;
}

export function createServerGate(ask: () => Promise<boolean> = serverAnswers): ServerGate {
  let open: boolean | undefined;
  return {
    isOpen: async () => (open ??= await ask()),
    lost: () => {
      open = undefined;
    },
  };
}

interface WaitingEntry extends Partial<FailedTries> {
  id: string;
}

/** Keeps a failed entry in line for another try; false when it is refused instead. */
export type KeepWaiting<T> = (entry: T, error: unknown, message: string) => Promise<boolean>;

interface RetryRuleParams<T> {
  /** Whether the server recognises a second send of this entry. */
  canSendTwice: (entry: T) => boolean;
  markWaiting: (id: string, error: string, tries: FailedTries) => void;
  gate: ServerGate;
}

/**
 * Only a failure while the server answers other calls counts towards giving
 * up: an outage would otherwise use up the attempts of every waiting entry.
 * A till that is signed out had nothing looked at, so any entry can go again.
 */
export function createRetryRule<T extends WaitingEntry>({
  canSendTwice,
  markWaiting,
  gate,
}: RetryRuleParams<T>): KeepWaiting<T> {
  return async (entry, error, message) => {
    const canGoAgain = isSignedOutError(error) || (canSendTwice(entry) && isRetryableTransportError(error));
    if (!canGoAgain) return false;
    const { failedAttempts = 0, failingSince } = entry;
    if (!(await gate.isOpen())) {
      markWaiting(entry.id, message, { failedAttempts, failingSince });
      return true;
    }
    const tries = { failedAttempts: failedAttempts + 1, failingSince: failingSince ?? new Date().toISOString() };
    const tryingFor = Date.now() - Date.parse(tries.failingSince);
    if (tries.failedAttempts >= MOST_FAILED_ATTEMPTS && tryingFor >= KEEP_TRYING_MS) return false;
    markWaiting(entry.id, message, tries);
    return true;
  };
}

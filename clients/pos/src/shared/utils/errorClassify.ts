import { serverText } from './translatableError';

const RETRYABLE_HTTP_STATUS = new Set([408, 429]);

/** A queued entry that can never be sent as it is, however often it is tried. */
export class UnsendableEntryError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'UnsendableEntryError';
  }
}

/**
 * The generated clients call it `statusCode`, the shared one `status`. The
 * shared one says 0 when no answer came, and -1 for a request it never sent:
 * that one stays a status, because it is refused again however often it goes.
 */
export function statusOf(error: unknown): number | null {
  if (!error || typeof error !== 'object') return null;
  const status = 'statusCode' in error ? error.statusCode : 'status' in error ? error.status : null;
  return typeof status === 'number' && status !== 0 ? status : null;
}

/** The code the server gave its refusal, when it gave one. */
export function refusalCode(error: unknown): string | null {
  if (!error || typeof error !== 'object' || !('body' in error) || typeof error.body !== 'string') return null;
  try {
    const answer: { code?: unknown } | null = JSON.parse(error.body);
    return typeof answer?.code === 'string' ? answer.code : null;
  } catch {
    return null;
  }
}

/** Whether the server's idempotency check refused with this text, which it puts under `error`. */
function isKeyRefusal(error: unknown, text: string): boolean {
  if (statusOf(error) !== 409 || !error || typeof error !== 'object' || !('body' in error)) return false;
  return typeof error.body === 'string' && error.body.toLowerCase().includes(text);
}

/**
 * The server is still working on the first send of this key, or cannot reach
 * the store that keeps the keys. Nothing is decided yet.
 */
function isStillProcessing(error: unknown): boolean {
  return isKeyRefusal(error, 'idempotency-key is still being processed');
}

/** The key already succeeded for a different request. The server keeps a key only once it succeeded. */
export function isKeyAlreadyUsed(error: unknown): boolean {
  return isKeyRefusal(error, 'idempotency-key was already used with a different request');
}

const LOST_CONNECTION =
  /failed to fetch|load failed|network ?error|network request failed|network connection was lost|timed? ?out|did not answer in time|^request failed with status (5\d\d|408|429)$/i;

/** Whether an error text stored by an older version came from a send that got no answer. */
export function readsAsLostConnection(message: string | undefined): boolean {
  return message !== undefined && LOST_CONNECTION.test(message);
}

/** 401 messages that refuse the PIN sign-in stored with an entry, not the till's own sign-in. */
const PIN_REFUSALS = new Set([
  'pin sign-in is not accepted here',
  'pin sign-in has expired: enter your pin again',
  'invalid pin sign-in',
]);

/** True when the till itself is signed out, so the server never looked at the request. */
export function isSignedOutError(error: unknown): boolean {
  if (statusOf(error) !== 401) return false;
  return !PIN_REFUSALS.has(serverText(error).trim().toLowerCase());
}

/** The server answered, but that it could not serve the request, not that it refuses it. */
export function isServerFault(error: unknown): boolean {
  const status = statusOf(error);
  return status !== null && (status >= 500 || RETRYABLE_HTTP_STATUS.has(status));
}

/**
 * True when a failure looks transport-related: no HTTP response at all
 * (network down, DNS, timeout - oneKit clients throw plain TypeErrors), or a
 * status the caller may legitimately retry (5xx, 408, 429, or a 409 for a
 * request the server is still working on). Definitive 4xx
 * business rejections must NOT be replayed offline - they would fail forever
 * as poison queue entries.
 */
export function isRetryableTransportError(error: unknown): boolean {
  if (error instanceof UnsendableEntryError) return false;
  return statusOf(error) === null || isServerFault(error) || isStillProcessing(error);
}

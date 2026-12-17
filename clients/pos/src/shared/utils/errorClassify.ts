import { getOneKitErrorMessage } from '@voxire/api';

const RETRYABLE_HTTP_STATUS = new Set([408, 429]);

/** A queued entry that can never be sent as it is, however often it is tried. */
export class UnsendableEntryError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'UnsendableEntryError';
  }
}

/** 401 messages that refuse the PIN sign-in stored with an entry, not the till's own sign-in. */
const PIN_REFUSALS = new Set([
  'pin sign-in is not accepted here',
  'pin sign-in has expired: enter your pin again',
  'invalid pin sign-in',
]);

/** True when the till itself is signed out, so the server never looked at the request. */
export function isSignedOutError(error: unknown): boolean {
  if (!error || typeof error !== 'object' || !('statusCode' in error) || error.statusCode !== 401) return false;
  return !PIN_REFUSALS.has(getOneKitErrorMessage(error, '').trim().toLowerCase());
}

/**
 * True when a failure looks transport-related: no HTTP response at all
 * (network down, DNS, timeout - oneKit clients throw plain TypeErrors), or a
 * status the caller may legitimately retry (5xx, 408, 429). Definitive 4xx
 * business rejections must NOT be replayed offline - they would fail forever
 * as poison queue entries.
 */
export function isRetryableTransportError(error: unknown): boolean {
  if (error instanceof UnsendableEntryError) return false;
  if (error && typeof error === 'object' && 'statusCode' in error) {
    const status = (error as { statusCode?: unknown }).statusCode;
    if (typeof status === 'number') {
      return status >= 500 || RETRYABLE_HTTP_STATUS.has(status);
    }
  }
  return true;
}

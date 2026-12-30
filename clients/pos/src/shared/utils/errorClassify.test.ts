import { describe, expect, it } from 'vitest';
import { isRetryableTransportError, isServerFault, isSignedOutError } from './errorClassify';

const apiError = (statusCode: number, message = `unexpected status ${statusCode}`): Error =>
  Object.assign(new Error(message), { statusCode, name: 'ApiError' });

describe('isRetryableTransportError', () => {
  it('treats missing HTTP responses as retryable', () => {
    expect(isRetryableTransportError(new TypeError('fetch failed'))).toBe(true);
    expect(isRetryableTransportError(undefined)).toBe(true);
    expect(isRetryableTransportError('boom')).toBe(true);
  });

  it('treats 5xx, 408 and 429 as retryable', () => {
    expect(isRetryableTransportError(apiError(500))).toBe(true);
    expect(isRetryableTransportError(apiError(503))).toBe(true);
    expect(isRetryableTransportError(apiError(408))).toBe(true);
    expect(isRetryableTransportError(apiError(429))).toBe(true);
  });

  it('treats definitive 4xx business rejections as permanent', () => {
    expect(isRetryableTransportError(apiError(400))).toBe(false);
    expect(isRetryableTransportError(apiError(401))).toBe(false);
    expect(isRetryableTransportError(apiError(403))).toBe(false);
    expect(isRetryableTransportError(apiError(422))).toBe(false);
  });
});

describe('an error of the shared client, which is no Error and has a status', () => {
  const shared = (status: number, message = 'Refused') => ({ status, code: 'UNKNOWN', message });

  it.each([400, 403, 404, 409, 422])('is a refusal at %s', (status) => {
    expect(isRetryableTransportError(shared(status))).toBe(false);
  });

  it.each([0, 408, 429, 500, 503])('may go again at %s', (status) => {
    expect(isRetryableTransportError(shared(status))).toBe(true);
  });

  it('never goes again when it was not sent at all', () => {
    expect(isRetryableTransportError(shared(-1, 'invalid request: items'))).toBe(false);
    expect(isServerFault(shared(-1))).toBe(false);
  });

  it('tells a till that is signed out apart from a PIN', () => {
    expect(isSignedOutError(shared(401, 'Unauthorized'))).toBe(true);
    expect(isSignedOutError(shared(401, 'PIN sign-in has expired: enter your PIN again'))).toBe(false);
  });
});

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AxiosError } from 'axios';
import {
  BUSINESS_ID_HEADER,
  BUSINESS_MISMATCH_CODE,
  capturePinnedBusinessId,
  createApiClient,
  createOneKitFetch,
  hasBusinessMismatch,
  onBusinessMismatch,
  resetBusinessContextForTests,
} from './client';
import { resetSessionInvalidationForTests } from './session';

function makeJwt(payload: Record<string, unknown>, sig = 'sig'): string {
  const encoded = btoa(JSON.stringify(payload))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
  return `eyJhbGciOiJub25lIn0.${encoded}.${sig}`;
}

function setTokenCookie(token: string): void {
  document.cookie = `token=${token}; path=/`;
}

function clearTokenCookie(): void {
  document.cookie = 'token=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; path=/';
}

describe('business context header and conflict handling', () => {
  beforeEach(() => {
    clearTokenCookie();
    resetBusinessContextForTests();
    resetSessionInvalidationForTests();
    vi.restoreAllMocks();
  });

  afterEach(() => {
    clearTokenCookie();
    resetBusinessContextForTests();
    resetSessionInvalidationForTests();
  });

  it('latches the business id captured on load even after the cookie changes to another business', async () => {
    const tokenA = makeJwt({ user_id: 1, business_id: 101 }, 'a');
    const tokenB = makeJwt({ user_id: 1, business_id: 202 }, 'b');

    setTokenCookie(tokenA);
    expect(capturePinnedBusinessId(tokenA)).toBe('101');

    // Another tab switches the browser cookie to business B.
    setTokenCookie(tokenB);

    const seenHeaders: { auth: string | null; businessId: string | null }[] = [];
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (_input, init) => {
      const headers = new Headers(init?.headers);
      seenHeaders.push({
        auth: headers.get('Authorization'),
        businessId: headers.get(BUSINESS_ID_HEADER),
      });
      return new Response(
        JSON.stringify({ code: BUSINESS_MISMATCH_CODE, message: 'Your active business has changed.' }),
        { status: 409, headers: { 'Content-Type': 'application/json' } }
      );
    });

    const mismatches: unknown[] = [];
    const unsubscribe = onBusinessMismatch((detail) => mismatches.push(detail));

    const oneKitFetch = createOneKitFetch('portal');
    const res = await oneKitFetch('https://api.test.com/crm/customers', { method: 'POST' });

    expect(res.status).toBe(409);
    // Stale tab announces business A (101) while cookie now carries business B (202),
    // so the server detects and rejects the mismatch.
    expect(seenHeaders).toEqual([{ auth: `Bearer ${tokenB}`, businessId: '101' }]);
    expect(hasBusinessMismatch()).toBe(true);
    expect(mismatches).toHaveLength(1);
    unsubscribe();
  });

  it('preserves an explicit X-Business-Id header for queued POS records without wedging the live tab', async () => {
    const tokenB = makeJwt({ user_id: 1, business_id: 202 }, 'b');
    setTokenCookie(tokenB);
    capturePinnedBusinessId(tokenB);

    const seenBusinessHeaders: (string | null)[] = [];
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (_input, init) => {
      const headers = new Headers(init?.headers);
      seenBusinessHeaders.push(headers.get(BUSINESS_ID_HEADER));
      return new Response(
        JSON.stringify({ code: BUSINESS_MISMATCH_CODE, message: 'Mismatch' }),
        { status: 409, headers: { 'Content-Type': 'application/json' } }
      );
    });

    const oneKitFetch = createOneKitFetch('pos');
    const res = await oneKitFetch('https://api.test.com/pos/orders/v1/orders', {
      method: 'POST',
      headers: { [BUSINESS_ID_HEADER]: '101' },
    });

    expect(res.status).toBe(409);
    expect(seenBusinessHeaders).toEqual(['101']);
    // Explicit queued override for another business must not trap business B's live tab.
    expect(hasBusinessMismatch()).toBe(false);
  });

  it('sends pinned X-Business-Id on Axios requests and notifies listeners on 409 business_mismatch', async () => {
    const tokenA = makeJwt({ user_id: 1, business_id: 101 }, 'a');
    const tokenB = makeJwt({ user_id: 1, business_id: 202 }, 'b');
    setTokenCookie(tokenA);
    capturePinnedBusinessId(tokenA);

    setTokenCookie(tokenB);

    const client = createApiClient('portal');
    let capturedHeader: unknown;
    client.defaults.adapter = async (config) => {
      capturedHeader = config.headers?.[BUSINESS_ID_HEADER];
      throw new AxiosError('Conflict', AxiosError.ERR_BAD_REQUEST, config, undefined, {
        data: { code: BUSINESS_MISMATCH_CODE, message: 'Your active business has changed.' },
        status: 409,
        statusText: 'Conflict',
        headers: {},
        config,
      });
    };

    const listener = vi.fn();
    const unsubscribe = onBusinessMismatch(listener);

    await expect(client.post('/hr/shifts', {})).rejects.toBeInstanceOf(AxiosError);

    expect(capturedHeader).toBe('101');
    expect(listener).toHaveBeenCalledTimes(1);
    expect(hasBusinessMismatch()).toBe(true);
    unsubscribe();
  });
});

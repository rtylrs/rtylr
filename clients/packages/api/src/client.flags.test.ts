import { afterEach, describe, expect, it, vi } from 'vitest';
import { hydrateServerFlags, resolveFlag, FLAG_KEYS } from '@voxire/config';
import { BUSINESS_ID_HEADER, resetBusinessContextForTests } from './client';

function makeJwt(payload: Record<string, unknown>): string {
  const encoded = btoa(JSON.stringify(payload)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  return `eyJhbGciOiJub25lIn0.${encoded}.sig`;
}

describe('feature flags read as the signed-in user', () => {
  afterEach(() => {
    document.cookie = 'token=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; path=/';
    resetBusinessContextForTests();
    vi.restoreAllMocks();
  });

  it('sends the session and business, and a refused read neither signs out nor redirects', async () => {
    const token = makeJwt({ user_id: 7, business_id: 303 });
    document.cookie = `token=${token}; path=/`;
    const href = window.location.href;
    const calls: { url: string; auth: string | null; business: string | null }[] = [];
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
      const headers = new Headers(init?.headers);
      const url = String(input);
      calls.push({ url, auth: headers.get('Authorization'), business: headers.get(BUSINESS_ID_HEADER) });
      if (url.endsWith('/features/me')) {
        return new Response(JSON.stringify({ message: 'Unauthorized' }), { status: 401 });
      }
      return new Response(JSON.stringify({ features: { [FLAG_KEYS.APP_FLOW_RELEASES]: { enabled: true } } }), {
        status: 200,
      });
    });

    await hydrateServerFlags();

    expect(calls[0]).toEqual({
      url: expect.stringMatching(/\/hub\/feature\/v1\/features\/me$/),
      auth: `Bearer ${token}`,
      business: '303',
    });
    expect(calls[1].url).toMatch(/\/hub\/feature\/v1\/features$/);
    expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(true);
    expect(document.cookie).toContain(`token=${token}`);
    expect(window.location.href).toBe(href);
  });
});

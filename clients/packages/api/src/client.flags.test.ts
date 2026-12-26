import { afterEach, describe, expect, it, vi } from 'vitest';
import { clearServerFlags, hydrateServerFlags, refreshServerFlags, resolveFlag, FLAG_KEYS } from '@voxire/config';
import { BUSINESS_ID_HEADER, createOneKitFetch, resetBusinessContextForTests } from './client';

function makeJwt(payload: Record<string, unknown>): string {
  const encoded = btoa(JSON.stringify(payload)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  return `eyJhbGciOiJub25lIn0.${encoded}.sig`;
}

describe('feature flags read as the signed-in user', () => {
  afterEach(() => {
    clearServerFlags();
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
    expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(false);
    expect(document.cookie).toContain(`token=${token}`);
    expect(window.location.href).toBe(href);
  });

  it('reads the user\'s flags again once the session renews an expired token', async () => {
    const expired = makeJwt({ user_id: 7, business_id: 303, exp: 1 });
    const renewed = makeJwt({ user_id: 7, business_id: 303, exp: 4102444800 });
    // The test setup keeps document.cookie as one string, so both cookies go in one write.
    document.cookie = `token=${expired}; refresh_token=refresh-for-test`;
    const flagReads: { url: string; auth: string | null }[] = [];
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
      const url = String(input);
      const auth = new Headers(init?.headers).get('Authorization');
      if (url.endsWith('/common/auth/v1/refresh')) {
        return new Response(JSON.stringify({ token: renewed }), { status: 200 });
      }
      if (url.includes('/hub/feature/v1/features')) {
        flagReads.push({ url, auth });
        const signedInWithRenewed = url.endsWith('/features/me') && auth === `Bearer ${renewed}`;
        if (url.endsWith('/features/me') && !signedInWithRenewed) {
          return new Response('{}', { status: 401 });
        }
        return new Response(
          JSON.stringify({ features: { [FLAG_KEYS.APP_FLOW_LABEL_CREATE]: { enabled: signedInWithRenewed } } }),
          { status: 200 }
        );
      }
      return new Response('{}', { status: auth === `Bearer ${renewed}` ? 200 : 401 });
    });

    await hydrateServerFlags();
    expect(resolveFlag(FLAG_KEYS.APP_FLOW_LABEL_CREATE)).toBe(false);

    const res = await createOneKitFetch('dash')('https://api.test/any/v1/thing', { method: 'POST' });
    expect(res.status).toBe(200);

    // No read is started here: the renewal itself reads the flags again.
    await vi.waitFor(() => expect(resolveFlag(FLAG_KEYS.APP_FLOW_LABEL_CREATE)).toBe(true));
    expect(flagReads[flagReads.length - 1]).toEqual({ url: expect.stringMatching(/\/features\/me$/), auth: `Bearer ${renewed}` });
  });

  it.each([{ user_id: 7 }, { business_id: 303 }, { user_id: 7, business_id: 0 }])(
    'closes flags without requesting or reusing grants for incomplete claims %j',
    async (claims) => {
      const request = vi.spyOn(globalThis, 'fetch').mockImplementation(async () =>
        new Response(JSON.stringify({ features: {
          [FLAG_KEYS.APP_FLOW_RELEASES]: { enabled: true },
          [FLAG_KEYS.APP_POS_REGISTER]: { enabled: true },
        } }))
      );
      document.cookie = `token=${makeJwt({ user_id: 7, business_id: 303 })}; path=/`;
      await hydrateServerFlags();
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(true);
      expect(resolveFlag(FLAG_KEYS.APP_POS_REGISTER)).toBe(true);
      document.cookie = `token=${makeJwt(claims)}; path=/`;
      await hydrateServerFlags();
      expect(resolveFlag(FLAG_KEYS.APP_FLOW_RELEASES)).toBe(false);
      expect(resolveFlag(FLAG_KEYS.APP_POS_REGISTER)).toBe(false);
      expect(request).toHaveBeenCalledTimes(1);
    }
  );

  it('keeps the last known flags through failed reads only for the same person and business', async () => {
    const signIn = (user_id: number, business_id: number, exp: number): void => {
      document.cookie = `token=${makeJwt({ user_id, business_id, exp })}; path=/`;
    };
    let online = true;
    vi.spyOn(globalThis, 'fetch').mockImplementation(async () => {
      if (!online) throw new Error('offline');
      return new Response(JSON.stringify({ features: { [FLAG_KEYS.APP_POS_REGISTER]: { enabled: true } } }));
    });
    const readAgain = async (): Promise<boolean> => {
      refreshServerFlags();
      await hydrateServerFlags();
      return resolveFlag(FLAG_KEYS.APP_POS_REGISTER);
    };
    await hydrateServerFlags();

    signIn(7, 303, 1);
    expect(await readAgain()).toBe(true);
    online = false;
    signIn(7, 303, 2);
    expect(await readAgain()).toBe(true);
    signIn(7, 404, 3);
    expect(await readAgain()).toBe(false);

    online = true;
    signIn(7, 303, 4);
    expect(await readAgain()).toBe(true);
    online = false;
    signIn(8, 303, 5);
    expect(await readAgain()).toBe(false);
  });
});

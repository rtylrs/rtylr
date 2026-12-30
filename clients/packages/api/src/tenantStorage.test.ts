// @vitest-environment jsdom-at-run
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  capturePinnedBusinessId,
  notifyBusinessMismatch,
  resetBusinessContextForTests,
} from './businessContext';
import {
  createTenantStateStorage,
  getTenantKey,
  readTenantItem,
  removeTenantItem,
  resolveTenantBusinessId,
  writeTenantItem,
} from './tenantStorage';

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

describe('tenantStorage', () => {
  beforeEach(() => {
    localStorage.clear();
    clearTokenCookie();
    resetBusinessContextForTests();
  });

  afterEach(() => {
    localStorage.clear();
    clearTokenCookie();
    resetBusinessContextForTests();
  });

  it('refuses to read or write when no token cookie is present, ignoring stale user-store', () => {
    localStorage.setItem('user-store', JSON.stringify({ state: { user: { businessId: 999 } } }));
    localStorage.setItem('pos-active-cart', JSON.stringify({ items: ['stale'] }));
    localStorage.setItem('pos-active-cart:999', JSON.stringify({ items: ['other'] }));

    expect(resolveTenantBusinessId()).toBeNull();
    expect(getTenantKey('pos-active-cart')).toBeNull();

    const storage = createTenantStateStorage();
    expect(storage.getItem('pos-active-cart')).toBeNull();

    storage.setItem('pos-active-cart', '{"items":["new"]}');
    expect(localStorage.getItem('pos-active-cart')).toBe(JSON.stringify({ items: ['stale'] }));
    expect(localStorage.getItem('pos-active-cart:999')).toBe(JSON.stringify({ items: ['other'] }));
    expect(localStorage.getItem('pos-active-cart:null')).toBeNull();
  });

  it('keys storage by the token business_id and isolates Business A from Business B', () => {
    const tokenA = makeJwt({ user_id: 1, business_id: 101 }, 'a');
    const tokenB = makeJwt({ user_id: 1, business_id: 202 }, 'b');

    // Stale user-store points to another business and must be ignored.
    localStorage.setItem('user-store', JSON.stringify({ state: { user: { businessId: 202 } } }));

    setTokenCookie(tokenA);
    expect(getTenantKey('pos-settings')).toBe('pos-settings:101');
    writeTenantItem('pos-settings', '{"currency":"USD"}');
    expect(localStorage.getItem('pos-settings:101')).toBe('{"currency":"USD"}');
    expect(localStorage.getItem('pos-settings')).toBeNull();
    expect(localStorage.getItem('pos-settings:202')).toBeNull();

    setTokenCookie(tokenB);
    expect(readTenantItem('pos-settings')).toBeNull();
    writeTenantItem('pos-settings', '{"currency":"EUR"}');
    expect(readTenantItem('pos-settings')).toBe('{"currency":"EUR"}');

    setTokenCookie(tokenA);
    expect(readTenantItem('pos-settings')).toBe('{"currency":"USD"}');
    removeTenantItem('pos-settings');
    expect(readTenantItem('pos-settings')).toBeNull();
    expect(localStorage.getItem('pos-settings:202')).toBe('{"currency":"EUR"}');
  });

  it('supports location scoping and refuses reads/writes when location is unknown', () => {
    const tokenA = makeJwt({ user_id: 1, business_id: 101 }, 'a');
    setTokenCookie(tokenA);

    let activeLocationId: number | null = null;
    const storage = createTenantStateStorage({
      getScopeParts: () => [activeLocationId],
    });

    // No location selected -> refuse read and write.
    localStorage.setItem('pos-active-cart:101', 'unscoped-location');
    expect(storage.getItem('pos-active-cart')).toBeNull();
    storage.setItem('pos-active-cart', 'should-not-write');
    expect(localStorage.getItem('pos-active-cart:101')).toBe('unscoped-location');
    expect(localStorage.getItem('pos-active-cart')).toBeNull();

    activeLocationId = 10;
    storage.setItem('pos-active-cart', '{"items":["espresso"]}');
    expect(localStorage.getItem('pos-active-cart:101:10')).toBe('{"items":["espresso"]}');

    activeLocationId = 20;
    expect(storage.getItem('pos-active-cart')).toBeNull();
    storage.setItem('pos-active-cart', '{"items":["latte"]}');
    expect(localStorage.getItem('pos-active-cart:101:20')).toBe('{"items":["latte"]}');

    activeLocationId = 10;
    expect(storage.getItem('pos-active-cart')).toBe('{"items":["espresso"]}');
  });

  it('refuses reads and writes when the cookie business disagrees with the latched tab business or after a mismatch', () => {
    const tokenA = makeJwt({ user_id: 1, business_id: 101 }, 'a');
    const tokenB = makeJwt({ user_id: 1, business_id: 202 }, 'b');

    setTokenCookie(tokenA);
    capturePinnedBusinessId(tokenA);
    writeTenantItem('pos-active-cart', '{"items":["A"]}');

    // Another tab switches the cookie to B while this tab stays pinned to A.
    setTokenCookie(tokenB);
    expect(resolveTenantBusinessId()).toBeNull();
    expect(readTenantItem('pos-active-cart')).toBeNull();
    writeTenantItem('pos-active-cart', '{"items":["leaked-from-A"]}');
    expect(localStorage.getItem('pos-active-cart:202')).toBeNull();
    expect(localStorage.getItem('pos-active-cart:101')).toBe('{"items":["A"]}');

    // Restoring tokenA after a mismatch notification still blocks storage writes.
    setTokenCookie(tokenA);
    notifyBusinessMismatch({ reason: 'cookie_changed', expectedBusinessId: '101', actualBusinessId: '202' });
    expect(resolveTenantBusinessId()).toBeNull();
    writeTenantItem('pos-active-cart', '{"items":["after-mismatch"]}');
    expect(localStorage.getItem('pos-active-cart:101')).toBe('{"items":["A"]}');
  });

  it('distinguishes an absent item from unavailable or changed tenant storage on request', () => {
    const storage = createTenantStateStorage({
      expectedBusinessId: '101',
      getScopeParts: () => [9],
      onUnavailable: () => {
        throw new Error('Storage unavailable');
      },
    });
    expect(() => storage.getItem('proof')).toThrow('Storage unavailable');
    setTokenCookie(makeJwt({ user_id: 1, business_id: 101 }));
    expect(storage.getItem('proof')).toBeNull();
    storage.setItem('proof', 'first');
    expect(storage.getItem('proof')).toBe('first');

    setTokenCookie(makeJwt({ user_id: 1, business_id: 202 }));
    localStorage.setItem('proof:202:9', 'second');
    expect(() => storage.getItem('proof')).toThrow('Storage unavailable');
    expect(() => storage.setItem('proof', 'other')).toThrow('Storage unavailable');
    expect(() => storage.removeItem('proof')).toThrow('Storage unavailable');
    expect(localStorage.getItem('proof:101:9')).toBe('first');
    expect(localStorage.getItem('proof:202:9')).toBe('second');
  });

  it('keeps storage errors optional and signals denied reads, writes and removals on request', () => {
    setTokenCookie(makeJwt({ user_id: 1, business_id: 101 }));
    const denied = (): never => {
      throw new Error('Browser denied access');
    };
    const storage = { getItem: denied, setItem: denied, removeItem: denied };
    expect(readTenantItem('proof', { storage })).toBeNull();
    writeTenantItem('proof', 'first', { storage });
    removeTenantItem('proof', { storage });

    const required = {
      storage,
      onUnavailable: (): never => {
        throw new Error('Storage unavailable');
      },
    };
    expect(() => readTenantItem('proof', required)).toThrow('Storage unavailable');
    expect(() => writeTenantItem('proof', 'first', required)).toThrow('Storage unavailable');
    expect(() => removeTenantItem('proof', required)).toThrow('Storage unavailable');
  });
});

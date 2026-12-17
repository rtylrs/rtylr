import { resolveApiBase } from '@voxire/config';
import { getCookie, getDefaultCookieDomain, removeCookie, setCookie } from './cookies';

const SESSION_COOKIES = ['token', 'refresh_token'] as const;

/** A session taken off this browser, held in memory only. */
export interface HeldSession {
  /** Ends the session on the server. Never waits and never throws. */
  revoke: () => void;
  /** Puts the session back, unless someone has signed in since. */
  restore: () => void;
}

/**
 * Takes the signed-in session off this browser at once, on this host and on the
 * shared domain. Closing the page before `revoke` or `restore` leaves nobody
 * signed in here.
 */
export function holdSession(): HeldSession {
  const [token, refreshToken] = SESSION_COOKIES.map((name) => getCookie(name));
  const domain = getDefaultCookieDomain();
  for (const name of SESSION_COOKIES) {
    removeCookie(name, { domain });
    removeCookie(name);
  }

  return {
    revoke: () => {
      if (!refreshToken) return;
      try {
        void fetch(`${resolveApiBase().replace(/\/+$/, '')}/common/auth/v1/revoke`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ refresh_token: refreshToken }),
          keepalive: true,
        }).catch(() => undefined);
      } catch {
        // The browser no longer holds the session either way.
      }
    },
    restore: () => {
      if (getCookie('token')) return;
      const held = { token, refresh_token: refreshToken };
      for (const name of SESSION_COOKIES) {
        const value = held[name];
        if (value) setCookie(name, value, { days: 30, sameSite: 'lax', domain });
      }
    },
  };
}

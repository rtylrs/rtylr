import { useEffect } from 'react';
import {
  hasBusinessMismatch,
  notifyBusinessMismatch,
  peekPinnedBusinessId,
  readTokenBusinessId,
  readTokenFromCookie,
} from '@voxire/api';

const DEFAULT_POLL_INTERVAL_MS = 2000;

/**
 * Compares the current `token` cookie's business id against the tab's latched
 * business id and notifies the mismatch prompt if they diverge (including when
 * the cookie is cleared or replaced by another business in another tab).
 */
export function checkTokenCookieBusinessMismatch(): boolean {
  if (hasBusinessMismatch()) return true;
  const expectedBusinessId = peekPinnedBusinessId();
  if (expectedBusinessId === null) return false;
  const actualBusinessId = readTokenBusinessId(readTokenFromCookie());
  if (actualBusinessId !== expectedBusinessId) {
    notifyBusinessMismatch({
      reason: 'cookie_changed',
      expectedBusinessId,
      actualBusinessId,
    });
    return true;
  }
  return false;
}

export function useTokenBusinessWatcher(pollIntervalMs = DEFAULT_POLL_INTERVAL_MS): void {
  useEffect(() => {
    const check = (): void => {
      checkTokenCookieBusinessMismatch();
    };

    const onVisibilityChange = (): void => {
      if (typeof document === 'undefined' || document.visibilityState === 'visible') {
        check();
      }
    };

    window.addEventListener('focus', check);
    window.addEventListener('storage', check);
    document.addEventListener('visibilitychange', onVisibilityChange);
    const timer = window.setInterval(check, pollIntervalMs);

    return () => {
      window.removeEventListener('focus', check);
      window.removeEventListener('storage', check);
      document.removeEventListener('visibilitychange', onVisibilityChange);
      window.clearInterval(timer);
    };
  }, [pollIntervalMs]);
}

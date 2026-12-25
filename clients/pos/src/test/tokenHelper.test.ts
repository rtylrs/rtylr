import { afterEach, describe, expect, it, vi } from 'vitest';
import { getCookie } from '../shared/services/api/cookies';
import { clearTestBusinessToken, setTestBusinessToken } from './tokenHelper';

describe('the test sign-in cookie', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    clearTestBusinessToken();
  });

  // A cookie cleared with Max-Age=0 stays readable in happy-dom until the
  // clock moves on, so a fast test read an empty token as nobody signed in.
  it('is gone the moment it is cleared, before the clock moves on', () => {
    vi.spyOn(Date, 'now').mockReturnValue(1_700_000_000_000);
    setTestBusinessToken(101, 7);
    clearTestBusinessToken();
    expect(getCookie('token')).toBeNull();
    expect(document.cookie).toBe('');
  });
});

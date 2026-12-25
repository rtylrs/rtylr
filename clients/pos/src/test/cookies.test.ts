import { afterEach, describe, expect, it, vi } from 'vitest';
import { getCookie } from '../shared/services/api/cookies';
import { clearCookies } from './cookies';
import { setTestBusinessToken } from './tokenHelper';

describe('clearing the cookies between tests', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    clearCookies();
  });

  it('leaves no sign-in behind, before the clock moves on', () => {
    vi.spyOn(Date, 'now').mockReturnValue(1_700_000_000_000);
    setTestBusinessToken(101, 7);
    clearCookies();
    expect(getCookie('token')).toBeNull();
    expect(document.cookie).toBe('');
  });
});

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installCookieJar } from '../../../app/test/cookieJar';
import { holdSession } from './browserSession';
import { getCookie, setCookie } from './cookies';

describe('holdSession', () => {
  let removeCookieJar: () => void;
  const fetchMock = vi.fn<typeof fetch>();

  beforeEach(() => {
    removeCookieJar = installCookieJar();
    fetchMock.mockReset().mockResolvedValue(new Response('{}'));
    vi.stubGlobal('fetch', fetchMock);
    setCookie('token', 'access-a');
    setCookie('refresh_token', 'refresh-a');
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    removeCookieJar();
  });

  it('takes both cookies off the browser without ending the session', () => {
    holdSession();

    expect(getCookie('token')).toBeNull();
    expect(getCookie('refresh_token')).toBeNull();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('revokes the refresh token it held, even after someone else signs in', () => {
    const held = holdSession();
    setCookie('refresh_token', 'refresh-b');
    held.revoke();

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0];
    expect(String(url)).toMatch(/\/common\/auth\/v1\/revoke$/);
    expect(init).toMatchObject({ keepalive: true, body: '{"refresh_token":"refresh-a"}' });
    expect(getCookie('refresh_token')).toBe('refresh-b');
  });

  it('survives a revoke that fails', async () => {
    fetchMock.mockRejectedValue(new TypeError('Failed to fetch'));

    expect(() => holdSession().revoke()).not.toThrow();
    await Promise.resolve();
  });

  it('asks the server nothing when nobody was signed in', () => {
    holdSession();
    holdSession().revoke();

    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('puts the session back', () => {
    holdSession().restore();

    expect(getCookie('token')).toBe('access-a');
    expect(getCookie('refresh_token')).toBe('refresh-a');
  });

  it('never puts it back over a session started since', () => {
    const held = holdSession();
    setCookie('token', 'access-b');
    setCookie('refresh_token', 'refresh-b');
    held.restore();

    expect(getCookie('token')).toBe('access-b');
    expect(getCookie('refresh_token')).toBe('refresh-b');
  });
});

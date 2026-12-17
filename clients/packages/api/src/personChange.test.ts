import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installCookieJar } from '../../../app/test/cookieJar';

// Each test loads the client afresh: the refresh it registers on load, and the
// person this tab belongs to, are what is under test.
type Api = typeof import('./index');

function jwt(userId: number, businessId: number, signature = 'sig'): string {
  const payload = btoa(JSON.stringify({ user_id: userId, business_id: businessId }))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
  return `eyJhbGciOiJub25lIn0.${payload}.${signature}`;
}

const signInAs = (token: string, refreshToken: string): void => {
  document.cookie = `token=${token}; path=/`;
  document.cookie = `refresh_token=${refreshToken}; path=/`;
};

const unauthorized = (): Response =>
  new Response(JSON.stringify({ message: 'Unauthorized' }), { status: 401 });

describe('another person signing in on this browser', () => {
  let removeCookieJar: () => void;
  let api: Api;

  beforeEach(async () => {
    removeCookieJar = installCookieJar();
    signInAs(jwt(1, 10), 'refresh-a');
    vi.resetModules();
    api = await import('./index');
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
    removeCookieJar();
  });

  it('does not let a renewal already under way bring the previous person back', async () => {
    const renewedA = jwt(1, 10, 'renewed');
    const sent: string[] = [];
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (input) => {
      const path = new URL(String(input)).pathname;
      sent.push(path);
      if (!path.endsWith('/common/auth/v1/refresh')) return unauthorized();
      signInAs(jwt(2, 10), 'refresh-b');
      return new Response(JSON.stringify({ token: renewedA }), { status: 200 });
    });

    const response = await api.createOneKitFetch('dash')('https://api.test.com/flow/tasks', {
      method: 'POST',
    });

    expect(document.cookie).toContain(`token=${jwt(2, 10)}`);
    expect(document.cookie).not.toContain(renewedA);
    // Nor is what the first person asked for sent again as the second.
    expect(response.status).toBe(401);
    expect(sent.filter((path) => path === '/flow/tasks')).toHaveLength(1);
    expect(api.hasBusinessMismatch()).toBe(true);
  });

  it('still renews the session of the person who is signed in', async () => {
    const renewedA = jwt(1, 10, 'renewed');
    vi.spyOn(globalThis, 'fetch')
      .mockResolvedValueOnce(unauthorized())
      .mockResolvedValueOnce(new Response(JSON.stringify({ token: renewedA }), { status: 200 }))
      .mockResolvedValueOnce(new Response('{}', { status: 200 }));

    const response = await api.createOneKitFetch('dash')('https://api.test.com/flow/tasks');

    expect(response.status).toBe(200);
    expect(document.cookie).toContain(`token=${renewedA}`);
  });

  it('tells an open tab that its person has changed, within the same business', () => {
    vi.useFakeTimers();
    const onPersonChanged = vi.fn();
    const stop = api.startWorkspaceSessionWatcher({ onPersonChanged });

    signInAs(jwt(1, 10, 'renewed'), 'refresh-a');
    vi.advanceTimersByTime(4000);
    expect(onPersonChanged).not.toHaveBeenCalled();

    signInAs(jwt(2, 10), 'refresh-b');
    vi.advanceTimersByTime(6000);
    stop();

    expect(onPersonChanged).toHaveBeenCalledTimes(1);
    expect(api.hasBusinessMismatch()).toBe(false);
  });

  it('tells it even when the tab saw the sign-out in between', () => {
    vi.useFakeTimers();
    const onPersonChanged = vi.fn();
    const stop = api.startWorkspaceSessionWatcher({ onPersonChanged });

    document.cookie = 'token=; Max-Age=0; path=/';
    vi.advanceTimersByTime(2000);
    expect(api.hasBusinessMismatch()).toBe(true);

    signInAs(jwt(2, 20), 'refresh-b');
    vi.advanceTimersByTime(2000);
    stop();

    expect(onPersonChanged).toHaveBeenCalledTimes(1);
  });

  it('names the business of the new person once the old context is forgotten', async () => {
    const fetchSpy = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response('{}'));
    signInAs(jwt(2, 20), 'refresh-b');
    api.forgetBusinessContext();

    await api.createOneKitFetch('auth')('https://api.test.com/hub/user/v1/users/me');

    const headers = new Headers(fetchSpy.mock.calls[0]?.[1]?.headers);
    expect(headers.get(api.BUSINESS_ID_HEADER)).toBe('20');
  });
});

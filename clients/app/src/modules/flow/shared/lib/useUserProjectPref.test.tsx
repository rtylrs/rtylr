import type { PropsWithChildren } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook, waitFor } from '@testing-library/react';

/** The account: what each project's view holds, shared by every "browser" here. */
const account = vi.hoisted(() => ({
  saved: new Map<string, string>(),
  get: vi.fn(),
  put: vi.fn(),
}));
vi.mock('./clients', () => ({
  projectV2: { getProjectViewSettings: account.get, saveProjectViewSettings: account.put },
}));
const toast = vi.hoisted(() => ({ error: vi.fn() }));
vi.mock('sonner', () => ({ toast }));

type Scope = { id: string; view: string };
const at = ({ id, view }: Scope): string => `${view}/${id}`;

type Hook = typeof import('./useUserProjectPref').useUserProjectPref;
const parse = (stored: unknown): number => (typeof stored === 'number' ? stored : 0);

/** Signs in to a business; the cached copy is kept under it. */
function signIn(businessId: number): void {
  const part = (value: object): string => btoa(JSON.stringify(value));
  const token = `${part({ alg: 'HS256' })}.${part({ business_id: businessId, user_id: 1 })}.sig`;
  document.cookie = `token=${encodeURIComponent(token)}; path=/`;
}

/** A browser opening the app: its own memory, and whatever storage is left. */
async function openBrowser(): Promise<(userId?: string | null, projectId?: string) => Rendered> {
  vi.resetModules();
  const { QueryClient, QueryClientProvider } = await import('@tanstack/react-query');
  const { useUserProjectPref }: { useUserProjectPref: Hook } = await import('./useUserProjectPref');
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: PropsWithChildren) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return (userId: string | null = '1', projectId = '2') =>
    renderHook(
      (props: { userId: string | null; projectId: string }) =>
        useUserProjectPref('board', props.userId, props.projectId, parse),
      { wrapper, initialProps: { userId, projectId } }
    );
}
type Rendered = ReturnType<
  typeof renderHook<
    [number, (change: (n: number) => number) => void, boolean],
    { userId: string | null; projectId: string }
  >
>;

function deferred(): { promise: Promise<void>; resolve: () => void; reject: () => void } {
  let resolve = (): void => undefined;
  let reject = (): void => undefined;
  const promise = new Promise<void>((yes, no) => {
    resolve = () => yes();
    reject = () => no(new Error('refused'));
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  signIn(7);
  localStorage.clear();
  account.saved.clear();
  toast.error.mockReset();
  account.get.mockReset().mockImplementation(async (scope: Scope) => ({
    settings: account.saved.get(at(scope)),
  }));
  account.put.mockReset().mockImplementation(async (req: Scope & { settings: string }) => {
    account.saved.set(at(req), req.settings);
    return {};
  });
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe('useUserProjectPref', () => {
  it('shows a second browser with nothing stored what the first one chose', async () => {
    const first = (await openBrowser())();
    await waitFor(() => expect(first.result.current[2]).toBe(true));
    act(() => first.result.current[1](() => 7));
    await waitFor(() => expect(account.saved.get('board/2')).toBe('7'));
    first.unmount();
    localStorage.clear();

    const second = (await openBrowser())();
    await waitFor(() => expect(second.result.current[0]).toBe(7));
  });

  it('is not ready until the account answers, so no wrong layout is drawn', async () => {
    account.saved.set('board/2', '7');
    const answer = deferred();
    account.get.mockImplementation(async (scope: Scope) => {
      await answer.promise;
      return { settings: account.saved.get(at(scope)) };
    });
    const { result } = (await openBrowser())();
    expect(result.current[2]).toBe(false);

    await act(async () => answer.resolve());
    await waitFor(() => expect(result.current[2]).toBe(true));
    expect(result.current[0]).toBe(7);
  });

  it('shows the last known value at once, then the account value', async () => {
    account.saved.set('board/2', '7');
    const before = (await openBrowser())();
    await waitFor(() => expect(before.result.current[0]).toBe(7));
    before.unmount();

    account.saved.set('board/2', '9');
    const { result } = (await openBrowser())();
    expect(result.current[0]).toBe(7);
    expect(result.current[2]).toBe(true);
    await waitFor(() => expect(result.current[0]).toBe(9));
  });

  it('ignores and removes what browsers kept before the account did', async () => {
    const old = [
      'flow:board:view:1:2',
      'flow:board:groupBy:2',
      'flow:list:columns:1:2',
      'flow:list:groupBy:2',
    ];
    old.forEach((key) => localStorage.setItem(key, '5'));
    localStorage.setItem('flow:board:filters:2', 'kept');

    const { result } = (await openBrowser())();
    await waitFor(() => expect(result.current[2]).toBe(true));
    expect(result.current[0]).toBe(0);
    old.forEach((key) => expect(localStorage.getItem(key)).toBeNull());
    expect(localStorage.getItem('flow:board:filters:2')).toBe('kept');
    expect(account.put).not.toHaveBeenCalled();
  });

  it('keeps a change on screen and says so when it could not be saved', async () => {
    account.saved.set('board/2', '3');
    const { result } = (await openBrowser())();
    await waitFor(() => expect(result.current[0]).toBe(3));
    account.put.mockRejectedValue(new Error('offline'));

    act(() => result.current[1](() => 8));
    await waitFor(() => expect(toast.error).toHaveBeenCalledTimes(1));
    expect(result.current[0]).toBe(8);

    // Coming back to the window must not take it away either.
    await act(async () => {
      window.dispatchEvent(new Event('visibilitychange'));
    });
    expect(result.current[0]).toBe(8);

    // This browser only remembers what the account holds.
    const reopened = (await openBrowser())();
    expect(reopened.result.current[0]).toBe(3);
  });

  it('sends changes one at a time and ends on the newest', async () => {
    const { result } = (await openBrowser())();
    await waitFor(() => expect(result.current[2]).toBe(true));
    const slow = deferred();
    account.put.mockImplementationOnce(async (req: Scope & { settings: string }) => {
      await slow.promise;
      account.saved.set(at(req), req.settings);
      return {};
    });

    act(() => result.current[1]((n) => n + 1));
    act(() => result.current[1]((n) => n + 1));
    act(() => result.current[1]((n) => n + 1));
    expect(account.put).toHaveBeenCalledTimes(1);

    await act(async () => slow.resolve());
    await waitFor(() => expect(account.saved.get('board/2')).toBe('3'));
    expect(account.put).toHaveBeenCalledTimes(2);
    expect(result.current[0]).toBe(3);
  });

  it('does not let an answer that was on its way undo a change', async () => {
    account.saved.set('board/2', '1');
    const slow = deferred();
    account.get.mockImplementationOnce(async () => {
      await slow.promise;
      return { settings: '1' };
    });
    const { result } = (await openBrowser())();
    await waitFor(() => expect(account.get).toHaveBeenCalledTimes(1));
    act(() => result.current[1](() => 6));
    await act(async () => slow.resolve());
    await waitFor(() => expect(account.saved.get('board/2')).toBe('6'));
    expect(result.current[0]).toBe(6);
    expect(localStorage.getItem('flow:account-view:board:7:1:2')).toBe('6');
  });

  it('picks up another device when the window is focused again', async () => {
    account.saved.set('board/2', '1');
    const { result } = (await openBrowser())();
    await waitFor(() => expect(result.current[0]).toBe(1));
    account.saved.set('board/2', '2');
    await act(async () => {
      window.dispatchEvent(new Event('visibilitychange'));
    });
    await waitFor(() => expect(result.current[0]).toBe(2));
  });

  it('falls back to the default when the account cannot be read', async () => {
    account.get.mockRejectedValue(new Error('500'));
    const { result } = (await openBrowser())();
    await waitFor(() => expect(result.current[2]).toBe(true));
    expect(result.current[0]).toBe(0);
  });

  it('puts a change made after a failed load on top of what the account holds', async () => {
    account.saved.set('board/2', '40');
    account.get.mockRejectedValueOnce(new Error('500'));
    const { result } = (await openBrowser())();
    await waitFor(() => expect(result.current[2]).toBe(true));

    account.get.mockRejectedValueOnce(new Error('500'));
    act(() => result.current[1]((n) => n + 1));
    await waitFor(() => expect(toast.error).toHaveBeenCalledTimes(1));
    expect(result.current[0]).toBe(1);
    expect(account.put).not.toHaveBeenCalled();

    // The next one takes the first with it, and the screen shows all of it.
    act(() => result.current[1]((n) => n + 2));
    await waitFor(() => expect(account.saved.get('board/2')).toBe('43'));
    await waitFor(() => expect(result.current[0]).toBe(43));
    expect(account.put).toHaveBeenCalledTimes(1);
  });

  it('stays drawn while it asks again after a failed load', async () => {
    account.get.mockRejectedValueOnce(new Error('500'));
    const { result } = (await openBrowser())();
    await waitFor(() => expect(result.current[2]).toBe(true));
    const slow = deferred();
    account.get.mockImplementationOnce(async () => {
      await slow.promise;
      return { settings: '5' };
    });
    await act(async () => {
      window.dispatchEvent(new Event('visibilitychange'));
    });
    await waitFor(() => expect(account.get).toHaveBeenCalledTimes(2));
    expect(result.current[2]).toBe(true);
    await act(async () => slow.resolve());
    await waitFor(() => expect(result.current[0]).toBe(5));
  });

  it('keeps people and projects apart', async () => {
    account.saved.set('board/3', '9');
    const { result, rerender } = (await openBrowser())('1', '3');
    await waitFor(() => expect(result.current[0]).toBe(9));
    rerender({ userId: '1', projectId: '4' });
    expect(result.current[0]).toBe(0);
    rerender({ userId: '5', projectId: '3' });
    expect(result.current[0]).toBe(0);
    expect(result.current[2]).toBe(false);
  });

  it('does not show the copy kept under another business', async () => {
    account.saved.set('board/2', '7');
    const first = (await openBrowser())();
    await waitFor(() => expect(first.result.current[0]).toBe(7));
    first.unmount();

    signIn(8);
    const { result } = (await openBrowser())();
    expect(result.current[2]).toBe(false);
    expect(result.current[0]).toBe(0);
  });

  it('asks and saves nothing before the user is known, but still changes', async () => {
    const { result } = (await openBrowser())(null);
    expect(result.current[2]).toBe(true);
    act(() => result.current[1]((n) => n + 4));
    expect(result.current[0]).toBe(4);
    expect(account.get).not.toHaveBeenCalled();
    expect(account.put).not.toHaveBeenCalled();
    expect(localStorage.length).toBe(0);
  });

  it('saves nothing when a change keeps the value', async () => {
    const { result } = (await openBrowser())();
    await waitFor(() => expect(result.current[2]).toBe(true));
    act(() => result.current[1]((n) => n));
    expect(account.put).not.toHaveBeenCalled();
  });

  it('works when this browser blocks storage', async () => {
    account.saved.set('board/2', '7');
    const blocked = (): never => {
      throw new Error('blocked');
    };
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(blocked);
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(blocked);
    const { result } = (await openBrowser())();
    await waitFor(() => expect(result.current[0]).toBe(7));
  });
});

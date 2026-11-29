// @vitest-environment happy-dom
import React from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

type Listener = (event: { type: string; data?: unknown }) => void;
type StatusListener = (status: string) => void;

const realtime = vi.hoisted(() => ({
  topics: new Map<string, Listener>(),
  statuses: [] as StatusListener[],
  options: null as null | { url: string; getTicket: () => Promise<string | null> },
  unsubscribe: vi.fn(),
  unsubscribeStatus: vi.fn(),
  fetch: vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  getOneKitApiBaseUrl: () => 'https://api.example.test/',
  createOneKitFetch: () => realtime.fetch,
  getRealtimeClient: (options: { url: string; getTicket: () => Promise<string | null> }) => {
    realtime.options = options;
    return {
      subscribe: (topic: string, listener: Listener) => {
        realtime.topics.set(topic, listener);
        return realtime.unsubscribe;
      },
      subscribeStatus: (listener: StatusListener) => {
        realtime.statuses.push(listener);
        return realtime.unsubscribeStatus;
      },
    };
  },
}));

import { useLiveNotifications, useTitleCount } from './live';

const swTarget = new EventTarget();

const mount = (userId: string | undefined) => {
  const queryClient = new QueryClient();
  const invalidate = vi.spyOn(queryClient, 'invalidateQueries').mockResolvedValue();
  function Probe() {
    useLiveNotifications(userId);
    return null;
  }
  const view = render(
    <QueryClientProvider client={queryClient}>
      <Probe />
    </QueryClientProvider>
  );
  return { invalidate, ...view };
};

const keys = (invalidate: ReturnType<typeof vi.spyOn>) =>
  invalidate.mock.calls.map((call) => (call[0] as { queryKey: string[] }).queryKey[0]);

beforeEach(() => {
  vi.clearAllMocks();
  realtime.topics.clear();
  realtime.statuses = [];
  realtime.options = null;
  Object.defineProperty(navigator, 'serviceWorker', { value: swTarget, configurable: true });
});

afterEach(() => {
  Reflect.deleteProperty(navigator, 'serviceWorker');
});

describe('useLiveNotifications', () => {
  it('opens nothing before the person is known', () => {
    mount(undefined);
    expect(realtime.options).toBeNull();
  });

  it('listens on the person’s own topic over the dash socket', () => {
    mount('42');
    expect(realtime.options?.url).toBe('wss://api.example.test/dash/ws');
    expect([...realtime.topics.keys()]).toEqual(['user:42']);
  });

  it('refreshes the bell and Flow’s inbox on a notification event only', () => {
    const { invalidate } = mount('42');
    const listener = realtime.topics.get('user:42')!;

    act(() => listener({ type: 'task.updated' }));
    expect(invalidate).not.toHaveBeenCalled();

    act(() => listener({ type: 'notification.created' }));
    expect(keys(invalidate)).toEqual(['notifications', 'flow-notifications']);
  });

  it('catches up after a reconnect, not on the first connect', () => {
    const { invalidate } = mount('42');
    const status = realtime.statuses[0];

    act(() => status('connecting'));
    act(() => status('connected'));
    expect(invalidate).not.toHaveBeenCalled();

    act(() => status('reconnecting'));
    act(() => status('connected'));
    expect(keys(invalidate)).toEqual(['notifications', 'flow-notifications']);
  });

  it('refreshes when the service worker held a push back for this tab', () => {
    const { invalidate } = mount('42');
    act(() => {
      swTarget.dispatchEvent(new MessageEvent('message', { data: { type: 'something-else' } }));
    });
    expect(invalidate).not.toHaveBeenCalled();
    act(() => {
      swTarget.dispatchEvent(new MessageEvent('message', { data: { type: 'rtylr-notification' } }));
    });
    expect(invalidate).toHaveBeenCalledTimes(2);
  });

  it('lets go of everything on unmount', () => {
    const { invalidate, unmount } = mount('42');
    unmount();
    expect(realtime.unsubscribe).toHaveBeenCalled();
    expect(realtime.unsubscribeStatus).toHaveBeenCalled();
    swTarget.dispatchEvent(new MessageEvent('message', { data: { type: 'rtylr-notification' } }));
    expect(invalidate).not.toHaveBeenCalled();
  });

  it('asks for a ticket by POST, and gives none when the server says no', async () => {
    mount('42');
    realtime.fetch.mockResolvedValueOnce(
      new Response(JSON.stringify({ ticket: 't-1' }), { status: 200 })
    );
    await expect(realtime.options!.getTicket()).resolves.toBe('t-1');
    expect(realtime.fetch).toHaveBeenCalledWith(
      'https://api.example.test/dash/ws-ticket',
      expect.objectContaining({ method: 'POST' })
    );

    realtime.fetch.mockResolvedValueOnce(new Response('{}', { status: 401 }));
    await expect(realtime.options!.getTicket()).resolves.toBeNull();
    realtime.fetch.mockRejectedValueOnce(new Error('offline'));
    await expect(realtime.options!.getTicket()).resolves.toBeNull();
    realtime.fetch.mockResolvedValueOnce(new Response('{"ticket":7}', { status: 200 }));
    await expect(realtime.options!.getTicket()).resolves.toBeNull();
  });
});

describe('useTitleCount', () => {
  function Title({ count }: { count: number }) {
    useTitleCount(count);
    return null;
  }

  it('puts the unread count in front of the page title and keeps it there', async () => {
    document.head.innerHTML = '<title>Orders</title>';
    const view = render(<Title count={3} />);
    expect(document.title).toBe('(3) Orders');

    // A page changes its title: the count stays in front.
    document.title = 'Customers';
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(document.title).toBe('(3) Customers');

    view.rerender(<Title count={120} />);
    expect(document.title).toBe('(99+) Customers');

    view.rerender(<Title count={0} />);
    expect(document.title).toBe('Customers');

    view.rerender(<Title count={2} />);
    view.unmount();
    expect(document.title).toBe('Customers');
  });
});

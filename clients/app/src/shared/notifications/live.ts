import { useEffect, useRef } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import {
  createOneKitFetch,
  getOneKitApiBaseUrl,
  getRealtimeClient,
  type RealtimeEvent,
  type RealtimeStatus,
} from '@voxire/api';

// The Portal's live channel. /dash/ws and /flow/ws serve the same hub with
// the same topic rules, and the realtime client is one per page, so whichever
// opens first (this, or Flow's) carries both the bell and Flow's boards.

const oneKitFetch = createOneKitFetch('dash');

async function dashTicket(): Promise<string | null> {
  const baseUrl = getOneKitApiBaseUrl().replace(/\/$/, '');
  try {
    const response = await oneKitFetch(`${baseUrl}/dash/ws-ticket`, {
      method: 'POST',
      headers: { Accept: 'application/json' },
    });
    if (!response.ok) return null;
    const body: unknown = await response.json();
    const ticket = body && typeof body === 'object' ? (body as { ticket?: unknown }).ticket : null;
    return typeof ticket === 'string' && ticket ? ticket : null;
  } catch {
    return null;
  }
}

function dashSocketUrl(): string {
  const url = new URL(
    `${getOneKitApiBaseUrl().replace(/\/$/, '')}/dash/ws`,
    window.location.origin
  );
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
  return url.toString();
}

const NOTIFICATION_KEYS = [['notifications'], ['flow-notifications']] as const;

/**
 * Keeps the bell current on every Portal page: a new or changed notification
 * refreshes it at once, and so does a push the service worker held back
 * because this tab was in front.
 */
export function useLiveNotifications(userId: string | undefined): void {
  const qc = useQueryClient();
  const previous = useRef<RealtimeStatus | null>(null);

  useEffect(() => {
    if (!userId || typeof window === 'undefined') return;
    const refresh = () => {
      for (const queryKey of NOTIFICATION_KEYS) void qc.invalidateQueries({ queryKey });
    };
    const client = getRealtimeClient({ url: dashSocketUrl(), getTicket: dashTicket });
    const unsubscribe = client.subscribe(`user:${userId}`, (event: RealtimeEvent) => {
      if (event.type.startsWith('notification.')) refresh();
    });
    // Events missed while the socket was down are not replayed: catch up.
    const unsubscribeStatus = client.subscribeStatus((status) => {
      if (status === 'connected' && previous.current === 'reconnecting') refresh();
      previous.current = status;
    });
    const onMessage = (event: MessageEvent) => {
      if (event.data && event.data.type === 'rtylr-notification') refresh();
    };
    navigator.serviceWorker?.addEventListener('message', onMessage);
    return () => {
      unsubscribe();
      unsubscribeStatus();
      navigator.serviceWorker?.removeEventListener('message', onMessage);
    };
  }, [userId, qc]);
}

const COUNT_PREFIX = /^\(\d+\+?\) /;

/** Shows the unread count in the tab title, as "(3) Notifications". */
export function useTitleCount(count: number): void {
  useEffect(() => {
    if (typeof document === 'undefined') return;
    const label = count > 99 ? '99+' : String(count);
    const apply = () => {
      const base = document.title.replace(COUNT_PREFIX, '');
      const next = count > 0 ? `(${label}) ${base}` : base;
      if (document.title !== next) document.title = next;
    };
    apply();
    // Pages set their own titles; keep the count in front of whatever they set.
    const title = document.querySelector('title');
    const observer = title ? new MutationObserver(apply) : null;
    if (title && observer)
      observer.observe(title, { childList: true, characterData: true, subtree: true });
    return () => {
      observer?.disconnect();
      document.title = document.title.replace(COUNT_PREFIX, '');
    };
  }, [count]);
}

import { notificationClient } from '../lib/clients';

// Notification pushes for this browser, through public/portal-sw.js. Every
// step can fail quietly: the bell keeps working without them.

export const PORTAL_SW_URL = '/portal-sw.js';

export type PushState = 'unsupported' | 'ios-tab' | 'blocked' | 'off' | 'on';

export function pushSupported(): boolean {
  return (
    typeof window !== 'undefined' &&
    'serviceWorker' in navigator &&
    'PushManager' in window &&
    'Notification' in window
  );
}

/**
 * An iPhone or iPad browser tab. iOS gives Web Push only to a site added to the
 * home screen. iPadOS reports a Mac, told apart by its touch screen.
 */
export function iosTabWithoutPush(): boolean {
  if (typeof navigator === 'undefined' || pushSupported()) return false;
  const agent = navigator.userAgent;
  return (
    /iPhone|iPad|iPod/.test(agent) || (/Macintosh/.test(agent) && navigator.maxTouchPoints > 1)
  );
}

/** The VAPID key as the browser wants it. */
export function keyBytes(base64Url: string): Uint8Array {
  const padded = base64Url.replace(/-/g, '+').replace(/_/g, '/');
  const raw = atob(padded + '='.repeat((4 - (padded.length % 4)) % 4));
  return Uint8Array.from(raw, (c) => c.charCodeAt(0));
}

async function registration(): Promise<ServiceWorkerRegistration | undefined> {
  if (!pushSupported()) return undefined;
  return navigator.serviceWorker.getRegistration(PORTAL_SW_URL);
}

/** Where push stands for this browser right now. */
export async function currentPushState(): Promise<PushState> {
  if (iosTabWithoutPush()) return 'ios-tab';
  if (!pushSupported()) return 'unsupported';
  if (Notification.permission === 'denied') return 'blocked';
  const reg = await registration();
  const sub = reg ? await reg.pushManager.getSubscription() : null;
  return sub && Notification.permission === 'granted' ? 'on' : 'off';
}

/**
 * Asks for permission, subscribes this browser and tells the server.
 * Returns the resulting state: 'blocked' when the person said no.
 */
export async function enablePush(publicKey: string): Promise<PushState> {
  if (!pushSupported()) return iosTabWithoutPush() ? 'ios-tab' : 'unsupported';
  const permission = await Notification.requestPermission();
  if (permission !== 'granted') return permission === 'denied' ? 'blocked' : 'off';
  const reg = await navigator.serviceWorker.register(PORTAL_SW_URL, { scope: '/' });
  await navigator.serviceWorker.ready;
  let sub = await reg.pushManager.getSubscription();
  if (!sub) {
    sub = await reg.pushManager.subscribe({
      userVisibleOnly: true,
      applicationServerKey: keyBytes(publicKey) as BufferSource,
    });
  }
  const json = sub.toJSON();
  await notificationClient.registerPushSubscription({
    endpoint: sub.endpoint,
    p256dh: json.keys?.p256dh ?? '',
    auth: json.keys?.auth ?? '',
  });
  return 'on';
}

/** Stops pushes to this browser, on the server and in the browser. */
export async function disablePush(): Promise<PushState> {
  const reg = await registration();
  const sub = reg ? await reg.pushManager.getSubscription() : null;
  if (sub) {
    await notificationClient
      .removePushSubscription({ endpoint: sub.endpoint })
      .catch(() => undefined);
    await sub.unsubscribe().catch(() => false);
  }
  return currentPushState();
}

/** Runs a clean-up that must never hold the person up, or stop them. */
async function forAMoment(cleanUp: Promise<unknown>, timeoutMs: number): Promise<void> {
  try {
    await Promise.race([cleanUp, new Promise((resolve) => window.setTimeout(resolve, timeoutMs))]);
  } catch {
    // Getting in or out matters more.
  }
}

async function unsubscribeBrowser(): Promise<void> {
  const reg = await registration();
  const sub = reg ? await reg.pushManager.getSubscription() : null;
  await sub?.unsubscribe();
}

/**
 * When someone else has signed in: this browser stops getting the previous
 * person's pushes. Only the browser can be told, since the server takes the
 * subscription from its owner alone; it drops it at the next push, refused as gone.
 */
export function dropPreviousPersonPush(timeoutMs = 1500): Promise<void> {
  return forAMoment(unsubscribeBrowser(), timeoutMs);
}

/**
 * Before signing out: this browser stops getting the person's pushes. Never
 * holds sign-out up for more than a moment.
 */
export function disablePushBeforeSignOut(timeoutMs = 1500): Promise<void> {
  return forAMoment(disablePush(), timeoutMs);
}

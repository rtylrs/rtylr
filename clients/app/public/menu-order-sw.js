// Service worker for the public menu's order page: shows the order's steps
// (accepted, preparing, ready, cancelled) on a locked phone. Registered only
// for the order pages, beside portal-sw.js at the root; it has no fetch
// handler, so it never serves or caches pages. The page stores each order's
// notification text, in the visitor's language, and its own address; see
// src/modules/public-menu/shared/lib/orderPush.ts and
// src/modules/pager/shared/lib/pushAlerts.ts.

const PUSH_TEXT_CACHE = 'menu-order-push-text';
const TEXT_PREFIX = '/menu-order-push/';
const VIBRATION = [600, 250, 600, 250, 600, 250, 600];
const ICON = '/favicon/android-chrome-192x192.png';

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));

/** Only pages on this origin are opened; anything else opens the worker's scope. */
function sameOriginUrl(value) {
  try {
    const url = new URL(value, self.location.origin);
    if (url.origin === self.location.origin) return url.href;
  } catch {
    // fall through
  }
  return self.registration.scope;
}

async function storedText(token) {
  try {
    const cache = await caches.open(PUSH_TEXT_CACHE);
    const stored = await cache.match(`${TEXT_PREFIX}${token}`);
    return stored ? await stored.json() : null;
  } catch {
    return null;
  }
}

self.addEventListener('push', (event) => {
  let message = null;
  try {
    message = event.data ? event.data.json() : null;
  } catch {
    message = null;
  }
  if (!message || typeof message.token !== 'string') return;
  event.waitUntil(
    storedText(message.token).then((text) => {
      const kind = text && text[message.kind];
      const title = kind && kind.title ? kind.title : message.label || message.venue || '';
      return self.registration.showNotification(title, {
        body: kind && kind.title ? kind.body : message.venue || '',
        // One notification per order: each step replaces the last and, with
        // renotify, rings and vibrates again.
        tag: `pager-${message.token}`,
        renotify: true,
        // Only a ready order stays until tapped; other steps are a passing notice.
        requireInteraction: message.kind === 'ready' || message.kind === 'remind',
        vibrate: VIBRATION,
        icon: ICON,
        badge: ICON,
        data: { url: sameOriginUrl(text && text.url) },
      });
    })
  );
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const url = sameOriginUrl(event.notification.data && event.notification.data.url);
  event.waitUntil(
    self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then((windows) => {
      const open = windows.find((client) => client.url === url);
      if (open) return open.focus();
      return self.clients.openWindow(url);
    })
  );
});

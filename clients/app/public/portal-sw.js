/* RTYLR Portal service worker: notification pushes only.
 *
 * A push is shown unless a Portal tab is focused right now, where the bell has
 * it already: like Slack, someone at their desk is not buzzed twice. Tapping a
 * notification focuses an open Portal tab on the record, or opens one.
 * Nothing is cached; the Portal works the same with or without this worker.
 */

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));

const ICON = '/favicon/android-chrome-192x192.png';

/** Only links on this origin are opened; anything else falls back to the bell. */
function safeUrl(value) {
  try {
    const url = new URL(value, self.location.origin);
    if (url.origin === self.location.origin) return url.href;
  } catch {
    // fall through
  }
  return new URL('/notifications', self.location.origin).href;
}

self.addEventListener('push', (event) => {
  let data = {};
  try {
    data = event.data ? event.data.json() : {};
  } catch {
    data = {};
  }
  const title = typeof data.title === 'string' && data.title ? data.title : 'RTYLR';
  event.waitUntil(
    self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then((windows) => {
      const looking = windows.some(
        (client) => client.focused && client.visibilityState === 'visible'
      );
      if (looking) {
        // The open tab shows it in the bell; tell it to refresh now.
        windows.forEach((client) => client.postMessage({ type: 'rtylr-notification' }));
        return undefined;
      }
      return self.registration.showNotification(title, {
        body: typeof data.body === 'string' ? data.body : '',
        tag: typeof data.tag === 'string' ? data.tag : 'rtylr',
        lang: data.lang === 'ar' || data.lang === 'fr' ? data.lang : 'en',
        dir: data.dir === 'rtl' ? 'rtl' : 'ltr',
        icon: ICON,
        badge: ICON,
        data: { url: safeUrl(data.url || '/notifications') },
      });
    })
  );
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const target = safeUrl(event.notification.data && event.notification.data.url);
  event.waitUntil(
    self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then((windows) => {
      const portal = windows.find((client) => new URL(client.url).origin === self.location.origin);
      if (portal) {
        return portal
          .focus()
          .then((client) => (client && 'navigate' in client ? client.navigate(target) : undefined));
      }
      return self.clients.openWindow(target);
    })
  );
});

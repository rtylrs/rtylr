import React from 'react';
import { act, renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  FAKE_SUBSCRIPTION,
  installFakePushBrowser,
  type FakePushBrowser,
} from '../testing/fakePushBrowser';

const api = vi.hoisted(() => ({ getPushKey: vi.fn(), subscribePush: vi.fn() }));
vi.mock('./clients', () => ({ publicPagerClient: api }));

// URL-safe base64 of the bytes 1..65, the shape of a VAPID public key.
const KEY_BYTES = Uint8Array.from({ length: 65 }, (_, i) => i + 1);
const PUBLIC_KEY = btoa(String.fromCharCode(...KEY_BYTES))
  .replace(/\+/g, '-')
  .replace(/\//g, '_')
  .replace(/=+$/, '');
const TEXT = {
  ready: { title: 'Order 42 is ready', body: 'Collect it at the counter of Acme.' },
  remind: { title: 'Order 42 is waiting for you', body: 'Acme is calling your number again.' },
  confirmed: { title: 'Order 42 accepted', body: 'Acme accepted your order.' },
  preparing: { title: 'Order 42 is being prepared', body: 'Acme started on your order.' },
  cancelled: { title: 'Order 42 was cancelled', body: 'Acme cancelled your order.' },
  eta: { title: 'New time for order 42', body: 'Acme updated when your order will be ready.' },
};
// The menu order page's worker, on the menu's own origin.
const MENU_CHANNEL = {
  swUrl: '/menu-order-sw.js',
  scope: '/order-status/',
  textCache: 'menu-order-push-text',
  textPrefix: '/menu-order-push/',
};
const MENU_PAGE = 'https://acme.rtylr.com/order-status/9?pager_token=tok-1';

let browser: FakePushBrowser;

// Each test gets fresh module state: the cached key and any open prompt.
async function load() {
  vi.resetModules();
  return import('./pushAlerts');
}

beforeEach(() => {
  browser = installFakePushBrowser();
  api.getPushKey.mockReset().mockResolvedValue({ publicKey: PUBLIC_KEY });
  api.subscribePush.mockReset().mockResolvedValue({});
});

afterEach(() => {
  browser.restore();
});

describe('asking for notification permission', () => {
  it('asks synchronously, inside the tap, when the server has push on', async () => {
    const { askPushPermission } = await load();

    askPushPermission(PUBLIC_KEY);

    expect(browser.requestPermission).toHaveBeenCalledTimes(1);
  });

  it('stays silent without a server key', async () => {
    const { askPushPermission } = await load();

    askPushPermission('');

    expect(browser.requestPermission).not.toHaveBeenCalled();
  });

  it('asks immediately via askPushPermissionNow without waiting for the server key', async () => {
    const { askPushPermissionNow } = await load();

    void askPushPermissionNow();

    expect(browser.requestPermission).toHaveBeenCalledTimes(1);
  });

  it('does not ask again once the visitor has answered', async () => {
    const { askPushPermission } = await load();
    for (const answered of ['granted', 'denied'] as const) {
      browser.setPermission(answered);
      askPushPermission(PUBLIC_KEY);
    }
    expect(browser.requestPermission).not.toHaveBeenCalled();
  });

  it('stays silent on a browser without Web Push, such as an iPhone Safari tab', async () => {
    browser.restore();
    const { askPushPermission, loadPushKey } = await load();

    askPushPermission(PUBLIC_KEY);

    expect(await loadPushKey()).toBe('');
    expect(api.getPushKey).not.toHaveBeenCalled();
  });
});

describe('following a ticket by push', () => {
  it('subscribes with the server key once permission is granted and tells the server', async () => {
    browser.setPermission('granted');
    const { followTicketByPush } = await load();

    await expect(
      followTicketByPush({ publicKey: PUBLIC_KEY, token: 'tok-1', text: TEXT })
    ).resolves.toBe(true);

    expect(browser.register).toHaveBeenCalledWith('/pager-sw.js', { scope: '/t/' });
    expect(browser.subscribe).toHaveBeenCalledWith({
      userVisibleOnly: true,
      applicationServerKey: KEY_BYTES,
    });
    expect(api.subscribePush).toHaveBeenCalledWith({
      publicToken: 'tok-1',
      endpoint: FAKE_SUBSCRIPTION.endpoint,
      p256dh: FAKE_SUBSCRIPTION.keys.p256dh,
      auth: FAKE_SUBSCRIPTION.keys.auth,
    });
    // Where entrypoints/rennili/public/pager-sw.js reads the text in the visitor's language.
    expect(await browser.storedText('/t/tok-1')).toEqual(TEXT);
  });

  it('waits for the prompt opened by the tap', async () => {
    const { askPushPermission, followTicketByPush } = await load();
    let answer: (permission: NotificationPermission) => void = () => undefined;
    browser.requestPermission.mockReturnValue(new Promise((resolve) => (answer = resolve)));

    askPushPermission(PUBLIC_KEY);
    const following = followTicketByPush({ publicKey: PUBLIC_KEY, token: 'tok-1', text: TEXT });
    await Promise.resolve();
    expect(browser.register).not.toHaveBeenCalled();

    browser.setPermission('granted');
    answer('granted');
    await expect(following).resolves.toBe(true);
    expect(api.subscribePush).toHaveBeenCalledTimes(1);
  });

  it('does nothing when permission is refused or was never asked', async () => {
    const { followTicketByPush } = await load();
    for (const permission of ['default', 'denied'] as const) {
      browser.setPermission(permission);
      await expect(
        followTicketByPush({ publicKey: PUBLIC_KEY, token: 'tok-1', text: TEXT })
      ).resolves.toBe(false);
    }
    expect(browser.register).not.toHaveBeenCalled();
    expect(api.subscribePush).not.toHaveBeenCalled();
  });

  it('does nothing while the server has push off', async () => {
    browser.setPermission('granted');
    const { followTicketByPush } = await load();

    await expect(followTicketByPush({ publicKey: '', token: 'tok-1', text: TEXT })).resolves.toBe(
      false
    );

    expect(browser.register).not.toHaveBeenCalled();
  });

  it('reuses this browser subscription, and replaces one made with an old server key', async () => {
    browser.setPermission('granted');
    const { followTicketByPush } = await load();

    browser.setExisting(KEY_BYTES);
    await followTicketByPush({ publicKey: PUBLIC_KEY, token: 'tok-1', text: TEXT });
    expect(browser.subscribe).not.toHaveBeenCalled();
    expect(api.subscribePush).toHaveBeenCalledTimes(1);

    browser.setExisting(new Uint8Array(65));
    await followTicketByPush({ publicKey: PUBLIC_KEY, token: 'tok-1', text: TEXT });
    expect(browser.unsubscribe).toHaveBeenCalledTimes(1);
    expect(browser.subscribe).toHaveBeenCalledTimes(1);
  });
});

describe('following a ticket from another origin', () => {
  it("registers that origin's worker on its own scope and leaves the text where it looks", async () => {
    browser.setPermission('granted');
    const { followTicketByPush } = await load();
    const text = { ...TEXT, url: MENU_PAGE };

    await expect(
      followTicketByPush({ publicKey: PUBLIC_KEY, token: 'tok-1', text, channel: MENU_CHANNEL })
    ).resolves.toBe(true);

    expect(browser.register).toHaveBeenCalledWith('/menu-order-sw.js', {
      scope: '/order-status/',
    });
    expect(browser.register).not.toHaveBeenCalledWith('/pager-sw.js', expect.anything());
    expect(caches.open).toHaveBeenCalledWith('menu-order-push-text');
    // public/menu-order-sw.js reads the text and the page to open from here.
    expect(await browser.storedText('/menu-order-push/tok-1')).toEqual(text);
    expect(api.subscribePush).toHaveBeenCalledWith(
      expect.objectContaining({ publicToken: 'tok-1', endpoint: FAKE_SUBSCRIPTION.endpoint })
    );
  });

  it('shows its local notification through that worker, opening the order page, and closes it', async () => {
    browser.setPermission('granted');
    const { closeTicketNotification, showTicketNotification } = await load();

    await showTicketNotification({
      token: 'tok-1',
      ...TEXT.confirmed,
      channel: MENU_CHANNEL,
      url: MENU_PAGE,
    });
    await closeTicketNotification('tok-1', MENU_CHANNEL);

    expect(browser.register).toHaveBeenCalledWith('/menu-order-sw.js', {
      scope: '/order-status/',
    });
    expect(browser.showNotification).toHaveBeenCalledWith(
      'Order 42 accepted',
      expect.objectContaining({ tag: 'pager-tok-1', data: { url: MENU_PAGE } })
    );
    expect(navigator.serviceWorker.getRegistration).toHaveBeenCalledWith('/order-status/');
  });
});

describe('the screens push key', () => {
  async function renderKey(sandbox: boolean) {
    const { usePushKey } = await load();
    // After load(): the same pagerClients module the hook reads.
    const { PagerClientsProvider } = await import('./pagerClients');
    const value = { publicClient: api as never, staffClient: api as never, sandbox };
    return renderHook(() => usePushKey(), {
      wrapper: ({ children }: { children: React.ReactNode }) =>
        React.createElement(PagerClientsProvider, { value }, children),
    });
  }

  it('loads the server key outside the demo', async () => {
    const { result } = await renderKey(false);

    await waitFor(() => expect(result.current).toBe(PUBLIC_KEY));
  });

  it('stays empty in the demo, without asking the server', async () => {
    const { result } = await renderKey(true);

    await act(async () => {
      await Promise.resolve();
    });
    expect(result.current).toBe('');
    expect(api.getPushKey).not.toHaveBeenCalled();
  });
});

describe('local notification vibration fallback and Android WebView detection', () => {
  it('shows a vibrating Service Worker notification when permission is granted', async () => {
    browser.setPermission('granted');
    const { showTicketNotification } = await load();

    await expect(
      showTicketNotification({
        token: 'tok-1',
        title: 'Order 42 is ready',
        body: 'Collect it at the counter of Acme.',
      })
    ).resolves.toBe(true);

    expect(browser.showNotification).toHaveBeenCalledWith(
      'Order 42 is ready',
      expect.objectContaining({
        body: 'Collect it at the counter of Acme.',
        tag: 'pager-tok-1',
        renotify: true,
        requireInteraction: true,
        vibrate: expect.any(Array),
      })
    );
  });

  it('skips local notification when permission is not granted', async () => {
    browser.setPermission('default');
    const { showTicketNotification } = await load();

    await expect(
      showTicketNotification({ token: 'tok-1', title: 'Ready', body: 'Acme' })
    ).resolves.toBe(false);
    expect(browser.showNotification).not.toHaveBeenCalled();
  });

  it('detects social app browsers on an iPhone and builds a Safari link', async () => {
    const originalUA = navigator.userAgent;
    const setAgent = (value: string): void => {
      Object.defineProperty(navigator, 'userAgent', { configurable: true, value });
    };
    try {
      const { iosInAppBrowser, openInSafariUrl } = await load();
      setAgent(
        'Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148 Instagram 350.0.0.0.0'
      );
      expect(iosInAppBrowser()).toBe(true);
      setAgent(
        'Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1'
      );
      expect(iosInAppBrowser()).toBe(false);
      setAgent(
        'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Mobile Safari/537.36 Instagram 350.0.0.0.0'
      );
      expect(iosInAppBrowser()).toBe(false);
      expect(openInSafariUrl('https://rennili.rtylr.com/t/tok-1')).toBe(
        'x-safari-https://rennili.rtylr.com/t/tok-1'
      );
      expect(openInSafariUrl('javascript:alert(1)')).toBeNull();
    } finally {
      setAgent(originalUA);
    }
  });

  it('detects Android in-app WebViews and builds a Chrome intent URL', async () => {
    const originalUA = navigator.userAgent;
    Object.defineProperty(navigator, 'userAgent', {
      configurable: true,
      value:
        'Mozilla/5.0 (Linux; Android 14; Pixel 8; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/120.0.0.0 Mobile Safari/537.36',
    });
    try {
      const { androidWebView, openInChromeUrl } = await load();
      expect(androidWebView()).toBe(true);
      expect(openInChromeUrl('https://rennili.rtylr.com/t/tok-1')).toBe(
        'intent://rennili.rtylr.com/t/tok-1#Intent;scheme=https;package=com.android.chrome;end'
      );
    } finally {
      Object.defineProperty(navigator, 'userAgent', { configurable: true, value: originalUA });
    }
  });
});

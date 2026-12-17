// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const client = vi.hoisted(() => ({
  registerPushSubscription: vi.fn(),
  removePushSubscription: vi.fn(),
}));
vi.mock('../lib/clients', () => ({ notificationClient: client }));

import {
  currentPushState,
  disablePush,
  disablePushBeforeSignOut,
  dropPreviousPersonPush,
  enablePush,
  iosTabWithoutPush,
  keyBytes,
  PORTAL_SW_URL,
} from './push';

type Permission = 'default' | 'granted' | 'denied';

const fakeSubscription = (endpoint = 'https://fcm.googleapis.com/fcm/send/abc') => ({
  endpoint,
  toJSON: () => ({ endpoint, keys: { p256dh: 'P256', auth: 'AUTH' } }),
  unsubscribe: vi.fn().mockResolvedValue(true),
});

let permission: Permission;
let subscription: ReturnType<typeof fakeSubscription> | null;
let registration: {
  pushManager: { getSubscription: ReturnType<typeof vi.fn>; subscribe: ReturnType<typeof vi.fn> };
};
let serviceWorker: {
  getRegistration: ReturnType<typeof vi.fn>;
  register: ReturnType<typeof vi.fn>;
  ready: Promise<unknown>;
};

const install = (withPush = true) => {
  permission = 'default';
  subscription = null;
  registration = {
    pushManager: {
      getSubscription: vi.fn(async () => subscription),
      subscribe: vi.fn(async () => {
        subscription = fakeSubscription();
        return subscription;
      }),
    },
  };
  serviceWorker = {
    getRegistration: vi.fn(async () => registration),
    register: vi.fn(async () => registration),
    ready: Promise.resolve(registration),
  };
  if (withPush) {
    vi.stubGlobal('Notification', {
      get permission() {
        return permission;
      },
      requestPermission: vi.fn(async () => permission),
    });
    vi.stubGlobal('PushManager', function PushManager() {});
    Object.defineProperty(navigator, 'serviceWorker', { value: serviceWorker, configurable: true });
  }
};

const setAgent = (agent: string, touchPoints = 0) => {
  Object.defineProperty(navigator, 'userAgent', { value: agent, configurable: true });
  Object.defineProperty(navigator, 'maxTouchPoints', { value: touchPoints, configurable: true });
};

beforeEach(() => {
  vi.clearAllMocks();
  client.registerPushSubscription.mockResolvedValue({});
  client.removePushSubscription.mockResolvedValue({});
  setAgent('Mozilla/5.0 (X11; Linux x86_64) Chrome/130');
});

afterEach(() => {
  vi.unstubAllGlobals();
  Reflect.deleteProperty(navigator, 'serviceWorker');
  Reflect.deleteProperty(window, 'PushManager');
  Reflect.deleteProperty(window, 'Notification');
});

describe('keyBytes', () => {
  it('decodes an unpadded base64url VAPID key', () => {
    expect(Array.from(keyBytes('-_8'))).toEqual([0xfb, 0xff]);
    expect(Array.from(keyBytes('AQID'))).toEqual([1, 2, 3]);
  });
});

describe('where push stands', () => {
  it('is unsupported in a browser without push', async () => {
    install(false);
    expect(await currentPushState()).toBe('unsupported');
  });

  it('points an iPhone tab, and an iPad posing as a Mac, at the Home Screen', async () => {
    install(false);
    setAgent('Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)');
    expect(await currentPushState()).toBe('ios-tab');
    setAgent('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605', 5);
    expect(iosTabWithoutPush()).toBe(true);
    setAgent('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605', 0);
    expect(iosTabWithoutPush()).toBe(false);
  });

  it('is blocked when the person said no, off without a subscription, on with one', async () => {
    install();
    permission = 'denied';
    expect(await currentPushState()).toBe('blocked');
    permission = 'granted';
    expect(await currentPushState()).toBe('off');
    subscription = fakeSubscription();
    expect(await currentPushState()).toBe('on');
    expect(serviceWorker.getRegistration).toHaveBeenCalledWith(PORTAL_SW_URL);
  });
});

describe('turning push on and off', () => {
  it('asks, subscribes with the server key and tells the server', async () => {
    install();
    (Notification.requestPermission as ReturnType<typeof vi.fn>).mockImplementation(async () => {
      permission = 'granted';
      return permission;
    });

    expect(await enablePush('AQID')).toBe('on');

    expect(serviceWorker.register).toHaveBeenCalledWith(PORTAL_SW_URL, { scope: '/' });
    const options = registration.pushManager.subscribe.mock.calls[0][0];
    expect(options.userVisibleOnly).toBe(true);
    expect(Array.from(options.applicationServerKey as Uint8Array)).toEqual([1, 2, 3]);
    expect(client.registerPushSubscription).toHaveBeenCalledWith({
      endpoint: 'https://fcm.googleapis.com/fcm/send/abc',
      p256dh: 'P256',
      auth: 'AUTH',
    });
  });

  it('reuses a subscription the browser already has', async () => {
    install();
    subscription = fakeSubscription('https://updates.push.services.mozilla.com/wpush/v2/x');
    (Notification.requestPermission as ReturnType<typeof vi.fn>).mockResolvedValue('granted');

    await enablePush('AQID');

    expect(registration.pushManager.subscribe).not.toHaveBeenCalled();
    expect(client.registerPushSubscription).toHaveBeenCalledWith(
      expect.objectContaining({ endpoint: 'https://updates.push.services.mozilla.com/wpush/v2/x' })
    );
  });

  it('subscribes nothing when the person says no or closes the prompt', async () => {
    install();
    (Notification.requestPermission as ReturnType<typeof vi.fn>).mockResolvedValueOnce('denied');
    expect(await enablePush('AQID')).toBe('blocked');
    (Notification.requestPermission as ReturnType<typeof vi.fn>).mockResolvedValueOnce('default');
    expect(await enablePush('AQID')).toBe('off');
    expect(serviceWorker.register).not.toHaveBeenCalled();
    expect(client.registerPushSubscription).not.toHaveBeenCalled();
  });

  it('forgets the browser on the server and in the browser', async () => {
    install();
    permission = 'granted';
    const sub = fakeSubscription();
    subscription = sub;
    sub.unsubscribe.mockImplementation(async () => {
      subscription = null;
      return true;
    });

    expect(await disablePush()).toBe('off');

    expect(client.removePushSubscription).toHaveBeenCalledWith({ endpoint: sub.endpoint });
    expect(sub.unsubscribe).toHaveBeenCalled();
  });

  it('still unsubscribes the browser when the server cannot be reached', async () => {
    install();
    permission = 'granted';
    const sub = fakeSubscription();
    subscription = sub;
    client.removePushSubscription.mockRejectedValue(new Error('offline'));

    await disablePush();

    expect(sub.unsubscribe).toHaveBeenCalled();
  });

  it('never holds sign-out up for long', async () => {
    vi.useFakeTimers();
    try {
      install();
      permission = 'granted';
      subscription = fakeSubscription();
      client.removePushSubscription.mockReturnValue(new Promise(() => undefined));

      let done = false;
      void disablePushBeforeSignOut(1500).then(() => {
        done = true;
      });
      await vi.advanceTimersByTimeAsync(1499);
      expect(done).toBe(false);
      await vi.advanceTimersByTimeAsync(1);
      expect(done).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it("ends another person's pushes in the browser, without asking the server as someone else", async () => {
    install();
    const sub = fakeSubscription();
    subscription = sub;

    await dropPreviousPersonPush();

    expect(sub.unsubscribe).toHaveBeenCalledTimes(1);
    expect(client.removePushSubscription).not.toHaveBeenCalled();
  });

  it('lets the new person in when the browser cannot end them', async () => {
    install();
    serviceWorker.getRegistration.mockRejectedValue(new Error('blocked'));
    await expect(dropPreviousPersonPush()).resolves.toBeUndefined();

    vi.useFakeTimers();
    try {
      serviceWorker.getRegistration.mockReturnValue(new Promise(() => undefined));
      const done = vi.fn();
      void dropPreviousPersonPush(1500).then(done);
      await vi.advanceTimersByTimeAsync(1500);
      expect(done).toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });
});

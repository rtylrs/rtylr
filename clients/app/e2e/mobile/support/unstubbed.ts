import type { Request } from '@playwright/test';
import { expect, type BrowserContext, type Page, type Route } from '../../fixtures';

/** Every host a screen calls for data, the same ones `../../fixtures` blocks. */
const API_HOSTS =
  /localhost:9999|https?:\/\/(?:api\.(?:rtylr|voxire)\.com|[^/]*(?:posthog|sentry)[^/]*)\//;

/** Every request `failAsLeak` refused. */
const leaked = new WeakSet<Request>();

/** How long the network has to stay quiet before a screen counts as done. */
const QUIET_MS = 500;
const SETTLE_TIMEOUT_MS = 20_000;

/** Fails a call no stub answered. The recorder below lists it. */
export function failAsLeak(route: Route): Promise<void> {
  leaked.add(route.request());
  return route.fulfill({
    status: 500,
    json: { error: 'TEST_LEAK', message: `Unstubbed request: ${route.request().url()}` },
  });
}

export interface UnstubbedCalls {
  /** `GET /path?query` for every call no stub answered so far. */
  readonly calls: string[];
  /** Resolves once no request is open and none has started or ended for half a second. */
  settled: () => Promise<void>;
}

/**
 * Records every API call no stub answered and fails it with a 500, so a screen
 * cannot quietly draw its error or empty state.
 *
 * It sits on the context, where any `page.route` wins over it, so it can be
 * installed before or after the stubs. Install it before `page.goto`.
 */
export async function recordUnstubbedCalls(context: BrowserContext): Promise<UnstubbedCalls> {
  const seen: Request[] = [];
  const open = new Set<Request>();
  let lastChange = Date.now();

  context.on('request', (request) => {
    seen.push(request);
    open.add(request);
    lastChange = Date.now();
  });
  const close = (request: Request): void => {
    open.delete(request);
    lastChange = Date.now();
  };
  context.on('requestfinished', close);
  context.on('requestfailed', close);
  // A page load ends the requests of the document it replaces without saying so.
  context.on('response', (response) => {
    const loaded = response.request();
    if (!loaded.isNavigationRequest()) return;
    for (const request of open) {
      const replaced = !request.serviceWorker() && request.frame() === loaded.frame();
      if (replaced && request !== loaded) open.delete(request);
    }
    lastChange = Date.now();
  });
  await context.route(API_HOSTS, failAsLeak);

  const settled = async (): Promise<void> => {
    const from = Date.now();
    await expect
      .poll(
        () => {
          if (open.size > 0) return [...open].map((request) => request.url());
          return Date.now() - Math.max(from, lastChange) >= QUIET_MS ? [] : ['quiet for too short'];
        },
        { message: 'requests still open', intervals: [50], timeout: SETTLE_TIMEOUT_MS }
      )
      .toEqual([]);
  };
  return {
    // Worked out when read, so a call the page gave up on counts too.
    get calls() {
      return seen
        .filter((request) => leaked.has(request))
        .map((request) => {
          const { pathname, search } = new URL(request.url());
          return `${request.method()} ${pathname}${search}`;
        });
    },
    settled,
  };
}

/**
 * Waits for the screen to stop asking, then fails with the calls no stub
 * answered. It does not use `networkidle`, which fires once per document, so it
 * says nothing about what a tap or a timer asks for later.
 */
export async function expectNoUnstubbedCalls(page: Page, recorder: UnstubbedCalls): Promise<void> {
  await page.waitForLoadState('load');
  await recorder.settled();
  expect(recorder.calls, 'API calls no stub answered').toEqual([]);
}

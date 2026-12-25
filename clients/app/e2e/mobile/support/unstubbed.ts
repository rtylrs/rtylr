import type { Request } from '@playwright/test';
import { expect, type BrowserContext, type Page, type Route } from '../../fixtures';

/** Every host a screen calls for data, the same ones `../../fixtures` blocks. */
const API_HOSTS =
  /localhost:9999|https?:\/\/(?:api\.(?:rtylr|voxire)\.com|[^/]*(?:posthog|sentry)[^/]*)\//;

/** Marks an answer that stands in for a missing stub. */
const LEAK_HEADER = 'x-test-leak';

/** How long the network has to stay quiet before a screen counts as done. */
const QUIET_MS = 500;
const SETTLE_TIMEOUT_MS = 20_000;

/** Fails a call no stub answered. The recorder below lists it. */
export function failAsLeak(route: Route): Promise<void> {
  return route.fulfill({
    status: 500,
    headers: { [LEAK_HEADER]: '1' },
    json: { error: 'TEST_LEAK', message: `Unstubbed request: ${route.request().url()}` },
  });
}

export interface UnstubbedCalls {
  /** `GET /path?query` for every call no stub answered. It fills as the page runs. */
  calls: string[];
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
  const calls: string[] = [];
  const open = new Set<Request>();
  let lastChange = Date.now();

  context.on('request', (request) => {
    open.add(request);
    lastChange = Date.now();
  });
  const close = (request: Request): void => {
    open.delete(request);
    lastChange = Date.now();
  };
  context.on('requestfinished', close);
  context.on('requestfailed', close);
  context.on('response', (response) => {
    if (!response.headers()[LEAK_HEADER]) return;
    const url = new URL(response.url());
    calls.push(`${response.request().method()} ${url.pathname}${url.search}`);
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
  return { calls, settled };
}

/**
 * Waits for the screen to stop asking, then fails with the calls no stub
 * answered. `networkidle` alone is not enough: it fires once per document, so
 * it says nothing about what a tap or a timer asks for later.
 */
export async function expectNoUnstubbedCalls(page: Page, recorder: UnstubbedCalls): Promise<void> {
  await page.waitForLoadState('networkidle');
  await recorder.settled();
  expect(recorder.calls, 'API calls no stub answered').toEqual([]);
}

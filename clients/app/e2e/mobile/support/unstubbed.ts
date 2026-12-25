import { expect, type BrowserContext, type Page } from '../../fixtures';

/** Every host a screen calls for data, the same ones `../../fixtures` blocks. */
const API_HOSTS =
  /localhost:9999|https?:\/\/(?:api\.(?:rtylr|voxire)\.com|[^/]*(?:posthog|sentry)[^/]*)\//;

/**
 * Records every API call no stub answered and fails it with a 500, so a screen
 * cannot quietly draw its error or empty state. The returned list fills as the
 * page runs, as `GET /path?query`.
 *
 * It sits on the context, where any `page.route` wins over it, so it can be
 * installed before or after the stubs.
 */
export async function recordUnstubbedCalls(context: BrowserContext): Promise<string[]> {
  const calls: string[] = [];
  await context.route(API_HOSTS, (route) => {
    const request = route.request();
    const url = new URL(request.url());
    calls.push(`${request.method()} ${url.pathname}${url.search}`);
    return route.fulfill({
      status: 500,
      json: { error: 'TEST_LEAK', message: `Unstubbed request: ${request.url()}` },
    });
  });
  return calls;
}

/** Waits for the screen to stop asking, then fails with the calls no stub answered. */
export async function expectNoUnstubbedCalls(page: Page, calls: string[]): Promise<void> {
  await page.waitForLoadState('networkidle');
  expect(calls, 'API calls no stub answered').toEqual([]);
}

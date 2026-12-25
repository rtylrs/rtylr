import { test, expect, type Page } from '../fixtures';
import { FINANCE_URL, stubFinanceWorkspace } from './support/finance';
import { HR_URL, stubHrWorkspace } from './support/hr';
import { expectNoFailures, recordFailures } from './support/smoke';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

/** Asks the stubbed API from inside the page, `delay` ms from now, without waiting for it. */
const askLater = (page: Page, method: string, path: string, delay: number): Promise<void> =>
  page.evaluate(
    ([verb, url, wait]) => {
      setTimeout(() => void fetch(url, { method: verb }), wait);
    },
    [method, `http://localhost:9999${path}`, delay] as const
  );

/** An empty page of its own, for tests that need the network and no screen. */
async function openBlankPage(page: Page): Promise<void> {
  const url = 'http://localhost/blank';
  await page.route(url, (route) =>
    route.fulfill({ contentType: 'text/html', body: '<p>blank</p>' })
  );
  await page.goto(url);
}

test.describe('unstubbed call recorder', () => {
  for (const delay of [0, 300]) {
    test(`catches a call made ${delay}ms after the page went idle`, async ({ page, context }) => {
      const unstubbed = await recordUnstubbedCalls(context);
      await stubFinanceWorkspace(page, context);
      await page.goto(`${FINANCE_URL}/expenses`);
      await expectNoUnstubbedCalls(page, unstubbed);

      await askLater(page, 'GET', '/finance/not-stubbed', delay);
      await expect(expectNoUnstubbedCalls(page, unstubbed)).rejects.toThrow(
        'GET /finance/not-stubbed'
      );
    });
  }

  for (const path of ['', '/read-all', '/41/read']) {
    test(`catches a write to notifications${path}`, async ({ page, context }) => {
      const unstubbed = await recordUnstubbedCalls(context);
      await stubFinanceWorkspace(page, context);
      await page.goto(`${FINANCE_URL}/expenses`);
      await expectNoUnstubbedCalls(page, unstubbed);

      await askLater(page, 'POST', `/hub/notification/v1/notifications${path}`, 0);
      await expect(expectNoUnstubbedCalls(page, unstubbed)).rejects.toThrow(
        `POST /hub/notification/v1/notifications${path}`
      );
    });
  }

  test('forgets a call the page left behind on a reload', async ({ page, context }) => {
    const unstubbed = await recordUnstubbedCalls(context);
    await openBlankPage(page);
    // Held open for the whole test: nothing ever answers it.
    await page.route('**/finance/held', () => {});
    const held = page.waitForRequest('**/finance/held');
    await askLater(page, 'GET', '/finance/held', 0);
    await held;

    await page.reload();
    await expectNoUnstubbedCalls(page, unstubbed);
  });

  test('catches a call the page gave up on before the answer', async ({ page, context }) => {
    const unstubbed = await recordUnstubbedCalls(context);
    await openBlankPage(page);
    // Lets the recorder answer only once the page has given up.
    await page.route('**/finance/not-stubbed', async (route) => {
      const failed = page.waitForEvent('requestfailed');
      await page.evaluate(() => window.dispatchEvent(new Event('give-up')));
      await failed;
      await route.fallback();
    });
    await page.evaluate(() => {
      const controller = new AbortController();
      window.addEventListener('give-up', () => controller.abort());
      fetch('http://localhost:9999/finance/not-stubbed', { signal: controller.signal }).catch(
        () => undefined
      );
    });

    await expect(expectNoUnstubbedCalls(page, unstubbed)).rejects.toThrow(
      'GET /finance/not-stubbed'
    );
  });
});

test.describe('smoke failures', () => {
  test('an uncaught page error is a failure', async ({ page, context }) => {
    const failures = recordFailures(page);
    await stubFinanceWorkspace(page, context);
    await page.goto(`${FINANCE_URL}/expenses`);
    const thrown = page.waitForEvent('pageerror');
    // The stubbed clock swallows what a timer throws, so this throws from an event.
    await page.evaluate(() => {
      window.addEventListener('break', () => {
        throw new Error('broken on purpose');
      });
      window.dispatchEvent(new Event('break'));
    });
    await thrown;
    await expect(expectNoFailures(page, failures)).rejects.toThrow('broken on purpose');
  });

  test('a crashed screen is a failure', async ({ page, context }) => {
    const failures = recordFailures(page);
    await stubHrWorkspace(page, context);
    // Without its script the screen throws, and the app draws its error page instead.
    await page.route('**/onboarding/Offboarding.tsx*', (route) => route.abort());
    await page.goto(`${HR_URL}/offboarding`);
    await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible();
    await expect(expectNoFailures(page, failures)).rejects.toThrow('the screen crashed');
  });
});

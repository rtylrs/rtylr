import { test, expect } from './fixtures';
import { stubInsightsAPIs } from './support/insights';

import { PORTAL_URL, stubPortalSession } from './portal-session';

const INSIGHTS_URL = `${PORTAL_URL}/insights`;

test.describe('Insights', () => {
  test.beforeEach(async ({ page, context }) => {
    await stubPortalSession(page, context, { isOwner: true });
    await stubInsightsAPIs(page);
  });

  test('dashboard loads past auth guard', async ({ page }) => {
    await page.goto(INSIGHTS_URL);
    await expect(page.getByRole('heading', { name: 'Business Overview', exact: true })).toBeVisible(
      { timeout: 10_000 }
    );
    await expect(page.getByRole('link', { name: 'Home', exact: true })).toBeVisible();
  });

  test('renders without console errors', async ({ page }) => {
    const errors: string[] = [];
    page.on('console', (msg) => {
      if (msg.type() === 'error') errors.push(msg.text());
    });
    await page.goto(INSIGHTS_URL);
    await page.waitForTimeout(2_000);
    const meaningful = errors.filter((e) => !/posthog|sentry|Failed to load resource/i.test(e));
    expect(meaningful, meaningful.join('\n')).toHaveLength(0);
  });
});

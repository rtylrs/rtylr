import { test, expect } from './fixtures';
import { PORTAL_URL, stubPortalSession } from './portal-session';
import { captureForPR } from './support/screenshot';

for (const language of ['en', 'ar']) {
  test(`Work and CRM show the active business and user (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    await stubPortalSession(page, context, {
      isOwner: true,
      appIds: ['flow', 'crm'],
      permissions: ['flow:projects:view', 'flow:tasks:view', 'crm:customers:view'],
    });
    await context.addCookies([{ name: 'language', value: language, url: PORTAL_URL }]);
    await page.route(/^https?:\/\/(?!localhost[:/])/, (route) => route.abort());
    await page.route(/localhost:9999\/flow\/project\/v2\/projects(\?.*)?$/, (route) =>
      route.fulfill({ json: { projects: [], pagination: { total: 0 } } })
    );
    await page.route(/localhost:9999\/crm\/dashboard\/v1\/dashboard/, (route) =>
      route.fulfill({ json: { total_customers: 0, top_customers: [] } })
    );
    for (const path of ['flow/cycles', 'crm']) {
      await page.goto(`${PORTAL_URL}/${path}`);
      const header = page.locator('header.portal-topbar');
      await expect(header.getByText('Northwind', { exact: true })).toBeVisible({ timeout: 25000 });
      await expect(header.getByText('Sam Test', { exact: true })).toBeVisible();
      for (const width of [1280, 1024, 390, 320]) {
        await page.setViewportSize({ width, height: 844 });
        await captureForPR(page, `identity-${path.split('/')[0]}-${language}-${width}`);
        expect(
          await page.evaluate(
            () => document.documentElement.scrollWidth - document.documentElement.clientWidth
          )
        ).toBe(0);
        expect(await header.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
      }
    }
  });
}

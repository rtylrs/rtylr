import { test, expect } from '../fixtures';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
} from './support/checks';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './support/session';

const copy = {
  en: { dir: 'ltr', welcome: 'Welcome back, Sam', apps: 'Apps', insights: 'Open Insights' },
  ar: { dir: 'rtl', welcome: 'مرحباً بعودتك، Sam', apps: 'التطبيقات', insights: 'فتح التحليلات' },
};

for (const language of MOBILE_LANGUAGES) {
  test(`Home fits the phone (${language}) @screenshots`, async ({ page, context }) => {
    const text = copy[language];
    await stubMobileSession(page, context, { language });
    await page.goto(PORTAL_URL);

    await expect(page.locator('html')).toHaveAttribute('dir', text.dir);
    await expect(page.getByRole('heading', { name: text.welcome })).toBeVisible();
    await expect(page.getByRole('heading', { name: text.apps, exact: true })).toBeVisible();
    const apps = page.locator('.portal-home-apps').getByRole('link');
    await expect(apps).toHaveCount(8);
    const insights = page.getByRole('link', { name: text.insights, exact: true });
    await expectFitsViewport(insights);
    await expectFitsViewport(apps.last());
    await expectTapTarget(insights);

    await expectNoHorizontalOverflow(page);
    await captureMobile(page, 'home');
  });
}

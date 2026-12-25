import arNames from '../../src/locales/ar/appNames.json' with { type: 'json' };
import enNames from '../../src/locales/en/appNames.json' with { type: 'json' };
import { test, expect } from '../fixtures';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
} from './support/checks';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './support/session';

// Home lists the workspace apps in this order, then Rennili. Menu has no tile.
const tiles = [
  'insights',
  'pos',
  'erp',
  'hr',
  'crm',
  'finance',
  'flow',
  'recruit',
  'rennili',
] as const;

const copy = {
  en: { dir: 'ltr', welcome: 'Welcome back, Sam', apps: 'Apps', names: enNames.short },
  ar: { dir: 'rtl', welcome: 'مرحباً بعودتك، Sam', apps: 'التطبيقات', names: arNames.short },
};

for (const language of MOBILE_LANGUAGES) {
  test(`Home fits the phone (${language}) @screenshots`, async ({ page, context }) => {
    const text = copy[language];
    const leaks: string[] = [];
    page.on('response', (response) => {
      if (response.status() === 500) leaks.push(`${response.request().method()} ${response.url()}`);
    });
    await stubMobileSession(page, context, { language });
    await page.goto(PORTAL_URL);

    await expect(page.locator('html')).toHaveAttribute('dir', text.dir);
    await expect(page.getByRole('heading', { name: text.welcome })).toBeVisible();
    await expect(page.getByRole('heading', { name: text.apps, exact: true })).toBeVisible();
    const apps = page.locator('.portal-home-apps').getByRole('link');
    await expect(apps).toHaveText(tiles.map((id) => text.names[id]));
    await expectFitsViewport(apps.first());
    await expectTapTarget(apps.first());

    await expectNoHorizontalOverflow(page);
    await captureMobile(page, 'home');
    // Nine tiles can run past the first screen, so the last one is reached by scrolling.
    await apps.last().scrollIntoViewIfNeeded();
    await expectFitsViewport(apps.last());
    await page.waitForLoadState('networkidle');
    expect(leaks, 'the default session leaves nothing unstubbed on Home').toEqual([]);
  });
}

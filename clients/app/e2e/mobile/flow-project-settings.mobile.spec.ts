import type { Locator } from '@playwright/test';
import { test, expect } from '../fixtures';
import { captureMobile, expectFitsViewport, expectNoHorizontalOverflow } from './support/checks';
import { FLOW_PROJECT_ID, FLOW_URL, stubFlowWorkspace } from './support/flow';
import { MOBILE_LANGUAGES } from './support/session';

const dir = { en: 'ltr', ar: 'rtl' };
const copy = {
  en: {
    heading: 'Settings',
    tabs: ['General', 'Members', 'Fields', 'Templates', 'Integrations', 'Danger zone'],
  },
  ar: {
    heading: 'الإعدادات',
    tabs: ['عام', 'الأعضاء', 'الحقول', 'القوالب', 'التكاملات', 'منطقة الخطر'],
  },
};

/**
 * The screen scrolls in its own box inside `<main>`, so that box is what would
 * scroll sideways. `expectNoHorizontalOverflow` only measures `<main>` and
 * what wraps it unless it is handed the box.
 */
const scrollerOf = (heading: Locator): Locator =>
  heading.locator('xpath=ancestor::div[contains(@class, "overflow-")][1]');

for (const language of MOBILE_LANGUAGES) {
  test(`Every project settings tab is reachable on the phone (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const { heading, tabs } = copy[language];
    await stubFlowWorkspace(page, context, { language });
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}/settings`);

    await expect(page.locator('html')).toHaveAttribute('dir', dir[language]);
    const main = page.locator('main');
    const title = main.getByRole('heading', { name: heading, exact: true });
    await expect(title).toBeVisible();
    const scroller = scrollerOf(title);
    await expectNoHorizontalOverflow(page, scroller);
    await captureMobile(page, 'flow-project-settings');

    const tab = (name: string) => main.getByRole('button', { name, exact: true });
    const oneLine = (await tab(tabs[0]).boundingBox())?.height;
    for (const name of tabs) {
      await tab(name).scrollIntoViewIfNeeded();
      await expectFitsViewport(tab(name));
      expect((await tab(name).boundingBox())?.height, `"${name}" stays on one line`).toBe(oneLine);
      await tab(name).tap();
      // Bringing a tab into view must move the tab strip, never the page.
      await expectNoHorizontalOverflow(page, scroller);
      await expectFitsViewport(title);
    }

    // The last tab was tapped, so its panel is the one on screen.
    await expect(main.locator('.lucide-trash-2')).toBeVisible();
    await captureMobile(page, 'flow-project-settings-danger');
  });
}

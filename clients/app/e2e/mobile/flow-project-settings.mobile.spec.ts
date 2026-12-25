import type { Locator } from '@playwright/test';
import { test, expect } from '../fixtures';
import { captureMobile, expectFitsViewport, expectNoHorizontalOverflow } from './support/checks';
import { FLOW_PROJECT_ID, FLOW_URL, stubFlowWorkspace } from './support/flow';
import { scrollerOf } from './support/scroller';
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

interface Edges {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

/** Where the element is drawn; `inner` leaves out its border and scrollbar. */
const edges = (locator: Locator, inner = false): Promise<Edges> =>
  locator.evaluate((element, client) => {
    const box = element.getBoundingClientRect();
    if (!client) return { left: box.left, right: box.right, top: box.top, bottom: box.bottom };
    const left = box.left + element.clientLeft;
    const top = box.top + element.clientTop;
    return { left, right: left + element.clientWidth, top, bottom: top + element.clientHeight };
  }, inner);

/** How far the keyboard focus ring reaches outside the element it is drawn on. */
const ringReach = (locator: Locator): Promise<number> =>
  locator.evaluate((element) => {
    const style = getComputedStyle(element);
    if (style.outlineStyle === 'none') return 0;
    return parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
  });

async function expectInside(tab: Locator, strip: Locator, slack = 0): Promise<void> {
  const [inner, outer] = [await edges(tab), await edges(strip, true)];
  const message = `Expected ${tab} at ${JSON.stringify(inner)} inside the strip at ${JSON.stringify(outer)}`;
  expect(inner.left - slack, message).toBeGreaterThanOrEqual(outer.left - 0.5);
  expect(inner.right + slack, message).toBeLessThanOrEqual(outer.right + 0.5);
  expect(inner.top - slack, message).toBeGreaterThanOrEqual(outer.top - 0.5);
  expect(inner.bottom + slack, message).toBeLessThanOrEqual(outer.bottom + 0.5);
}

/** How many pixels of the tab's width the strip shows. */
async function shown(tab: Locator, strip: Locator): Promise<number> {
  const [inner, outer] = [await edges(tab), await edges(strip, true)];
  return Math.max(0, Math.min(inner.right, outer.right) - Math.max(inner.left, outer.left));
}

/** Taps the part of the tab that shows, without scrolling to it first as `tap()` would. */
async function tapWhatShows(tab: Locator, strip: Locator): Promise<void> {
  const [inner, outer] = [await edges(tab), await edges(strip, true)];
  const left = Math.max(inner.left, outer.left);
  const right = Math.min(inner.right, outer.right);
  await tab.page().touchscreen.tap((left + right) / 2, (inner.top + inner.bottom) / 2);
}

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
    const strip = tab(tabs[0]).locator('xpath=..');
    // Clipping the strip would also stop the page scrolling, and hide the last tabs for good.
    await expect(strip).toHaveCSS('overflow-x', 'auto');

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

  test(`The settings tab strip does not cut the keyboard focus ring (${language})`, async ({
    page,
    context,
  }) => {
    const { heading, tabs } = copy[language];
    await stubFlowWorkspace(page, context, { language });
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}/settings`);

    const main = page.locator('main');
    await expect(main.getByRole('heading', { name: heading, exact: true })).toBeVisible();
    const tab = (name: string) => main.getByRole('button', { name, exact: true });
    const strip = tab(tabs[0]).locator('xpath=..');

    for (const name of [tabs[0], tabs[tabs.length - 1]]) {
      await tab(name).scrollIntoViewIfNeeded();
      await tab(name).focus();
      await page.keyboard.press('Shift+Tab');
      await page.keyboard.press('Tab');
      await expect(tab(name)).toBeFocused();
      const reach = await ringReach(tab(name));
      expect(reach, `"${name}" draws a focus ring outside itself`).toBeGreaterThan(0);
      await expectInside(tab(name), strip, reach);
    }
  });

  test(`A half-visible settings tab comes fully into view when tapped (${language})`, async ({
    page,
    context,
  }) => {
    const { heading, tabs } = copy[language];
    // Narrow enough that the Arabic labels, which fit at 440px, are cut as well.
    await page.setViewportSize({ width: 340, height: 740 });
    await stubFlowWorkspace(page, context, { language });
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}/settings`);

    const main = page.locator('main');
    const title = main.getByRole('heading', { name: heading, exact: true });
    await expect(title).toBeVisible();
    const tab = (name: string) => main.getByRole('button', { name, exact: true });
    const strip = tab(tabs[0]).locator('xpath=..');
    await page.evaluate(() => document.fonts.ready);

    // Leave half of the last tab showing at the end of the strip, as a swipe would.
    const cut = tabs[tabs.length - 1];
    const [last, outer] = [await edges(tab(cut)), await edges(strip, true)];
    const half = (last.right - last.left) / 2;
    const left =
      language === 'ar' ? last.left - outer.left + half : last.right - outer.right - half;
    await strip.evaluate(
      (element, by) => element.scrollBy({ left: by, behavior: 'instant' }),
      left
    );
    const part = await shown(tab(cut), strip);
    expect(Math.abs(part - half), `half of "${cut}" shows before the tap`).toBeLessThan(2);

    await tapWhatShows(tab(cut), strip);
    await expectInside(tab(cut), strip);
    await expect(tab(cut)).not.toHaveCSS('border-bottom-color', 'rgba(0, 0, 0, 0)');
    await expectNoHorizontalOverflow(page, scrollerOf(title));

    // Going back: the strip has moved, so the first tab is cut or out of sight now.
    if ((await shown(tab(tabs[0]), strip)) > 8) await tapWhatShows(tab(tabs[0]), strip);
    else await tab(tabs[0]).tap();
    await expectInside(tab(tabs[0]), strip);
    await expect(tab(tabs[0])).not.toHaveCSS('border-bottom-color', 'rgba(0, 0, 0, 0)');
    await expectNoHorizontalOverflow(page, scrollerOf(title));
  });
}

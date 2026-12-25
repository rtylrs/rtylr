import type { Locator } from '@playwright/test';
import { boxOf, expectOneLine } from '../desktop-layout';
import { test, expect } from '../fixtures';
import { captureMobile, expectNoHorizontalOverflow, expectWithinWidth } from './support/checks';
import { ERP_URL, stubErpWorkspace } from './support/erp';
import { isOnTop, screenOf } from './support/placement';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

/** The create buttons in the shared header. Some are English in both languages today. */
const HEADERS = [
  { path: '/products', button: /New Product$|منتج جديد$/ },
  { path: '/stock-takes', button: /New Stock Take$/ },
  { path: '/warehouses', button: /New Warehouse$|مستودع جديد$/ },
  { path: '/price-lists', button: /New Price List$/ },
  { path: '/variants', button: /New Variant$/ },
  { path: '/transfers', button: /New Transfer$/ },
  { path: '/brands', button: /New Brand$/ },
];

/** How many lines the element's text is drawn on. */
const linesOf = (target: Locator): Promise<number> =>
  target.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    const tops = [...range.getClientRects()]
      .filter((box) => box.width > 0 && box.height > 14)
      .map((box) => Math.round(box.top));
    return new Set(tops).size;
  });

for (const language of MOBILE_LANGUAGES) {
  for (const width of [440, 390]) {
    // OPS-M01, OPS-M14: the title and the buttons shared one row.
    test(`header buttons are whole and on one line in ${language} at ${width}px`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width, height: 956 });
      const unstubbed = await recordUnstubbedCalls(context);
      await stubErpWorkspace(page, context, { language, now: null });
      for (const { path, button } of HEADERS) {
        await test.step(path, async () => {
          await page.goto(`${ERP_URL}${path}`);
          const create = screenOf(page).getByRole('button', { name: button });
          await expect(create).toBeVisible();
          if (width === 440) await captureMobile(page, `ops-header${path.replace('/', '-')}`);
          await expectNoHorizontalOverflow(page);
          await expectWithinWidth(create);
          expect(await linesOf(create), 'lines in the button').toBe(1);
          expect(await isOnTop(create)).toBe(true);
          const title = await boxOf(screenOf(page).getByRole('heading').first());
          const box = await boxOf(create);
          expect(title.y + title.height, 'the buttons start below the title').toBeLessThanOrEqual(
            box.y
          );
          // Leaving with a request open would read as a leak.
          await unstubbed.settled();
        });
      }
      await expectNoUnstubbedCalls(page, unstubbed);
    });
  }
}

test('from 640px up the title and the buttons share a row', async ({ page, context }) => {
  await page.setViewportSize({ width: 640, height: 956 });
  await stubErpWorkspace(page, context, { now: null });
  await page.goto(`${ERP_URL}/stock-takes`);
  await expectOneLine([
    screenOf(page).getByRole('heading', { name: 'Stock Takes', exact: true }),
    screenOf(page).getByRole('button', { name: HEADERS[1].button }),
  ]);
});

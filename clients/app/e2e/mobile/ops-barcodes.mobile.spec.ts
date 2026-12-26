import type { Locator } from '@playwright/test';
import { blockWith, boxOf, expectOneLine } from '../desktop-layout';
import { test, expect } from '../fixtures';
import { expectStartVisible } from './support/bidi';
import { captureMobile, expectNoHorizontalOverflow, expectTapTarget } from './support/checks';
import { ERP_URL, stubErpWorkspace } from './support/erp';
import { erpLongNames, LONG_ARABIC, LONG_LATIN } from './support/erp-names';
import { isOnTop, screenOf } from './support/placement';
import { MOBILE_LANGUAGES } from './support/session';

async function expectInside(target: Locator, frame: Locator): Promise<void> {
  const [box, around] = [await boxOf(target), await boxOf(frame)];
  expect(box.x).toBeGreaterThanOrEqual(around.x);
  expect(box.x + box.width).toBeLessThanOrEqual(around.x + around.width);
}

for (const language of MOBILE_LANGUAGES) {
  for (const width of [440, 390]) {
    // OPS-M06: 200px barcodes sat in 150px cards, below a list as tall as the screen.
    test(`barcode labels are whole in ${language} at ${width}px`, async ({ page, context }) => {
      await page.setViewportSize({ width, height: 956 });
      await stubErpWorkspace(page, context, { language, products: erpLongNames(language) });
      await page.goto(`${ERP_URL}/barcodes`);
      const main = screenOf(page);
      const choice = (name: string): Locator => main.getByRole('button', { name });
      await choice(LONG_LATIN).tap();
      await choice(LONG_ARABIC).tap();

      const labels = [LONG_LATIN, LONG_ARABIC].map((name) =>
        blockWith(main, [page.getByText(name, { exact: true }), page.locator('svg text')])
      );
      await labels[0].scrollIntoViewIfNeeded();
      if (width === 440) await captureMobile(page, 'ops-barcodes');
      await expectNoHorizontalOverflow(page);
      for (const [index, label] of labels.entries()) {
        await label.scrollIntoViewIfNeeded();
        await expectInside(label.locator('svg'), label);
        await expectStartVisible(
          label.getByText([LONG_LATIN, LONG_ARABIC][index], { exact: true })
        );
      }

      // The list is short, scrolls inside, and its last product can still be reached.
      const rows = main.getByRole('button').filter({ hasText: /-/ });
      const list = rows.first().locator('xpath=..');
      expect((await boxOf(list)).height).toBeLessThanOrEqual(300);
      await expect(list).toHaveCSS('overflow-y', 'auto');
      await rows.last().scrollIntoViewIfNeeded();
      await expect(rows.last()).toBeInViewport({ ratio: 1 });
      expect(await isOnTop(rows.last())).toBe(true);
      await expectTapTarget(main.locator('label').filter({ has: page.locator('input') }));
    });
  }
}

for (const media of ['screen', 'print'] as const) {
  test(`two labels share a row on ${media === 'screen' ? 'a 640px screen' : 'paper'}`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 640, height: 956 });
    await stubErpWorkspace(page, context, { now: null });
    await page.goto(`${ERP_URL}/barcodes`);
    const main = screenOf(page);
    await main.getByRole('button', { name: /CUP-12/ }).tap();
    await main.getByRole('button', { name: /LID-12/ }).tap();
    // A4 paper is narrower than 640px once it has margins.
    if (media === 'print') await page.setViewportSize({ width: 600, height: 956 });
    await page.emulateMedia({ media });
    const drawings = main.locator('svg:has(text)');
    await expectOneLine([drawings.nth(0), drawings.nth(1)]);
  });
}

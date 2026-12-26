import { boxOf, expectOneLine } from '../desktop-layout';
import { test, expect } from '../fixtures';
import { expectStartVisible, isMirrored } from './support/bidi';
import {
  captureMobile,
  expectNoHorizontalOverflow,
  expectTapTarget,
  expectWithinWidth,
} from './support/checks';
import { ERP_DRAFT_ORDER_IDS, ERP_LONG_PRODUCT_ID, ERP_URL, stubErpWorkspace } from './support/erp';
import { erpLongNames, LONG_ARABIC, LONG_LATIN } from './support/erp-names';
import { isOnTop, screenOf } from './support/placement';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

const DETAIL = {
  en: { more: 'Increase stock', warehouse: 'Warehouse for this change', back: 'Back to Inventory' },
  ar: {
    more: 'زيادة المخزون',
    warehouse: 'المستودع الخاص بهذا التعديل',
    back: 'العودة إلى المخزون',
  },
};

for (const language of MOBILE_LANGUAGES) {
  for (const width of [440, 390]) {
    // OPS-M05: four columns left 62px for the warehouse and pushed the plus off the screen.
    for (const [script, id, name] of [
      ['Latin', ERP_LONG_PRODUCT_ID, LONG_LATIN],
      ['Arabic', '6187', LONG_ARABIC],
    ]) {
      test(`stock can be changed on a ${script} product in ${language} at ${width}px`, async ({
        page,
        context,
      }) => {
        await page.setViewportSize({ width, height: 956 });
        const unstubbed = await recordUnstubbedCalls(context);
        await stubErpWorkspace(page, context, { language, products: erpLongNames(language) });
        await page.goto(`${ERP_URL}/products/${id}`);
        const main = screenOf(page);
        const title = main.getByRole('heading', { name, exact: true });
        await expect(title).toBeVisible();
        if (width === 440) await captureMobile(page, `ops-product-${script.toLowerCase()}`);
        await expectNoHorizontalOverflow(page);
        await expectStartVisible(title);
        await expectWithinWidth(main.getByTestId('product-delete-button'));

        const back = main.getByRole('link', { name: DETAIL[language].back, exact: true });
        await expectTapTarget(back);
        expect(await isMirrored(back)).toBe(language === 'ar');

        const warehouse = main.getByLabel(DETAIL[language].warehouse, { exact: true });
        await expectWithinWidth(warehouse);
        expect((await boxOf(warehouse)).width).toBeGreaterThanOrEqual(200);
        const more = main.getByRole('button', { name: DETAIL[language].more, exact: true });
        await expectWithinWidth(more);
        await expectTapTarget(more);
        expect(await isOnTop(more)).toBe(true);
        // Nothing here changes stock: a write would be listed as a call no stub answered.
        await expectNoUnstubbedCalls(page, unstubbed);
      });
    }
  }
}

test('from 640px up the four figures and the header keep one row each', async ({
  page,
  context,
}) => {
  await page.setViewportSize({ width: 640, height: 956 });
  await stubErpWorkspace(page, context, { now: null });
  await page.goto(`${ERP_URL}/products/${ERP_LONG_PRODUCT_ID}`);
  const main = screenOf(page);
  await expectOneLine(
    ['Cost Price', 'Sale Price', 'Margin', 'Stock'].map((name) =>
      main.getByText(name, { exact: true }).first()
    )
  );
  await expectOneLine([main.getByRole('heading').first(), main.getByTestId('product-edit-button')]);
});

for (const language of MOBILE_LANGUAGES) {
  test(`the back arrow of an order is large enough to tap in ${language}`, async ({
    page,
    context,
  }) => {
    await stubErpWorkspace(page, context, { language });
    // A touch tablet too: the size follows the finger, not the width.
    for (const width of [440, 390, 1024]) {
      await page.setViewportSize({ width, height: 956 });
      await page.goto(`${ERP_URL}/purchasing/${ERP_DRAFT_ORDER_IDS[1]}`);
      const back = screenOf(page).getByRole('link', {
        name: /^(Back to purchase orders|العودة إلى أوامر الشراء)$/i,
      });
      await expectTapTarget(back);
      expect(await isOnTop(back)).toBe(true);
    }
  });
}

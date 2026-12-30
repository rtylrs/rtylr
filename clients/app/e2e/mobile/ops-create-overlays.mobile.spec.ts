import type { Locator, Page, Request } from '@playwright/test';
import { boxOf, formBox } from '../desktop-layout';
import { test, expect } from '../fixtures';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
} from './support/checks';
import {
  ERP_DRAFT_ORDER_IDS,
  ERP_LONG_PRODUCT_ID,
  ERP_URL,
  ERP_WAREHOUSE_IDS,
  erpProducts,
  erpWarehouses,
  stubErpWorkspace,
} from './support/erp';
import { api } from './support/reads';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

const TEXT = {
  en: {
    cancel: 'Cancel',
    create: 'Create',
    order: 'New Purchase Order',
    draft: 'Create draft',
    transfer: 'New Stock Transfer',
    addItem: '+ Add item',
    product: 'Product',
    quantity: 'Qty',
    cost: 'Cost',
    number: 'PO number*',
    notes: 'Notes (optional)',
  },
  ar: {
    cancel: 'إلغاء',
    create: 'إنشاء',
    order: 'أمر شراء جديد',
    draft: 'إنشاء مسودة',
    transfer: 'تحويل مخزون جديد',
    addItem: '+ إضافة عنصر',
    product: 'المنتج',
    quantity: 'الكمية',
    cost: 'التكلفة',
    number: 'رقم أمر الشراء*',
    notes: 'ملاحظات (اختياري)',
  },
};

const UNTRANSLATED = { en: 'Create', ar: 'Create' };

/** The eight create forms. Some of their buttons are English in both languages today. */
const FORMS = [
  {
    path: '/brands',
    opener: /New Brand$/,
    title: { en: 'New Brand', ar: 'علامة تجارية جديدة' },
    submit: UNTRANSLATED,
  },
  {
    path: '/price-lists',
    opener: /New Price List$/,
    title: { en: 'New Price List', ar: 'قائمة أسعار جديدة' },
    submit: UNTRANSLATED,
  },
  {
    path: '/purchasing',
    opener: /New Order$|أمر جديد$/,
    title: { en: TEXT.en.order, ar: TEXT.ar.order },
    submit: { en: TEXT.en.draft, ar: TEXT.ar.draft },
  },
  {
    path: '/stock-takes',
    opener: /New Stock Take$/,
    title: { en: 'New Stock Take', ar: 'جرد جديد' },
    submit: UNTRANSLATED,
  },
  {
    path: '/transfers',
    opener: /New Transfer$/,
    title: { en: TEXT.en.transfer, ar: TEXT.ar.transfer },
    submit: { en: 'Create Draft', ar: 'Create Draft' },
  },
  {
    path: '/suppliers',
    opener: /Add Supplier$/,
    title: { en: 'New Supplier', ar: 'مورد جديد' },
    submit: UNTRANSLATED,
  },
  {
    path: '/variants',
    opener: /New Variant$/,
    title: { en: 'New Variant', ar: 'متغير جديد' },
    submit: { en: TEXT.en.create, ar: TEXT.ar.create },
  },
  {
    path: '/warehouses',
    opener: /New Warehouse$|مستودع جديد$/,
    title: { en: 'New Warehouse', ar: 'مستودع جديد' },
    submit: { en: TEXT.en.create, ar: TEXT.ar.create },
  },
];

const LONG_LATIN = 'Single origin Ethiopian Yirgacheffe whole bean coffee, 1 kilo';
const LONG_ARABIC = 'قهوة إثيوبية يرغاتشيف أحادية المصدر حبوب كاملة محمصة تحميصًا فاتحًا';

/** Whether a tap in the middle of the element lands on it, not on something drawn over it. */
const isOnTop = (target: Locator): Promise<boolean> =>
  target.evaluate((element) => {
    const box = element.getBoundingClientRect();
    const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
    return element.contains(hit);
  });

async function expectInside(target: Locator, frame: Locator): Promise<void> {
  const [box, around] = [await boxOf(target), await boxOf(frame)];
  expect(box.x).toBeGreaterThanOrEqual(around.x);
  expect(box.x + box.width).toBeLessThanOrEqual(around.x + around.width);
  expect(box.y).toBeGreaterThanOrEqual(around.y);
  expect(box.y + box.height).toBeLessThanOrEqual(around.y + around.height);
}

/** Answers the one create call a form makes, and keeps what it sent. */
async function captureCreate(page: Page, path: string, json: object): Promise<Request[]> {
  const sent: Request[] = [];
  await page.route(api(path), (route) => {
    if (route.request().method() !== 'POST') return route.fallback();
    sent.push(route.request());
    return route.fulfill({ json });
  });
  return sent;
}

for (const language of MOBILE_LANGUAGES) {
  const text = TEXT[language];

  for (const width of [440, 390]) {
    // OPS-M04: from six lines the form was taller than the phone and did not scroll.
    test(`an order of eight lines fits in ${language} at ${width}px`, async ({ page, context }) => {
      await page.setViewportSize({ width, height: 956 });
      const unstubbed = await recordUnstubbedCalls(context);
      await stubErpWorkspace(page, context, { language });
      await page.goto(`${ERP_URL}/purchasing`);
      await page.getByRole('button', { name: FORMS[2].opener }).tap();
      const form = formBox(page, text.order, text.draft);
      const title = form.getByRole('heading', { name: text.order, exact: true });
      const add = form.getByRole('button', { name: text.addItem, exact: true });
      for (let line = 1; line < 8; line += 1) {
        await add.evaluate((button: HTMLElement) => button.click());
      }
      await expect(form.getByTestId('purchase-order-line-fields')).toHaveCount(8);
      if (width === 440) await captureMobile(page, 'ops-order-eight-lines');

      // The second height stands in for a phone with its keyboard up.
      for (const height of [956, 560]) {
        await page.setViewportSize({ width, height });
        await expectFitsViewport(form);
        await expectNoHorizontalOverflow(page, form);
        for (const name of [text.cancel, text.draft]) {
          const button = form.getByRole('button', { name, exact: true });
          await button.scrollIntoViewIfNeeded();
          await expect(button).toBeInViewport({ ratio: 1 });
          expect(await isOnTop(button), `${name} can be tapped at ${height}px`).toBe(true);
        }
        if (width === 440 && height === 956) await captureMobile(page, 'ops-order-eight-end');
        await title.scrollIntoViewIfNeeded();
        await expect(title).toBeInViewport({ ratio: 1 });
        expect(await isOnTop(title), `the title is in view at ${height}px`).toBe(true);
      }
      await expectNoUnstubbedCalls(page, unstubbed);
    });

    // OPS-M03: the picker was as wide as its longest name and pushed the rest off the screen.
    test(`a transfer of long names fits in ${language} at ${width}px`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width, height: 956 });
      const products = erpProducts(language);
      products[0] = { ...products[0], name: LONG_LATIN, sku: 'BEAN-ETH-YIRG-WASHED-LIGHT-1000G' };
      products[1] = { ...products[1], name: LONG_ARABIC, sku: 'BEAN-AR-1KG' };
      const warehouses = erpWarehouses(language);
      warehouses[0] = { ...warehouses[0], name: `${LONG_LATIN} (north)` };
      warehouses[1] = { ...warehouses[1], name: `${LONG_ARABIC} (شمال)` };
      await stubErpWorkspace(page, context, { language, products, warehouses });
      await page.goto(`${ERP_URL}/transfers`);
      await page.getByRole('button', { name: FORMS[4].opener }).tap();
      const form = formBox(page, text.transfer, 'Create Draft');
      await form.getByRole('button', { name: '+ Add item', exact: true }).tap();
      for (const [index, row] of [products[0], products[1]].entries()) {
        const line = index + 1;
        const product = form.getByLabel(`Product for transfer item ${line}`);
        await form
          .getByRole('combobox')
          .nth(index)
          .selectOption(warehouses[index].id ?? '');
        await product.selectOption(row.id ?? '');
        const quantity = form.getByLabel(`Quantity for transfer item ${line}`);
        const remove = form.getByRole('button', { name: `Remove transfer item ${line}` });
        if (width === 440 && line === 2) await captureMobile(page, 'ops-transfer-long-names');
        for (const control of [product, quantity, remove]) {
          await expect(control).toBeInViewport({ ratio: 1 });
          await expectInside(control, form);
          expect(await isOnTop(control)).toBe(true);
        }
        await expectTapTarget(remove);
        // A name in the other script still starts at its own beginning.
        for (const picker of [form.getByRole('combobox').nth(index), product]) {
          const direction = await picker.evaluate(
            (select: HTMLSelectElement) => getComputedStyle(select.selectedOptions[0]).direction
          );
          expect(direction).toBe(index === 0 ? 'ltr' : 'rtl');
        }
      }
      await expectFitsViewport(form);
      await expectNoHorizontalOverflow(page, form);
    });
  }

  for (const { path, opener, title, submit } of FORMS) {
    test(`${path} opens and closes its form in ${language}`, async ({ page, context }) => {
      const unstubbed = await recordUnstubbedCalls(context);
      await stubErpWorkspace(page, context, { language });
      await page.goto(`${ERP_URL}${path}`);
      const open = page.getByRole('main').last().getByRole('button', { name: opener });
      const form = formBox(page, title[language], submit[language]);

      await open.tap();
      await expectFitsViewport(form);
      // The form only: the Suppliers screen behind it still scrolls sideways.
      const sideways = await form.evaluate((panel) => panel.scrollWidth - panel.clientWidth);
      expect(sideways).toBeLessThanOrEqual(0);
      // Nothing to type in has focus, so the keyboard stays down.
      await expect(form.locator('input:focus, select:focus')).toHaveCount(0);

      // Most submit buttons are off until the form is filled in, so Cancel is often the last stop.
      const stops = form.locator('input:not([disabled]), select:not([disabled])');
      await page.keyboard.press('Shift+Tab');
      await expect(form.locator('button:enabled').last()).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(stops.first()).toBeFocused();

      await page.keyboard.press('Escape');
      await expect(form).toHaveCount(0);
      await expect(open).toBeFocused();

      await open.tap();
      const box = await boxOf(form);
      await page.touchscreen.tap(box.x + 8, box.y + 8);
      await expect(form).toBeVisible();
      await page.touchscreen.tap(box.x + box.width / 2, box.y / 2);
      await expect(form).toHaveCount(0);
      await expect(open).toBeFocused();
      await expectNoUnstubbedCalls(page, unstubbed);
    });
  }

  test(`the form covers a wide touch screen and keeps its styles in ${language}`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 1600, height: 900 });
    await stubErpWorkspace(page, context, { language });
    await page.goto(`${ERP_URL}/transfers`);
    await page.getByRole('button', { name: FORMS[4].opener }).tap();
    const form = formBox(page, text.transfer, 'Create Draft');
    await expectTapTarget(form.getByRole('button', { name: text.cancel, exact: true }));
    expect(await form.evaluate((panel) => getComputedStyle(panel).direction)).toBe(
      language === 'ar' ? 'rtl' : 'ltr'
    );

    // The backdrop reaches every corner, over the header and the sidebar.
    const covered = await form.evaluate((panel) =>
      [
        [2, 2],
        [1597, 2],
        [2, 897],
        [1597, 897],
      ].every(([x, y]) => document.elementFromPoint(x, y)?.contains(panel))
    );
    expect(covered).toBe(true);
    await page.touchscreen.tap(1597, 2);
    await expect(form).toHaveCount(0);

    // Small text is 12px on a phone.
    await page.setViewportSize({ width: 390, height: 956 });
    await page.getByRole('button', { name: FORMS[4].opener }).tap();
    await expect(form.getByText('Items *', { exact: true })).toHaveCSS('font-size', '12px');
  });

  test(`a wrong supplier email is explained inside the form in ${language}`, async ({
    page,
    context,
  }) => {
    // The height stands in for a phone with its keyboard up: the form has to scroll.
    await page.setViewportSize({ width: 390, height: 400 });
    const unstubbed = await recordUnstubbedCalls(context);
    await stubErpWorkspace(page, context, { language });
    const sent = await captureCreate(page, '/erp/supplier/v1/suppliers', {});
    await page.goto(`${ERP_URL}/suppliers`);
    await page.getByRole('button', { name: /Add Supplier$/ }).tap();
    const form = formBox(page, language === 'en' ? 'New Supplier' : 'مورد جديد', 'Create');
    const fields = form.getByRole('textbox');
    const email = fields.nth(1);
    for (const [index, value] of [
      [0, 'Test Orchard'],
      [1, 'alex@personal'],
      [3, 'Austin'],
      [4, 'US'],
    ] as const) {
      await fields.nth(index).fill(value);
    }
    const create = form.getByRole('button', { name: 'Create', exact: true });
    await create.tap();

    const error = form.getByRole('alert');
    await expect(error).toBeVisible();
    await expect(email).toHaveAccessibleDescription((await error.textContent()) ?? '');
    await expectFitsViewport(form);
    for (const target of [error, create]) {
      await target.scrollIntoViewIfNeeded();
      await expect(target).toBeInViewport({ ratio: 1 });
      expect(await isOnTop(target)).toBe(true);
    }
    expect(sent).toHaveLength(0);
    await email.fill('alex@personal.example');
    await expect(error).toHaveCount(0);
    await expectNoUnstubbedCalls(page, unstubbed);
  });

  // The same two orders as `erp-desktop-layout.spec.ts`: the body must not change.
  test(`a purchase order is sent once and as typed in ${language}`, async ({ page, context }) => {
    const unstubbed = await recordUnstubbedCalls(context);
    await stubErpWorkspace(page, context, { language });
    const sent = await captureCreate(page, '/erp/purchase-order/v1/purchase-orders', {
      purchase_order_id: ERP_DRAFT_ORDER_IDS[0],
      message: 'created',
    });
    await page.goto(`${ERP_URL}/purchasing`);
    await page.getByRole('button', { name: FORMS[2].opener }).tap();
    const form = formBox(page, text.order, text.draft);
    await form.getByRole('combobox').first().selectOption('521');
    await form.getByPlaceholder(text.number).fill('PO-2026-0112');
    await form.locator('input[type="date"]').fill('2026-03-24');
    await form.getByPlaceholder(text.notes).fill('Ring the back gate');
    await form.getByRole('button', { name: text.addItem, exact: true }).tap();
    const lines = form.getByTestId('purchase-order-line-fields');
    for (const [index, [product, quantity, cost]] of [
      [ERP_LONG_PRODUCT_ID, '12', '14.35'],
      ['6187', '5000', '0.08'],
    ].entries()) {
      await lines.nth(index).getByLabel(text.product).selectOption(product);
      await lines.nth(index).getByLabel(text.quantity).fill(quantity);
      await lines.nth(index).getByLabel(text.cost).fill(cost);
    }
    await form.getByRole('button', { name: text.draft, exact: true }).tap();
    await expect(form).toHaveCount(0);
    await expectNoUnstubbedCalls(page, unstubbed);

    expect(sent).toHaveLength(1);
    expect(sent[0].postDataJSON()).toEqual({
      supplier_id: '521',
      po_number: 'PO-2026-0112',
      tax_amount: 0,
      expected_delivery: '2026-03-24',
      notes: 'Ring the back gate',
      items: [
        { product_id: '6204', quantity_ordered: 12, unit_cost: 14.35 },
        { product_id: '6187', quantity_ordered: 5000, unit_cost: 0.08 },
      ],
    });
  });

  test(`a stock transfer is sent once and as typed in ${language}`, async ({ page, context }) => {
    const unstubbed = await recordUnstubbedCalls(context);
    await stubErpWorkspace(page, context, { language });
    const sent = await captureCreate(page, '/erp/stock-transfer/v1/stock-transfers', {
      transfer_id: '274',
      message: 'created',
    });
    await page.goto(`${ERP_URL}/transfers`);
    await page.getByRole('button', { name: FORMS[4].opener }).tap();
    const form = formBox(page, text.transfer, 'Create Draft');
    await form.getByRole('combobox').nth(0).selectOption(ERP_WAREHOUSE_IDS[0]);
    await form.getByRole('combobox').nth(1).selectOption(ERP_WAREHOUSE_IDS[1]);
    await form.getByPlaceholder(text.notes).fill('Friday refill');
    await form.getByRole('button', { name: '+ Add item', exact: true }).tap();
    for (const [index, [product, quantity]] of [
      [ERP_LONG_PRODUCT_ID, '3'],
      ['6187', '250'],
    ].entries()) {
      await form.getByLabel(`Product for transfer item ${index + 1}`).selectOption(product);
      const field = form.getByLabel(`Quantity for transfer item ${index + 1}`);
      await field.tap();
      await field.fill(quantity);
    }
    await form.getByRole('button', { name: 'Create Draft', exact: true }).tap();
    await expect(form).toHaveCount(0);
    await expectNoUnstubbedCalls(page, unstubbed);

    expect(sent).toHaveLength(1);
    expect(sent[0].postDataJSON()).toEqual({
      from_warehouse_id: '81',
      to_warehouse_id: '86',
      notes: 'Friday refill',
      items: [
        { product_id: '6204', quantity: 3 },
        { product_id: '6187', quantity: 250 },
      ],
    });
  });
}

import type { Locator, Page, Request } from '@playwright/test';
import { formBox } from '../desktop-layout';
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
  stubErpWorkspace,
} from './support/erp';
import { screenOf } from './support/placement';
import { api } from './support/reads';
import { MOBILE_LANGUAGES } from './support/session';

const TEXT = {
  en: {
    order: 'New Purchase Order',
    draft: 'Create draft',
    transfer: 'New Stock Transfer',
    variant: 'New Variant',
    create: 'Create',
    addItem: '+ Add item',
    product: 'Product',
    quantity: 'Qty',
    cost: 'Cost',
    price: 'Price',
    number: 'PO number*',
    name: 'Variant name (e.g. Large / Red)',
    edit: 'Edit lines',
    save: 'Save lines',
    noProduct: 'Choose a product.',
    noQuantity: 'Enter a quantity above 0.',
    noCost: 'No cost entered. Enter a cost, or use 0.',
    noPrice: 'No price entered. Enter a price, or use 0.',
    zeroCost: 'Use 0 for blank costs',
    zeroPrice: 'Use 0 as the price',
  },
  ar: {
    order: 'أمر شراء جديد',
    draft: 'إنشاء مسودة',
    transfer: 'تحويل مخزون جديد',
    variant: 'متغير جديد',
    create: 'إنشاء',
    addItem: '+ إضافة عنصر',
    product: 'المنتج',
    quantity: 'الكمية',
    cost: 'التكلفة',
    price: 'السعر',
    number: 'رقم أمر الشراء*',
    name: 'اسم المتغير (مثل كبير / أحمر)',
    edit: 'تعديل البنود',
    save: 'حفظ البنود',
    noProduct: 'اختر منتجًا.',
    noQuantity: 'أدخل كمية أكبر من 0.',
    noCost: 'لم تُدخل التكلفة. أدخل تكلفة أو استخدم 0.',
    noPrice: 'لم تُدخل السعر. أدخل سعرًا أو استخدم 0.',
    zeroCost: 'استخدام 0 للتكاليف الفارغة',
    zeroPrice: 'استخدام 0 كسعر',
  },
};

/** Answers one kind of write, and keeps what was sent. */
async function captureWrite(page: Page, path: string, method: string): Promise<Request[]> {
  const sent: Request[] = [];
  await page.route(api(path), (route) => {
    if (route.request().method() !== method) return route.fallback();
    sent.push(route.request());
    return route.fulfill({
      json: { purchase_order_id: '41', transfer_id: '274', variant_id: '9', message: 'ok' },
    });
  });
  return sent;
}

/** The field has focus, is in view, and is read out with this message. */
async function expectAsked(field: Locator, message: string): Promise<void> {
  await expect(field).toBeFocused();
  await expect(field).toBeInViewport({ ratio: 1 });
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await expect(field).toHaveAccessibleDescription(message);
}

for (const language of MOBILE_LANGUAGES) {
  const text = TEXT[language];

  test(`a new order names what a line misses in ${language}`, async ({ page, context }) => {
    await stubErpWorkspace(page, context, { language });
    const sent = await captureWrite(page, '/erp/purchase-order/v1/purchase-orders', 'POST');
    await page.goto(`${ERP_URL}/purchasing`);
    await page.getByRole('button', { name: /New Order$|أمر جديد$/ }).tap();
    const form = formBox(page, text.order, text.draft);
    await form.getByRole('combobox').first().selectOption('521');
    await form.getByPlaceholder(text.number).fill('PO-2026-0112');
    const lines = form.getByTestId('purchase-order-line-fields');
    const submit = form.getByRole('button', { name: text.draft, exact: true });
    await lines.nth(0).getByLabel(text.product).selectOption(ERP_LONG_PRODUCT_ID);
    await lines.nth(0).getByLabel(text.quantity).fill('12');
    await form.getByRole('button', { name: text.addItem, exact: true }).tap();
    await lines.nth(1).getByLabel(text.quantity).fill('30');
    await lines.nth(1).getByLabel(text.cost).fill('0.08');
    await form.getByRole('button', { name: text.addItem, exact: true }).tap();
    await submit.tap();

    // Both are marked, and the first one gets the focus.
    await expectAsked(lines.nth(0).getByLabel(text.cost), text.noCost);
    await expect(lines.nth(1).getByLabel(text.product)).toHaveAccessibleDescription(text.noProduct);
    await expect(lines.nth(2).getByLabel(text.product)).not.toHaveAttribute('aria-invalid');
    expect(sent).toHaveLength(0);
    await expectFitsViewport(form);
    await expectNoHorizontalOverflow(page, form);
    await captureMobile(page, 'ops-order-warnings');

    const borderOf = (field: Locator) =>
      field.evaluate((element) => getComputedStyle(element).borderTopColor);
    const normal = await borderOf(lines.nth(2).getByLabel(text.product));
    expect(await borderOf(lines.nth(1).getByLabel(text.product))).not.toBe(normal);
    await lines.nth(1).getByLabel(text.product).selectOption('6187');
    expect(await borderOf(lines.nth(1).getByLabel(text.product))).toBe(normal);
    await submit.tap();
    await expectAsked(lines.nth(0).getByLabel(text.cost), text.noCost);
    expect(sent).toHaveLength(0);
    const zero = form.getByRole('button', { name: text.zeroCost });
    await expectTapTarget(zero);
    await zero.tap();
    await expect(lines.nth(0).getByLabel(text.cost)).toHaveValue('0');
    await submit.tap();
    await expect(form).toHaveCount(0);
    expect(sent).toHaveLength(1);
    expect(sent[0].postDataJSON().items).toEqual([
      { product_id: ERP_LONG_PRODUCT_ID, quantity_ordered: 12, unit_cost: 0 },
      { product_id: '6187', quantity_ordered: 30, unit_cost: 0.08 },
    ]);
  });

  test(`the lines of a draft name what they miss in ${language}`, async ({ page, context }) => {
    await stubErpWorkspace(page, context, { language });
    const id = ERP_DRAFT_ORDER_IDS[0];
    const sent = await captureWrite(
      page,
      `/erp/purchase-order/v1/purchase-orders/${id}/items`,
      'PUT'
    );
    await page.goto(`${ERP_URL}/purchasing/${id}`);
    const screen = screenOf(page);
    await screen.getByRole('button', { name: text.edit, exact: true }).tap();
    const first = screen.getByTestId('purchase-order-line-fields').first();
    await first.getByLabel(text.cost).fill('');
    await first.getByLabel(text.quantity).fill('');
    await screen.getByRole('button', { name: text.save, exact: true }).tap();

    await expectAsked(first.getByLabel(text.quantity), text.noQuantity);
    await expect(first.getByLabel(text.cost)).toHaveAccessibleDescription(text.noCost);
    await expectNoHorizontalOverflow(page);
    await captureMobile(page, 'ops-draft-warnings');
    expect(sent).toHaveLength(0);
  });

  test(`a new transfer names what a line misses in ${language}`, async ({ page, context }) => {
    await stubErpWorkspace(page, context, { language });
    const sent = await captureWrite(page, '/erp/stock-transfer/v1/stock-transfers', 'POST');
    await page.goto(`${ERP_URL}/transfers`);
    await page.getByRole('button', { name: /New Transfer$/ }).tap();
    const form = formBox(page, text.transfer, 'Create Draft');
    await form.getByRole('combobox').nth(0).selectOption(ERP_WAREHOUSE_IDS[0]);
    await form.getByRole('combobox').nth(1).selectOption(ERP_WAREHOUSE_IDS[1]);
    const product = (line: number) => form.getByLabel(`Product for transfer item ${line}`);
    const quantity = (line: number) => form.getByLabel(`Quantity for transfer item ${line}`);
    const submit = form.getByRole('button', { name: 'Create Draft', exact: true });
    await product(1).selectOption(ERP_LONG_PRODUCT_ID);
    await quantity(1).fill('3');
    await form.getByRole('button', { name: '+ Add item', exact: true }).tap();
    await product(2).selectOption('6187');
    await submit.tap();

    await expectAsked(quantity(2), text.noQuantity);
    expect(sent).toHaveLength(0);
    await expectFitsViewport(form);
    await expectNoHorizontalOverflow(page, form);
    await captureMobile(page, 'ops-transfer-warnings');

    await quantity(2).fill('250');
    await submit.tap();
    await expect(form).toHaveCount(0);
    expect(sent).toHaveLength(1);
    expect(sent[0].postDataJSON().items).toEqual([
      { product_id: ERP_LONG_PRODUCT_ID, quantity: 3 },
      { product_id: '6187', quantity: 250 },
    ]);
  });

  test(`a new variant asks about a blank price in ${language}`, async ({ page, context }) => {
    await stubErpWorkspace(page, context, { language });
    const sent = await captureWrite(page, '/erp/variant/v1/variants', 'POST');
    await page.goto(`${ERP_URL}/variants`);
    await page.getByRole('button', { name: /New Variant$/ }).tap();
    const form = formBox(page, text.variant, text.create);
    await form.getByRole('combobox').selectOption(ERP_LONG_PRODUCT_ID);
    await form.getByPlaceholder(text.name).fill('Large');
    const price = form.getByLabel(text.price, { exact: true });
    const create = form.getByRole('button', { name: text.create, exact: true });
    await create.tap();

    await expectAsked(price, text.noPrice);
    expect(sent).toHaveLength(0);
    await expectNoHorizontalOverflow(page, form);
    await captureMobile(page, 'ops-variant-warning');

    const zero = form.getByRole('button', { name: text.zeroPrice });
    await expectTapTarget(zero);
    await zero.tap();
    await expect(price).toHaveValue('0');
    await create.tap();
    await expect(form).toHaveCount(0);
    expect(sent).toHaveLength(1);
    expect(sent[0].postDataJSON()).toMatchObject({
      product_id: ERP_LONG_PRODUCT_ID,
      sale_price: 0,
    });
  });
}

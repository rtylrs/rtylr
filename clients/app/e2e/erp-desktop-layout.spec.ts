import type { Locator, Page, Request } from '@playwright/test';
import {
  blockWith,
  boxOf,
  expectHeight,
  expectOneLine,
  expectUnder,
  formBox,
  headerRow,
  shownText,
} from './desktop-layout';
import { expect, test } from './fixtures';
import {
  ERP_DRAFT_ORDER_IDS,
  ERP_LONG_PRODUCT_ID,
  ERP_URL,
  ERP_WAREHOUSE_IDS,
  stubErpWorkspace,
} from './mobile/support/erp';
import { api } from './mobile/support/reads';
import {
  expectNoUnstubbedCalls,
  recordUnstubbedCalls,
  type UnstubbedCalls,
} from './mobile/support/unstubbed';

// These pin the desktop layout the phone fixes must leave alone, and what the
// two create forms send. They measure rendered boxes, not class names.
test.use({ viewport: { width: 1280, height: 720 } });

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

let unstubbed: UnstubbedCalls;

test.beforeEach(async ({ page, context }, testInfo) => {
  test.skip(testInfo.project.name === 'chromium-390', 'the width is set in this file');
  unstubbed = await recordUnstubbedCalls(context);
  await stubErpWorkspace(page, context);
});

test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status === 'passed') await expectNoUnstubbedCalls(page, unstubbed);
});

/** Checks that each cell sits under its own column name and that both rows are one line. */
async function expectColumns(
  header: Locator,
  row: Locator,
  cells: Record<string, string | RegExp>
): Promise<void> {
  const names = Object.keys(cells).map((name) => shownText(header, name));
  const values = Object.values(cells).map((value) => shownText(row, value));
  await expectOneLine(names);
  await expectOneLine(values);
  for (const [index, name] of names.entries()) await expectUnder(name, values[index]);
}

test('a purchase order sits on one line under its column headers', async ({ page }) => {
  await page.goto(`${ERP_URL}/purchasing`);
  const main = page.getByRole('main').last();
  const row = main.getByTestId('purchase-order-row').filter({ hasText: 'PO-2026-041' });

  await expectColumns(headerRow(main, ['Supplier', 'Total', 'Status']), row, {
    Supplier: /^Mediterranean Specialty/,
    Items: '2',
    Total: '$140,637.00',
    Status: 'Draft',
  });
  // The three together: a row split over two lines keeps some pairs side by side.
  await expectOneLine([
    row.getByRole('link'),
    shownText(row, '$140,637.00'),
    row.getByRole('button', { name: 'Print' }),
  ]);
});

test('products keep their column headers and one line a row', async ({ page }) => {
  await page.goto(`${ERP_URL}/products`);
  const main = page.getByRole('main').last();
  const row = blockWith(main, [
    page.getByRole('link', { name: 'Cup lid 12 oz', exact: true }),
    page.getByText('LID-12', { exact: true }),
    page.getByText('$0.10', { exact: true }),
    page.getByText('Low Stock', { exact: true }),
  ]);

  await expectColumns(headerRow(main, ['Name', 'SKU', 'Status']), row, {
    SKU: 'LID-12',
    Category: 'Cups and packaging',
    // The list draws a dash for every brand today.
    Brand: /^(-|Northwind Paper)$/,
    Stock: '900',
    Price: '$0.10',
    Status: 'Low Stock',
  });
  await expectOneLine([
    row.getByRole('checkbox'),
    row.getByRole('link', { name: 'Cup lid 12 oz', exact: true }),
    shownText(row, 'LID-12'),
  ]);
});

test('a stock transfer reads from and to on one line', async ({ page }) => {
  await page.goto(`${ERP_URL}/transfers`);
  const main = page.getByRole('main').last();
  const row = blockWith(main, [
    page.getByText('#274', { exact: true }),
    page.getByText('Hamra Branch Store', { exact: true }),
    page.getByRole('button'),
  ]);

  await expectOneLine([
    shownText(row, '#274'),
    shownText(row, 'Karantina Central Warehouse'),
    shownText(row, 'Hamra Branch Store'),
    shownText(row, 'Draft'),
    row.getByRole('button'),
  ]);
});

test('category rows keep their height', async ({ page }) => {
  await page.goto(`${ERP_URL}/categories`);
  const main = page.getByRole('main').last();
  const rowOf = (name: string): Locator =>
    blockWith(main, [page.getByText(name, { exact: true }), page.getByRole('button')]);

  await expectHeight(rowOf('Syrups'), 57);
  await expectHeight(rowOf('Coffee beans'), 61.5);
});

test('the new brand form is 320px wide in the middle of the window', async ({ page }) => {
  await page.goto(`${ERP_URL}/brands`);
  await page.getByRole('button', { name: 'New Brand' }).click();

  await expect(async () => {
    const box = await boxOf(formBox(page, 'New Brand', 'Create'));
    expect(box.width).toBeCloseTo(320, 0);
    expect(Math.abs(box.x + box.width / 2 - 640)).toBeLessThanOrEqual(1);
    expect(Math.abs(box.y + box.height / 2 - 360)).toBeLessThanOrEqual(1);
  }).toPass({ timeout: 5000 });
});

test('New Purchase Order sends the order the form describes, once', async ({ page }) => {
  const sent = await captureCreate(page, '/erp/purchase-order/v1/purchase-orders', {
    purchase_order_id: ERP_DRAFT_ORDER_IDS[0],
    message: 'created',
  });
  await page.goto(`${ERP_URL}/purchasing`);
  await page.getByRole('button', { name: 'New Order' }).click();

  const form = formBox(page, 'New Purchase Order', 'Create draft');
  await form.getByRole('combobox').first().selectOption('521');
  await form.getByPlaceholder('PO number*').fill('PO-2026-0112');
  await form.locator('input[type="date"]').fill('2026-03-24');
  await form.getByPlaceholder('Notes (optional)').fill('Ring the back gate');
  await form.getByRole('button', { name: '+ Add item' }).click();
  const lines = form.getByTestId('purchase-order-line-fields');
  await expect(lines).toHaveCount(2);
  await lines.nth(0).getByLabel('Product').selectOption(ERP_LONG_PRODUCT_ID);
  await lines.nth(0).getByLabel('Qty').fill('12');
  await lines.nth(0).getByLabel('Cost').fill('14.35');
  await lines.nth(1).getByLabel('Product').selectOption('6187');
  await lines.nth(1).getByLabel('Qty').fill('5000');
  await lines.nth(1).getByLabel('Cost').fill('0.08');

  await expectOneLine([
    lines.nth(0).getByLabel('Product'),
    lines.nth(0).getByLabel('Qty'),
    lines.nth(0).getByLabel('Cost'),
    lines.nth(0).getByRole('button'),
  ]);
  await expectHeight(lines.nth(0), 32);

  await form.getByRole('button', { name: 'Create draft' }).click();
  await expect(form).toBeHidden();
  await unstubbed.settled();

  expect(sent).toHaveLength(1);
  expect(sent[0].postDataJSON()).toEqual({
    supplier_id: '521',
    po_number: 'PO-2026-0112',
    currency: 'USD',
    tax_amount: 0,
    expected_delivery: '2026-03-24',
    notes: 'Ring the back gate',
    items: [
      { product_id: '6204', quantity_ordered: 12, unit_cost: 14.35 },
      { product_id: '6187', quantity_ordered: 5000, unit_cost: 0.08 },
    ],
  });
});

test('New Stock Transfer sends the transfer the form describes, once', async ({ page }) => {
  const sent = await captureCreate(page, '/erp/stock-transfer/v1/stock-transfers', {
    transfer_id: '274',
    message: 'created',
  });
  await page.goto(`${ERP_URL}/transfers`);
  await page.getByRole('button', { name: 'New Transfer' }).click();

  const form = formBox(page, 'New Stock Transfer', 'Create Draft');
  await form.getByRole('combobox').nth(0).selectOption(ERP_WAREHOUSE_IDS[0]);
  await form.getByRole('combobox').nth(1).selectOption(ERP_WAREHOUSE_IDS[1]);
  await form.getByPlaceholder('Notes (optional)').fill('Friday refill');
  await form.getByRole('button', { name: '+ Add item' }).click();
  await form.getByLabel('Product for transfer item 1').selectOption(ERP_LONG_PRODUCT_ID);
  await form.getByLabel('Quantity for transfer item 1').fill('3');
  await form.getByLabel('Product for transfer item 2').selectOption('6187');
  await form.getByLabel('Quantity for transfer item 2').fill('250');
  const line = [
    page.getByLabel('Product for transfer item 1'),
    page.getByLabel('Quantity for transfer item 1'),
    page.getByRole('button', { name: 'Remove transfer item 1' }),
  ];
  await expectOneLine(line);
  await expectHeight(blockWith(form, line), 42);

  await form.getByRole('button', { name: 'Create Draft' }).click();
  await expect(form).toBeHidden();
  await unstubbed.settled();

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
  expect(sent[0].headers()['idempotency-key']).toBeTruthy();
});

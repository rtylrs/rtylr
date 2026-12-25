import type { Locator, Page, Request } from '@playwright/test';
import { boxOf, expectHeight, expectOneLine, expectUnder } from './desktop-layout';
import { expect, test } from './fixtures';
import {
  ERP_DRAFT_ORDER_IDS,
  ERP_LONG_PRODUCT_ID,
  ERP_URL,
  ERP_WAREHOUSE_IDS,
  stubErpWorkspace,
} from './mobile/support/erp';
import { api } from './mobile/support/reads';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './mobile/support/unstubbed';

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

let unstubbed: string[];

test.beforeEach(async ({ page, context }, testInfo) => {
  test.skip(testInfo.project.name === 'chromium-390', 'These force a desktop width');
  unstubbed = await recordUnstubbedCalls(context);
  await stubErpWorkspace(page, context);
});

test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status === 'passed') await expectNoUnstubbedCalls(page, unstubbed);
});

test('a purchase order sits on one line under its column headers', async ({ page }) => {
  await page.goto(`${ERP_URL}/purchasing`);
  const main = page.getByRole('main').last();
  const row = main.getByTestId('purchase-order-row').first();

  await expectOneLine([
    row,
    row.getByRole('link'),
    row.getByText(/^Mediterranean Specialty/),
    row.getByText('$140,637.00', { exact: true }),
    row.getByText('Draft', { exact: true }),
  ]);
  await expectUnder(main.getByText('Supplier', { exact: true }), row.getByText(/^Mediterranean/));
  await expectUnder(main.getByText('Total', { exact: true }), row.getByText('$140,637.00'));
});

test('products keep their column headers and one line a row', async ({ page }) => {
  await page.goto(`${ERP_URL}/products`);
  const main = page.getByRole('main').last();
  const name = main.getByText('Cup lid 12 oz', { exact: true });

  await expectOneLine([
    main.getByText('Name', { exact: true }),
    main.getByText('SKU', { exact: true }),
    main.getByText('Category', { exact: true }),
  ]);
  await expectUnder(
    main.getByText('SKU', { exact: true }),
    main.getByText('LID-12', { exact: true })
  );
  await expectOneLine([name, main.getByText('LID-12', { exact: true })]);
});

test('a stock transfer reads from and to on one line', async ({ page }) => {
  await page.goto(`${ERP_URL}/transfers`);
  const main = page.getByRole('main').last();
  const row = main.getByText('#274', { exact: true }).locator('..');

  await expectOneLine([
    row,
    row.getByText('#274', { exact: true }),
    row.getByText('Karantina Central Warehouse', { exact: true }),
    row.getByText('Hamra Branch Store', { exact: true }),
    row.getByRole('button'),
  ]);
});

test('category rows keep their height', async ({ page }) => {
  await page.goto(`${ERP_URL}/categories`);
  const main = page.getByRole('main').last();
  const rowOf = (name: string): Locator =>
    main.getByText(name, { exact: true }).locator('xpath=../..');

  await expectHeight(rowOf('Syrups'), 57);
  await expectHeight(rowOf('Coffee beans'), 61.5);
});

test('the new brand form is a narrow box in the middle of the window', async ({ page }) => {
  await page.goto(`${ERP_URL}/brands`);
  await page.getByRole('button', { name: 'New Brand' }).click();
  const form = page.getByRole('heading', { name: 'New Brand', exact: true }).locator('..');

  await expect.poll(async () => (await boxOf(form)).width).toBe(320);
});

test('New Purchase Order sends the order the form describes, once', async ({ page }) => {
  const sent = await captureCreate(page, '/erp/purchase-order/v1/purchase-orders', {
    purchase_order_id: ERP_DRAFT_ORDER_IDS[0],
    message: 'created',
  });
  await page.goto(`${ERP_URL}/purchasing`);
  await page.getByRole('button', { name: 'New Order' }).click();

  const heading = page.getByRole('heading', { name: 'New Purchase Order', exact: true });
  const form = heading.locator('..');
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

  // The two controls of a line keep their height and share its line.
  await expectOneLine([lines.nth(0).getByLabel('Product'), lines.nth(0).getByLabel('Qty')]);
  await expectHeight(lines.nth(0), 32);

  await form.getByRole('button', { name: 'Create draft' }).click();
  await expect(heading).toBeHidden();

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

test('New Stock Transfer sends the transfer the form describes, once', async ({ page }) => {
  const sent = await captureCreate(page, '/erp/stock-transfer/v1/stock-transfers', {
    transfer_id: '274',
    message: 'created',
  });
  await page.goto(`${ERP_URL}/transfers`);
  await page.getByRole('button', { name: 'New Transfer' }).click();

  const heading = page.getByRole('heading', { name: 'New Stock Transfer', exact: true });
  const form = heading.locator('..');
  await form.getByRole('combobox').nth(0).selectOption(ERP_WAREHOUSE_IDS[0]);
  await form.getByRole('combobox').nth(1).selectOption(ERP_WAREHOUSE_IDS[1]);
  await form.getByPlaceholder('Notes (optional)').fill('Friday refill');
  await form.getByRole('button', { name: '+ Add item' }).click();
  await form.getByLabel('Product for transfer item 1').selectOption(ERP_LONG_PRODUCT_ID);
  await form.getByLabel('Quantity for transfer item 1').fill('3');
  await form.getByLabel('Product for transfer item 2').selectOption('6187');
  await form.getByLabel('Quantity for transfer item 2').fill('250');
  await form.getByRole('button', { name: 'Create Draft' }).click();
  await expect(heading).toBeHidden();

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

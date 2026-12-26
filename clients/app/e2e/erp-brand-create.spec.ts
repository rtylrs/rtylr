import { expect, test } from './fixtures';
import { ERP_URL, stubErpWorkspace } from './mobile/support/erp';
import { api } from './mobile/support/reads';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './mobile/support/unstubbed';

test('brand creation finishes before the catalog refresh and keeps a rejected draft', async ({
  page,
  context,
}, testInfo) => {
  const unstubbed = await recordUnstubbedCalls(context);
  await stubErpWorkspace(page, context);
  await page.goto(`${ERP_URL}/brands`);
  await expect(page.getByText('Cedar Roasters', { exact: true })).toBeVisible();

  let release!: () => void;
  const catalog = new Promise<void>((resolve) => {
    release = resolve;
  });
  let refreshing = false;
  let writes = 0;
  await page.route(api('/erp/brand/v1/brands'), async (route) => {
    const request = route.request();
    if (request.method() === 'POST') {
      writes += 1;
      if (writes === 1) {
        return route.fulfill({ status: 400, json: { message: 'Invalid name' } });
      }
      return route.fulfill({ json: { brand_id: '902', message: 'Created' } });
    }
    if (request.method() !== 'GET' || writes < 2) return route.fallback();
    refreshing = true;
    await catalog;
    return route.fulfill({
      json: { brands: [{ id: '902', name: 'Test Orchard', product_count: '0' }], has_more: false },
    });
  });

  await page.getByRole('button', { name: 'New Brand' }).click();
  const name = page.getByPlaceholder('Brand name');
  const submit = page.getByRole('button', { name: 'Create', exact: true });
  await name.fill('Test Orchard');
  await submit.click();
  await expect(page.getByText('Failed to create brand', { exact: true })).toHaveCount(1);
  await expect(name).toHaveValue('Test Orchard');
  await page.screenshot({ path: `brand-error-${testInfo.project.name}.png`, animations: 'disabled' });
  try {
    await submit.click();
    await expect.poll(() => refreshing).toBe(true);
    await expect(name).toBeHidden();
    await expect(page.getByText('Brand created', { exact: true })).toBeVisible();
    await page.screenshot({ path: `brand-success-${testInfo.project.name}.png`, animations: 'disabled' });
  } finally {
    release();
  }
  await expect(page.getByText('Test Orchard', { exact: true })).toBeVisible();
  expect(writes).toBe(2);
  await expectNoUnstubbedCalls(page, unstubbed);
});

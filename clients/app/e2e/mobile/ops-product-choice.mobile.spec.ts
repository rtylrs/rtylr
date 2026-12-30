import type { Locator, Request } from '@playwright/test';
import { formBox } from '../desktop-layout';
import { test, expect } from '../fixtures';
import { captureMobile, expectFitsViewport, expectNoHorizontalOverflow } from './support/checks';
import { ERP_URL, ERP_WAREHOUSE_IDS, erpProducts, stubErpWorkspace } from './support/erp';
import { api } from './support/reads';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

const TEXT = {
  en: {
    transfer: 'New Stock Transfer',
    variant: 'New Variant',
    create: 'Create',
    search: 'Search products',
    pick: 'Select a product',
    long: 'Single origin Ethiopian Yirgacheffe whole bean coffee, 1 kilo',
  },
  ar: {
    transfer: 'تحويل مخزون جديد',
    variant: 'متغير جديد',
    create: 'إنشاء',
    search: 'البحث عن المنتجات',
    pick: 'اختر منتجًا',
    long: 'قهوة إثيوبية يرغاتشيف أحادية المصدر حبوب كاملة محمصة تحميصًا فاتحًا',
  },
};

const shownIn = (picker: Locator): Promise<string> =>
  picker.evaluate((select: HTMLSelectElement) => select.selectedOptions[0]?.text ?? '');

for (const language of MOBILE_LANGUAGES) {
  const text = TEXT[language];

  test(`a transfer line keeps its product through a search in ${language}`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const unstubbed = await recordUnstubbedCalls(context);
    const products = erpProducts(language);
    products[0] = { ...products[0], name: text.long, sku: 'BEAN-1KG' };
    products[1] = { ...products[1], sku: 'SECOND-2' };
    await stubErpWorkspace(page, context, { language, products });
    const sent: Request[] = [];
    await page.route(api('/erp/stock-transfer/v1/stock-transfers'), (route) => {
      if (route.request().method() !== 'POST') return route.fallback();
      sent.push(route.request());
      return route.fulfill({ json: { transfer_id: '274', message: 'created' } });
    });
    const searches: string[] = [];
    page.on('request', (request) => {
      const url = new URL(request.url());
      if (url.pathname.endsWith('/erp/product/v1/products')) {
        searches.push(url.searchParams.get('search') ?? '');
      }
    });

    await page.goto(`${ERP_URL}/transfers`);
    await page.getByRole('button', { name: /New Transfer$/ }).tap();
    const form = formBox(page, text.transfer, 'Create Draft');
    await form.getByRole('combobox').nth(0).selectOption(ERP_WAREHOUSE_IDS[0]);
    await form.getByRole('combobox').nth(1).selectOption(ERP_WAREHOUSE_IDS[1]);
    const first = form.getByLabel('Product for transfer item 1');
    const second = form.getByLabel('Product for transfer item 2');
    await first.selectOption(products[0].id ?? '');
    await form.getByRole('button', { name: '+ Add item', exact: true }).tap();
    const before = searches.length;
    await form.getByLabel(text.search).fill('SECOND-2');
    await expect(second.locator('option')).toHaveCount(2);

    expect(await shownIn(first)).toBe(`${text.long} (BEAN-1KG)`);
    await second.selectOption(products[1].id ?? '');
    await form.getByLabel('Quantity for transfer item 1').fill('3');
    await form.getByLabel('Quantity for transfer item 2').fill('250');
    await expectFitsViewport(form);
    await expectNoHorizontalOverflow(page, form);
    await captureMobile(page, 'ops-transfer-product-kept');
    // The search itself is the only call: the chosen product is not fetched again.
    expect(searches.slice(before)).toEqual(['SECOND-2']);

    await form.getByRole('button', { name: 'Create Draft', exact: true }).tap();
    await expect(form).toHaveCount(0);
    await expectNoUnstubbedCalls(page, unstubbed);
    expect(sent).toHaveLength(1);
    expect(sent[0].postDataJSON()).toEqual({
      from_warehouse_id: ERP_WAREHOUSE_IDS[0],
      to_warehouse_id: ERP_WAREHOUSE_IDS[1],
      notes: '',
      items: [
        { product_id: products[0].id, quantity: 3 },
        { product_id: products[1].id, quantity: 250 },
      ],
    });
  });

  test(`a new variant keeps its product through a search in ${language}`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const products = erpProducts(language);
    products[0] = { ...products[0], name: text.long, sku: 'BEAN-1KG' };
    products[1] = { ...products[1], sku: 'SECOND-2' };
    await stubErpWorkspace(page, context, { language, products });
    await page.goto(`${ERP_URL}/variants`);
    await page.getByRole('button', { name: /New Variant$/ }).tap();
    const form = formBox(page, text.variant, text.create);
    const picker = form.getByRole('combobox');
    await picker.selectOption(products[0].id ?? '');
    await form.getByLabel(text.search).fill('SECOND-2');

    // The placeholder, the chosen product and the one that matches.
    await expect(picker.locator('option')).toHaveCount(3);
    expect(await shownIn(picker)).toBe(`${text.long} (BEAN-1KG)`);
    await expectNoHorizontalOverflow(page, form);
  });
}

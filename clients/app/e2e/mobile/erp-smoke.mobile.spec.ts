import { test, expect } from '../fixtures';
import {
  ERP_DRAFT_ORDER_IDS,
  ERP_LONG_PRODUCT_ID,
  ERP_RECEIVABLE_ORDER_ID,
  ERP_URL,
  stubErpWorkspace,
  type ErpWorkspace,
} from './support/erp';
import {
  expectNoFailures,
  expectSmokeScreen,
  recordFailures,
  type SmokeScreen,
} from './support/smoke';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

type Screen = SmokeScreen<ErpWorkspace>;

const productNamed = (erp: ErpWorkspace, id: string): string | undefined =>
  erp.products.find((product) => product.id === id)?.name;

const screens: Screen[] = [
  { path: '', heading: 'Inventory Overview', shows: (erp) => erp.orders[0].poNumber },
  { path: '/inventory', heading: 'Inventory', shows: (erp) => erp.products[0].name },
  { path: '/products', heading: 'Products', shows: (erp) => erp.products[0].name },
  {
    path: `/products/${ERP_LONG_PRODUCT_ID}`,
    heading: /^Single origin Ethiopian/,
    shows: (erp) => erp.brands[0].name,
  },
  { path: '/categories', heading: 'Categories', shows: (erp) => erp.categories[1].name },
  { path: '/brands', heading: 'Brands', shows: (erp) => erp.brands[0].name },
  { path: '/variants', heading: 'Product Variants', shows: (erp) => erp.variants[0].name },
  { path: '/price-lists', heading: 'Price Lists', shows: (erp) => erp.priceLists[1].name },
  { path: '/barcodes', heading: 'Barcode Generator', shows: (erp) => erp.products[0].name },
  { path: '/warehouses', heading: 'Warehouses', shows: (erp) => erp.warehouses[0].name },
  { path: '/transfers', heading: 'Stock Transfers', shows: () => '#274' },
  { path: '/stock-takes', heading: 'Stock Takes', shows: (erp) => erp.warehouses[0].name },
  {
    path: `/receiving?order=${ERP_RECEIVABLE_ORDER_ID}`,
    heading: 'Goods Receiving',
    shows: (erp) => productNamed(erp, ERP_LONG_PRODUCT_ID),
  },
  { path: '/expiry', heading: 'Expiry Tracking', shows: (erp) => erp.expiring[0].name },
  { path: '/alerts', heading: 'Low Stock Alerts', shows: (erp) => productNamed(erp, '6187') },
  { path: '/reorder', heading: 'Reorder Suggestions', shows: (erp) => productNamed(erp, '6187') },
  {
    path: '/valuation',
    heading: 'Inventory Valuation',
    shows: (erp) => erp.categories[3].name,
  },
  { path: '/purchasing', heading: 'Purchase Orders', shows: (erp) => erp.orders[0].poNumber },
  {
    path: `/purchasing/${ERP_DRAFT_ORDER_IDS[0]}`,
    heading: /PO-2026-041/,
    shows: () => '$140,637.00',
  },
  { path: '/suppliers', heading: 'Suppliers', shows: (erp) => erp.suppliers[0].name },
];

const arabicScreens: Screen[] = [
  { path: '/warehouses', heading: 'المستودعات', shows: (erp) => erp.warehouses[0].name },
  { path: '/categories', heading: 'الفئات', shows: (erp) => erp.categories[1].name },
];

for (const language of ['en', 'ar'] as const) {
  test.describe(`operations screens in ${language}`, () => {
    for (const screen of language === 'en' ? screens : arabicScreens) {
      test(`${screen.path || '/'} opens with its heading and data`, async ({ page, context }) => {
        const unstubbed = await recordUnstubbedCalls(context);
        const failures = recordFailures(page);
        const erp = await stubErpWorkspace(page, context, { language });
        await page.goto(`${ERP_URL}${screen.path}`);

        await expect(page.locator('html')).toHaveAttribute(
          'dir',
          language === 'ar' ? 'rtl' : 'ltr'
        );
        await expectSmokeScreen(page, screen, erp);
        await expectNoUnstubbedCalls(page, unstubbed);
        await expectNoFailures(page, failures);
      });
    }
  });
}

import type { Locator, Page } from '@playwright/test';
import { encodeCreateInvoiceResponse } from '@voxire/voxie/finance/invoices/v1/types';
import { test, expect } from '../fixtures';
import { captureMobile, expectNoHorizontalOverflow } from './support/checks';
import {
  FINANCE_URL,
  FIN_INVOICE_ID,
  finInvoiceDetail,
  stubFinanceWorkspace,
} from './support/finance';
import { MOBILE_LANGUAGES } from './support/session';

/** Saving an invoice with an unfinished line, after jumping ahead with the step strip. */
const WORDS = {
  en: {
    items: '2 Items',
    preview: '4 Preview',
    draft: 'Save as Draft',
    send: 'Save & Send',
    description: 'Add a description',
    quantity: 'Enter a quantity above 0',
    price: 'Enter a price above 0',
  },
  ar: {
    items: '2 البنود',
    preview: '4 المعاينة',
    draft: 'حفظ كمسودة',
    send: 'حفظ وإرسال',
    description: 'أضف وصفًا',
    quantity: 'أدخل كمية أكبر من 0',
    price: 'أدخل سعرًا أكبر من 0',
  },
} as const;

const screen = (page: Page): Locator => page.getByRole('main').last();
const button = (page: Page, name: string): Locator =>
  screen(page).getByRole('button', { name, exact: true });
const field = (page: Page, line: number, index: number): Locator =>
  screen(page).getByRole('row').nth(line).locator('input').nth(index);

for (const language of MOBILE_LANGUAGES) {
  const words = WORDS[language];

  for (const saveAs of ['draft', 'send'] as const) {
    test(`an unfinished line stops ${saveAs} and is shown in ${language}`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      const finance = await stubFinanceWorkspace(page, context, { language });
      const bodies: { items: unknown[] }[] = [];
      await page.route(
        /localhost:9999\/finance\/invoices\/v1\/invoices(\/\d+\/status)?$/,
        (route) => {
          const method = route.request().method();
          if (method === 'PATCH') return route.fulfill({ json: { message: 'updated' } });
          if (method !== 'POST') return route.fallback();
          bodies.push(route.request().postDataJSON());
          const invoice = finInvoiceDetail(language, { id: '4255', status: 'draft' });
          return route.fulfill({ json: encodeCreateInvoiceResponse({ invoice }) });
        }
      );
      await page.goto(`${FINANCE_URL}/invoices/new`);
      const { firstName, lastName } = finance.customers[0];
      await screen(page).getByRole('button', { name: 'Select client', exact: true }).click();
      await screen(page)
        .getByRole('button', { name: `${firstName} ${lastName}` })
        .click();
      await button(page, words.items).click();
      await field(page, 1, 0).fill('Catering');
      await field(page, 1, 2).fill('25.50');
      for (let extra = 0; extra < 2; extra++) await button(page, 'Add line item').click();
      await field(page, 2, 0).fill('Delivery');
      await field(page, 2, 2).fill('10');
      await button(page, words.preview).click();
      await button(page, words[saveAs]).click();

      await expect(screen(page).getByRole('alert')).toHaveCount(1);
      const description = field(page, 3, 0);
      const price = field(page, 3, 2);
      await expect(description).toBeFocused();
      await expect(description).toBeInViewport({ ratio: 0.98 });
      await expect(description).toHaveAccessibleDescription(words.description);
      await expect(price).toHaveAccessibleDescription(words.price);
      for (const message of [words.description, words.price]) {
        await expect(screen(page).getByText(message, { exact: true })).toBeInViewport({ ratio: 1 });
      }
      await expect(field(page, 1, 0)).not.toHaveAttribute('aria-invalid');
      await expectNoHorizontalOverflow(page);
      await captureMobile(page, `fin-invoice-line-checks-${saveAs}`);
      expect(bodies).toHaveLength(0);

      await description.fill('Staff');
      await price.fill('5');
      await expect(screen(page).getByRole('alert')).toHaveCount(0);
      await button(page, words.preview).click();
      await button(page, words[saveAs]).click();
      await expect(page).toHaveURL(`${FINANCE_URL}/invoices`);
      expect(bodies).toHaveLength(1);
      expect(bodies[0].items).toEqual([
        expect.objectContaining({ description: 'Catering', unit_price: 25.5 }),
        expect.objectContaining({ description: 'Delivery', unit_price: 10 }),
        expect.objectContaining({ description: 'Staff', unit_price: 5 }),
      ]);
    });
  }

  test(`a cloned line of no quantity stops the save and is shown in ${language}`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const detail = finInvoiceDetail(language);
    const items = (detail.items ?? []).slice(0, 1).map((item) => ({ ...item, quantity: 0 }));
    await stubFinanceWorkspace(page, context, {
      language,
      invoiceDetails: { [FIN_INVOICE_ID]: { invoice: { ...detail, items }, payments: [] } },
    });
    await page.goto(`${FINANCE_URL}/invoices/${FIN_INVOICE_ID}`);
    await button(page, 'Clone').click();
    await button(page, words.items).click();
    await expect(field(page, 1, 1)).toHaveValue('0');
    await button(page, words.preview).click();
    await button(page, words.draft).click();
    await expect(field(page, 1, 1)).toBeFocused();
    await expect(field(page, 1, 1)).toHaveAccessibleDescription(words.quantity);
    await expect(screen(page).getByText(words.quantity, { exact: true })).toBeInViewport({
      ratio: 1,
    });
    await expect(page).toHaveURL(/invoices\/new/);
    await expectNoHorizontalOverflow(page);
    await captureMobile(page, 'fin-invoice-line-checks-quantity');
  });
}

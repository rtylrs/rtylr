import type { Locator, Page } from '@playwright/test';
import { encodeCreateInvoiceResponse } from '@voxire/voxie/finance/invoices/v1/types';
import { test, expect } from '../fixtures';
import { captureMobile, expectNoHorizontalOverflow } from './support/checks';
import { FINANCE_URL, finInvoiceDetail, stubFinanceWorkspace } from './support/finance';
import { MOBILE_LANGUAGES } from './support/session';

/** A price with thousands signs, typed key by key on a phone as a person does. */
const WORDS = {
  en: { next: 'Next', draft: 'Save as Draft', read: 'Read as' },
  ar: { next: 'التالي', draft: 'حفظ كمسودة', read: 'تُقرأ' },
} as const;

const screen = (page: Page): Locator => page.getByRole('main').last();
const button = (page: Page, name: string): Locator =>
  screen(page).getByRole('button', { name, exact: true });
const field = (page: Page, index: number): Locator =>
  screen(page).getByRole('row').nth(1).locator('input').nth(index);

for (const language of MOBILE_LANGUAGES) {
  const words = WORDS[language];

  test(`one and a half million is read aloud and saved whole in ${language}`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const finance = await stubFinanceWorkspace(page, context, { language });
    const bodies: { items: { quantity: number; unit_price: number; total: number }[] }[] = [];
    await page.route(/localhost:9999\/finance\/invoices\/v1\/invoices$/, (route) => {
      if (route.request().method() !== 'POST') return route.fallback();
      bodies.push(route.request().postDataJSON());
      const invoice = finInvoiceDetail(language, { id: '4255', status: 'draft' });
      return route.fulfill({ json: encodeCreateInvoiceResponse({ invoice }) });
    });
    await page.goto(`${FINANCE_URL}/invoices/new`);
    const { firstName, lastName } = finance.customers[0];
    await screen(page).getByRole('button', { name: 'Select client', exact: true }).click();
    await screen(page)
      .getByRole('button', { name: `${firstName} ${lastName}` })
      .click();
    await button(page, words.next).click();
    await field(page, 0).fill('Catering');

    // Text between the digits of a quantity is refused, and the 1 comes back.
    await field(page, 1).fill('2 x 5');
    await field(page, 1).blur();
    await expect(field(page, 1)).toHaveValue('1');

    const price = field(page, 2);
    const reading = page.locator(`id=${await price.getAttribute('aria-describedby')}`);
    await price.tap();
    await expect(reading).toBeEmpty();
    for (const [typed, amount] of [
      ['1,5', '$1.50'],
      ['00', '$1,500.00'],
      [',0', '$15,000.00'],
      ['00', '$1,500,000.00'],
    ]) {
      await price.pressSequentially(typed);
      await expect(reading).toHaveText(`${words.read} ${amount}`);
    }
    await expect(price).toHaveValue('1,500,000');
    await expect(reading).toBeInViewport({ ratio: 1 });
    await expectNoHorizontalOverflow(page);
    await captureMobile(page, 'fin-amount-thousands');

    // One tap with the field still focused is enough: nothing moves under the finger.
    await button(page, words.next).tap();
    await expect(price).toHaveCount(0);
    await button(page, words.next).click();
    await button(page, words.draft).click();
    await expect(page).toHaveURL(`${FINANCE_URL}/invoices`);
    expect(bodies).toHaveLength(1);
    expect(bodies[0].items).toEqual([
      expect.objectContaining({ quantity: 1, unit_price: 1500000, total: 1500000 }),
    ]);
  });
}

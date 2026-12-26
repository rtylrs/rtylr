import type { Locator, Page } from '@playwright/test';
import { encodeCreateInvoiceResponse } from '@voxire/voxie/finance/invoices/v1/types';
import { encodeFinanceSettings } from '@voxire/voxie/finance/settings/v1/types';
import { test, expect } from '../fixtures';
import { captureMobile } from './support/checks';
import { FINANCE_URL, finInvoiceDetail, stubFinanceWorkspace } from './support/finance';
import { MOBILE_LANGUAGES } from './support/session';

/** Typing the numbers of an invoice line on a phone, digit by digit as a person does. */
const WORDS = {
  en: { next: 'Next', items: '2 Items', draft: 'Save as Draft' },
  ar: { next: 'التالي', items: '2 البنود', draft: 'حفظ كمسودة' },
} as const;

const screen = (page: Page): Locator => page.getByRole('main').last();
const button = (page: Page, name: string): Locator =>
  screen(page).getByRole('button', { name, exact: true });
const field = (page: Page, index: number): Locator =>
  screen(page).getByRole('row').nth(1).locator('input').nth(index);

async function typeOver(target: Locator, text: string) {
  await target.tap();
  await target.press('End');
  const { length } = await target.inputValue();
  for (let i = 0; i < length; i++) await target.press('Backspace');
  await expect(target).toHaveValue('');
  await target.pressSequentially(text);
  await expect(target).toHaveValue(text);
}

for (const language of MOBILE_LANGUAGES) {
  const words = WORDS[language];

  test(`a quantity typed over and an Arabic price are what is saved in ${language}`, async ({
    page,
    context,
  }) => {
    const finance = await stubFinanceWorkspace(page, context, { language });
    const bodies: { items: unknown[] }[] = [];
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
    await typeOver(field(page, 1), '2');
    await typeOver(field(page, 2), '٢٥٫٥٠');
    await captureMobile(page, 'fin-amount-entry-typed');
    await typeOver(field(page, 3), '٥٫٥');
    await field(page, 3).blur();
    await expect(field(page, 2)).toHaveValue('25.5');
    await expect(field(page, 3)).toHaveValue('5.5');
    // 2 x 25.50 is 51.00, and 5.5% of that is 2.805.
    const line = screen(page).getByRole('row').nth(1);
    await expect(line.getByText('$53.81', { exact: true })).toBeVisible();

    await button(page, words.next).click();
    await button(page, words.next).click();
    await button(page, words.draft).click();
    await expect(page).toHaveURL(`${FINANCE_URL}/invoices`);
    expect(bodies).toHaveLength(1);
    expect(bodies[0].items).toEqual([
      {
        description: 'Catering',
        quantity: 2,
        unit: 'item',
        unit_price: 25.5,
        tax_rate: 5.5,
        discount_pct: 0,
        sort_order: '0',
        total: 51,
      },
    ]);
  });

  for (const currency of ['USD', 'KWD', 'LBP', 'CHF']) {
    test(`the ${currency} symbol stays clear of the price in ${language}`, async ({
      page,
      context,
    }) => {
      const finance = await stubFinanceWorkspace(page, context, { language });
      await page.route(/localhost:9999\/finance\/settings\/v1\/settings/, (route) =>
        route.fulfill({ json: encodeFinanceSettings({ ...finance.settings, currency }) })
      );
      for (const width of [390, 1280]) {
        await page.setViewportSize({ width, height: 956 });
        await page.goto(`${FINANCE_URL}/invoices/new`);
        await button(page, words.items).click();
        const price = field(page, 2);
        await price.fill('123456.75');
        const { symbol, start, end, cut } = await price.evaluate((input: HTMLInputElement) => {
          const code = document.createRange();
          code.selectNodeContents(input.previousElementSibling as Element);
          const drawn = code.getBoundingClientRect();
          const box = input.getBoundingClientRect();
          const style = getComputedStyle(input);
          const rtl = style.direction === 'rtl';
          return {
            symbol: code.toString(),
            // How far each reaches from the edge the text starts at.
            end: rtl ? box.right - drawn.left : drawn.right - box.left,
            start: parseFloat(style.paddingInlineStart),
            cut: input.scrollWidth > input.clientWidth + 1,
          };
        });
        expect(symbol).toBe(currency === 'USD' ? '$' : currency);
        expect(start, `the amount starts after ${symbol} at ${width}px`).toBeGreaterThan(end + 2);
        if (width === 390) {
          expect(cut, 'a six figure price is whole on a phone').toBe(false);
          await captureMobile(page, `fin-amount-entry-${currency}`);
        }
      }
    });
  }
}

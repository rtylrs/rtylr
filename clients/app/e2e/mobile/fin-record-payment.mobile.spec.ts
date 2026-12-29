import type { Locator, Page } from '@playwright/test';
import { encodeGetInvoiceResponse } from '@voxire/voxie/finance/invoices/v1/types';
import { test, expect } from '../fixtures';
import { captureMobile } from './support/checks';
import {
  FINANCE_URL,
  FIN_INVOICE_ID,
  finInvoiceDetail,
  stubFinanceWorkspace,
} from './support/finance';
import { MOBILE_LANGUAGES } from './support/session';

/** Another payment is recorded elsewhere while Record Payment is open. */
const TOO_MUCH = {
  en: 'Payment cannot exceed the remaining amount due',
  ar: 'لا يمكن أن يتجاوز الدفع المبلغ المتبقي المستحق',
} as const;

/** The phone comes back online after the invoice has gone stale, so the page reads it again. */
async function reconnect(page: Page): Promise<void> {
  await page.clock.fastForward('06:00');
  const read = page.waitForResponse(
    (response) =>
      response.url().endsWith(`/invoices/${FIN_INVOICE_ID}`) &&
      response.request().method() === 'GET'
  );
  await page.evaluate(() => {
    window.dispatchEvent(new Event('offline'));
    window.dispatchEvent(new Event('online'));
  });
  await read;
}

for (const language of MOBILE_LANGUAGES) {
  test(`a typed payment stays when the balance changes in ${language}`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await stubFinanceWorkspace(page, context, { language });
    let paid = 0;
    const payments: unknown[] = [];
    await page.route(
      new RegExp(`localhost:9999/finance/invoices/.*/invoices/${FIN_INVOICE_ID}(/payments)?$`),
      (route) => {
        if (route.request().method() === 'POST') {
          payments.push(route.request().postDataJSON());
          return route.fulfill({ json: {} });
        }
        const invoice = finInvoiceDetail(language, {
          total: 500,
          amountPaid: paid,
          amountDue: 500 - paid,
        });
        return route.fulfill({ json: encodeGetInvoiceResponse({ invoice, payments: [] }) });
      }
    );
    await page.goto(`${FINANCE_URL}/invoices/${FIN_INVOICE_ID}`);
    await page.getByRole('button', { name: 'Record Payment', exact: true }).click();
    const dialog = page.getByRole('dialog');
    const amount: Locator = dialog.getByRole('textbox').first();
    await expect(amount).toHaveValue('500');

    paid = 100;
    await reconnect(page);
    await expect(amount).toHaveValue('400');

    await amount.fill('250');
    paid = 300;
    await reconnect(page);
    await dialog.getByRole('textbox').last().fill('TXN-1');
    await expect(amount).toHaveValue('250');
    await dialog.getByRole('button', { name: 'Record Payment', exact: true }).click();
    await expect(page.getByText(TOO_MUCH[language])).toBeVisible();
    await expect(amount).toHaveValue('250');
    await captureMobile(page, 'fin-record-payment-typed');
    expect(payments).toEqual([]);
  });
}

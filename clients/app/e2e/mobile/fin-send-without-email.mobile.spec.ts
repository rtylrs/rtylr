import type { Locator, Page } from '@playwright/test';
import { encodeCreateInvoiceResponse } from '@voxire/voxie/finance/invoices/v1/types';
import { test, expect } from '../fixtures';
import { captureMobile } from './support/checks';
import { FINANCE_URL, finInvoiceDetail, stubFinanceWorkspace } from './support/finance';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';

/** Sending invoices that have no email address: nothing is emailed, so the app asks. */
const WORDS = {
  en: {
    send: 'Send',
    title: 'No email address',
    both: 'Mark as sent anyway?',
    list: 'Send anyway?',
    mark: 'Mark as sent',
    cancel: 'Cancel',
    marked: 'Invoice marked as sent. Nothing was emailed.',
    line: 'Line 1: no price',
    leaveOut: 'Send only the ones with an email (2)',
    ready: 'Send only the complete ones with an email (1)',
    all: 'Go on with all (4)',
    items: '2 Items',
    preview: '4 Preview',
    saveAndSend: 'Save & Send',
    saved: 'Invoice INV-9 marked as sent',
  },
  ar: {
    send: 'إرسال',
    title: 'لا يوجد عنوان بريد إلكتروني',
    both: 'هل تريد وضع علامة «مرسلة» رغم ذلك؟',
    list: 'هل تريد الإرسال رغم ذلك؟',
    mark: 'وضع علامة «مرسلة»',
    cancel: 'إلغاء',
    marked: 'وُضعت علامة «مرسلة» على الفاتورة. لم يُرسل أي بريد إلكتروني.',
    line: 'البند 1: بلا سعر',
    leaveOut: 'إرسال التي لها بريد إلكتروني فقط (2)',
    ready: 'إرسال المكتملة التي لها بريد إلكتروني فقط (1)',
    all: 'المتابعة مع الكل (4)',
    items: '2 البنود',
    preview: '4 المعاينة',
    saveAndSend: 'حفظ وإرسال',
    saved: 'وُضعت علامة «مرسلة» على الفاتورة INV-9',
  },
} as const;

/** Complete and with an email, unfinished, without an email, and both unfinished and without. */
const DRAFTS = [
  { id: '5201', price: 40, email: 'accounts@example.test' },
  { id: '5202', price: 0, email: 'accounts@example.test' },
  { id: '5203', price: 40, email: '' },
  { id: '5204', price: 0, email: '' },
] as const;

const screen = (page: Page): Locator => page.getByRole('main').last();

async function expectTappable(buttons: Locator[]): Promise<void> {
  for (const button of buttons) {
    await expect(button).toBeInViewport({ ratio: 1 });
    // The dialog grows while it opens, which a bounding box would measure.
    const height = await button.evaluate((element) => (element as HTMLElement).offsetHeight);
    expect(height).toBeGreaterThanOrEqual(44);
  }
}

async function open(
  page: Page,
  context: Parameters<typeof stubFinanceWorkspace>[1],
  language: MobileLanguage
): Promise<string[]> {
  const service = language === 'ar' ? 'تدريب الموظفين' : 'Staff training';
  const details = DRAFTS.map(({ id, price, email }) =>
    finInvoiceDetail(language, {
      id,
      invoiceNumber: `INV-${id}`,
      status: 'draft',
      clientEmail: email,
      items: [{ description: service, unitPrice: price, quantity: 1, taxRate: 0, total: price }],
    })
  );
  await page.setViewportSize({ width: 390, height: 844 });
  await stubFinanceWorkspace(page, context, {
    language,
    invoices: details,
    invoiceDetails: Object.fromEntries(
      details.map((invoice) => [invoice.id, { invoice, payments: [] }])
    ),
  });
  const sends: string[] = [];
  await page.route(/localhost:9999\/finance\/invoices\/v1\/invoices\/\d+\/send$/, (route) => {
    sends.push(/invoices\/(\d+)\/send$/.exec(route.request().url())?.[1] ?? '');
    return route.fulfill({ json: { message: 'sent' } });
  });
  return sends;
}

for (const language of MOBILE_LANGUAGES) {
  const words = WORDS[language];

  test(`the page of an invoice asks before it is marked as sent in ${language}`, async ({
    page,
    context,
  }) => {
    const sends = await open(page, context, language);
    await page.goto(`${FINANCE_URL}/invoices/5204`);
    const send = screen(page).getByRole('button', { name: words.send, exact: true });
    await send.click();
    const both = page.getByRole('dialog', { name: words.both });
    await expect(both.getByText(words.line)).toBeInViewport();
    await both.getByRole('button', { name: words.cancel, exact: true }).click();
    expect(sends).toEqual([]);

    await page.goto(`${FINANCE_URL}/invoices/5203`);
    await send.click();
    const dialog = page.getByRole('dialog', { name: words.title });
    const cancel = dialog.getByRole('button', { name: words.cancel, exact: true });
    const mark = dialog.getByRole('button', { name: words.mark, exact: true });
    await expect(cancel).toBeFocused();
    await expectTappable([cancel, mark]);
    await captureMobile(page, 'fin-send-without-email-page');
    await mark.dblclick();
    await expect(page.getByText(words.marked)).toBeVisible();
    await expect(dialog).toHaveCount(0);
    expect(sends).toEqual(['5203']);
  });

  test(`the list names the invoices without an email in ${language}`, async ({ page, context }) => {
    const sends = await open(page, context, language);
    await page.goto(`${FINANCE_URL}/invoices`);
    const boxes = screen(page).getByRole('table').getByRole('checkbox');
    for (let row = 0; row < DRAFTS.length; row++) await boxes.nth(row).check();
    await screen(page).getByRole('button', { name: 'Send 4', exact: true }).click();
    const dialog = page.getByRole('dialog', { name: words.list });
    const button = (name: string): Locator => dialog.getByRole('button', { name, exact: true });
    await expect(button(words.cancel)).toBeFocused();
    await expect(dialog.getByRole('list')).toHaveCount(2);
    await expect(dialog.getByRole('list').first().getByRole('listitem')).toHaveText([
      /INV-5203/,
      /INV-5204/,
    ]);
    await expectTappable([words.cancel, words.leaveOut, words.ready, words.all].map(button));
    const overflow = await dialog.evaluate((element) => element.scrollWidth - element.clientWidth);
    expect(overflow).toBeLessThanOrEqual(1);
    await captureMobile(page, 'fin-send-without-email-list');

    await button(words.leaveOut).click();
    for (const id of ['5201', '5202']) {
      await page
        .getByRole('dialog', { name: `Send ${id}` })
        .getByRole('button', { name: 'Send Invoice' })
        .click();
    }
    await expect(page.getByRole('dialog')).toHaveCount(0);
    expect(sends).toEqual(['5201', '5202']);
  });

  test(`Save and Send asks for a client without an email in ${language}`, async ({
    page,
    context,
  }) => {
    await open(page, context, language);
    const writes: string[] = [];
    await page.route('http://localhost:9999/crm/**/customers**', (route) =>
      route.fulfill({
        json: { customers: [{ id: '911', first_name: 'Rana', last_name: 'Khoury', email: '' }] },
      })
    );
    await page.route(/localhost:9999\/finance\/invoices\/v1\/invoices(\/9\/status)?$/, (route) => {
      const method = route.request().method();
      if (method === 'GET') return route.fallback();
      writes.push(method);
      if (method === 'PATCH') return route.fulfill({ json: { message: 'updated' } });
      const invoice = finInvoiceDetail(language, { id: '9', invoiceNumber: 'INV-9' });
      return route.fulfill({ json: encodeCreateInvoiceResponse({ invoice }) });
    });
    await page.goto(`${FINANCE_URL}/invoices/new`);
    const button = (name: string): Locator =>
      screen(page).getByRole('button', { name, exact: true });
    await button('Select client').click();
    await screen(page).getByRole('button', { name: 'Rana Khoury' }).click();
    await button(words.items).click();
    const fields = screen(page).getByRole('row').nth(1).locator('input');
    await fields.nth(0).fill('Catering');
    await fields.nth(2).fill('25.50');
    await button(words.preview).click();
    await button(words.saveAndSend).click();
    const dialog = page.getByRole('dialog', { name: words.title });
    const cancel = dialog.getByRole('button', { name: words.cancel, exact: true });
    const mark = dialog.getByRole('button', { name: words.mark, exact: true });
    await expect(cancel).toBeFocused();
    await expectTappable([cancel, mark]);
    await captureMobile(page, 'fin-send-without-email-new');
    await cancel.click();
    expect(writes).toEqual([]);
    await button(words.saveAndSend).click();
    await mark.click();
    await expect(page.getByText(words.saved)).toBeVisible();
    expect(writes).toEqual(['POST', 'PATCH']);
  });
}

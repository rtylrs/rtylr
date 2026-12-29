import type { Locator, Page } from '@playwright/test';
import type { InvoiceItem } from '@voxire/voxie/finance/invoices/v1/types';
import { test, expect } from '../fixtures';
import { captureMobile } from './support/checks';
import { FINANCE_URL, finInvoiceDetail, stubFinanceWorkspace } from './support/finance';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';

/** Sending saved drafts that have a line without a description or a price. */
const WORDS = {
  en: {
    send: 'Send',
    title: 'Send anyway?',
    anyway: 'Send anyway',
    cancel: 'Cancel',
    lines: ['Line 2: no description', 'Line 3: no price', 'Line 4: no description and no price'],
    onlyComplete: 'Send only the complete ones (1)',
    all: 'Send all (3)',
    service: 'Staff training for the summer season at the seaside branch',
  },
  ar: {
    send: 'إرسال',
    title: 'هل تريد الإرسال رغم ذلك؟',
    anyway: 'إرسال رغم ذلك',
    cancel: 'إلغاء',
    lines: ['البند 2: بلا وصف', 'البند 3: بلا سعر', 'البند 4: بلا وصف ولا سعر'],
    onlyComplete: 'إرسال المكتملة فقط (1)',
    all: 'إرسال الكل (3)',
    service: 'تدريب الموظفين لموسم الصيف في فرع الواجهة البحرية',
  },
} as const;

const DRAFTS = ['5101', '5102', '5103'] as const;

const screen = (page: Page): Locator => page.getByRole('main').last();
// The dialog grows while it opens, which a bounding box would measure.
const layoutHeight = (target: Locator): Promise<number> =>
  target.evaluate((element) => (element as HTMLElement).offsetHeight);
const sidewaysOverflow = (target: Locator): Promise<number> =>
  target.evaluate((element) => element.scrollWidth - element.clientWidth);

async function openDrafts(
  page: Page,
  context: Parameters<typeof stubFinanceWorkspace>[1],
  language: MobileLanguage
): Promise<{ reads: string[]; sends: string[] }> {
  const line = (description: string, unitPrice: number): InvoiceItem => ({
    description,
    unitPrice,
    quantity: 1,
    taxRate: 0,
    total: unitPrice,
  });
  const { service } = WORDS[language];
  const complete = [line(service, 40)];
  const incomplete = [line(service, 40), line(' ', 5), line(service, 0), line('', 0)];
  const details = DRAFTS.map((id, index) =>
    finInvoiceDetail(language, {
      id,
      invoiceNumber: `INV-${id}`,
      status: 'draft',
      items: index === 0 ? complete : incomplete,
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
  const calls = { reads: [] as string[], sends: [] as string[] };
  await page.route(/localhost:9999\/finance\/invoices\/v1\/invoices\/\d+(\/send)?$/, (route) => {
    const [, id, send] = /invoices\/(\d+)(\/send)?$/.exec(route.request().url()) ?? [];
    if (send && route.request().method() === 'POST') {
      calls.sends.push(id);
      return route.fulfill({ json: { message: 'sent' } });
    }
    calls.reads.push(id);
    return route.fallback();
  });
  return calls;
}

for (const language of MOBILE_LANGUAGES) {
  const words = WORDS[language];

  test(`the page of a draft asks about its unfinished lines in ${language}`, async ({
    page,
    context,
  }) => {
    const { sends } = await openDrafts(page, context, language);
    await page.goto(`${FINANCE_URL}/invoices/${DRAFTS[1]}`);
    const send = screen(page).getByRole('button', { name: words.send, exact: true });
    await send.click();
    const dialog = page.getByRole('dialog', { name: words.title });
    const cancel = dialog.getByRole('button', { name: words.cancel, exact: true });
    await expect(cancel).toBeFocused();
    for (const text of words.lines) await expect(dialog.getByText(text)).toBeInViewport();
    const anyway = dialog.getByRole('button', { name: words.anyway, exact: true });
    for (const button of [cancel, anyway]) {
      await expect(button).toBeInViewport({ ratio: 1 });
      expect(await layoutHeight(button)).toBeGreaterThanOrEqual(44);
    }
    expect(await sidewaysOverflow(dialog)).toBeLessThanOrEqual(1);
    await captureMobile(page, 'fin-draft-send-warning-page');

    await page.keyboard.press('Enter');
    await expect(dialog).toHaveCount(0);
    expect(sends).toEqual([]);
    await send.click();
    await anyway.dblclick();
    await expect(dialog).toHaveCount(0);
    expect(sends).toEqual([DRAFTS[1]]);
  });

  test(`the list asks which of the selected drafts to send in ${language}`, async ({
    page,
    context,
  }) => {
    const { reads, sends } = await openDrafts(page, context, language);
    await page.goto(`${FINANCE_URL}/invoices`);
    const boxes = screen(page).getByRole('table').getByRole('checkbox');
    for (let row = 0; row < 3; row++) await boxes.nth(row).check();
    const start = screen(page).getByRole('button', { name: 'Send 3', exact: true });
    await start.click();
    const dialog = page.getByRole('dialog', { name: words.title });
    const cancel = dialog.getByRole('button', { name: words.cancel, exact: true });
    await expect(cancel).toBeFocused();
    await expect(dialog.getByRole('listitem')).toHaveCount(2);
    for (const id of DRAFTS.slice(1)) {
      await expect(dialog.getByText(`INV-${id}`)).toBeInViewport({ ratio: 1 });
    }
    const complete = dialog.getByRole('button', { name: words.onlyComplete, exact: true });
    for (const button of [
      cancel,
      complete,
      dialog.getByRole('button', { name: words.all, exact: true }),
    ]) {
      await expect(button).toBeInViewport({ ratio: 1 });
      expect(await layoutHeight(button)).toBeGreaterThanOrEqual(44);
    }
    expect(await sidewaysOverflow(dialog)).toBeLessThanOrEqual(1);
    await captureMobile(page, 'fin-draft-send-warning-list');
    expect([...reads].sort()).toEqual([...DRAFTS]);

    await cancel.click();
    expect(sends).toEqual([]);
    await start.click();
    await complete.click();
    const confirm = page.getByRole('dialog', { name: `Send ${DRAFTS[0]}` });
    expect(sends).toEqual([]);
    await confirm.getByRole('button', { name: 'Send Invoice' }).click();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    expect(sends).toEqual([DRAFTS[0]]);
  });
}

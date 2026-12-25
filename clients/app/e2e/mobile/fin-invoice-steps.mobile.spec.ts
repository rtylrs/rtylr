import type { Locator, Page } from '@playwright/test';
import { encodeCreateInvoiceResponse } from '@voxire/voxie/finance/invoices/v1/types';
import { test, expect } from '../fixtures';
import { captureMobile, expectNoHorizontalOverflow, expectWithinWidth } from './support/checks';
import { FINANCE_URL, finInvoiceDetail, stubFinanceWorkspace } from './support/finance';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

/**
 * The four steps of a new invoice on a phone (FIN-M03, FIN-M05), and the
 * request that saving sends. The line table of step 2 is still wider than the
 * phone (FIN-M04): it scrolls inside its card and its fields stay readable.
 */
const WORDS = {
  en: {
    dir: 'ltr',
    steps: ['Client', 'Items', 'Tax & Notes', 'Preview'],
    next: 'Next',
    back: 'Back',
    cancel: 'Cancel',
    draft: 'Save as Draft',
    send: 'Save & Send',
    hint: /^Review the invoice preview\./,
  },
  ar: {
    dir: 'rtl',
    steps: ['العميل', 'البنود', 'الضريبة والملاحظات', 'المعاينة'],
    next: 'التالي',
    back: 'رجوع',
    cancel: 'إلغاء',
    draft: 'حفظ كمسودة',
    send: 'حفظ وإرسال',
    hint: /^راجع معاينة الفاتورة\./,
  },
} as const;

/** 440px is the iPhone 16 Pro Max, 390px the narrowest phone we support. */
const WIDTHS = [440, 390];

const screen = (page: Page): Locator => page.getByRole('main').last();
const button = (page: Page, name: string): Locator =>
  screen(page).getByRole('button', { name, exact: true });

async function boxOf(target: Locator): Promise<{ x: number; y: number; w: number; h: number }> {
  const box = await target.boundingBox();
  if (!box) throw new Error(`${target} is not drawn`);
  return { x: box.x, y: box.y, w: box.width, h: box.height };
}

/** The open step is readable in full inside the strip, and no step name wraps. */
async function expectStepInView(page: Page, language: MobileLanguage, index: number) {
  const { steps } = WORDS[language];
  const step = button(page, `${index + 1} ${steps[index]}`);
  await expect(step).toHaveAttribute('aria-current', 'step');
  await expect
    .poll(() =>
      step.evaluate((element) => {
        const strip = element.parentElement?.getBoundingClientRect();
        const box = element.getBoundingClientRect();
        return !!strip && box.left >= strip.left - 1 && box.right <= strip.right + 1;
      })
    )
    .toBe(true);
  await expectOneLine(step);
}

async function expectOneLine(target: Locator) {
  const lines = await target.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    const text = [...range.getClientRects()].filter((rect) => rect.width > 0);
    const line = parseFloat(getComputedStyle(element).fontSize);
    return (
      Math.max(...text.map((rect) => rect.bottom)) - Math.min(...text.map((r) => r.top)) < line * 2
    );
  });
  expect(lines, `${target} is on one line`).toBe(true);
}

async function chooseClient(page: Page, name: string) {
  const picker = screen(page).getByRole('button', { name: 'Select client', exact: true });
  await picker.click();
  await screen(page).getByRole('button', { name }).click();
}

async function fillLine(page: Page) {
  const [description, quantity, price] = await screen(page)
    .getByRole('row')
    .nth(1)
    .locator('input')
    .all();
  await description.fill('Catering');
  await quantity.fill('2');
  await price.fill('25.50');
}

for (const language of MOBILE_LANGUAGES) {
  const words = WORDS[language];

  for (const width of WIDTHS) {
    test(`every step of a new invoice fits ${width}px in ${language}`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width, height: 956 });
      const unstubbed = await recordUnstubbedCalls(context);
      const finance = await stubFinanceWorkspace(page, context, { language });
      const shoot = (name: string) => captureMobile(page, `fin-invoice-steps-${name}-${width}`);
      await page.goto(`${FINANCE_URL}/invoices/new`);
      await expect(page.locator('html')).toHaveAttribute('dir', words.dir);

      await test.step('1: client and dates', async () => {
        const project = screen(page).locator('#invoice-project');
        await expect(project).toBeEnabled();
        await shoot('1-client');
        await expectNoHorizontalOverflow(page);
        await expectStepInView(page, language, 0);
        const picker = screen(page).getByRole('button', { name: 'Select client', exact: true });
        await expectWithinWidth(picker);
        await expectWithinWidth(screen(page).locator('input[type="date"]').first());
        await expectWithinWidth(screen(page).locator('input[type="date"]').last());
        await expectWithinWidth(project);

        await picker.click();
        const { firstName, lastName } = finance.customers[0];
        const option = screen(page).getByRole('button', { name: `${firstName} ${lastName}` });
        await expectWithinWidth(option);
        await expectNoHorizontalOverflow(page);
        await option.click();
        await button(page, words.next).click();
      });

      await test.step('2: items', async () => {
        await expectStepInView(page, language, 1);
        await expect(screen(page).locator('#contract-prefill')).toBeVisible();
        await shoot('2-items');
        await expectWithinWidth(screen(page).locator('#contract-prefill'));
        await expectWithinWidth(button(page, words.next));
        await fillLine(page);
        await expectNoHorizontalOverflow(page);
        const fields = await screen(page).getByRole('row').nth(1).locator('input').all();
        expect(fields).toHaveLength(4);
        for (const field of fields) {
          await field.scrollIntoViewIfNeeded();
          // Scrolling stops on whole pixels, so a sliver of the edge may stay hidden.
          await expect(field).toBeInViewport({ ratio: 0.98 });
          const clipped = await field.evaluate(
            (element: HTMLInputElement) => element.scrollWidth > element.clientWidth + 1
          );
          expect(clipped, 'the typed value is cut off').toBe(false);
        }
        await button(page, words.next).click();
      });

      await test.step('3: tax and notes', async () => {
        await expectStepInView(page, language, 2);
        await shoot('3-tax');
        await expectNoHorizontalOverflow(page);
        await expectWithinWidth(screen(page).locator('input[type="number"]'));
        await expectWithinWidth(screen(page).locator('textarea'));
        await button(page, words.next).click();
      });

      await test.step('4: preview', async () => {
        await expectStepInView(page, language, 3);
        await shoot('4-preview');
        await expectNoHorizontalOverflow(page);

        const hint = screen(page).getByText(words.hint);
        await expect(hint).toContainText(words.draft);
        await expect(hint).toContainText(words.send);
        const hintBox = await boxOf(hint);
        const company = await boxOf(screen(page).getByText(finance.settings.companyName ?? ''));
        expect(hintBox.w).toBeGreaterThanOrEqual(230);
        expect(company.y).toBeGreaterThan(hintBox.y + hintBox.h);

        await expectWithinWidth(screen(page).getByText('$56.61', { exact: true }).last());
        for (const name of [words.back, words.draft, words.send]) {
          await expectWithinWidth(button(page, name));
          await expectOneLine(button(page, name));
        }
      });

      await test.step('back to step 1 through the strip', async () => {
        for (const step of [2, 1, 0]) {
          await button(page, words.back).click();
          await expectStepInView(page, language, step);
        }
        await expect(button(page, words.cancel)).toBeVisible();
      });
      await expectNoUnstubbedCalls(page, unstubbed);
    });
  }

  for (const saveAs of ['draft', 'send'] as const) {
    test(`saving an invoice as ${saveAs} sends the same request in ${language}`, async ({
      page,
      context,
    }) => {
      const unstubbed = await recordUnstubbedCalls(context);
      const finance = await stubFinanceWorkspace(page, context, { language });
      const writes: unknown[] = [];
      await page.route(
        /localhost:9999\/finance\/invoices\/v1\/invoices(\/\d+\/status)?$/,
        (route) => {
          const request = route.request();
          const method = request.method();
          if (method !== 'POST' && method !== 'PATCH') return route.fallback();
          writes.push({
            method,
            path: new URL(request.url()).pathname,
            body: request.postDataJSON(),
          });
          const invoice = finInvoiceDetail(language, { id: '4255', status: 'draft' });
          return route.fulfill({
            json:
              method === 'POST' ? encodeCreateInvoiceResponse({ invoice }) : { message: 'updated' },
          });
        }
      );

      await page.goto(`${FINANCE_URL}/invoices/new`);
      const { id, firstName, lastName, email } = finance.customers[0];
      await chooseClient(page, `${firstName} ${lastName}`);
      await screen(page).locator('input[type="date"]').first().fill('2026-03-12');
      await screen(page).locator('input[type="date"]').last().fill('2026-04-15');
      await screen(page)
        .locator('#invoice-project')
        .selectOption(finance.projects[0].id ?? '');
      await button(page, words.next).click();
      await fillLine(page);
      await button(page, words.next).click();
      await screen(page).locator('input[type="number"]').fill('5');
      await screen(page).locator('textarea').fill('Two days');
      await button(page, words.next).click();

      // 2 x 25.50 less 5.00 is 46.00, and 11% of that is 5.06.
      for (const amount of ['$51.00', '$5.00', '$5.06', '$51.06']) {
        await expect(screen(page).getByText(amount, { exact: true }).last()).toBeVisible();
      }
      await button(page, words[saveAs]).click();
      await expect(page).toHaveURL(`${FINANCE_URL}/invoices`);

      const created = {
        method: 'POST',
        path: '/finance/invoices/v1/invoices',
        body: {
          customer_id: id,
          project_id: '52',
          client_name: `${firstName} ${lastName}`,
          client_email: email,
          client_address: '',
          client_tax_id: '',
          issue_date: '2026-03-12',
          due_date: '2026-04-15',
          currency: 'USD',
          discount_type: 'fixed',
          discount_value: 5,
          tax_rate: 0,
          notes: 'Two days',
          terms: '',
          items: [
            {
              description: 'Catering',
              quantity: 2,
              unit: 'item',
              unit_price: 25.5,
              tax_rate: 11,
              discount_pct: 0,
              sort_order: '0',
              total: 51,
            },
          ],
        },
      };
      const sent = {
        method: 'PATCH',
        path: '/finance/invoices/v1/invoices/4255/status',
        body: { status: 'sent' },
      };
      expect(writes).toEqual(saveAs === 'send' ? [created, sent] : [created]);
      await expectNoUnstubbedCalls(page, unstubbed);
    });
  }
}

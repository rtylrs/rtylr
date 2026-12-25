import { test, expect, type Page } from './fixtures';
import { PORTAL_URL, stubPortalSession } from './portal-session';

/**
 * A phone with the app icons on screen leaves 324px for the page. Money must
 * still read in full there: "$3,14…" for $3,145.00 reads as another amount.
 */

const API_URL = 'http://localhost:9999';

const stub = (page: Page, path: string, json: object) =>
  page.route(`${API_URL}${path}`, (route) => route.fulfill({ json }));

const stubProject = (page: Page, amounts: Record<string, string>) =>
  stub(page, '/insights/dashboard/v1/projects/8', {
    project: { project_id: '8', project_name: 'Terrace', status: 'active' },
    progress: { total_tasks: '10', completed_tasks: '4', percent: 40 },
    overdue_task_count: '0',
    overdue_tasks: [],
    hours: { this_month: { value: '90', delta_pct: 0 }, prior_minutes: '0' },
    invoices: { invoice_count: '3', overdue_count: '1', ...amounts },
  });

/** The text is on one line, inside its card, and nothing cuts it. */
async function expectWhole(page: Page, amount: string) {
  const figure = page.locator('main').getByText(amount, { exact: true });
  await expect(figure).toBeVisible();
  const fit = await figure.evaluate((element) => {
    const text = document.createRange();
    text.selectNodeContents(element);
    const inner = text.getBoundingClientRect();
    const card = element.closest('.rounded-xl')!.getBoundingClientRect();
    return {
      cut: element.scrollWidth > element.clientWidth,
      lines: text.getClientRects().length,
      inside: inner.left >= card.left && inner.right <= card.right,
    };
  });
  expect(fit, amount).toEqual({ cut: false, lines: 1, inside: true });
}

async function expectNoSidewaysScroll(page: Page) {
  const wider = await page.locator('main, main *').evaluateAll((elements) =>
    elements
      .filter((element) => {
        const { overflowX } = getComputedStyle(element);
        return (
          (overflowX === 'auto' || overflowX === 'scroll') &&
          element.scrollWidth > element.clientWidth
        );
      })
      .map((element) => `${element.scrollWidth}px of content in ${element.clientWidth}px`)
  );
  expect(wider).toEqual([]);
}

for (const language of ['en', 'ar']) {
  test.describe(`money on a phone (${language})`, () => {
    test.use({ viewport: { width: 390, height: 844 } });

    test.beforeEach(async ({ page, context }) => {
      await stubPortalSession(page, context, { isOwner: true, appIds: ['insights', 'finance'] });
      await context.addCookies([{ name: 'language', value: language, url: PORTAL_URL }]);
    });

    test('Insights shows every amount in full', async ({ page }) => {
      await stub(page, '/insights/**', {});
      await stub(page, '/insights/dashboard/v1/summary', {
        revenue: { value: '123456789', delta_pct: 12.4 },
        customers: { value: '0', delta_pct: 0 },
        orders: { value: '40', delta_pct: 3900 },
        margin: { value: 38.9, delta_pct: 6.5 },
      });
      await stub(page, '/insights/dashboard/v1/sales', {
        open_pipeline_value: '314500',
        open_deal_count: '6',
        won: { value: '73000', delta_pct: 0 },
        recent_won_deal_count: '1',
        mrr: { value: '1234500', delta_pct: 2 },
        active_contract_count: '2',
      });
      await page.goto(`${PORTAL_URL}/insights`);
      // The dash stands in for the customers, of whom there are none.
      for (const amount of ['$1,234,567.89', '–', '$3,145.00', '$730.00', '$12,345.00']) {
        await expectWhole(page, amount);
      }
      await expectNoSidewaysScroll(page);
    });

    test('a project in Insights shows every invoice amount in full', async ({ page }) => {
      await stub(page, '/insights/**', {});
      await stubProject(page, {
        invoiced: '123456789',
        paid: '1234500',
        outstanding: '314500',
        overdue: '73000',
      });
      await page.goto(`${PORTAL_URL}/insights/projects/8`);
      for (const amount of ['$1,234,567.89', '$12,345.00', '$3,145.00', '$730.00']) {
        await expectWhole(page, amount);
      }
      await expectNoSidewaysScroll(page);
    });

    test('the Finance dashboard does not scroll sideways', async ({ page }) => {
      await stub(page, '/finance/**', {});
      await stub(page, '/finance/dashboard/v1/dashboard', {
        total_revenue_mtd: 1234567.89,
        total_expenses_mtd: 5,
        net_profit_mtd: -5,
        total_receivable: 67.1,
        pending_expenses: 2,
        pending_expense_count: '1',
        monthly: ['07', '08', '09', '10', '11', '12'].map((month) => ({
          month: `2026-${month}`,
          revenue: 0,
          expenses: month === '12' ? 5 : 0,
        })),
        recent_activity: [
          {
            kind: 'expense',
            id: '1',
            description: 'Petty cash: a receipt with a long description',
            amount: 1234567.89,
            date: '2026-12-24',
            status: 'pending',
          },
        ],
      });
      await page.goto(`${PORTAL_URL}/finance`);
      await expect(page.locator('main svg[role="img"]')).toBeVisible();
      await expectNoSidewaysScroll(page);
    });
  });
}

test('very large amounts in every card read in full on a small laptop', async ({
  page,
  context,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await stubPortalSession(page, context, { isOwner: true });
  await stub(page, '/insights/**', {});
  await stubProject(page, {
    invoiced: '1234567890112',
    paid: '1234567890113',
    outstanding: '1234567890114',
    overdue: '1234567890115',
  });
  await page.goto(`${PORTAL_URL}/insights/projects/8`);
  for (const cents of ['12', '13', '14', '15']) {
    await expectWhole(page, `$12,345,678,901.${cents}`);
  }
  await expectNoSidewaysScroll(page);
});

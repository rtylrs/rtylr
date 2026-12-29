import { encodeResolveMyFeaturesResponse } from '@voxire/voxie/hub/feature/v1/types';
import { expectFitsViewport, expectNoHorizontalOverflow } from './support/checks';
import { test, expect } from '../fixtures';
import {
  FINANCE_URL,
  FIN_EXPENSE_ID,
  FIN_INVOICE_ID,
  stubFinanceWorkspace,
  type FinanceWorkspace,
} from './support/finance';
import {
  expectNoFailures,
  expectSmokeScreen,
  recordFailures,
  usd,
  type SmokeScreen,
} from './support/smoke';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

type Screen = SmokeScreen<FinanceWorkspace>;

const screens: Screen[] = [
  {
    path: '',
    heading: 'Recent activity',
    shows: (fin) => fin.dashboard.recentActivity?.[0].description,
  },
  {
    path: '/expenses',
    heading: 'Expenses',
    shows: (fin) => fin.expenses[0].description,
    // FIN-M01: the amount sits past the right edge of the table.
    cutOff: (scope) => scope.getByRole('cell', { name: '$1,284.60' }),
  },
  {
    path: '/expenses/new',
    heading: 'Submit Expense',
    offers: (fin) => fin.categories[0].name,
  },
  {
    path: `/expenses/${FIN_EXPENSE_ID}`,
    heading: /^Quarterly espresso machine maintenance/,
    shows: (fin) => fin.expenses[0].supplierName,
  },
  {
    path: '/invoices',
    heading: 'Invoices',
    shows: (fin) => fin.invoices[0].clientName,
    // FIN-M01: the row's actions sit past the right edge of the table.
    cutOff: (scope) =>
      scope.getByRole('row', { name: /INV-2026-0418/ }).getByRole('link', { name: 'View' }),
  },
  {
    path: '/invoices/new',
    heading: 'New Invoice',
    offers: (fin) => fin.projects[0].name,
  },
  {
    path: `/invoices/${FIN_INVOICE_ID}`,
    heading: 'Invoice INV-2026-0418',
    shows: () => '$128,450.42',
  },
  { path: '/invoices/recurring', heading: 'Recurring Invoices', shows: () => 'Quarterly' },
  {
    path: '/quotes',
    heading: 'Quotes & Estimates',
    shows: (fin) => fin.quotes[1].customerName,
  },
  {
    path: '/categories',
    heading: 'Expense Categories',
    shows: (fin) => fin.categories[2].name,
  },
  {
    path: '/bills',
    heading: 'Bills to Pay',
    shows: (fin) => fin.bills[0].supplierName,
    // FIN-M08: the due date and status sit past the right edge of the table.
    cutOff: (scope) => scope.getByRole('cell', { name: 'overdue', exact: true }),
  },
  { path: '/bank', heading: 'Bank Feeds', shows: (fin) => usd(fin.bankAccounts[0].balance) },
  {
    path: '/reconcile',
    heading: 'Reconciliation',
    shows: (fin) => fin.bankTransactions[0].description,
  },
  { path: '/pl', heading: 'Profit & Loss', shows: (fin) => usd(fin.profitAndLoss.netProfit) },
  {
    path: '/reports/balance-sheet',
    heading: 'Balance Sheet',
    shows: (fin) => usd(fin.accounts[3].currentBalance),
  },
  { path: '/reports/cash-flow', heading: 'Cash Flow', shows: () => '$30,255.50' },
  { path: '/reports/tax', heading: 'Tax Summary', shows: (fin) => usd(fin.taxReport.taxCollected) },
  {
    path: '/journal',
    heading: 'Journal',
    shows: (fin) => fin.journalEntries[1].description,
  },
  {
    path: '/accounts',
    heading: 'Chart of Accounts',
    shows: (fin) => fin.accounts[1].name,
  },
  { path: '/tax', heading: 'Tax rates', shows: (fin) => fin.taxConfigs[0].name },
];

const arabicScreens: Screen[] = [
  { path: '/expenses', heading: 'المصروفات', shows: (fin) => fin.expenses[0].description },
  {
    path: '/bills',
    heading: 'الفواتير المستحقة الدفع',
    shows: (fin) => fin.bills[0].supplierName,
  },
];

for (const language of ['en', 'ar'] as const) {
  test.describe(`finance screens in ${language}`, () => {
    for (const screen of language === 'en' ? screens : arabicScreens) {
      test(`${screen.path || '/'} opens with its heading and data`, async ({ page, context }) => {
        const unstubbed = await recordUnstubbedCalls(context);
        const failures = recordFailures(page);
        const finance = await stubFinanceWorkspace(page, context, { language });
        await page.goto(`${FINANCE_URL}${screen.path}`);

        await expect(page.locator('html')).toHaveAttribute(
          'dir',
          language === 'ar' ? 'rtl' : 'ltr'
        );
        await expectSmokeScreen(page, screen, finance);
        if (language === 'en' && screen.path === `/invoices/${FIN_INVOICE_ID}`) {
          await expectNoHorizontalOverflow(page);
          const balance = page.getByText('Balance due', { exact: true });
          await balance.scrollIntoViewIfNeeded();
          await expectFitsViewport(balance);
        }
        await expectNoUnstubbedCalls(page, unstubbed);
        await expectNoFailures(page, failures);
      });
    }
  });
}

test('payment help keeps keyboard focus without closing the payment dialog', async ({
  page,
  context,
}) => {
  const unstubbed = await recordUnstubbedCalls(context);
  const failures = recordFailures(page);
  await stubFinanceWorkspace(page, context, { language: 'en' });
  await page.route('**/hub/feature/v1/features/me', (route) =>
    route.fulfill({
      json: encodeResolveMyFeaturesResponse({
        features: { 'app.guide.allAreas': { enabled: true } },
      }),
    })
  );
  await page.goto(`${FINANCE_URL}/invoices/${FIN_INVOICE_ID}`);
  await page.getByRole('button', { name: 'Record Payment', exact: true }).click();
  const trigger = page.getByRole('button', { name: 'Help: Recording a payment', exact: true });
  const payment = page.getByRole('dialog').filter({ has: trigger });
  await trigger.focus();
  await page.keyboard.press('Enter');
  const help = page
    .getByRole('dialog')
    .filter({ has: page.getByRole('link') })
    .last();
  await expect(help).toBeVisible();
  await page.keyboard.press('Tab');
  await expect.poll(() => help.evaluate((el) => el.contains(document.activeElement))).toBe(true);
  await page.keyboard.press('Escape');
  await expect(help).toBeHidden();
  await expect(trigger).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(payment).toBeHidden();
  await expectNoUnstubbedCalls(page, unstubbed);
  await expectNoFailures(page, failures);
});

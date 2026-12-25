import type { BrowserContext, Page, Route } from './fixtures';
import { stubPortalSession } from './portal-session';
import { test, expect } from './fixtures';

/**
 * End-to-end: a manager reviews an expense a cashier paid at the till.
 *
 * Only the API is stubbed, so the generated client builds the real request.
 * The unit tests replace that client, and cannot see a field it drops.
 */

const FINANCE_URL = process.env.FINANCE_URL ?? 'http://localhost:5197/finance';
const API_URL = 'http://localhost:9999';

const json = (status: number, body: unknown) => ({
  status,
  contentType: 'application/json',
  body: JSON.stringify(body),
});

// As the server sends it: what is false or zero is left out, the version too.
const waiting = {
  id: '7',
  owner_id: '1',
  amount: 11.17,
  currency: 'USD',
  description: 'Ice',
  payment_method: 'cash',
  expense_date: '2026-12-15',
  status: 'approved',
  source_type: 'pos_register_entry',
  source_id: '5',
  review_status: 'pending',
  original_amount: 1000000,
  original_currency: 'LBP',
  exchange_rate: '89500',
};
const register = { base_currency: 'USD', cashier_name: 'Rana', location_name: 'Hamra' };

/** Opens the expense and answers its review with `answer`; returns what was sent. */
async function openExpense(
  page: Page,
  context: BrowserContext,
  language: string,
  answer: (route: Route) => Promise<void>,
  expense: Record<string, unknown> = waiting
): Promise<unknown[]> {
  const sent: unknown[] = [];
  await context.addCookies([
    { name: 'token', value: 'e2e-stub-token', url: FINANCE_URL },
    { name: 'language', value: language, url: FINANCE_URL },
  ]);
  await page.route(`${API_URL}/finance/**`, (route) => route.fulfill(json(200, {})));
  await stubPortalSession(page, context, { isOwner: true, appIds: ['finance'] });
  await page.route(`${API_URL}/hub/subscription/v1/my`, (route) =>
    route.fulfill(json(200, { subscription: null }))
  );
  await page.route(`${API_URL}/finance/expenses/v1/expenses/7`, (route) =>
    route.fulfill(json(200, { expense, register }))
  );
  await page.route(`${API_URL}/finance/expenses/v1/expenses/7/review`, async (route) => {
    expect(route.request().method()).toBe('PATCH');
    sent.push(route.request().postDataJSON());
    await answer(route);
  });
  await page.goto(`${FINANCE_URL}/expenses/7`);
  return sent;
}

test.describe('Finance - review of an expense from the register', () => {
  test('Confirm sends the version it saw, even the first one', async ({ page, context }) => {
    const sent = await openExpense(page, context, 'en', (route) =>
      route.fulfill(
        json(200, { expense: { ...waiting, review_status: 'approved', review_version: 1 } })
      )
    );
    await page.getByRole('button', { name: 'Confirm', exact: true }).click({ timeout: 15_000 });

    await expect(page.getByText('Expense confirmed')).toBeVisible({ timeout: 10_000 });
    expect(sent).toEqual([{ action: 'confirm', review_version: 0 }]);
  });

  test('shows a refusal in the language of the manager', async ({ page, context }) => {
    const message = 'Someone else reviewed this expense in the meantime';
    const sent = await openExpense(page, context, 'fr', (route) =>
      route.fulfill(json(409, { code: 'expense_review_stale', message }))
    );
    await page.getByRole('button', { name: 'Confirmer', exact: true }).click({ timeout: 15_000 });

    await expect(page.getByText(/a vérifié cette dépense entre-temps/)).toBeVisible({
      timeout: 10_000,
    });
    await expect(page.getByText(message)).toHaveCount(0);
    expect(sent).toHaveLength(1);
  });

  test('Settle sends the account chosen from the accounts the server lists', async ({
    page,
    context,
  }) => {
    const rejected = {
      ...waiting,
      status: 'rejected',
      review_status: 'rejected',
      review_version: 1,
    };
    const sent = await openExpense(
      page,
      context,
      'en',
      (route) => route.fulfill(json(200, { expense: rejected })),
      rejected
    );
    const bank = { id: '31', code: '1010', name: 'Bank', type: 'asset', currency: 'LBP' };
    await page.route(`${API_URL}/finance/account/v1/accounts?*`, (route) =>
      route.fulfill(
        json(200, {
          accounts: [
            { ...bank, is_active: true },
            { ...bank, id: '32', name: 'Dollar bank', currency: 'USD', is_active: true },
          ],
        })
      )
    );
    await page.getByRole('button', { name: 'Settle', exact: true }).click({ timeout: 15_000 });
    const dialog = page.getByRole('dialog', { name: 'Settle the expense' });
    await expect(dialog.getByRole('option')).toHaveText(['Cash (LBP)', '1010 Bank']);
    await dialog.getByLabel('Where the money went').selectOption('1010 Bank');
    await dialog.getByLabel('Reason').fill('The shop gave it back');
    await dialog.getByRole('button', { name: 'Settle expense' }).click();

    await expect(page.getByText('Expense settled')).toBeVisible({ timeout: 10_000 });
    expect(sent).toEqual([
      { action: 'settle', reason: 'The shop gave it back', account_id: '31', review_version: 1 },
    ]);
  });
});

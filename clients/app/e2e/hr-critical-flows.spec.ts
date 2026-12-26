import { stubPortalSession } from './portal-session';
import { test, expect, type Page, type Route } from './fixtures';

const HR_URL = process.env.HR_URL ?? 'http://localhost:5197/hr';
const API = 'http://localhost:9999';

const USER = {
  id: 1,
  email: 'hr-admin@acme.test',
  full_name: 'HR Admin',
  business_id: '1',
  role: 'admin',
  apps: ['hr'],
  plan_slug: 'pro',
};

async function installStubs(page: Page): Promise<void> {
  await page.route(`${API}/hr/**`, (route: Route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: '{}' })
  );
  await page.route(`${API}/subscriptions/**`, (route: Route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ subscription: null, billing: null }),
    })
  );
  await stubPortalSession(page, page.context(), { isOwner: true, appIds: ['hr'] });
  await page.route(`${API}/hr/config`, (route: Route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        config: {
          id: 1,
          setup_completed_at: '1767225600',
          currency: 'USD',
          weekly_hours: 40,
          payroll_enabled: true,
          payroll_configured: true,
          payroll_period: 'monthly',
        },
      }),
    })
  );
  await page.route(`${API}/hr/dashboard/v1/dashboard`, (route: Route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        stats: {
          total_staff: '1',
          on_shift_today: '0',
          pending_time_off: '0',
          payroll_draft: '0',
        },
      }),
    })
  );
  await page.route(/localhost:9999\/hr\/employees\/me(\?.*)?$/, (route: Route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ employee: { id: '42' } }),
    })
  );
  await page.route(/localhost:9999\/hr\/payroll\/runs(\?.*)?$/, (route: Route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        runs: [
          {
            id: 7,
            period_start: '2026-08-01',
            period_end: '2026-08-31',
            status: 'approved',
            total_gross: 12000,
            total_net: 9600,
            entries: [{ id: 1 }],
          },
        ],
        total: 1,
      }),
    })
  );
  await page.route(/localhost:9999\/hr\/leave\/v1\/balances(\?.*)?$/, (route: Route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        balances: [
          {
            leave_type_id: 3,
            entitled_days: 20,
            used_days: 5,
            pending_days: 2,
            remaining_days: 13,
          },
        ],
      }),
    })
  );
  await page.route(`${API}/hr/time-entry/v1/timesheets**`, (route: Route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        timesheets: [
          {
            id: 12,
            employee_id: 42,
            period_start: '2026-08-03',
            period_end: '2026-08-09',
            total_minutes: 2400,
            entries: [{ id: 1 }],
            status: 'submitted',
          },
        ],
        total: 1,
      }),
    })
  );
  await page.route(/localhost:9999\/hr\/timesheets(\?.*)?$/, (route: Route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        timesheets: [
          {
            id: 12,
            employee_id: 42,
            period_start: '2026-08-03',
            period_end: '2026-08-09',
            total_minutes: 2400,
            entries: [{ id: 1 }],
            status: 'submitted',
          },
        ],
        total: 1,
      }),
    })
  );
}

test.describe('HR critical staff flows', () => {
  test.beforeEach(async ({ context }) => {
    await context.addCookies([{ name: 'token', value: 'test-token', url: HR_URL }]);
  });

  test('Team Leave filters by staff directory membership', async ({ page }) => {
    await installStubs(page);
    await page.route(`${API}/hr/staff/v1/staff**`, (route) =>
      route.fulfill({
        json: {
          staff: [
            {
              id: '7',
              first_name: 'Avery',
              last_name: 'Reed',
              email: 'avery@example.test',
              role: 'Manager',
              status: 'Active',
              employment_type: 'Full-time',
            },
          ],
        },
      })
    );
    await page.route(/localhost:9999\/hr\/employees(\?.*)?$/, (route) =>
      route.fulfill({
        json: {
          employees: [
            { id: '43', email: 'avery@example.test' },
            { id: '7', email: 'former@example.test' },
          ],
        },
      })
    );
    await page.route(`${API}/hr/leave/v1/requests**`, (route) =>
      route.fulfill({
        json: {
          requests: new URL(route.request().url()).searchParams.has('employee_id')
            ? []
            : [
                {
                  id: '88',
                  employee_id: '72',
                  employee_name: 'Jordan Lee',
                  leave_type_id: '3',
                  start_date: '2026-01-12',
                  end_date: '2026-01-12',
                  total_days: 1,
                  status: 'approved',
                },
              ],
        },
      })
    );
    await page.goto(`${HR_URL}/leave`);
    await page.getByText('Team Leave', { exact: true }).click();
    const filter = page.getByLabel('Filter by employee');
    await expect(page.getByText('Jordan Lee', { exact: true })).toBeVisible();
    await expect(filter.locator('option')).toHaveText(['All employees', 'Avery Reed']);
    await filter.selectOption('43');
    await expect(page.getByText('Jordan Lee', { exact: true })).toHaveCount(0);
  });

  test('payroll shows an approved run and net total', async ({ page }) => {
    await installStubs(page);
    await page.goto(`${HR_URL}/payroll`);
    await expect(page.getByText('2026-08-01, 2026-08-31')).toBeVisible();
    await expect(page.getByText('$9,600.00', { exact: true }).first()).toBeVisible();
  });

  test('leave balances show remaining and used days', async ({ page }) => {
    await installStubs(page);
    await page.goto(`${HR_URL}/leave`);
    await expect(page.getByText('13')).toBeVisible();
    await expect(page.getByText('5')).toBeVisible();
  });

  test('pending approvals opens pending team leave', async ({ page }) => {
    await installStubs(page);
    await page.route(`${API}/hr/dashboard/v1/dashboard`, (route) =>
      route.fulfill({ json: { stats: { total_staff: '2', pending_time_off: '1' } } })
    );
    await page.route(`${API}/hr/leave/v1/requests**`, (route) => {
      const params = new URL(route.request().url()).searchParams;
      const team = !params.has('employee_id') && params.get('status') === 'pending';
      const request = {
        id: '51',
        employee_id: '43',
        employee_name: 'Avery Reed',
        leave_type_id: '3',
        start_date: '2026-12-28',
        end_date: '2026-12-28',
        total_days: 1,
        status: 'pending',
      };
      return route.fulfill({ json: { requests: team ? [request] : [] } });
    });
    await page.goto(`${HR_URL}/`);
    const link = page.getByRole('link', { name: /Leave\s*1$/ });
    await expect(link).toBeVisible();
    await link.click();
    await expect(page.getByText('Avery Reed', { exact: true }).first()).toBeVisible();
    await expect(page.getByRole('button', { name: 'Approve', exact: true })).toBeVisible();
  });

  test('approval chain lists submitted timesheet with approve action', async ({ page }) => {
    await installStubs(page);
    await page.goto(`${HR_URL}/timesheets/approvals`);
    await expect(page.getByText(/Employee #?42/i)).toBeVisible();
    await expect(page.getByRole('button', { name: /approve/i })).toBeVisible();
  });
});

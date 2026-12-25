import { flowAuthFields } from './support/flow-auth';
import { captureForPR } from './support/screenshot';
import { defaultStatuses, stubStatuses } from './support/flow-statuses';
import { test, expect, type Route } from './fixtures';

/**
 * Flow Cycles & Milestones E2E Specs
 */

const FLOW_URL = process.env.FLOW_URL ?? 'http://localhost:5197/flow';
const API_HOST = 'http://localhost:9999';

const FAKE_USER = {
  id: '1001',
  email: 'owner@test.local',
  full_name: 'Test Owner',
  business_id: '1',
  ...flowAuthFields('owner'),
};

const FAKE_CYCLES = [
  {
    id: '1',
    name: 'Sprint 1 - Foundations',
    description: 'Initial sprint cycle',
    start_date: '2026-08-01',
    end_date: '2026-08-15',
    status: 'active',
    project_id: '1',
  },
];

const FAKE_MILESTONES = [
  {
    id: '1',
    name: 'v1.0 Beta Release',
    description: 'Public beta milestone',
    target_date: '2026-08-30',
    computed_progress: 0,
    done_count: 0,
    task_count: 0,
    status: 'active',
    project_id: '1',
    project: { name: 'Alpha Project', color: '#64C5B9' },
  },
];

async function primeAuthCookie(context: import('@playwright/test').BrowserContext): Promise<void> {
  const fakeJwt = 'e2e-test-token';
  await context.addCookies([
    {
      name: 'token',
      value: fakeJwt,
      domain: 'localhost',
      path: '/',
      httpOnly: false,
      sameSite: 'Lax',
      secure: false,
    },
  ]);
}

test.describe('Flow - Cycles & Milestones', () => {
  test.beforeEach(async ({ context, page }) => {
    await primeAuthCookie(context);

    await page.route(`${API_HOST}/hub/user/v1/users/me`, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify(FAKE_USER),
      })
    );

    await page.route(/localhost:9999\/flow\/cycle\/v2\/cycles/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ cycles: FAKE_CYCLES }),
      })
    );

    await page.route(/localhost:9999\/flow\/project\/v2\/projects(\?.*)?$/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          projects: [{ id: '1', name: 'Alpha Project', color: '#64C5B9' }],
          pagination: { total: 1 },
        }),
      })
    );

    await page.route(/localhost:9999\/flow\/cycle\/v2\/cycles(\?.*)?$/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ cycles: FAKE_CYCLES, pagination: { total: 1 } }),
      })
    );

    await page.route(/localhost:9999\/flow\/milestone\/v2\/milestones/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ milestones: FAKE_MILESTONES }),
      })
    );

    await page.route(/localhost:9999\/flow\/milestone\/v2\/milestones(\?.*)?$/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ milestones: FAKE_MILESTONES, pagination: { total: 1 } }),
      })
    );

    await page.route(/localhost:9999\/flow\/workspace\/v1\/workspaces/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ workspaces: [{ id: '10', name: 'Personal Workspace' }] }),
      })
    );
  });

  for (const language of ['en', 'ar']) {
    test(`2235 ${language}`, async ({ page }) => {
      await page.context().addCookies([
        { name: 'language', value: language, domain: 'localhost', path: '/' },
        { name: 'rtylr-consent', value: 'denied', domain: 'localhost', path: '/' },
      ]);
      await page.route(/^https?:\/\/(?!localhost[:/])/, (route) => route.abort());
      await page.clock.setFixedTime(new Date('2026-08-10T12:00:00Z'));
      const project = {
        id: '1',
        name: 'New branch: Jounieh — Retail operations and launch readiness',
        color: '#64C5B9',
        status: 'active',
        visibility: 'private',
        icon: 'folder',
        task_count: 1,
      };
      const cycle = {
        ...FAKE_CYCLES[0],
        name: 'Cycle 1',
        scope: 1,
        completed: 0,
        committed_points: 5,
      };
      const prior = {
        ...cycle,
        id: '3',
        name: 'July launch',
        status: 'completed',
        start_date: '2026-07-01',
        end_date: '2026-07-15',
        completed_points: 3,
      };
      await page.route(/localhost:9999\/flow\/cycle\/v2\/cycles\/1$/, (r) =>
        r.fulfill({ json: { cycle } })
      );
      const tasks = [
        {
          id: '101',
          project_id: '1',
          owner_id: '1001',
          cycle_id: '1',
          title: 'Confirm opening hours',
          status: 'todo',
          status_id: '1',
          priority: 'medium',
          identifier: 'T-101',
          archived: false,
          subtask_count: 2,
          story_points: 5,
          completed_subtasks: 1,
          created_at: '2026-08-02T10:00:00Z',
        },
      ];
      await stubStatuses(page, () => defaultStatuses('1'));
      await page.route(/localhost:9999\/flow\/project\/v2\/projects(\?.*)?$/, (r) =>
        r.fulfill({
          json: {
            projects: [{ ...project, id: '2', name: 'Catering and events' }, project],
            pagination: { total: 2 },
          },
        })
      );
      await page.route(/localhost:9999\/flow\/project\/v2\/projects\/1$/, (r) =>
        r.fulfill({ json: { project } })
      );
      await page.route(/localhost:9999\/flow\/project\/v2\/projects\/members/, (r) =>
        r.fulfill({
          json: {
            members: [
              { id: '1', project_id: '1', user_id: '1001', name: 'Test Owner', role: 'admin' },
            ],
          },
        })
      );
      await page.route(/localhost:9999\/flow\/task\/v2\/tasks(\?.*)?$/, (r) =>
        r.fulfill({ json: { tasks, pagination: { total: 1 } } })
      );
      await page.route(/localhost:9999\/flow\/cycle\/v2\/cycles(\?.*)?$/, (r) =>
        r.fulfill({
          json: {
            cycles:
              new URL(r.request().url()).searchParams.get('project_id') === '1'
                ? [cycle, prior]
                : [],
          },
        })
      );
      await page.setViewportSize({ width: 1280, height: 844 });
      await page.goto(`${FLOW_URL}/cycles`);
      await expect(page.getByRole('progressbar').filter({ visible: true }).first()).toHaveAttribute(
        'aria-valuenow',
        '50',
        { timeout: 30000 }
      );
      await expect(page.locator('select').filter({ hasText: 'Jounieh' })).toHaveValue('1');
      const select = page.locator('select').filter({ hasText: 'Jounieh' });
      await expect(select).toHaveAccessibleName(/.+/);
      await expect(select.getByRole('option', { name: project.name, exact: true })).toHaveCount(1);
      await select.focus();
      await select.press('ArrowUp');
      await expect(select).toHaveValue('2');
      await select.press('ArrowDown');
      await expect(select).toHaveValue('1');
      await expect(page.getByText('July launch').first()).toBeVisible();
      await expect(select).toHaveAttribute('title', project.name);
      for (const width of [1280, 390, 640, 768, 320, 1024]) {
        await page.setViewportSize({ width, height: 844 });
        await captureForPR(page, `long-${language}-${width}`);
        expect
          .soft(
            await page.evaluate(
              () => document.documentElement.scrollWidth - document.documentElement.clientWidth
            )
          )
          .toBe(0);
        const controls = await select.evaluate((el) =>
          [el, el.parentElement.nextElementSibling].map((node) => {
            const r = node.getBoundingClientRect();
            return {
              left: r.left,
              right: r.right,
              width: r.width,
              clipped: node.scrollWidth > node.clientWidth + 1,
            };
          })
        );
        console.log(language, width, JSON.stringify(controls));
        for (const c of controls)
          expect.soft(c.left >= 0 && c.right <= width && c.width >= 44).toBeTruthy();
      }
      await page.setViewportSize({ width: 1280, height: 844 });
      await page.goto(`${FLOW_URL}/cycles/1`);
      await page.waitForLoadState('networkidle');
      await captureForPR(page, `points-${language}`);
      await page.goto(`${FLOW_URL}/p/1/dashboard`);
      await expect(page.getByText('Cycle 1', { exact: true }).first()).toBeVisible({
        timeout: 15000,
      });
      await page.waitForLoadState('networkidle');
      await captureForPR(page, `current-${language}`);
      await page.clock.setFixedTime(new Date('2026-08-16T12:00:00Z'));
      const response = page.waitForResponse(/cycle\/v2\/cycles/);
      await page.reload();
      await response;
      await page.waitForLoadState('networkidle');
      await expect(page.getByText('Cycle 1', { exact: true })).toHaveCount(0);
      await captureForPR(page, `ended-${language}`);
    });
  }

  test('cycles view renders cycle list', async ({ page }) => {
    await page.goto(`${FLOW_URL}/cycles`);
    await page.waitForLoadState('networkidle');

    await expect(page.getByText('Sprint 1 - Foundations').first()).toBeVisible();
  });

  test('milestones view renders milestone list', async ({ page }) => {
    await page.goto(`${FLOW_URL}/milestones`);
    await page.waitForLoadState('networkidle');

    await expect(page.getByText('v1.0 Beta Release').first()).toBeVisible();
  });
});

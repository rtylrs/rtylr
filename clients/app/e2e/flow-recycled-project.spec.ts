import { flowAuthFields } from './support/flow-auth';
import { test, expect, type Page, type Route } from './fixtures';
import { captureForPR } from './support/screenshot';
import { defaultStatuses, stubStatuses } from './support/flow-statuses';

/** An open project page while the project is in the recycle bin. */

const FLOW_URL = process.env.FLOW_URL ?? 'http://localhost:5197/flow';
const API_HOST = 'http://localhost:9999';

const PROJECT = {
  id: '1',
  name: 'Summer menu launch',
  description: '',
  icon: 'folder',
  color: '#64C5B9',
  status: 'active',
  visibility: 'private',
  task_count: 2,
  completed_count: 0,
};
const BIN_DATES = { archived_at: '2026-12-17T09:00:00Z', purge_at: '2027-01-16T09:00:00Z' };

const TASKS = ['Print the new price list', 'Photograph the cold drinks'].map((title, i) => ({
  id: String(101 + i),
  project_id: '1',
  owner_id: '1001',
  title,
  description: '',
  status: 'todo',
  status_id: '1',
  priority: 'medium',
  assignee_id: '1001',
  assignee_name: 'Test Owner',
  project_name: PROJECT.name,
  identifier: `T-${101 + i}`,
  archived: false,
  created_at: '2026-12-01T00:00:00Z',
}));

async function openRecycledProject(page: Page, language: string): Promise<{ restores: string[] }> {
  const restores: string[] = [];
  let recycled = true;
  await page.context().addCookies([
    { name: 'token', value: 'e2e-test-token', domain: 'localhost', path: '/', sameSite: 'Lax' },
    { name: 'rtylr-consent', value: 'denied', domain: 'localhost', path: '/', sameSite: 'Lax' },
    { name: 'language', value: language, domain: 'localhost', path: '/' },
  ]);
  await page.route(`${API_HOST}/hub/user/v1/users/me`, (route: Route) =>
    route.fulfill({
      json: {
        id: '1001',
        email: 'owner@test.local',
        full_name: 'Test Owner',
        business_id: '1',
        ...flowAuthFields('owner'),
      },
    })
  );
  await stubStatuses(page, () => defaultStatuses('1'));
  await page.route(/localhost:9999\/flow\/project\/v2\/projects\/1$/, (route: Route) =>
    route.fulfill({ json: { project: { ...PROJECT, ...(recycled ? BIN_DATES : {}) } } })
  );
  // The list holds live projects only.
  await page.route(/localhost:9999\/flow\/project\/v2\/projects(\?.*)?$/, (route: Route) =>
    route.fulfill({
      json: { projects: recycled ? [] : [PROJECT], pagination: { total: recycled ? 0 : 1 } },
    })
  );
  await page.route(/localhost:9999\/flow\/project\/v2\/projects\/archived\/restore$/, (route) => {
    restores.push(route.request().postData() ?? '');
    recycled = false;
    return route.fulfill({ json: { project: PROJECT } });
  });
  await page.route(/localhost:9999\/flow\/project\/v2\/projects\/members(\?.*)?$/, (route) =>
    route.fulfill({
      json: {
        members: [{ id: '1', project_id: '1', user_id: '1001', name: 'Test Owner', role: 'admin' }],
        pagination: { total: 1 },
      },
    })
  );
  await page.route(/localhost:9999\/flow\/task\/v2\/tasks(\?.*)?$/, (route: Route) =>
    route.fulfill({ json: { tasks: TASKS, pagination: { total: TASKS.length } } })
  );
  await page.goto(`${FLOW_URL}/p/1`);
  return { restores };
}

const TEXT = {
  en: ['This project is in the recycle bin.', 'January 16, 2027', 'Restore project', 'New task'],
  ar: ['هذا المشروع في سلة المحذوفات.', '16 يناير 2027', 'استعادة المشروع', 'مهمة جديدة'],
} as const;

test.describe('Flow: a project in the recycle bin @screenshots', () => {
  for (const [language, width] of [
    ['en', 1280],
    ['en', 390],
    ['ar', 390],
    ['ar', 1280],
  ] as const) {
    test(`says so and offers Restore, not New task (${language}, ${width}px)`, async ({ page }) => {
      const [notice, date, restore, newTask] = TEXT[language];
      await page.setViewportSize({ width, height: 844 });
      const { restores } = await openRecycledProject(page, language);

      const bar = page.getByRole('status').filter({ hasText: notice });
      await expect(bar).toContainText(date, { timeout: 30_000 });
      await expect(page.getByText(TASKS[0].title)).toBeVisible();
      // The app's own "+" stays; it starts a task in My tasks from here.
      await expect(page.getByText(newTask, { exact: true })).toHaveCount(0);
      await captureForPR(page, `flow-recycled-project-${language}-${width}`);
      const overflows = await page.evaluate(
        () => document.documentElement.scrollWidth > document.documentElement.clientWidth
      );
      expect(overflows).toBe(false);

      await bar.getByRole('button', { name: restore }).click();
      await expect(bar).toHaveCount(0);
      expect(restores).toHaveLength(1);
      // Back in the header, where a phone leaves it to the plus in the top bar.
      const create = page.getByText(newTask, { exact: true });
      await expect(create).toHaveCount(1);
      await expect(create).toBeVisible({ visible: width >= 640 });
      await captureForPR(page, `flow-restored-project-${language}-${width}`);
    });
  }
});

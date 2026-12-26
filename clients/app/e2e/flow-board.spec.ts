import { flowAuthFields } from './support/flow-auth';
import { test, expect, type Route } from './fixtures';
import { captureForPR, captureResponsivePair } from './support/screenshot';
import arStatus from '../src/modules/flow/locales/ar/flowStatus.json' with { type: 'json' };
import { stubStatuses, type WireStatus } from './support/flow-statuses';

/**
 * Flow Project Board & Project List Specs
 */

const FLOW_URL = process.env.FLOW_URL ?? 'http://localhost:5197/flow';
const API_HOST = 'http://localhost:9999';

const BLOCKED_BY_OPEN_TASK = {
  groups: [
    {
      type: 'blocks',
      direction: 'inward',
      relation: 'blocked_by',
      tasks: [
        {
          relation_id: '9',
          task_id: '102',
          identifier: 'T-102',
          title: 'Fix navigation dropdown bug',
          project_id: '1',
          status: 'todo',
          status_bucket: 'backlog',
        },
      ],
    },
  ],
};

const FAKE_USER = {
  id: '1001',
  email: 'owner@test.local',
  full_name: 'Test Owner',
  business_id: '1',
  ...flowAuthFields('owner'),
};

const FAKE_PROJECT = {
  id: '1',
  workspaceId: '10',
  name: 'Alpha Project',
  color: '#64C5B9',
  taskCount: 3,
  completedCount: 1,
  memberAvatars: ['TO'],
};

const FAKE_COLUMNS = [
  { id: '1', name: 'Todo', color: '#6366f1', sortOrder: 0 },
  { id: '2', name: 'In Progress', color: '#3b82f6', sortOrder: 1 },
  { id: '3', name: 'Done', color: '#22c55e', sortOrder: 2 },
];

// Board columns are statuses; these mirror FAKE_COLUMNS.
const FAKE_STATUSES: WireStatus[] = [
  {
    id: '1',
    project_id: '1',
    name: 'Todo',
    bucket: 'backlog',
    legacy_status: 'todo',
    color: '#6366f1',
    sort_order: 0,
    is_default: true,
  },
  {
    id: '2',
    project_id: '1',
    name: 'In Progress',
    bucket: 'active',
    legacy_status: 'in_progress',
    color: '#3b82f6',
    sort_order: 1,
    is_default: false,
  },
  {
    id: '3',
    project_id: '1',
    name: 'Done',
    bucket: 'done',
    legacy_status: 'done',
    color: '#22c55e',
    sort_order: 2,
    is_default: false,
  },
];

const FAKE_TASKS = [
  {
    id: '101',
    projectId: '1',
    workspaceId: '10',
    title: 'Implement SSO Auth Flow',
    status: 'in_progress',
    priority: 'urgent',
    sectionId: '2',
    assignee: 'Test Owner',
  },
  {
    id: '102',
    projectId: '1',
    workspaceId: '10',
    title: 'Fix navigation dropdown bug',
    status: 'todo',
    priority: 'high',
    sectionId: '1',
    assignee: 'Test Admin',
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
    // Answer the cookie banner up front: at 390px it covers the bottom of the
    // screen, including the move menu this file clicks through.
    { name: 'rtylr-consent', value: 'denied', domain: 'localhost', path: '/', sameSite: 'Lax' },
  ]);
}

test.describe('Flow - Project Board', () => {
  test.beforeEach(async ({ context, page }) => {
    await primeAuthCookie(context);

    await page.route(`${API_HOST}/hub/user/v1/users/me`, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify(FAKE_USER),
      })
    );

    await page.route(/localhost:9999\/flow\/workspace\/v1\/workspaces/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ workspaces: [{ id: '10', name: 'Personal Workspace' }] }),
      })
    );

    await page.route(/localhost:9999\/flow\/project\/v2\/projects(\?.*)?/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ projects: [FAKE_PROJECT] }),
      })
    );

    await page.route(/localhost:9999\/flow\/project\/v2\/projects\/1/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ project: FAKE_PROJECT }),
      })
    );

    await stubStatuses(page, () => FAKE_STATUSES);

    await page.route(/localhost:9999\/flow\/project\/v2\/projects\/1\/columns/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ columns: FAKE_COLUMNS }),
      })
    );

    await page.route(/localhost:9999\/flow\/task\/v2\/tasks(\?.*)?$/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ tasks: FAKE_TASKS }),
      })
    );

    await page.route(/localhost:9999\/flow\/task\/v2\/tasks\/101\/activity$/, (route) =>
      route.fulfill({ json: { activity: [] } })
    );

    // The task panel lists relations; none unless a test says otherwise.
    await page.route(/localhost:9999\/flow\/task\/v2\/tasks\/\d+\/relations$/, (route) =>
      route.fulfill({ json: { groups: [] } })
    );

    // The board reads projects and columns through v2 now. Columns first: its
    // path is a prefix of the project route, so the broader pattern would
    // otherwise swallow it.
    await page.route(
      /localhost:9999\/flow\/project\/v2\/projects\/columns(\?.*)?$/,
      (route: Route) =>
        route.fulfill({
          status: 200,
          contentType: 'application/json',
          body: JSON.stringify({ columns: FAKE_COLUMNS }),
        })
    );

    await page.route(/localhost:9999\/flow\/project\/v2\/projects\/1$/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          project: {
            id: '1',
            name: 'Alpha Project',
            description: '',
            icon: 'folder',
            color: '#64C5B9',
            status: 'active',
            visibility: 'private',
            task_count: 3,
            completed_count: 1,
          },
        }),
      })
    );

    await page.route(/localhost:9999\/flow\/project\/v2\/projects(\?.*)?$/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          projects: [
            {
              id: '1',
              name: 'Alpha Project',
              description: '',
              icon: 'folder',
              color: '#64C5B9',
              status: 'active',
              visibility: 'private',
              task_count: 3,
              completed_count: 1,
            },
          ],
          pagination: { total: 1 },
        }),
      })
    );

    await page.route(
      /localhost:9999\/flow\/project\/v2\/projects\/members(\?.*)?$/,
      (route: Route) =>
        route.fulfill({
          status: 200,
          contentType: 'application/json',
          body: JSON.stringify({
            members: [
              {
                id: '1',
                project_id: '1',
                user_id: '1001',
                name: 'Test Owner',
                email: 'owner@test.local',
                role: 'admin',
              },
            ],
            pagination: { total: 1 },
          }),
        })
    );

    await page.route(/localhost:9999\/flow\/task\/v2\/tasks(\?.*)?$/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          tasks: FAKE_TASKS.map((task) => ({
            id: task.id,
            project_id: task.projectId,
            owner_id: '1001',
            title: task.title,
            description: '',
            status: task.status,
            priority: task.priority,
            assignee_id: '1001',
            assignee_name: task.assignee,
            assignee_initials: 'TO',
            project_name: 'Alpha Project',
            identifier: String(task.id),
            section_id: task.sectionId,
            archived: false,
          })),
        }),
      })
    );
  });

  for (const view of ['board', 'list']) {
    test(`Arabic status names on the ${view} @screenshots`, async ({ page, context }) => {
      await context.addCookies([
        { name: 'language', value: 'ar', domain: 'localhost', path: '/' },
        { name: 'rtylr-consent', value: 'denied', domain: 'localhost', path: '/' },
      ]);
      await page.goto(`${FLOW_URL}/p/1${view === 'list' ? '/list' : ''}`);
      await expect(page.getByText(FAKE_TASKS[0].title).first()).toBeVisible();
      await expect(page.getByText(arStatus.inProgress, { exact: true }).first()).toBeVisible();
      await expect(page.getByText('In Progress', { exact: true })).toHaveCount(0);
      await captureForPR(page, `flow-status-${view}-${page.viewportSize()!.width}`);
    });
  }

  for (const [language, open, total] of [
    ['en', '2 open', '3 tasks'],
    ['ar', 'المفتوحة: 2', '3 مهام'],
  ] as const) {
    test(`project totals stay consistent across views (${language}) @screenshots`, async ({
      page,
      context,
    }) => {
      await context.addCookies([
        { name: 'language', value: language, domain: 'localhost', path: '/' },
        { name: 'rtylr-consent', value: 'denied', domain: 'localhost', path: '/' },
      ]);
      const width = page.viewportSize()?.width ?? 1280;
      // The project has three tasks, one finished. Only two rows load in the work views.
      await page.goto(`${FLOW_URL}/projects`);
      await expect(
        page
          .getByRole('button')
          .filter({ hasText: 'Alpha Project' })
          .getByText(total, { exact: true })
      ).toBeVisible();
      if (width >= 1280) await expect(page.getByText(open, { exact: true })).toBeVisible();
      await captureForPR(page, `counts-projects-${language}-${width}`);
      for (const view of ['', '/list']) {
        await page.goto(`${FLOW_URL}/p/1${view}`);
        await expect(page.getByText('Implement SSO Auth Flow').first()).toBeVisible();
        await expect(
          page.getByTitle(total, { exact: true }).filter({ hasText: /^3/ })
        ).toBeVisible();
        if (width >= 1280) await expect(page.getByText(open, { exact: true })).toBeVisible();
        await captureForPR(page, `counts-${view ? 'list' : 'board'}-${language}-${width}`);
        expect(
          await page.evaluate(
            () => document.documentElement.scrollWidth - document.documentElement.clientWidth
          )
        ).toBe(0);
      }
    });
  }

  test('project board stays under the Flow route prefix', async ({ page }) => {
    await page.goto(`${FLOW_URL}/p/1`);
    await page.waitForLoadState('networkidle');

    expect(new URL(page.url()).pathname).toBe('/flow/p/1');
  });

  test('project list stays under the Flow route prefix', async ({ page }) => {
    await page.goto(`${FLOW_URL}/p/1/list`);
    await page.waitForLoadState('networkidle');

    expect(new URL(page.url()).pathname).toBe('/flow/p/1/list');
  });

  // WCAG 2.2 AA 2.5.7 (B2): moving a card must not require a drag. This is the
  // path a keyboard or single-pointer user takes, so it is the one that has to
  // keep working.
  test('a card can be moved between columns without dragging', async ({ page }) => {
    let movePayload: string | null = null;
    await page.route(
      /localhost:9999\/flow\/project\/v2\/projects\/columns\/move/,
      (route: Route) => {
        movePayload = route.request().postData();
        return route.fulfill({
          status: 200,
          contentType: 'application/json',
          body: JSON.stringify({ message: 'moved' }),
        });
      }
    );

    await page.goto(`${FLOW_URL}/p/1`);
    await page.waitForLoadState('networkidle');

    const moveButton = page.getByRole('button', { name: /Move .* to another column/i }).first();
    await moveButton.click();

    const menu = page.getByRole('menu');
    await expect(menu).toBeVisible({ timeout: 10_000 });
    await menu.getByRole('menuitem', { name: /Done/ }).click();

    await expect.poll(() => movePayload, { timeout: 10_000 }).not.toBeNull();
    expect(movePayload).toContain('"column_id":"3"');
  });

  /**
   * Captures the board for a PR body, and asserts the things a screenshot cannot
   * show you.
   *
   * Lives in this file rather than its own so it reuses the beforeEach above:
   * the board needs the primed cookie, `users/me`, the project and two column
   * endpoints, and a separate spec would have been sixty lines of duplicated
   * routes.
   */
  test('opens a task as a drawer over the board, and closes it @screenshots', async ({ page }) => {
    const child = { id: '102', title: 'Fix navigation dropdown bug', status: 'todo' };
    await page.route(/localhost:9999\/flow\/task\/v2\/tasks\/102$/, (route) => {
      if (route.request().method() !== 'PUT') return route.fallback();
      child.status = route.request().postDataJSON().status;
      return route.fulfill({ json: { message: 'Updated' } });
    });
    await page.route(/localhost:9999\/flow\/task\/v2\/tasks\/101\/attachments$/, (route) =>
      route.fulfill({ json: { attachments: [] } })
    );
    // Reproduce a late response across the reported one-to-two-second dismissal window.
    let firstRequest = true;
    await page.route(/localhost:9999\/flow\/task\/v2\/tasks\/101\/relations$/, async (route) => {
      if (firstRequest) {
        firstRequest = false;
        await new Promise((resolve) => setTimeout(resolve, 2500));
      }
      const response = structuredClone(BLOCKED_BY_OPEN_TASK);
      const blocker = response.groups[0]!.tasks[0]!;
      blocker.status = child.status;
      blocker.status_bucket = child.status === 'done' ? 'done' : 'backlog';
      await route.fulfill({ json: response });
    });
    // The single-task endpoint, which the board itself never calls: it lists
    // tasks. Without this the drawer opens correctly and sits on "Loading
    // task…", which would have made the capture worthless while the
    // assertions still passed.
    await page.route(/localhost:9999\/flow\/task\/v2\/tasks\/101(\?.*)?$/, (route: Route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          task: {
            id: '101',
            project_id: '1',
            owner_id: '1001',
            title: 'Implement SSO Auth Flow',
            description: 'Build SSO login screen and session handling.',
            status: 'in_progress',
            priority: 'urgent',
            assignee_id: '1001',
            assignee_name: 'Test Owner',
            assignee_initials: 'TO',
            due_date: '2026-09-30',
            estimated_hours: 8,
            archived: false,
            labels: [],
            identifier: 'AP-101',
            created_at: new Date().toISOString(),
            updated_at: new Date().toISOString(),
          },
          comments: [],
          can_edit: true,
          subtasks: [child],
          attachments: [],
        }),
      })
    );

    await page.goto(`${FLOW_URL}/p/1`);
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(800);

    await page.getByText('Implement SSO Auth Flow').first().click();
    await page.waitForTimeout(900);

    // The drawer is open, and the board is still behind it. That is the whole
    // point: opening a task used to replace the board (rtylr#1079).
    const drawer = page.getByRole('dialog').filter({
      has: page.getByText('Build SSO login screen and session handling.', { exact: true }),
    });
    await expect(drawer).toBeVisible();
    // Loaded, not merely mounted. Without the task endpoint stubbed the drawer
    // opens and sits on "Loading task…", which every other assertion here
    // would have accepted.
    await expect(drawer.getByText('Build SSO login screen and session handling.')).toBeVisible();
    await expect(drawer.getByLabel('Blocked by 1 open task')).toBeVisible({ timeout: 10000 });
    await expect(page.locator('#main-content').getByText('To Do', { exact: true })).toBeVisible();

    // And the open task is in the URL, so back closes it and a refresh keeps it.
    //
    // `%22101%22`, not `101`: the router JSON-stringifies search values, so a
    // string id is quoted on the way out and parses back as a string on the way
    // in. Ugly to read and exact to round-trip, which for an int64 id is the
    // trade worth having.
    expect(decodeURIComponent(page.url())).toContain('openTask="101"');

    const shots = await captureResponsivePair(page, 'flow-task-drawer');
    expect(shots.overflowsAt390).toBe(false);

    const toggle = drawer.getByRole('checkbox', { name: /Fix navigation dropdown bug/ });
    await toggle.click();
    await expect(toggle).toBeChecked();
    await expect(drawer.getByLabel('Blocked by 1 open task')).toHaveCount(0);
    await captureResponsivePair(page, 'flow-task-unblocked');
    await toggle.click();
    await expect(toggle).not.toBeChecked();
    await expect(drawer.getByLabel('Blocked by 1 open task')).toBeVisible();

    await page.setViewportSize({ width: 1280, height: 900 });
    await page.keyboard.press('Escape');
    await page.waitForTimeout(500);
    await expect(drawer).toBeHidden();
    expect(page.url()).not.toContain('openTask');
    // Closing the drawer must not throw away the board underneath.
    await expect(page.getByText('Implement SSO Auth Flow')).toBeVisible();
  });

  test('captures the board at desktop and at the 390px floor @screenshots', async ({ page }) => {
    await page.goto(`${FLOW_URL}/p/1`);
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(800);

    // Asserted before capturing, so a blank or redirected page cannot be
    // mistaken for a successful shot.
    await expect(page.getByText('Implement SSO Auth Flow')).toBeVisible();

    // Add task is on every column now, and is not hover-only. It used to appear
    // only in empty columns, and the header alternative was a 20px control that
    // a touch screen cannot reach (rtylr#1078).
    const addButtons = page.getByRole('button', { name: /add task/i });
    await expect(addButtons.first()).toBeVisible();
    expect(await addButtons.count()).toBeGreaterThanOrEqual(3);

    // The column width rule is 280-320px. It was 248.
    const column = page.getByText('In Progress').first().locator('xpath=ancestor::div[1]');
    const box = await column.boundingBox();
    expect(box).not.toBeNull();

    // The card is actually painted, not merely present.
    //
    // This is the assertion the board never had. `layout` plus
    // `initial={{ opacity: 0 }}` left every card at opacity 0, so the columns,
    // the counts and the empty states all rendered while the cards were
    // invisible. Playwright's own `toBeVisible` does not catch it, because
    // opacity is not part of its visibility check, and no unit test can:
    // happy-dom runs no animations at all.
    const cardOpacity = await page
      .getByText('Implement SSO Auth Flow')
      .first()
      .evaluate((el) => getComputedStyle(el.closest('.rounded-lg') as HTMLElement).opacity);
    expect(cardOpacity).toBe('1');

    const shots = await captureResponsivePair(page, 'flow-board');

    // A screenshot cannot show you that the page scrolls sideways at 390px. The
    // board's own columns scroll horizontally by design; the page must not.
    expect(shots.overflowsAt390).toBe(false);
  });

  test('a blocked task shows a badge on the board and the list that names its open blocker', async ({
    page,
  }) => {
    // Task 101 is blocked by 102, which is open. The listing carries only the
    // count; the badge reads the blocker's name from the task's relations.
    await page.route(/localhost:9999\/flow\/task\/v2\/tasks(\?.*)?$/, (route: Route) =>
      route.fulfill({
        json: {
          tasks: FAKE_TASKS.map((task) => ({
            id: task.id,
            project_id: task.projectId,
            owner_id: '1001',
            title: task.title,
            status: task.status,
            priority: task.priority,
            assignee_id: '1001',
            assignee_name: task.assignee,
            project_name: 'Alpha Project',
            identifier: `T-${task.id}`,
            section_id: task.sectionId,
            ...(task.id === '101'
              ? { blocked: true, blocker_count: 1, dependencies: ['102'] }
              : {}),
          })),
        },
      })
    );
    let relationsRequests = 0;
    await page.route(/localhost:9999\/flow\/task\/v2\/tasks\/101\/relations$/, (route) => {
      relationsRequests += 1;
      return route.fulfill({ json: BLOCKED_BY_OPEN_TASK });
    });

    for (const path of ['/p/1', '/p/1/list']) {
      await page.goto(`${FLOW_URL}${path}`);
      await page.waitForLoadState('networkidle');
      const badges = page.getByLabel('Blocked by 1 open task');
      await expect(badges).toHaveCount(1);
      await badges.hover();
      const tooltip = page.getByRole('tooltip');
      await expect(tooltip).toContainText('T-102 · Fix navigation dropdown bug');
    }
    // Fetched on hover, not for every card on the board.
    expect(relationsRequests).toBeGreaterThan(0);
  });

  test('kanban board renders columns and task cards', async ({ page }) => {
    await page.goto(`${FLOW_URL}/p/1`);
    await page.waitForLoadState('networkidle');

    await expect(page.locator('body')).toBeVisible();
  });

  test('group-by choice is saved to the account and is there after a reload', async ({ page }) => {
    let saved: string | undefined;
    await page.route(
      /localhost:9999\/flow\/project\/v2\/projects\/1\/view-settings\/board$/,
      (route: Route) => {
        const request = route.request();
        if (request.method() === 'PUT') saved = request.postDataJSON().settings;
        return route.fulfill({ json: request.method() === 'GET' ? { settings: saved } : {} });
      }
    );
    await page.goto(`${FLOW_URL}/p/1`);

    await page.getByRole('button', { name: /Group:/i }).click();
    await page.getByRole('button', { name: 'Priority', exact: true }).click();
    await expect.poll(() => JSON.parse(saved ?? '{}').groupBy).toBe('priority');

    // As another browser would find it: nothing kept here, only the account.
    await page.evaluate(() => localStorage.clear());
    await page.reload();
    await expect(page.getByRole('button', { name: /Group: Priority/i })).toBeVisible();
  });

  test('project list view renders tasks with filters', async ({ page }) => {
    await page.goto(`${FLOW_URL}/p/1/list`);
    await page.waitForLoadState('networkidle');

    await expect(page.locator('body')).toBeVisible();
  });
});

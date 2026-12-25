import { test, expect } from './fixtures';
import { FLOW_URL, stubFlowWorkspace } from './mobile/support/flow';
import { ROW_TITLES, TASK_ROW_SCREENS, taskRowWorkspace } from './mobile/support/task-rows';
import { captureForPR } from './support/screenshot';

test.use({ viewport: { width: 1280, height: 900 } });

for (const screen of TASK_ROW_SCREENS) {
  test(`Task rows on ${screen.name} stay on one line on desktop @screenshots`, async ({
    page,
    context,
  }) => {
    await stubFlowWorkspace(page, context, taskRowWorkspace('en'));
    await page.goto(`${FLOW_URL}${screen.path}`);
    const row = page
      .locator('main')
      .getByRole('button', { name: ROW_TITLES.shortEnglish })
      .filter({ has: page.locator('p') });
    await expect(row).toBeVisible();
    await page.waitForLoadState('networkidle');
    await captureForPR(page, `task-row-desktop-${screen.name}`);

    expect((await row.boundingBox())?.height).toBeLessThan(48);
    const checkbox = row.getByRole('button', { name: 'Select task', exact: true });
    await expect(checkbox).toHaveCSS('opacity', '0');
    await row.hover();
    await expect(checkbox).toHaveCSS('opacity', '1');
    expect(await checkbox.boundingBox()).toMatchObject({ width: 16, height: 16 });
  });
}

test('A click beside a selected checkbox opens the task on desktop', async ({ page, context }) => {
  await stubFlowWorkspace(page, context, taskRowWorkspace('en'));
  await page.goto(`${FLOW_URL}/team-tasks`);
  const row = page
    .locator('main')
    .getByRole('button', { name: ROW_TITLES.shortEnglish })
    .filter({ has: page.locator('p') });
  await row.click({ modifiers: ['ControlOrMeta'] });
  const checkbox = row.getByRole('button', { name: 'Deselect task', exact: true });
  await expect(checkbox).toBeVisible();
  const box = await checkbox.boundingBox();
  if (!box) throw new Error('No box for the checkbox');
  expect(box).toMatchObject({ width: 16, height: 16 });

  await page.mouse.click(box.x - 8, box.y + 8);
  await expect(page.getByRole('dialog')).toBeVisible();
  // Behind the open drawer the page has no roles to query.
  await expect(
    page.locator('main button[aria-label="Deselect task"]'),
    'the task stays selected'
  ).toHaveCount(1);
});

import type { Locator } from '@playwright/test';
import { test, expect } from './fixtures';
import { FLOW_PROJECT_ID, FLOW_URL, stubFlowWorkspace } from './mobile/support/flow';
import { captureForPR } from './support/screenshot';

const box = async (locator: Locator) => {
  const found = await locator.boundingBox();
  if (!found) throw new Error(`${locator} is not drawn`);
  return found;
};

// The phone layout of the project header stops at `md`. This keeps the desktop one.
for (const width of [768, 1024, 1280]) {
  test(`The project header keeps its desktop sizes and order at ${width}px @screenshots`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await stubFlowWorkspace(page, context);
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}`);
    const title = page.getByRole('heading', { level: 1, name: 'Store opening' });
    await expect(title).toBeVisible();
    const header = title.locator('xpath=../..');
    const views = header.getByRole('link', { name: 'Board', exact: true });
    const bell = header.getByRole('button', { name: /^Notifications for this project/ });
    const gear = header.getByRole('link', { name: 'Settings', exact: true });
    const add = header.getByRole('button', { name: 'New task', exact: true });

    expect(await box(bell)).toMatchObject({ width: 28, height: 28 });
    expect(await box(gear)).toMatchObject({ width: 28, height: 28 });
    expect((await box(add)).height).toBe(28);
    expect((await box(views)).height).toBeLessThan(30);
    // Reading order, on one line or wrapped onto two.
    const order = await Promise.all([views, bell, gear, add].map(box));
    for (const [index, next] of order.slice(1).entries()) {
      const previous = order[index];
      const sameLine = next.x > previous.x;
      expect(sameLine || next.y >= previous.y + previous.height).toBe(true);
    }
    await captureForPR(page, `project-header-desktop-${width}`);

    await header.getByRole('link', { name: 'Dashboard', exact: true }).focus();
    await captureForPR(page, `project-header-desktop-${width}-focus`);
  });
}

test('Between a phone and a desktop every view keeps its name and stays on screen', async ({
  page,
  context,
}) => {
  await page.setViewportSize({ width: 700, height: 900 });
  await stubFlowWorkspace(page, context);
  await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}`);
  const title = page.getByRole('heading', { level: 1, name: 'Store opening' });
  await expect(title).toBeVisible();
  const header = title.locator('xpath=../..');
  await captureForPR(page, 'project-header-700');
  for (const name of ['Backlog', 'Board', 'List', 'Timeline', 'Calendar', 'Dashboard']) {
    const link = header.getByRole('link', { name, exact: true });
    const { x, width, height } = await box(link);
    expect(x).toBeGreaterThanOrEqual(0);
    expect(x + width).toBeLessThanOrEqual(700);
    expect(height).toBeGreaterThanOrEqual(44);
  }
  await expect(header.getByRole('button', { name: 'New task', exact: true })).toBeVisible();
});

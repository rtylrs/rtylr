import type { Locator } from '@playwright/test';
import { test, expect } from './fixtures';
import {
  FLOW_DETAIL_TASK_ID,
  FLOW_PROJECT_ID,
  FLOW_URL,
  flowTaskDetail,
  stubFlowWorkspace,
} from './mobile/support/flow';
import { boxOf, shownOpacity } from './mobile/support/touch';
import { captureForPR } from './support/screenshot';

// On a touch screen these actions are always drawn. With a mouse they wait for it.
const SCREENS: {
  name: string;
  path: string;
  action: (scope: Locator) => Locator;
  size: { width: number; height: number } | null;
}[] = [
  {
    name: 'board card',
    path: `/p/${FLOW_PROJECT_ID}`,
    action: (main) => main.getByRole('button', { name: /^Move / }).first(),
    size: { width: 24, height: 24 },
  },
  {
    name: 'List row',
    path: `/p/${FLOW_PROJECT_ID}/list`,
    action: (main) => main.getByRole('button', { name: 'More options' }).first(),
    size: { width: 20, height: 20 },
  },
  {
    name: 'archived task',
    path: '/archive',
    action: (main) => main.getByRole('button', { name: 'Restore' }).first(),
    size: null,
  },
  {
    name: 'attachment',
    path: `/task/${FLOW_DETAIL_TASK_ID}`,
    action: (main) => main.getByRole('button', { name: 'Remove attachment' }).first(),
    size: { width: 20, height: 20 },
  },
  {
    name: 'comment',
    path: `/task/${FLOW_DETAIL_TASK_ID}`,
    action: (main) => main.getByRole('button', { name: 'Edit your comment' }).first(),
    size: null,
  },
];

for (const { name, path, action, size } of SCREENS) {
  test(`The actions of a ${name} wait for the mouse @screenshots`, async ({ page, context }) => {
    const detail = flowTaskDetail('en');
    await stubFlowWorkspace(page, context, {
      language: 'en',
      taskDetails: {
        [FLOW_DETAIL_TASK_ID]: {
          ...detail,
          comments: detail.comments?.map((comment) => ({ ...comment, userId: '1' })),
        },
      },
    });
    await page.goto(`${FLOW_URL}${path}`);
    const button = action(page.locator('main').last());
    await expect(button).toBeAttached();
    await button.scrollIntoViewIfNeeded();
    await page.mouse.move(5, 5);
    await expect.poll(() => shownOpacity(button)).toBe(0);
    if (size) expect(await boxOf(button)).toMatchObject(size);
    await captureForPR(page, `hover-actions-${name.replace(' ', '-')}`);
    await button.hover();
    await expect.poll(() => shownOpacity(button)).toBe(1);
  });
}

for (const width of [768, 1280]) {
  test(`List titles keep one line and their width at ${width}px`, async ({ page, context }) => {
    await page.setViewportSize({ width, height: 900 });
    await stubFlowWorkspace(page, context, { language: 'en' });
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}/list`);
    const cell = page.locator('[role="gridcell"][data-column="title"]').first();
    await expect(cell).toHaveCSS('min-width', '160px');
    const title = page
      .locator('[role="gridcell"][data-column="title"] button')
      .filter({ hasText: 'Order the espresso machine' });
    await expect(title).toHaveCSS('white-space', 'nowrap');
    await expect(title).toHaveCSS('text-overflow', 'ellipsis');
    expect((await boxOf(title)).height).toBeLessThanOrEqual(24);
    const grid = page.getByRole('treegrid');
    expect((await boxOf(grid)).width).toBeGreaterThanOrEqual(420);
    await expect(grid.locator('..')).toHaveCSS('background-image', 'none');
  });
}

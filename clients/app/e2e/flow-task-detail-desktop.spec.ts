import type { Locator } from '@playwright/test';
import { test, expect } from './fixtures';
import { FLOW_DETAIL_TASK_ID, FLOW_URL, stubFlowWorkspace } from './mobile/support/flow';
import { captureForPR } from './support/screenshot';

const boxOf = async (locator: Locator) => {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`${locator} is not drawn`);
  return box;
};

// Below 1024px the fields sit above the activity. This keeps them beside the task from there.
for (const language of ['en', 'ar'] as const) {
  for (const width of [1024, 1280]) {
    test(`The task's fields stay in a rail at its end (${language}, ${width}px) @screenshots`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width, height: 900 });
      await stubFlowWorkspace(page, context, { language });
      await page.goto(`${FLOW_URL}/task/${FLOW_DETAIL_TASK_ID}`);
      const task = page.locator('.flow-task-detail');
      const rail = task.locator('aside');
      await expect(rail).toHaveCount(1);
      await expect(rail.locator('.flow-task-detail-field').first()).toBeVisible();

      const [whole, side] = [await boxOf(task), await boxOf(rail)];
      expect(side.width).toBe(280);
      expect(side.height).toBeCloseTo(whole.height, 0);
      expect(side.x).toBeCloseTo(language === 'ar' ? whole.x : whole.x + whole.width - 280, 0);
      await expect(rail).toHaveCSS('overflow-y', 'auto');

      const icons = task.locator('.flow-task-detail-toolbar button');
      expect(await boxOf(icons.last())).toMatchObject({ width: 28, height: 28 });
      // Back gives up width when the row is full, so only its height is fixed.
      const back = await boxOf(icons.first());
      expect(back.height).toBe(24);
      expect(back.width).toBeLessThanOrEqual(24);
      await captureForPR(page, `task-detail-desktop-${width}-${language}`);

      const tab = task.getByRole('tab', { selected: true });
      await tab.focus();
      await page.keyboard.press('Home');
      await captureForPR(page, `task-detail-desktop-${width}-${language}-focus`);
    });
  }
}

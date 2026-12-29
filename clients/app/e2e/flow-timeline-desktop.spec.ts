import { test, expect } from './fixtures';
import {
  FLOW_PROJECT_ID,
  FLOW_URL,
  flowDay,
  flowTask,
  stubFlowWorkspace,
} from './mobile/support/flow';
import { boxOf } from './mobile/support/touch';
import { captureForPR } from './support/screenshot';

// The phone sizes stop at 768px: from there the names, rows and bars keep theirs.
for (const width of [768, 1280]) {
  test(`The Timeline keeps its sizes at ${width}px @screenshots`, async ({ page, context }) => {
    await page.setViewportSize({ width, height: 900 });
    await stubFlowWorkspace(page, context, {
      language: 'en',
      tasks: [
        flowTask({
          title: 'Sign the lease addendum',
          startDate: flowDay(-1),
          dueDate: flowDay(2),
        }),
        flowTask({
          id: '102',
          title: 'Book the health inspection',
          startDate: flowDay(1),
          dueDate: flowDay(4),
        }),
      ],
    });
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}/timeline`);
    const main = page.locator('main').last();
    const names = main.locator('button.sticky');
    await expect(names).toHaveCount(2);
    await captureForPR(page, `flow-timeline-${width}`);
    const [name, next] = [await boxOf(names.nth(0)), await boxOf(names.nth(1))];
    expect(name.width).toBe(260);
    expect(next.y - name.y).toBe(32);
    const bar = await boxOf(main.locator('button[aria-label^="Sign the lease"]'));
    expect(bar.height).toBe(20);
    expect(bar.y - name.y).toBe(6);
    // The window opens three days before today; the bar starts one day before it.
    expect(bar.x).toBe(name.x + 260 + 2 * 36 + 2);
    expect(bar.width).toBe(4 * 36 - 4);
    await expect(names.nth(0).getByText('OPS-1')).toBeVisible();
    await expect(names.nth(0)).toHaveText('OPS-1 Sign the lease addendum');
  });
}

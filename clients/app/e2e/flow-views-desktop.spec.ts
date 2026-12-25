import { test, expect } from './fixtures';
import {
  FLOW_URL,
  FLOW_VIEW_IDS,
  flowTasks,
  flowView,
  stubFlowWorkspace,
} from './mobile/support/flow';
import { captureForPR } from './support/screenshot';

test.use({ viewport: { width: 1280, height: 900 } });

test('Views keeps its side list and hover actions on desktop @screenshots', async ({
  page,
  context,
}) => {
  await stubFlowWorkspace(page, context, {
    tasks: flowTasks().slice(0, 10),
    views: [
      flowView({ name: 'All opening work', filters: '{}', visibility: 'shared' }),
      flowView({ id: FLOW_VIEW_IDS[1], name: 'High priority', filters: '{"priority":["high"]}' }),
    ],
  });
  await page.goto(`${FLOW_URL}/views`);

  const list = page.locator('main aside').filter({ hasText: 'Saved views' });
  const pane = list.locator('xpath=following-sibling::div[1]');
  await expect(pane.getByText('10 tasks', { exact: true })).toBeVisible();
  const [listBox, paneBox] = [await list.boundingBox(), await pane.boundingBox()];
  if (!listBox || !paneBox) throw new Error('The two panes are not drawn');
  expect(listBox.width).toBe(256);
  expect(paneBox.x).toBeCloseTo(listBox.x + 256, 0);
  expect(paneBox.y).toBeCloseTo(listBox.y, 0);
  await expect(list).toHaveCSS('border-right-width', '1px');
  await expect(list).toHaveCSS('border-bottom-width', '0px');

  const remove = list.getByRole('button', { name: 'Delete', exact: true }).first();
  const actions = remove.locator('..');
  expect(await remove.boundingBox()).toMatchObject({ width: 20, height: 20 });
  await expect(actions).toHaveCSS('opacity', '0');
  await captureForPR(page, 'flow-views-desktop');
  await remove.hover();
  await expect(actions).toHaveCSS('opacity', '1');

  // A keyboard user sees the whole focus ring and the row's actions.
  await page.mouse.move(900, 700);
  await expect(actions).toHaveCSS('opacity', '0');
  await list.getByRole('button', { name: 'New view', exact: true }).focus();
  await page.keyboard.press('Tab');
  const row = list.getByRole('button', { name: 'All opening work', exact: true });
  await expect(row).toBeFocused();
  await expect(actions).toHaveCSS('opacity', '1');
  const cut = await row.evaluate((element) => {
    const style = getComputedStyle(element);
    const reach = parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
    const own = element.getBoundingClientRect();
    const found: string[] = [];
    for (let box = element.parentElement; box; box = box.parentElement) {
      if (getComputedStyle(box).overflowX === 'visible') continue;
      const frame = box.getBoundingClientRect();
      if (own.left - reach < frame.left || own.right + reach > frame.right)
        found.push(box.className);
    }
    return { reach, found };
  });
  expect(cut.reach, 'the row draws a focus ring').toBeGreaterThan(0);
  expect(cut.found, 'nothing cuts the sides of the ring').toEqual([]);
  await captureForPR(page, 'flow-views-desktop-focus');
});

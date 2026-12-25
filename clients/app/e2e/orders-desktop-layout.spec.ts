import type { Locator } from '@playwright/test';
import { boxOf, expectHeight, expectOneLine, expectUnder, shownText } from './desktop-layout';
import { expect, test } from './fixtures';
import { menuUrl, stubMenuWorkspace, type MenuWorkspace } from './mobile/support/menu';
import {
  expectNoUnstubbedCalls,
  recordUnstubbedCalls,
  type UnstubbedCalls,
} from './mobile/support/unstubbed';

// These pin the desktop layout the phone fixes to Orders, Menus and the shared
// input must leave alone.
test.use({ viewport: { width: 1280, height: 720 } });

let unstubbed: UnstubbedCalls;
let menu: MenuWorkspace;

test.beforeEach(async ({ page, context }, testInfo) => {
  test.skip(testInfo.project.name === 'chromium-390', 'the width is set in this file');
  unstubbed = await recordUnstubbedCalls(context);
  menu = await stubMenuWorkspace(page, context);
});

test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status === 'passed') await expectNoUnstubbedCalls(page, unstubbed);
});

test('orders stay a table with the actions on each row', async ({ page }) => {
  await page.goto(menuUrl('/orders'));
  const main = page.getByRole('main').last();
  const header = (name: string): Locator => main.getByRole('columnheader', { name, exact: true });
  const row = main.getByRole('row', { name: new RegExp(`#${menu.orders[1].id}`) });

  await expectOneLine(['Order #', 'Customer', 'Total', 'Status', 'Actions'].map(header));
  await expectOneLine([
    row.getByRole('cell', { name: 'Karim Nassar', exact: true }),
    shownText(row, 'Preparing'),
    row.getByRole('button', { name: 'View' }),
  ]);
  await expectUnder(header('Customer'), row.getByRole('cell', { name: 'Karim Nassar' }));

  const action = await boxOf(row.getByRole('button', { name: 'View' }));
  expect(action.x + action.width).toBeLessThanOrEqual(1280);
});

test('order counts share one row and the tabs sit beside the title', async ({ page }) => {
  await page.goto(menuUrl('/orders'));
  const main = page.getByRole('main').last();
  // One order of each kind, so a card reads as its label then 1, and nothing else.
  const count = (label: string): Locator =>
    main
      .locator('div')
      .filter({ hasText: new RegExp(`^\\s*${label}\\s*1\\s*$`) })
      .last();

  await expectOneLine([count('Pending'), count('In Progress'), count('Completed')]);
  const widths = await Promise.all(
    ['Pending', 'In Progress', 'Completed'].map(async (label) => (await boxOf(count(label))).width)
  );
  expect(Math.max(...widths) - Math.min(...widths)).toBeLessThanOrEqual(1);
  await expectOneLine(
    ['All', 'Pending', 'In Progress', 'Completed'].map((name) => main.getByRole('tab', { name }))
  );

  const title = await boxOf(shownText(main, 'All Orders'));
  const tabs = await boxOf(main.getByRole('tablist'));
  expect(title.x + title.width).toBeLessThan(tabs.x);
  expect(title.y + title.height / 2).toBeGreaterThan(tabs.y);
  expect(title.y + title.height / 2).toBeLessThan(tabs.y + tabs.height);
});

test('a shared input is 40px high in Menu items', async ({ page }) => {
  await page.goto(menuUrl('/menus/items'));
  await expectHeight(page.getByPlaceholder('For example: Hot drinks'), 40);
});

test('an input that sets its own height keeps it in Promos', async ({ page }) => {
  await page.goto(menuUrl('/menus/promos'));
  await expectHeight(page.getByPlaceholder('10', { exact: true }), 36);
});

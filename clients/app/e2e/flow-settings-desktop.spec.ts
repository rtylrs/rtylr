import type { Locator } from '@playwright/test';
import { test, expect } from './fixtures';
import { BIN_PROJECTS, openFlowSettings } from './mobile/support/flowSettings';
import { captureForPR } from './support/screenshot';

// The phone layout of these screens starts below `md`. This keeps the desktop one.
test.use({ viewport: { width: 1280, height: 900 } });

const box = async (locator: Locator) => (await locator.boundingBox())!;
const size = async (locator: Locator): Promise<string> => {
  const { width, height } = await box(locator);
  return `${Math.round(width)}x${Math.round(height)}`;
};
/** How far apart the middles of these are, top to bottom. */
const spread = async (locators: Locator[]): Promise<number> => {
  const middles = await Promise.all(
    locators.map(async (locator) => {
      const { y, height } = await box(locator);
      return y + height / 2;
    })
  );
  return Math.max(...middles) - Math.min(...middles);
};

test('Work settings keep one line per row on a desktop @screenshots', async ({ page, context }) => {
  const { content } = await openFlowSettings(page, context, 'statuses');
  const row = content.getByRole('listitem').nth(1);
  const name = row.getByRole('textbox');
  await expect(name).toHaveValue('In Progress');
  await captureForPR(page, 'flow-settings-statuses-desktop');
  const up = row.getByRole('button', { name: 'Move In Progress up' });
  expect(await spread([name, row.getByRole('combobox'), up])).toBeLessThanOrEqual(1);
  expect(await size(up)).toBe('32x32');
  const swatches = row.locator('button[aria-pressed]');
  expect(await size(swatches.first())).toBe('20x20');
  expect((await box(swatches.nth(1))).x - (await box(swatches.first())).x).toBe(26);
  const status = await box(row);
  expect(Math.round(status.height)).toBe(76);
});

test('Work settings keep their desktop sizes in Sidebar, Labels and Recycle bin @screenshots', async ({
  page,
  context,
}) => {
  const sidebar = await openFlowSettings(page, context, 'sidebar');
  const item = sidebar.content.getByText('My tasks', { exact: true });
  await expect(item).toBeVisible();
  await captureForPR(page, 'flow-settings-sidebar-desktop');
  const hide = sidebar.content.getByRole('button', { name: 'Hide item' }).nth(1);
  expect(await size(hide)).toBe('40x40');
  const up = sidebar.content.getByRole('button', { name: 'Move My tasks up' });
  expect(await size(up)).toBe('40x40');
  expect(await spread([item, up, hide])).toBeLessThanOrEqual(1);

  const labels = await openFlowSettings(page, context, 'labels');
  const edit = labels.content.getByRole('button', { name: 'Edit Supplier' });
  await expect(edit).toBeVisible();
  await captureForPR(page, 'flow-settings-labels-desktop');
  expect(await size(edit)).toBe('28x28');
  expect(await size(labels.content.getByRole('button', { name: 'Choose custom color' }))).toBe(
    '24x24'
  );
  expect(await size(labels.content.locator('button[aria-pressed]').first())).toBe('20x20');

  const bin = await openFlowSettings(page, context, 'bin');
  const project = bin.content.getByText(BIN_PROJECTS[0].name!, { exact: true });
  await expect(project).toBeVisible();
  await captureForPR(page, 'flow-settings-bin-desktop');
  const date = bin.content.getByText('Deletes 2026-04-15').first();
  expect(await spread([project, date])).toBeLessThanOrEqual(2);
});

import type { Locator } from '@playwright/test';
import { test, expect } from './fixtures';
import { HR_URL, stubHrWorkspace } from './mobile/support/hr';

/**
 * What the phone fixes must leave alone at 1280px: the roster shows the whole
 * week beside the names, and the employee list keeps four equal columns.
 * Everything is measured in the browser, so a change of markup or styles that
 * keeps the layout still passes.
 */
test.use({ viewport: { width: 1280, height: 720 } });

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

async function boxOf(target: Locator): Promise<Box> {
  const box = await target.boundingBox();
  if (!box) throw new Error('The element is not drawn');
  return box;
}

test('roster shows seven equal days beside the names at 1280', async ({ page, context }) => {
  const { staff } = await stubHrWorkspace(page, context);
  await page.goto(`${HR_URL}/shifts/roster`);
  const main = page.getByRole('main').last();
  const cells = main.getByRole('button', { name: 'Assign Shift', exact: true });
  await expect(cells).toHaveCount(staff.length * 7);

  const names = await boxOf(main.getByText('Employee', { exact: true }));
  expect(names.width).toBeCloseTo(160, 0);
  const days = await Promise.all(
    ['Mon9', 'Tue10', 'Wed11', 'Thu12', 'Fri13', 'Sat14', 'Sun15'].map((day) =>
      boxOf(main.getByText(day, { exact: true }))
    )
  );
  for (const [index, day] of days.entries()) {
    const before = index === 0 ? names : days[index - 1];
    expect(Math.abs(day.x - (before.x + before.width))).toBeLessThan(1);
    expect(Math.abs(day.width - days[0].width)).toBeLessThan(1);
    expect(Math.abs(day.y - names.y)).toBeLessThan(1);
  }
  expect(days[6].x + days[6].width).toBeLessThanOrEqual(1280);

  const cellBoxes = await Promise.all((await cells.all()).map(boxOf));
  for (const [index, cell] of cellBoxes.entries()) {
    const day = days[index % 7];
    const middle = cell.x + cell.width / 2;
    expect(middle, `cell ${index} sits under its day`).toBeGreaterThan(day.x);
    expect(middle, `cell ${index} sits under its day`).toBeLessThan(day.x + day.width);
    const rowTop = cellBoxes[0].y + Math.floor(index / 7) * 56;
    expect(Math.abs(cell.y - rowTop), `cell ${index} is on its person's row`).toBeLessThan(1);
  }
  // The first person works on Monday, Wednesday and Friday, the second starts at noon.
  await expect(cells.nth(0)).toHaveText(/^09:00/);
  await expect(cells.nth(1)).toHaveText('');
  await expect(cells.nth(2)).toHaveText(/^09:00/);
  await expect(cells.nth(4)).toHaveText(/^16:00/);
  await expect(cells.nth(7)).toHaveText(/^12:00/);
});

test('employees keep four equal columns at 1280', async ({ page, context }) => {
  await stubHrWorkspace(page, context);
  await page.goto(`${HR_URL}/employees`);
  const main = page.getByRole('main').last();
  const shown = (value: string): Locator =>
    main.getByText(value, { exact: true }).filter({ visible: true }).first();

  await expect(shown('Omar Haddad')).toBeVisible();
  const headers = await Promise.all(
    ['Name', 'Contract Type', 'Hire Date', 'Status'].map((name) => boxOf(shown(name)))
  );
  const step = headers[1].x - headers[0].x;
  for (const [index, header] of headers.entries()) {
    expect(Math.abs(header.x - (headers[0].x + index * step))).toBeLessThan(1);
    expect(Math.abs(header.y - headers[0].y)).toBeLessThan(1);
  }
  expect(headers[3].x + step).toBeLessThanOrEqual(1280);

  // The first row: each value under its header, all on one line.
  const row = await Promise.all(
    ['Maria-Christina Abou Ghazaleh-Papadopoulos', 'Full-time', '2021-04-05'].map((value) =>
      boxOf(shown(value))
    )
  );
  for (const [index, value] of row.entries()) {
    expect(Math.abs(value.x - headers[index].x)).toBeLessThan(1);
    expect(Math.abs(value.y - row[0].y)).toBeLessThan(4);
    expect(value.height).toBeLessThanOrEqual(24);
  }
  const status = await boxOf(main.locator('span').getByText('Active', { exact: true }).first());
  expect(Math.abs(status.x - headers[3].x)).toBeLessThan(1);
  expect(Math.abs(status.y - row[0].y)).toBeLessThan(6);
  expect(status.y).toBeGreaterThan(headers[3].y);
});

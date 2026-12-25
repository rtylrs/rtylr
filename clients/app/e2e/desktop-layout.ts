import { expect, type Locator, type Page } from '@playwright/test';

/** What the desktop layout specs measure: rendered boxes, never class names. */
export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

export async function boxOf(target: Locator): Promise<Box> {
  await expect(target).toBeVisible();
  const box = await target.boundingBox();
  if (!box) throw new Error('The element has no box');
  return box;
}

/** The text as drawn on this screen. A copy kept hidden for phones does not match twice. */
export const shownText = (scope: Page | Locator, text: string | RegExp): Locator =>
  scope.getByText(text, { exact: true }).filter({ visible: true });

const blocksWith = (scope: Page | Locator, parts: Locator[]): Locator =>
  parts.reduce(
    (blocks, has) => blocks.filter({ has }),
    scope.locator('div, li, tr').filter({ visible: true })
  );

/** The innermost block holding all of these. It finds a row by its content, whatever the markup. */
export const blockWith = (scope: Page | Locator, parts: Locator[]): Locator =>
  blocksWith(scope, parts).last();

/**
 * The innermost block holding these column names and no digit. A data row always
 * has one, so a row that repeats the names as labels is not taken for the header.
 */
export function headerRow(scope: Locator, names: string[]): Locator {
  const page = scope.page();
  const parts = names.map((name) => page.getByText(name, { exact: true }));
  return blocksWith(scope, parts).filter({ hasNotText: /\d/ }).last();
}

/**
 * The box a form opens in: the innermost block with its title and submit button.
 * The dialog itself is only used when it has no heading to find, because its role
 * often sits on the overlay that covers the window.
 */
export function formBox(page: Page, title: string, submit: string): Locator {
  const heading = page.getByRole('heading', { name: title, exact: true });
  const button = page.getByRole('button', { name: submit, exact: true });
  const dialog = page.getByRole('dialog', { name: title, exact: true });
  return blockWith(page, [heading, button]).or(dialog.filter({ hasNot: heading }));
}

/** Waits out entrance animations, then checks the height within half a pixel. */
export async function expectHeight(target: Locator, height: number): Promise<void> {
  await expect
    .poll(async () => Math.abs((await boxOf(target)).height - height))
    .toBeLessThanOrEqual(0.5);
}

/**
 * Checks that the targets share one line, left to right. Every two are compared:
 * the middle of the shorter one falls inside the taller one, and the later one
 * starts where the earlier one ends or after it. Pass the items of a row, never
 * the row itself, which holds its items however they stack.
 */
export async function expectOneLine(targets: Locator[]): Promise<void> {
  await expect(async () => {
    const boxes = await Promise.all(targets.map(boxOf));
    for (const [index, box] of boxes.entries()) {
      for (const before of boxes.slice(0, index)) {
        const [short, tall] = box.height < before.height ? [box, before] : [before, box];
        const middle = short.y + short.height / 2;
        expect(middle, `item ${index} is on the line`).toBeGreaterThan(tall.y);
        expect(middle, `item ${index} is on the line`).toBeLessThan(tall.y + tall.height);
        // Half a pixel covers rounding between two items that touch.
        const end = before.x + before.width - 0.5;
        expect(box.x, `item ${index} starts after the ones before it`).toBeGreaterThanOrEqual(end);
      }
    }
  }).toPass({ timeout: 5000 });
}

/** Checks that a cell starts at its column header's left edge, below it. */
export async function expectUnder(header: Locator, cell: Locator): Promise<void> {
  await expect(async () => {
    const [top, bottom] = await Promise.all([boxOf(header), boxOf(cell)]);
    expect(Math.abs(top.x - bottom.x)).toBeLessThanOrEqual(1);
    expect(bottom.y).toBeGreaterThan(top.y);
  }).toPass({ timeout: 5000 });
}

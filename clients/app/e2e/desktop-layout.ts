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

const blocksWith = (scope: Page | Locator, parts: Locator[]): Locator =>
  parts.reduce((blocks, has) => blocks.filter({ has }), scope.locator('div'));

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

/** The box a form opens in: a real dialog, or the innermost block with its title and button. */
export function formBox(page: Page, title: string, submit: string): Locator {
  const block = blockWith(page, [
    page.getByRole('heading', { name: title, exact: true }),
    page.getByRole('button', { name: submit, exact: true }),
  ]);
  return page.getByRole('dialog', { name: title, exact: true }).or(block).first();
}

/** Waits out entrance animations, then checks the height within half a pixel. */
export async function expectHeight(target: Locator, height: number): Promise<void> {
  await expect
    .poll(async () => Math.abs((await boxOf(target)).height - height))
    .toBeLessThanOrEqual(0.5);
}

/**
 * Checks that the targets share one line, left to right. Every two are compared:
 * the middle of the shorter one falls inside the taller one. Pass the items of a
 * row, never the row itself, which holds its items however they stack.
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
        expect(box.x, `item ${index} comes after the ones before it`).toBeGreaterThan(before.x);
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

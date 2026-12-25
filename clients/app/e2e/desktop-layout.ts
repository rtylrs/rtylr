import { expect, type Locator } from '@playwright/test';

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

/** Waits out entrance animations, then checks the height within half a pixel. */
export async function expectHeight(target: Locator, height: number): Promise<void> {
  await expect
    .poll(async () => Math.abs((await boxOf(target)).height - height))
    .toBeLessThanOrEqual(0.5);
}

/** Checks that the targets share one line, in reading order from the left. */
export async function expectOneLine(targets: Locator[]): Promise<void> {
  await expect(async () => {
    const boxes = await Promise.all(targets.map(boxOf));
    const [first] = boxes;
    for (const box of boxes) {
      const middle = box.y + box.height / 2;
      expect(middle).toBeGreaterThan(first.y);
      expect(middle).toBeLessThan(first.y + first.height);
    }
    const starts = boxes.map((box) => box.x);
    expect(starts).toEqual([...starts].sort((a, b) => a - b));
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

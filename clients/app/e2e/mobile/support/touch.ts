import type { Locator } from '@playwright/test';
import type { Page } from '../../fixtures';

/** The drawn box, or an error that names what is missing. */
export async function boxOf(locator: Locator) {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`${locator} is not drawn`);
  return box;
}

/** How opaque the element is with every ancestor counted. `toBeVisible` ignores opacity. */
export const shownOpacity = (locator: Locator): Promise<number> =>
  locator.evaluate((element) => {
    let shown = 1;
    for (let box: Element | null = element; box; box = box.parentElement) {
      shown *= Number(getComputedStyle(box).opacity);
    }
    return shown;
  });

/** Whether a tap in the middle and near each corner of the control lands on it. */
export const isOnTop = (locator: Locator): Promise<boolean> =>
  locator.evaluate((element) => {
    const box = element.getBoundingClientRect();
    const [left, right, top, bottom] = [box.left + 3, box.right - 3, box.top + 3, box.bottom - 3];
    return [
      [(left + right) / 2, (top + bottom) / 2],
      [left, top],
      [right, top],
      [left, bottom],
      [right, bottom],
    ].every(([x, y]) => element.contains(document.elementFromPoint(x, y)));
  });

/**
 * Drags one finger `distance` px along the box, right when positive, and waits
 * until the box has settled. Returns where it stopped. The finger stays on the
 * screen: touches sent outside it scroll nothing.
 */
export async function dragSideways(page: Page, box: Locator, distance: number): Promise<number> {
  const frame = await boxOf(box);
  const y = Math.min(frame.y + frame.height / 2, (page.viewportSize()?.height ?? 0) - 60);
  const from = frame.x + (distance < 0 ? frame.width - 20 : 20);
  const steps = 8;
  const at = (step: number) => [{ x: from + (distance * step) / steps, y }];
  const touch = await page.context().newCDPSession(page);
  await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: at(0) });
  for (let step = 1; step <= steps; step += 1) {
    await touch.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: at(step) });
  }
  await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await touch.detach();
  const place = () => box.evaluate((element) => element.scrollLeft);
  let last = await place();
  for (let still = 0; still < 5; still += 1) {
    await page.waitForTimeout(50);
    const next = await place();
    if (next !== last) still = -1;
    last = next;
  }
  return last;
}

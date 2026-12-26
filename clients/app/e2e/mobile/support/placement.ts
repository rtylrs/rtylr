import type { Locator, Page } from '@playwright/test';

/** The page itself, not the shell around it. */
export const screenOf = (page: Page): Locator => page.getByRole('main').last();

/** Whether a tap in the middle of the element lands on it, not on something drawn over it. */
export const isOnTop = (target: Locator): Promise<boolean> =>
  target.evaluate((element) => {
    const box = element.getBoundingClientRect();
    const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
    return element.contains(hit);
  });

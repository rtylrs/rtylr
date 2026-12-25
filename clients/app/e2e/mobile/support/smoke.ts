import type { Locator } from '@playwright/test';
import { expect, type Page } from '../../fixtures';

/** What proves a screen opened with its stubbed data. `D` is the module's workspace. */
export interface SmokeScreen<D> {
  /** Path inside the module, query included. */
  path: string;
  heading: string | RegExp;
  /** A stubbed value the reader sees without scrolling sideways. */
  shows?: (data: D) => string | undefined;
  /** A stubbed value a form offers in a picker, for screens that list no records. */
  offers?: (data: D) => string | undefined;
  /** Drawn past the side of the phone by a known finding. Move it to `shows` once fixed. */
  cutOff?: (scope: Locator, data: D) => Locator;
}

const required = (value: string | undefined): string => {
  if (!value) throw new Error('The stubbed dataset has no value to look for');
  return value;
};

/** How far a box runs past the closer side of the screen, in px. Zero or less is on screen. */
async function overhang(page: Page, target: Locator): Promise<number> {
  const box = await target.boundingBox();
  if (!box) return Number.NaN;
  const width = page.viewportSize()?.width ?? 0;
  return Math.max(-box.x, box.x + box.width - width);
}

/** Collects every 4xx and 5xx answer. Call before `page.goto`. */
export function recordFailedResponses(page: Page): string[] {
  const failed: string[] = [];
  page.on('response', (response) => {
    if (response.status() >= 400) failed.push(`${response.status()} ${response.url()}`);
  });
  return failed;
}

/** Checks one opened screen: its heading, its stubbed value, and what a finding cuts off. */
export async function expectSmokeScreen<D>(
  page: Page,
  screen: SmokeScreen<D>,
  data: D
): Promise<void> {
  const scope = page.getByRole('main').last();
  await expect(scope.getByRole('heading', { name: screen.heading, exact: true })).toBeVisible();
  if (screen.shows) {
    const value = scope
      .getByText(required(screen.shows(data)), { exact: true })
      .filter({ visible: true })
      .first();
    await expect(value).toBeVisible();
    await expect.poll(() => overhang(page, value)).toBeLessThanOrEqual(1);
  }
  if (screen.offers) {
    const option = scope.getByRole('option', { name: required(screen.offers(data)), exact: true });
    await expect(option.first()).toBeAttached();
  }
  if (screen.cutOff) {
    const target = screen.cutOff(scope, data);
    await expect(target).toBeVisible();
    await expect.poll(() => overhang(page, target)).toBeGreaterThan(1);
  }
}

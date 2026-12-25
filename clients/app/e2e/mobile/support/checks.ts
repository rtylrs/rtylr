import { expect, type Page } from '../../fixtures';
import type { Locator } from '@playwright/test';
import { captureForPR } from '../../support/screenshot';

/**
 * Fails when the page scrolls sideways, naming the elements that stick out the
 * furthest. The Portal scrolls inside `<main>`, not the document, so this
 * measures the document, every `<main>` and what wraps it. Pass `container`
 * to also measure something drawn outside `<main>`, such as a dialog.
 */
export async function expectNoHorizontalOverflow(page: Page, container?: Locator): Promise<void> {
  const extra = container ? await container.elementHandle() : null;
  const failures = await page.evaluate((extraElement) => {
    const measured = new Set<Element>([document.documentElement]);
    for (const main of document.querySelectorAll('main, [role="main"]')) {
      for (let element: Element | null = main; element; element = element.parentElement) {
        measured.add(element);
      }
    }
    if (extraElement) measured.add(extraElement);

    const describe = (element: Element) => {
      const id = element.id ? `#${element.id}` : '';
      const classes = [...element.classList].slice(0, 3).map((name) => `.${name}`);
      return `${element.tagName.toLowerCase()}${id}${classes.join('')}`;
    };
    // Something inside a nearer clipping or scrolling box cannot widen `scroller`.
    const reaches = (element: Element, scroller: Element) => {
      for (let box = element.parentElement; box && box !== scroller; box = box.parentElement) {
        if (getComputedStyle(box).overflowX !== 'visible') return false;
      }
      return true;
    };

    const found: string[] = [];
    for (const scroller of measured) {
      // One pixel of slack: scrollWidth is rounded and the phone lays out in thirds of a pixel.
      if (scroller.scrollWidth <= scroller.clientWidth + 1) continue;
      const frame = scroller.getBoundingClientRect();
      const left = frame.left + scroller.clientLeft;
      const right = left + scroller.clientWidth;
      const offenders: { name: string; from: number; to: number; overshoot: number }[] = [];
      for (const element of scroller.querySelectorAll('*')) {
        const box = element.getBoundingClientRect();
        if (box.width === 0 || box.height === 0) continue;
        const overshoot = Math.max(box.right - right, left - box.left);
        if (overshoot <= 1 || !reaches(element, scroller)) continue;
        offenders.push({
          name: describe(element),
          from: Math.round(box.left),
          to: Math.round(box.right),
          overshoot,
        });
      }
      offenders.sort((a, b) => b.overshoot - a.overshoot);
      found.push(
        [
          `${describe(scroller)} is ${scroller.scrollWidth}px wide inside ${scroller.clientWidth}px (visible from ${Math.round(left)}px to ${Math.round(right)}px)`,
          ...offenders
            .slice(0, 5)
            .map((offender) => `  ${offender.name} spans ${offender.from}px to ${offender.to}px`),
        ].join('\n')
      );
    }
    return found;
  }, extra);
  expect(failures, `The page scrolls sideways.\n${failures.join('\n')}`).toEqual([]);
}

/**
 * Fails when something on a scrolling page cannot be brought on screen, or
 * sticks out of the left or right edge once it is. Use this for page content.
 */
export async function expectWithinWidth(locator: Locator): Promise<void> {
  // Scrolling into view may also scroll sideways, which would hide the very thing measured here.
  await locator.evaluate((element) => {
    element.scrollIntoView({ block: 'center' });
    for (let box = element.parentElement; box; box = box.parentElement) box.scrollLeft = 0;
  });
  await expect(locator).toBeVisible();
  const box = await locator.boundingBox();
  const viewport = locator.page().viewportSize();
  if (!box || !viewport) throw new Error('No box or viewport to measure');
  const left = Math.round(box.x);
  const right = Math.round(box.x + box.width);
  const message = `Expected ${locator} to sit inside ${viewport.width}px, got ${left}px to ${right}px`;
  expect(left, message).toBeGreaterThanOrEqual(0);
  expect(right, message).toBeLessThanOrEqual(viewport.width);
}

/**
 * Fails when a dialog, drawer or menu is not wholly inside the viewport, on
 * both axes. For fixed overlays only: page content may run below the first
 * screen, so measure that with `expectWithinWidth`.
 */
export async function expectFitsViewport(locator: Locator): Promise<void> {
  await expect(locator).toBeVisible();
  const box = await locator.boundingBox();
  const viewport = locator.page().viewportSize();
  if (!box || !viewport) throw new Error('No box or viewport to measure');
  const edges = {
    left: Math.round(box.x),
    top: Math.round(box.y),
    right: Math.round(box.x + box.width),
    bottom: Math.round(box.y + box.height),
  };
  const message = `Expected ${locator} to fit ${viewport.width}x${viewport.height}, got ${JSON.stringify(edges)}`;
  expect(edges.left, message).toBeGreaterThanOrEqual(0);
  expect(edges.top, message).toBeGreaterThanOrEqual(0);
  expect(edges.right, message).toBeLessThanOrEqual(viewport.width);
  expect(edges.bottom, message).toBeLessThanOrEqual(viewport.height);
}

/** Fails when a control is smaller than the touch target floor in either direction. */
export async function expectTapTarget(locator: Locator, min = 44): Promise<void> {
  await expect(locator).toBeVisible();
  const box = await locator.boundingBox();
  if (!box) throw new Error('No box to measure');
  const message = `Expected ${locator} to be at least ${min}x${min}px, got ${box.width}x${box.height}`;
  expect(Math.round(box.width), message).toBeGreaterThanOrEqual(min);
  expect(Math.round(box.height), message).toBeGreaterThanOrEqual(min);
}

/**
 * Saves `e2e/__screenshots__/<name>-<en|ar>.png`, taking the language from the
 * document so a shot can never be filed under the wrong one.
 */
export async function captureMobile(page: Page, name: string): Promise<string> {
  const language = await page.evaluate(() => document.documentElement.lang);
  return captureForPR(page, `${name}-${language}`);
}

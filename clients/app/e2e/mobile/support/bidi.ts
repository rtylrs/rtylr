import type { Locator } from '@playwright/test';
import { expect } from '../../fixtures';

/** Where one character of an element's text is drawn, in viewport pixels. */
export interface CharBox {
  char: string;
  left: number;
  right: number;
  top: number;
  bottom: number;
}

/**
 * The drawn box of one character of the element's `textContent`. `index`
 * counts UTF-16 units from the start, or from the end when negative. Compare
 * the boxes of two characters to learn the order the reader sees them in.
 */
export async function charBox(locator: Locator, index: number): Promise<CharBox> {
  return locator.evaluate((element, at) => {
    const text = element.textContent ?? '';
    const target = at < 0 ? text.length + at : at;
    if (target < 0 || target >= text.length) {
      throw new Error(`No character ${at} in "${text}" (${text.length} long)`);
    }
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    let before = 0;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const length = node.textContent?.length ?? 0;
      if (target < before + length) {
        const range = document.createRange();
        range.setStart(node, target - before);
        range.setEnd(node, target - before + 1);
        const rect = [...range.getClientRects()].find((box) => box.width > 0 && box.height > 0);
        if (!rect) {
          throw new Error(`Character ${at} ("${text[target]}") of "${text}" is not drawn`);
        }
        return {
          char: text[target],
          left: rect.left,
          right: rect.right,
          top: rect.top,
          bottom: rect.bottom,
        };
      }
      before += length;
    }
    throw new Error(`Character ${at} of "${text}" is not in a text node`);
  }, index);
}

/**
 * Fails when the first letter or digit of the element's text lies outside
 * what the element shows: its own box, cut by every clipping ancestor and the
 * viewport. Catches a truncated line that hides its start instead of its end.
 * Leading punctuation is skipped: a bracket that opens a Latin title on a
 * right-to-left base is drawn at the visible edge while its first word is cut.
 */
export async function expectStartVisible(locator: Locator): Promise<void> {
  await expect(locator).toBeVisible();
  const text = (await locator.evaluate((element) => element.textContent)) ?? '';
  const first = text.search(/[\p{L}\p{N}]/u);
  if (first < 0) throw new Error(`${locator} has no letter or digit to measure`);
  const start = await charBox(locator, first);
  const visible = await locator.evaluate((element) => {
    const own = element.getBoundingClientRect();
    const box = { left: own.left, right: own.right, top: own.top, bottom: own.bottom };
    const cut = (left: number, right: number, top: number, bottom: number) => {
      box.left = Math.max(box.left, left);
      box.right = Math.min(box.right, right);
      box.top = Math.max(box.top, top);
      box.bottom = Math.min(box.bottom, bottom);
    };
    const pen = document.createElement('canvas').getContext('2d');
    for (let clip: Element | null = element; clip; clip = clip.parentElement) {
      const style = getComputedStyle(clip);
      if (style.overflowX === 'visible' && style.overflowY === 'visible') continue;
      const frame = clip.getBoundingClientRect();
      cut(frame.left, frame.right, frame.top, frame.bottom);
      // The ellipsis covers the letters under it, at the end the line is cut on.
      if (style.textOverflow !== 'ellipsis' || clip.scrollWidth <= clip.clientWidth || !pen) {
        continue;
      }
      pen.font = style.font;
      const dots = pen.measureText('\u2026').width;
      if (style.direction === 'rtl') box.left = Math.max(box.left, frame.left + dots);
      else box.right = Math.min(box.right, frame.right - dots);
    }
    cut(0, window.innerWidth, 0, window.innerHeight);
    return box;
  });
  const round = (box: { left: number; right: number; top: number; bottom: number }) =>
    `${Math.round(box.left)}px to ${Math.round(box.right)}px across, ${Math.round(box.top)}px to ${Math.round(box.bottom)}px down`;
  // One pixel of slack: glyph boxes land on thirds of a pixel on the phone.
  const inside =
    start.left >= visible.left - 1 &&
    start.right <= visible.right + 1 &&
    start.top >= visible.top - 1 &&
    start.bottom <= visible.bottom + 1;
  expect(
    inside,
    `Expected the first letter "${start.char}" of "${text.trim()}" (${round(start)}) to be inside what ${locator} shows (${round(visible)})`
  ).toBe(true);
}

/**
 * Whether an icon is drawn flipped left to right, whatever flips it: a
 * transform, the `rotate` or `scale` property, or the same on an ancestor.
 * Pass the `<svg>` or an element that holds one.
 */
export async function isMirrored(locator: Locator): Promise<boolean> {
  return locator.evaluate((element) => {
    const svg = element instanceof SVGSVGElement ? element : element.querySelector('svg');
    if (!svg) throw new Error('No <svg> to measure');
    const shape = svg.querySelector<SVGGraphicsElement>('path, line, polyline, polygon') ?? svg;
    const matrix = shape.getScreenCTM();
    if (!matrix) throw new Error('The icon is not drawn');
    return matrix.a < 0;
  });
}

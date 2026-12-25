import { test, expect, type Page } from '../fixtures';
import { charBox, expectStartVisible, isMirrored } from './support/bidi';
import { PORTAL_URL, stubMobileSession } from './support/session';

/** Adds markup to the page, so each helper has something real to measure. */
async function inject(page: Page, html: string): Promise<void> {
  await page.evaluate((markup) => {
    const holder = document.createElement('div');
    holder.style.cssText = 'position:fixed;top:100px;left:20px;width:400px;font-size:16px';
    holder.innerHTML = markup;
    document.body.append(holder);
  }, html);
}

const ICON =
  '<svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor"><path d="m9 18 6-6-6-6"/></svg>';

test.describe('the reading direction helpers measure what is drawn', () => {
  test.beforeEach(async ({ page, context }) => {
    await stubMobileSession(page, context);
    await page.goto(PORTAL_URL);
    await expect(page.locator('.portal-home-apps')).toBeVisible();
  });

  test('the box of one character', async ({ page }) => {
    await inject(
      page,
      '<p id="plain" dir="ltr">[ab] <b>cd</b>.</p><p id="jumbled" dir="rtl">[ab] cd.</p><p id="gap">a <span style="display:none">b</span>c</p>'
    );
    const plain = page.locator('#plain');
    const open = await charBox(plain, 0);
    const close = await charBox(plain, 3);
    const stop = await charBox(plain, -1);
    expect([open.char, close.char, stop.char]).toEqual(['[', ']', '.']);
    expect(open.right).toBeLessThanOrEqual(close.left);
    // The index runs through nested elements.
    expect((await charBox(plain, 6)).char).toBe('d');
    expect(close.right).toBeLessThanOrEqual((await charBox(plain, 6)).left);
    expect((await charBox(plain, 6)).right).toBeLessThanOrEqual(stop.left);
    expect(open.top).toBe(stop.top);

    // Latin text on a right-to-left base: the brackets and the full stop jump.
    const jumbled = page.locator('#jumbled');
    expect((await charBox(jumbled, 0)).left).toBeGreaterThan((await charBox(jumbled, 3)).left);
    expect((await charBox(jumbled, -1)).left).toBeLessThan((await charBox(jumbled, 0)).left);

    await expect(charBox(plain, 99)).rejects.toThrow(/No character 99/);
    await expect(charBox(plain, -99)).rejects.toThrow(/No character -99/);
    await expect(charBox(page.locator('#gap'), 2)).rejects.toThrow(/is not drawn/);
  });

  test('a truncated line that hides its start', async ({ page }) => {
    const line = 'width:120px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis';
    const title = '[Portal &gt; Work &gt; Board] Fix the board before the opening';
    await inject(
      page,
      `<div dir="rtl">
        <p id="own" dir="auto" style="${line}">${title}</p>
        <p id="inherited" style="${line}">${title}</p>
        <div style="width:120px;overflow:hidden;white-space:nowrap"><span id="clipped">Fix the board before the opening</span></div>
        <p id="under-dots" style="${line};width:auto">[Portal] Fix</p>
        <p id="short" style="${line}">[Fix]</p>
        <p id="blank">()</p>
      </div>`
    );
    await expectStartVisible(page.locator('#own'));
    await expectStartVisible(page.locator('#short'));
    await expect(expectStartVisible(page.locator('#inherited'))).rejects.toThrow(
      /first letter "P" of "\[Portal > Work > Board\] Fix the board before the opening"/
    );
    // The line itself does not clip here: the box around it does.
    await expect(expectStartVisible(page.locator('#clipped'))).rejects.toThrow(/first letter "F"/);
    // The first word fits the box, but the ellipsis is drawn over its first letter.
    const hidden = page.locator('#under-dots');
    await expectStartVisible(hidden);
    const word = (await charBox(hidden, 0)).right - (await charBox(hidden, 1)).left;
    await hidden.evaluate((element, width) => {
      element.style.width = `${width}px`;
    }, word + 1);
    const frame = await hidden.boundingBox();
    expect((await charBox(hidden, 1)).left).toBeGreaterThanOrEqual(frame?.x ?? Infinity);
    await expect(expectStartVisible(hidden)).rejects.toThrow(/first letter "P"/);
    await expect(expectStartVisible(page.locator('#blank'))).rejects.toThrow(/no letter or digit/);
  });

  test('an icon drawn flipped', async ({ page }) => {
    await inject(
      page,
      `<span id="as-drawn">${ICON}</span>
       <span id="rotated"><svg style="rotate:180deg" ${ICON.slice(5)}</span>
       <span id="scaled"><svg style="scale:-1 1" ${ICON.slice(5)}</span>
       <span id="transformed"><svg style="transform:scaleX(-1)" ${ICON.slice(5)}</span>
       <span id="parent-flipped" style="display:inline-block;scale:-1 1">${ICON}</span>
       <span id="rtl-only" dir="rtl">${ICON}</span>
       <span id="upside-down"><svg style="transform:scaleY(-1)" ${ICON.slice(5)}</span>
       <span id="empty"></span>`
    );
    for (const id of ['rotated', 'scaled', 'transformed', 'parent-flipped']) {
      expect(await isMirrored(page.locator(`#${id}`)), id).toBe(true);
    }
    for (const id of ['as-drawn', 'rtl-only', 'upside-down']) {
      expect(await isMirrored(page.locator(`#${id}`)), id).toBe(false);
    }
    // The `<svg>` itself works as well as the element around it.
    expect(await isMirrored(page.locator('#rotated svg'))).toBe(true);
    await expect(isMirrored(page.locator('#empty'))).rejects.toThrow(/No <svg>/);
  });
});

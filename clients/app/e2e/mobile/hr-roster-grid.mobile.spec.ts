import type { Locator, Page } from '@playwright/test';
import { test, expect } from '../fixtures';
import { expectNoHorizontalOverflow } from './support/checks';
import { HR_URL, hrEmployee, stubHrWorkspace } from './support/hr';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

const TEXT = {
  en: {
    title: 'Roster Builder',
    monday: 'Mon9',
    sunday: 'Sun15',
    assign: 'Assign Shift',
    outcome: 'Shift outcome',
    cancel: 'Cancel',
  },
  ar: {
    title: 'بناء جدول المناوبات',
    monday: 'إثن9',
    sunday: 'أحد15',
    assign: 'تعيين مناوبة',
    outcome: 'نتيجة المناوبة',
    cancel: 'إلغاء',
  },
};

async function boxOf(target: Locator): Promise<{ x: number; y: number; right: number }> {
  const box = await target.boundingBox();
  if (!box) throw new Error(`${target} is not drawn`);
  return { x: box.x, y: box.y, right: box.x + box.width };
}

/** Whether a tap in the middle of the element lands on it, not on something drawn over it. */
const isOnTop = (target: Locator): Promise<boolean> =>
  target.evaluate((element) => {
    const box = element.getBoundingClientRect();
    const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
    return element.contains(hit);
  });

/** Whether the focused element is in view with none of its corners under a pinned name or day. */
const focusIsClear = (page: Page): Promise<boolean> =>
  page.evaluate(() => {
    const element = document.activeElement;
    if (!element) return false;
    const box = element.getBoundingClientRect();
    return [box.left + 3, box.right - 3].every((x) =>
      [box.top + 3, box.bottom - 3].every((y) => element.contains(document.elementFromPoint(x, y)))
    );
  });

/** Whether the text draws the same when nothing clips it, so no letter has lost its tail. */
async function keepsItsTails(text: Locator): Promise<boolean> {
  const box = await text.boundingBox();
  if (!box) throw new Error(`${text} is not drawn`);
  const clip = { ...box, height: box.height + 6 };
  const shown = await text.page().screenshot({ clip });
  await text.evaluate((element: HTMLElement) => (element.style.overflow = 'visible'));
  const whole = await text.page().screenshot({ clip });
  await text.evaluate((element: HTMLElement) => (element.style.overflow = ''));
  return shown.equals(whole);
}

/** Where the box has scrolled to, and where the page has scrolled it to. */
const placeOf = (box: Locator): Promise<string> =>
  box.evaluate((element) => `${element.scrollTop} ${element.getBoundingClientRect().top}`);

/** The place where the box comes to rest: the same for half a second, since a list glides on. */
async function restingPlaceOf(page: Page, box: Locator): Promise<string> {
  let place = await placeOf(box);
  for (let still = 0; still < 5; still += 1) {
    await page.waitForTimeout(100);
    const next = await placeOf(box);
    if (next !== place) still = -1;
    place = next;
  }
  return place;
}

/** Swipes up over the box, always on the screen, until two swipes in a row move nothing. */
async function swipeToTheEnd(page: Page, box: Locator): Promise<void> {
  const touch = await page.context().newCDPSession(page);
  let place = await restingPlaceOf(page, box);
  for (let idle = 0; idle < 2; idle += 1) {
    const frame = await box.boundingBox();
    const screen = page.viewportSize();
    if (!frame || !screen) throw new Error(`${box} is not drawn`);
    const x = frame.x + frame.width / 2;
    const from = Math.min(frame.y + frame.height, screen.height) - 40;
    const at = (step: number) => [{ x, y: from - step * 30 }];
    await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: at(0) });
    for (let step = 1; step <= 8; step += 1) {
      await touch.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: at(step) });
    }
    await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    const next = await restingPlaceOf(page, box);
    if (next !== place) idle = -1;
    place = next;
  }
  await touch.detach();
}

// HR-M02: each day was 25px wide and Sunday was cut off with no way to reach it.
for (const language of MOBILE_LANGUAGES) {
  const text = TEXT[language];

  for (const width of [440, 390]) {
    test(`the roster scrolls to Sunday beside the names in ${language} at ${width}px`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width, height: 956 });
      const unstubbed = await recordUnstubbedCalls(context);
      const { staff } = await stubHrWorkspace(page, context, { language });
      await page.goto(`${HR_URL}/shifts/roster`);
      const main = page.getByRole('main').last();
      const cells = main.getByRole('button', { name: text.assign, exact: true });
      await expect(cells).toHaveCount(staff.length * 7);
      await expectNoHorizontalOverflow(page);

      const sunday = main.getByText(text.sunday, { exact: true });
      const box = main.getByRole('region', { name: text.title, exact: true });
      // A box that only hides its overflow can still be scrolled by script, not by a finger.
      await expect(box).toHaveCSS('overflow-x', 'auto');
      expect((await cells.first().boundingBox())?.width).toBeGreaterThanOrEqual(96);

      // A keyboard reaches the days off screen too.
      const scrolled = () => box.evaluate((element) => Math.abs(element.scrollLeft));
      const [onward, back] =
        language === 'ar' ? ['ArrowLeft', 'ArrowRight'] : ['ArrowRight', 'ArrowLeft'];
      await box.focus();
      await page.keyboard.press(onward);
      await expect.poll(scrolled).toBeGreaterThan(20);
      const pressBack = async (): Promise<number> => {
        await page.keyboard.press(back);
        return scrolled();
      };
      await expect.poll(pressBack).toBe(0);

      // Person four works on Sunday from noon.
      const chip = cells.nth(3 * 7 + 6).getByRole('button', { name: '12:00–20:00', exact: true });
      await chip.scrollIntoViewIfNeeded();
      await sunday.evaluate((day) => day.scrollIntoView({ block: 'nearest', inline: 'nearest' }));
      const frame = await boxOf(box);
      const day = await boxOf(sunday);
      for (const edges of [day, await boxOf(chip)]) {
        expect(edges.x).toBeGreaterThanOrEqual(frame.x - 1);
        expect(edges.right).toBeLessThanOrEqual(frame.right + 1);
      }
      expect(Math.abs(day.x - (await boxOf(cells.nth(6))).x), 'day over its cells').toBeLessThan(1);

      const person = staff[1];
      const name = main.getByText(`${person.firstName} ${person.lastName}`, { exact: true });
      const nameBox = await boxOf(name);
      expect(nameBox.x).toBeGreaterThanOrEqual(frame.x - 1);
      expect(nameBox.right).toBeLessThanOrEqual(frame.right + 1);
      expect(await isOnTop(name), 'the name stays over the days').toBe(true);

      // The longest name wraps inside its row and keeps its last word.
      const { firstName, lastName } = staff[4];
      const longest = main.getByText(`${firstName} ${lastName}`, { exact: true });
      expect(await longest.evaluate((e) => e.scrollHeight > e.clientHeight + 1)).toBe(false);
      expect((await longest.boundingBox())?.height).toBeLessThanOrEqual(56);

      for (const { firstName, lastName } of staff) {
        const person = main.getByText(`${firstName} ${lastName}`, { exact: true });
        expect(await keepsItsTails(person), `${firstName} ${lastName} is drawn whole`).toBe(true);
      }

      // Back through the week by keyboard: the pinned names never cover the focused day.
      await cells.nth(3 * 7 + 6).focus();
      for (let press = 0; press < 7; press += 1) {
        await page.keyboard.press('Shift+Tab');
        await expect
          .poll(() => focusIsClear(page), `focus after ${press + 1} steps back`)
          .toBe(true);
      }
      await expect(cells.nth(3 * 7)).toBeFocused();
      await chip.scrollIntoViewIfNeeded();

      const shown = await chip.evaluate((element) => ({
        cut:
          element.scrollWidth > element.clientWidth || element.scrollHeight > element.clientHeight,
        size: Number.parseFloat(getComputedStyle(element).fontSize),
      }));
      expect(shown).toEqual({ cut: false, size: 12 });

      await chip.tap();
      await expect(page.getByRole('heading', { name: text.outcome, exact: true })).toBeVisible();
      await page.getByRole('button', { name: text.cancel, exact: true }).tap();
      await expect(page.getByRole('heading', { name: text.outcome, exact: true })).toHaveCount(0);
      await cells.nth(6).tap();
      await expect(page.getByRole('heading', { name: text.assign, exact: true })).toBeVisible();
      await expectNoUnstubbedCalls(page, unstubbed);
    });
  }

  test(`the days stay over a long roster in ${language}`, async ({ page, context }) => {
    const staff = Array.from({ length: 40 }, (_, index) =>
      hrEmployee({ id: String(300 + index), firstName: 'Person', lastName: String(index + 1) })
    );
    await stubHrWorkspace(page, context, { language, staff, roster: [] });
    await page.goto(`${HR_URL}/shifts/roster`);
    const main = page.getByRole('main').last();
    const sunday = main.getByText(text.sunday, { exact: true });
    const box = main.getByRole('region', { name: text.title, exact: true });
    await expect(main.getByText('Person 1', { exact: true })).toBeVisible();

    await box.evaluate((element) => element.scrollTo({ top: element.scrollHeight }));
    const last = main.getByText('Person 40', { exact: true });
    await expect(last).toBeVisible();
    await sunday.evaluate((day) => day.scrollIntoView({ block: 'nearest', inline: 'nearest' }));
    const cells = main.getByRole('button', { name: text.assign, exact: true });
    const [frame, day] = [await boxOf(box), await boxOf(sunday)];
    expect(Math.abs(day.y - frame.y), 'the days are at the top of the box').toBeLessThan(2);
    expect(Math.abs(day.x - (await boxOf(cells.last())).x), 'day over its cells').toBeLessThan(1);
    expect(await isOnTop(sunday), 'the days are drawn over the rows').toBe(true);
    await last.scrollIntoViewIfNeeded();
    expect(await isOnTop(last), 'the name stays over the days').toBe(true);
  });

  // Taller than the screen, but shorter than the limit the roster used to have.
  test(`a finger reaches the end of a roster of 15 in ${language}`, async ({ page, context }) => {
    const staff = Array.from({ length: 15 }, (_, index) =>
      hrEmployee({ id: String(300 + index), firstName: 'Person', lastName: String(index + 1) })
    );
    await stubHrWorkspace(page, context, { language, staff, roster: [] });
    await page.goto(`${HR_URL}/shifts/roster`);
    const main = page.getByRole('main').last();
    const box = main.getByRole('region', { name: text.title, exact: true });
    const last = main.getByText('Person 15', { exact: true });
    const monday = main.getByText(text.monday, { exact: true });
    await expect(monday).toBeVisible();

    await swipeToTheEnd(page, box);
    await expect(last).toBeInViewport({ ratio: 1 });
    await expect(monday).toBeInViewport({ ratio: 1 });
    expect(await isOnTop(monday)).toBe(true);

    // Back up by keyboard: the pinned days never cover the focused row.
    const cells = main.getByRole('button', { name: text.assign, exact: true });
    await expect(cells).toHaveCount(15 * 7);
    await cells.nth(4 * 7).focus();
    for (let press = 0; press < 4 * 7; press += 1) {
      await page.keyboard.press('Shift+Tab');
      await expect.poll(() => focusIsClear(page), `focus after ${press + 1} steps back`).toBe(true);
    }

    // On a short screen the finger carries on past the roster to the end of the page.
    await page.setViewportSize({ width: 440, height: 600 });
    await swipeToTheEnd(page, box);
    await expect(last).toBeInViewport({ ratio: 1 });
    const end = await box.boundingBox();
    expect((end?.y ?? 0) + (end?.height ?? 0)).toBeLessThanOrEqual(600);
  });
}

// Between a phone and a wide desktop, shifts used to be drawn under the wrong day.
for (const width of [768, 1024]) {
  test(`shifts sit whole under their day at ${width}px`, async ({ page, context }) => {
    await page.setViewportSize({ width, height: 900 });
    await stubHrWorkspace(page, context);
    await page.goto(`${HR_URL}/shifts/roster`);
    const main = page.getByRole('main').last();
    const cells = main.getByRole('button', { name: TEXT.en.assign, exact: true });
    // Person four works on Saturday.
    const saturday = cells.nth(3 * 7 + 5);
    const chip = saturday.getByRole('button', { name: /^09:00/ });
    await expect(chip).toBeVisible();
    const day = await boxOf(main.getByText('Sat14', { exact: true }));
    expect(Math.abs((await boxOf(saturday)).x - day.x)).toBeLessThan(1);
    expect(await chip.evaluate((element) => element.scrollWidth > element.clientWidth)).toBe(false);
  });
}

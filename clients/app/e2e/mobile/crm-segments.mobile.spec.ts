import type { Locator, Page } from '@playwright/test';
import { test, expect } from '../fixtures';
import { charBox } from './support/bidi';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
  expectWithinWidth,
} from './support/checks';
import { CRM_URL, crmSegments, stubCrm } from './support/crm';
import { api } from './support/reads';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoFailures, recordFailures } from './support/smoke';
import {
  expectNoUnstubbedCalls,
  recordUnstubbedCalls,
  type UnstubbedCalls,
} from './support/unstubbed';

const PHONES = [
  { width: 440, height: 956 },
  { width: 390, height: 844 },
];

const LONG_LATIN = 'Konstantinopoulou Al-Mashhadani regulars';
const LONG_ARABIC = 'عملاء عبد الرحمن نور الدين الشهابي الدائمون';
const MIXED = 'نادية Nadia (VIP)';

const labels = {
  en: {
    newSegment: 'New segment',
    title: 'Segment builder',
    name: 'Segment name',
    pageName: 'Name',
    description: 'Description',
    addRule: 'Add rule',
    removeRule: 'Remove rule',
    create: 'Create segment',
    deleteSegment: 'Delete segment',
    allRules: 'Rules (all must match)',
  },
  ar: {
    newSegment: 'شريحة جديدة',
    title: 'منشئ الشرائح',
    name: 'اسم الشريحة',
    pageName: 'الاسم',
    description: 'الوصف',
    addRule: 'إضافة قاعدة',
    removeRule: 'إزالة القاعدة',
    create: 'إنشاء الشريحة',
    deleteSegment: 'حذف الشريحة',
    allRules: 'القواعد (يجب أن تنطبق كلها)',
  },
};

const boxOf = async (locator: Locator) => {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`No box for ${locator}`);
  return box;
};

const isOnTop = (locator: Locator): Promise<boolean> =>
  locator.evaluate((element) => {
    const box = element.getBoundingClientRect();
    const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
    return hit !== null && element.contains(hit);
  });

/** The card of the open dialog, by its title and its width. */
const panelOf = (page: Page, title: string): Locator =>
  page
    .getByText(title, { exact: true })
    .locator('xpath=ancestor::*[contains(@style, "max-width")][1]');

/** Every control of a rule is inside the box, can be tapped and is big enough for a finger. */
async function expectRulesFit(box: Locator, rows: number): Promise<void> {
  const frame = await boxOf(box);
  const selects = box.locator('select');
  const removers = selects.locator('xpath=ancestor::*[button][1]/button');
  await expect(removers).toHaveCount(rows);
  const controls = [...(await selects.all()), ...(await removers.all())];
  for (const control of controls) {
    await control.scrollIntoViewIfNeeded();
    const { x, width } = await boxOf(control);
    expect(x, `${control} starts inside`).toBeGreaterThanOrEqual(frame.x);
    expect(x + width, `${control} ends inside`).toBeLessThanOrEqual(frame.x + frame.width);
    expect(await isOnTop(control), `${control} is not covered`).toBe(true);
  }
  for (const control of controls) await expectTapTarget(control);
}

// The app is not opened in French here, but its labels are the longest.
const FRENCH_OPERATORS = ['supérieur à', 'inférieur à', 'égal à', 'différent de'];

/** The widest label, in the select's own font, against the room between its padding and arrow. */
const operatorRoom = (select: Locator, extra: string[]): Promise<{ text: number; room: number }> =>
  select.evaluate((element, more) => {
    const ARROW = 24;
    const style = getComputedStyle(element);
    const pen = document.createElement('canvas').getContext('2d');
    if (!pen) throw new Error('No canvas');
    pen.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    const options = [...element.querySelectorAll('option')].map((option) => option.text);
    const text = Math.max(...[...options, ...more].map((label) => pen.measureText(label).width));
    const padding = parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
    return { text, room: element.clientWidth - padding - ARROW };
  }, extra);

const recordCreates = async (page: Page): Promise<unknown[]> => {
  const sent: unknown[] = [];
  await page.route(api('/crm/segment/v1/segments'), (route) => {
    if (route.request().method() !== 'POST') return route.fallback();
    sent.push(route.request().postDataJSON());
    return route.fulfill({ json: { segment_id: '671' } });
  });
  return sent;
};

let unstubbed: UnstubbedCalls;
let failures: string[];

test.beforeEach(async ({ page, context }) => {
  unstubbed = await recordUnstubbedCalls(context);
  failures = recordFailures(page);
});

test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status !== 'passed') return;
  await expectNoUnstubbedCalls(page, unstubbed);
  await expectNoFailures(page, failures);
});

for (const language of MOBILE_LANGUAGES) {
  const text = labels[language];

  for (const viewport of PHONES) {
    test.describe(`${language} at ${viewport.width}px`, () => {
      test.use({ viewport });

      test('the rules of the dialog are on the screen', async ({ page }) => {
        await stubCrm(page, { language });
        await page.goto(`${CRM_URL}/segments`);
        await page.getByRole('button', { name: text.newSegment, exact: true }).tap();
        const panel = panelOf(page, text.title);
        await expect(panel).toBeVisible();
        const add = page.getByRole('button', { name: text.addRule, exact: true });
        await add.click();
        await add.click();
        await captureMobile(page, `segment-dialog-${viewport.width}`);
        await expectFitsViewport(panel);
        await expectRulesFit(panel, 3);
        const create = page.getByRole('button', { name: text.create, exact: true });
        await expectWithinWidth(create);
        expect(await isOnTop(create), 'the segment can be created').toBe(true);
      });

      test('the rules of the full page are on the screen', async ({ page }) => {
        await stubCrm(page, { language });
        await page.goto(`${CRM_URL}/segments/new`);
        const main = page.getByRole('main').last();
        await expect(main.locator('select').first()).toBeVisible();
        await main.getByRole('button', { name: 'Add rule' }).click();
        await captureMobile(page, `segment-page-${viewport.width}`);
        await expectNoHorizontalOverflow(page);
        await expectRulesFit(main, 2);
        const operator = main.locator('select').nth(1);
        const { text: label, room } = await operatorRoom(operator, FRENCH_OPERATORS);
        expect(label, 'the longest operator is not cut off').toBeLessThanOrEqual(room);
      });

      test('the list is one column of whole cards', async ({ page }) => {
        const [first, second] = crmSegments(language);
        const names = [LONG_LATIN, LONG_ARABIC, MIXED];
        await stubCrm(page, {
          language,
          segments: [
            { ...first, name: names[0] },
            { ...second, name: names[1] },
            { ...second, id: '671', name: names[2] },
          ],
        });
        await page.goto(`${CRM_URL}/segments`);
        const create = page.getByRole('button', { name: text.newSegment, exact: true });
        const removers = page.getByRole('button', { name: text.deleteSegment, exact: true });
        await expect(removers).toHaveCount(3);
        await captureMobile(page, `segments-${viewport.width}`);
        await expectNoHorizontalOverflow(page);
        await expectTapTarget(create);
        expect((await boxOf(create)).height, 'the label is on one line').toBeLessThan(48);
        for (const name of names) {
          const shown = page.getByText(name, { exact: true });
          await expectWithinWidth(shown);
          // The first two letters stand in the order of their own script.
          const [one, two] = [await charBox(shown, 0), await charBox(shown, 1)];
          expect(one.left < two.left, `${name} reads its own way`).toBe(/^[A-Z]/.test(name));
        }
        const all = await removers.all();
        const boxes = await Promise.all(all.map(boxOf));
        expect(new Set(boxes.map((box) => box.x)).size, 'one column').toBe(1);
        for (const remover of all) await expectTapTarget(remover);
      });
    });
  }

  test(`the focus goes into the dialog, stays and comes back (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    await page.goto(`${CRM_URL}/segments`);
    const opener = page.getByRole('button', { name: text.newSegment, exact: true });
    const dialog = page.getByRole('dialog', { name: text.title });

    await opener.tap();
    await expect(dialog.getByLabel(text.name, { exact: true })).toBeFocused();
    await expect(dialog.getByText(text.allRules, { exact: true })).toBeVisible();
    await dialog.getByRole('button', { name: text.addRule, exact: true }).click();
    await expect(dialog.getByRole('button', { name: text.removeRule, exact: true })).toHaveCount(2);
    for (const key of ['Tab', 'Shift+Tab']) {
      for (let press = 0; press < 16; press += 1) {
        await page.keyboard.press(key);
        const inside = await dialog.evaluate((element) => element.contains(document.activeElement));
        expect(inside, `${key} ${press + 1} keeps the focus in the dialog`).toBe(true);
      }
    }
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();

    await opener.tap();
    await expect(dialog).toBeVisible();
    await page.touchscreen.tap(220, 20);
    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test(`a double tap on the opener creates nothing (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    const sent = await recordCreates(page);
    await page.goto(`${CRM_URL}/segments`);
    const from = await boxOf(page.getByRole('button', { name: text.newSegment, exact: true }));
    const [x, y] = [from.x + from.width / 2, from.y + from.height / 2];
    await page.touchscreen.tap(x, y);
    await page.touchscreen.tap(x, y);
    await page.waitForTimeout(600);
    expect(sent).toEqual([]);
  });

  test(`the full page sends the segment as it was typed (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    const sent = await recordCreates(page);
    await page.goto(`${CRM_URL}/segments/new`);
    const main = page.getByRole('main').last();
    await main.getByLabel(text.pageName, { exact: true }).fill('نادية Nadia');
    await main.getByLabel(text.description, { exact: true }).fill('Regulars');
    await main.getByRole('button', { name: 'Add rule' }).click();
    await main.locator('select').nth(1).selectOption('<');
    await main.getByRole('button', { name: 'Save segment' }).click();
    await expect(page).toHaveURL(/\/crm\/segments$/);
    expect(sent).toEqual([
      {
        name: 'نادية Nadia',
        description: 'Regulars',
        filters: '{"rules":["totalSpent < 500","visits > 5"]}',
      },
    ]);
  });
}

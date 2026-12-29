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
    creating: 'Creating…',
    created: 'Segment created',
    deleteSegment: 'Delete segment',
    allRules: 'Rules (all must match)',
    required: 'Required',
    nameMissing: 'Enter a segment name.',
    descriptionMissing: 'Enter a description.',
    refused: 'Failed to create segment',
    operators: ['greater than', 'less than', 'equals', 'not equals'],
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
    creating: 'جارٍ الإنشاء…',
    created: 'أُنشئت الشريحة',
    deleteSegment: 'حذف الشريحة',
    allRules: 'القواعد (يجب أن تنطبق كلها)',
    required: 'مطلوب',
    nameMissing: 'أدخل اسم الشريحة.',
    descriptionMissing: 'أدخل وصفًا للشريحة.',
    refused: 'تعذّر إنشاء الشريحة',
    operators: ['أكبر من', 'أصغر من', 'يساوي', 'لا يساوي'],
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
    const style = getComputedStyle(element);
    // The dialog draws its own arrow, inside the padding.
    const ARROW = style.appearance === 'none' ? 0 : 24;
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

const openDialog = async (
  page: Page,
  text: { newSegment: string; title: string }
): Promise<Locator> => {
  await page.goto(`${CRM_URL}/segments`);
  await page.getByRole('button', { name: text.newSegment, exact: true }).tap();
  const dialog = page.getByRole('dialog', { name: text.title });
  await expect(dialog).toBeVisible();
  // A tap this soon after the opening would count as the second tap of a double tap.
  await page.waitForTimeout(600);
  return dialog;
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
        const operator = panel.locator('select').nth(1);
        expect(await operator.locator('option').allTextContents()).toEqual(text.operators);
        const { text: label, room } = await operatorRoom(operator, FRENCH_OPERATORS);
        expect(label, 'the longest operator is not cut off').toBeLessThanOrEqual(room);
        const create = page.getByRole('button', { name: text.create, exact: true });
        await expectWithinWidth(create);
        expect(await isOnTop(create), 'the segment can be created').toBe(true);
      });

      test('the dialog still works in the room a keyboard leaves', async ({ page }) => {
        await stubCrm(page, { language });
        const dialog = await openDialog(page, text);
        const add = dialog.getByRole('button', { name: text.addRule, exact: true });
        await add.click();
        await add.click();
        await page.setViewportSize({ width: viewport.width, height: viewport.height - 336 });
        const description = dialog.getByLabel(text.description, { exact: true });
        const create = dialog.getByRole('button', { name: text.create, exact: true });
        await dialog.getByLabel(text.name, { exact: true }).fill(MIXED);
        await page.waitForTimeout(600);
        await create.tap();
        await expect(description).toBeFocused();
        const message = dialog.getByRole('alert');
        for (const target of [description, message, create]) {
          await expect(target).toBeInViewport({ ratio: 1 });
          expect(await isOnTop(target), `${target} is not covered`).toBe(true);
        }
        await captureMobile(page, `segment-keyboard-${viewport.width}`);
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

  test(`the dialog sends what the full page sends, once (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    const sent = await recordCreates(page);

    const dialog = await openDialog(page, text);
    await dialog.getByLabel(text.name, { exact: true }).fill('نادية Nadia');
    await dialog.getByLabel(text.description, { exact: true }).fill(' Regulars\nof Beirut ');
    await dialog.getByRole('button', { name: text.addRule, exact: true }).click();
    const selects = dialog.locator('select');
    await selects.nth(1).selectOption('<');
    await selects.nth(3).selectOption('visits');
    await selects.nth(5).selectOption('5');
    await dialog.getByRole('button', { name: text.create, exact: true }).dblclick();
    await expect(dialog).toBeHidden();
    expect(sent).toEqual([
      {
        name: 'نادية Nadia',
        description: ' Regulars\nof Beirut ',
        filters: '{"rules":["totalSpent < 500","visits > 5"]}',
      },
    ]);

    await page.goto(`${CRM_URL}/segments/new`);
    const main = page.getByRole('main').last();
    await main.getByLabel(text.pageName, { exact: true }).fill('نادية Nadia');
    await main.getByLabel(text.description, { exact: true }).fill(' Regulars\nof Beirut ');
    await main.getByRole('button', { name: 'Add rule' }).click();
    await main.locator('select').nth(1).selectOption('<');
    await main.getByRole('button', { name: 'Save segment' }).click();
    await expect(page).toHaveURL(/\/crm\/segments$/);
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual(sent[0]);
  });

  test(`a missing name or description is said at the field (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    const sent = await recordCreates(page);
    const dialog = await openDialog(page, text);
    const name = dialog.getByLabel(text.name, { exact: true });
    const description = dialog.getByLabel(text.description, { exact: true });
    const create = dialog.getByRole('button', { name: text.create, exact: true });

    await expect(dialog.getByText(text.required, { exact: true })).toHaveCount(2);
    await expect(description).toHaveAttribute('aria-required', 'true');
    await expect(dialog.getByRole('alert')).toHaveCount(0);

    await create.tap();
    await expect(name).toBeFocused();
    await expect(name).toHaveAccessibleDescription(text.nameMissing);
    await expect(dialog.getByRole('alert')).toHaveText([text.nameMissing, text.descriptionMissing]);

    await name.fill('Nadia');
    await description.fill('   ');
    await create.tap();
    await expect(description).toBeFocused();
    await expect(description).toHaveAccessibleDescription(text.descriptionMissing);
    await expect(description).toHaveAttribute('aria-invalid', 'true');
    const message = dialog.getByRole('alert');
    await expect(message).toHaveText(text.descriptionMissing);
    expect(await isOnTop(message), 'the message can be read').toBe(true);
    await captureMobile(page, 'segment-missing');
    expect(sent).toEqual([]);

    await description.fill('Regulars');
    await expect(message).toHaveCount(0);
    await create.tap();
    await expect(dialog).toBeHidden();
    expect(sent).toHaveLength(1);
  });

  test(`Create says it is busy while the server thinks (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    let sent = 0;
    let answer = (): void => undefined;
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    await page.route(api('/crm/segment/v1/segments'), async (route) => {
      if (route.request().method() !== 'POST') return route.fallback();
      sent += 1;
      await held;
      return route.fulfill({ json: { segment_id: '671' } });
    });
    const dialog = await openDialog(page, text);
    await dialog.getByLabel(text.name, { exact: true }).fill('Nadia');
    await dialog.getByLabel(text.description, { exact: true }).fill('Regulars');
    await dialog.getByRole('button', { name: text.create, exact: true }).tap();
    const busy = dialog.getByRole('button', { name: text.creating, exact: true });
    await expect(busy).toHaveAttribute('aria-busy', 'true');
    await expect(busy).toBeFocused();
    await captureMobile(page, 'segment-busy');
    await busy.tap({ force: true });
    expect(sent, 'a busy button sends nothing').toBe(1);
    answer();
    await expect(dialog).toBeHidden();
    expect(sent).toBe(1);
  });

  test(`a late answer leaves the next dialog alone (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    const sent: { name: string }[] = [];
    let lists = 0;
    let answer = (): void => undefined;
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    await page.route(api('/crm/segment/v1/segments'), async (route) => {
      if (route.request().method() !== 'POST') {
        lists += 1;
        return route.fallback();
      }
      sent.push(route.request().postDataJSON());
      if (sent.length === 1) await held;
      return route.fulfill({ json: { segment_id: '671' } });
    });
    const dialog = await openDialog(page, text);
    const name = dialog.getByLabel(text.name, { exact: true });
    const description = dialog.getByLabel(text.description, { exact: true });
    await name.fill('First');
    await description.fill('Slow');
    await dialog.getByRole('button', { name: text.create, exact: true }).tap();
    await expect.poll(() => sent.length).toBe(1);
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();

    await page.getByRole('button', { name: text.newSegment, exact: true }).tap();
    await page.waitForTimeout(600);
    await name.fill('Second');
    await description.fill('Typed while waiting');
    const listsBefore = lists;
    answer();
    await expect(page.getByText(text.created, { exact: true }).first()).toBeVisible();
    await expect.poll(() => lists, 'the list is read again').toBeGreaterThan(listsBefore);
    await expect(name).toHaveValue('Second');
    await expect(description).toHaveValue('Typed while waiting');

    await dialog.getByRole('button', { name: text.create, exact: true }).tap();
    await expect(dialog).toBeHidden();
    expect(sent.map((segment) => segment.name)).toEqual(['First', 'Second']);
  });

  test(`a second dialog can create while the first waits (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    const sent: { name: string }[] = [];
    let answer = (): void => undefined;
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    await page.route(api('/crm/segment/v1/segments'), async (route) => {
      if (route.request().method() !== 'POST') return route.fallback();
      const isFirst = sent.push(route.request().postDataJSON()) === 1;
      if (isFirst) await held;
      return isFirst
        ? route.fulfill({ status: 500, json: { message: 'refused' } })
        : route.fulfill({ json: { segment_id: '671' } });
    });
    const dialog = await openDialog(page, text);
    const create = dialog.getByRole('button', { name: text.create, exact: true });
    for (const name of ['First', 'Second']) {
      if (name === 'Second') {
        await page.keyboard.press('Escape');
        await expect(dialog).toBeHidden();
        await page.getByRole('button', { name: text.newSegment, exact: true }).tap();
        await page.waitForTimeout(600);
      }
      await dialog.getByLabel(text.name, { exact: true }).fill(name);
      await dialog.getByLabel(text.description, { exact: true }).fill('Regulars');
      await create.tap();
    }
    await expect(dialog).toBeHidden();
    expect(sent.map((segment) => segment.name)).toEqual(['First', 'Second']);
    answer();
    await expect(
      page.locator('[data-sonner-toast][data-type="error"]'),
      'a late refusal is said too'
    ).toHaveCount(1);
    expect(failures.splice(0)).toHaveLength(1);
  });

  test(`a refusal is said and keeps what was typed (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    let sent = 0;
    await page.route(api('/crm/segment/v1/segments'), (route) => {
      if (route.request().method() !== 'POST') return route.fallback();
      sent += 1;
      return sent === 1
        ? route.fulfill({ status: 500, json: { message: 'refused' } })
        : route.fulfill({ json: { segment_id: '671' } });
    });
    const dialog = await openDialog(page, text);
    const description = dialog.getByLabel(text.description, { exact: true });
    await dialog.getByLabel(text.name, { exact: true }).fill('Nadia');
    await description.fill('Regulars');
    await dialog.getByRole('button', { name: text.create, exact: true }).tap();
    const message = page.getByText(text.refused, { exact: true });
    await expect(message).toBeVisible();
    await captureMobile(page, 'segment-refused');
    // An open dialog turns pointer events off outside it, and with them the look at what is on top.
    await page.addStyleTag({ content: '[data-sonner-toaster] { pointer-events: auto }' });
    await expect.poll(() => isOnTop(message), 'the message is over the dialog').toBe(true);
    expect(
      await message.evaluate(
        (element) =>
          element.closest('[aria-live]') !== null &&
          element.closest('[aria-hidden="true"]') === null
      ),
      'a screen reader is told'
    ).toBe(true);
    await expect(dialog).toBeVisible();
    await expect(description).toHaveValue('Regulars');
    expect(failures).toHaveLength(1);
    expect(failures.splice(0)[0]).toMatch(/^500 .*\/crm\/segment\/v1\/segments$/);
    await dialog.getByRole('button', { name: text.create, exact: true }).tap();
    await expect(dialog).toBeHidden();
    expect(sent, 'a second try goes out').toBe(2);
  });

  test(`a description reads in its own direction (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    const dialog = await openDialog(page, text);
    const description = dialog.getByLabel(text.description, { exact: true });
    const direction = () => description.evaluate((element) => getComputedStyle(element).direction);
    const align = () => description.evaluate((element) => getComputedStyle(element).textAlign);
    const edge = language === 'ar' ? 'right' : 'left';
    expect(await direction(), 'the placeholder').toBe(language === 'ar' ? 'rtl' : 'ltr');
    for (const [typed, expected] of [
      [LONG_LATIN, 'ltr'],
      [LONG_ARABIC, 'rtl'],
      [MIXED, 'rtl'],
    ]) {
      await description.fill(typed);
      expect(await direction(), typed).toBe(expected);
      expect(await align(), 'one edge for every language').toBe(edge);
    }
  });
}

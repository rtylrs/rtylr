import type { Locator } from '@playwright/test';
import { encodeGetProjectViewSettingsResponse } from '@voxire/voxie/flow/project/v2/types';
import arFlow from '../../src/modules/flow/locales/ar/flow.json' with { type: 'json' };
import enFlow from '../../src/modules/flow/locales/en/flow.json' with { type: 'json' };
import { test, expect, type Page } from '../fixtures';
import { expectStartVisible } from './support/bidi';
import { captureMobile, expectNoHorizontalOverflow, expectTapTarget } from './support/checks';
import { FLOW_PROJECT_ID, FLOW_URL, flowTask, stubFlowWorkspace } from './support/flow';
import { MOBILE_LANGUAGES } from './support/session';
import { boxOf, dragSideways, isOnTop, shownOpacity } from './support/touch';

const copy = { en: enFlow, ar: arFlow };
const LIST = `${FLOW_URL}/p/${FLOW_PROJECT_ID}/list`;
const TITLES = [
  // Cut after 21 of its 26 letters when a title had one line of 160px.
  'Book the health inspection',
  'تدريب فريق الافتتاح على نقطة البيع',
  'Order the espresso machine and both grinders from the supplier in Milan before the fit-out',
  'طلب ماكينة الإسبريسو والمطحنتين من المورّد في ميلانو وتأكيد موعد التسليم مع المالك قبل التجهيز',
  'Supercalifragilisticexpialidocious_menu_photography',
];
const WHOLE = TITLES.slice(0, 2);

const titleOf = (page: Page, title: string): Locator =>
  page.locator('[role="gridcell"][data-column="title"] button').filter({ hasText: title });
const rowOf = (title: Locator): Locator => title.locator('xpath=ancestor::*[@role="row"][1]');
const scrollerOf = (page: Page): Locator => page.getByRole('treegrid').locator('..');

/** The letters of a title that are drawn whole, and those a line cuts across. */
const lettersOf = (title: Locator) =>
  title.evaluate((element) => {
    const text = element.firstChild;
    if (!text?.textContent) throw new Error('The title is empty');
    const own = element.getBoundingClientRect();
    const found = { seen: 0, cut: [] as string[] };
    for (let at = 0; at < text.textContent.length; at += 1) {
      const range = document.createRange();
      range.setStart(text, at);
      range.setEnd(text, at + 1);
      const letter = range.getBoundingClientRect();
      const inside = letter.top >= own.top - 1 && letter.bottom <= own.bottom + 1;
      if (inside && letter.left >= own.left - 1 && letter.right <= own.right + 1) found.seen += 1;
      else if (!inside && letter.top < own.bottom - 1 && letter.bottom > own.top + 1) {
        found.cut.push(text.textContent[at]);
      }
    }
    return found;
  });

const tasks = (count = TITLES.length) =>
  Array.from({ length: count }, (_, index) =>
    flowTask({
      id: String(101 + index),
      title: TITLES[index % TITLES.length],
      assigneeId: '2',
      assigneeName: 'Layla Haddad',
      assigneeInitials: 'LH',
      dueDate: '2026-03-16',
    })
  );

for (const language of MOBILE_LANGUAGES) {
  test(`List titles are readable and the row fits at 440px (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    await stubFlowWorkspace(page, context, { language, tasks: tasks() });
    await page.goto(LIST);
    await expect(titleOf(page, TITLES[0])).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    await expect.poll(() => shownOpacity(titleOf(page, TITLES[0]))).toBe(1);
    await captureMobile(page, 'flow-list-440');

    await expectNoHorizontalOverflow(page, scrollerOf(page));
    for (const title of TITLES) {
      const cell = titleOf(page, title);
      await expectStartVisible(cell);
      const { seen, cut } = await lettersOf(cell);
      expect(cut, `letters of "${title}" cut across`).toEqual([]);
      if (WHOLE.includes(title)) expect(seen, `"${title}" is shown whole`).toBe(title.length);
      expect((await boxOf(rowOf(cell))).height, `the row of "${title}"`).toBeLessThanOrEqual(65);
      const more = rowOf(cell).getByRole('button', {
        name: copy[language].projectList.moreOptions,
        exact: true,
      });
      expect(await shownOpacity(more), 'the row menu is drawn without hover').toBe(1);
      await expectTapTarget(more);
      expect(await isOnTop(more), 'a tap on the row menu lands on it').toBe(true);
      expect(await isOnTop(cell), 'a tap on the title lands on it').toBe(true);
    }
  });

  test(`The List slides inside its own area at 390px (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await stubFlowWorkspace(page, context, { language, tasks: tasks() });
    await page.goto(LIST);
    const title = titleOf(page, TITLES[0]);
    await expect(title).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    await expect.poll(() => shownOpacity(title)).toBe(1);
    await captureMobile(page, 'flow-list-390');
    await expectNoHorizontalOverflow(page);

    const scroller = scrollerOf(page);
    await expect(scroller).toHaveCSS('overflow-x', 'auto');
    const more = rowOf(title).getByRole('button', {
      name: copy[language].projectList.moreOptions,
      exact: true,
    });
    // A shadow marks the edge that still hides something. What covers it at the
    // other edge has to be the colour the List is drawn on.
    const cue = await scroller.evaluate((box) => {
      let behind = box.parentElement;
      while (behind && getComputedStyle(behind).backgroundColor === 'rgba(0, 0, 0, 0)') {
        behind = behind.parentElement;
      }
      return {
        shadow: getComputedStyle(box).backgroundImage,
        page: behind ? getComputedStyle(behind).backgroundColor : '',
      };
    });
    expect(cue.shadow).toContain(`linear-gradient(to right, ${cue.page} 40%`);
    const whole = { ratio: 1 };
    await expect(more).not.toBeInViewport(whole);
    const towardsEnd = language === 'ar' ? 200 : -200;
    await dragSideways(page, scroller, towardsEnd);
    await expect(more).toBeInViewport(whole);
    expect(await isOnTop(more)).toBe(true);
    await captureMobile(page, 'flow-list-390-slid');
    expect(await dragSideways(page, scroller, -towardsEnd)).toBe(0);

    // The arrows move by cell, and End goes to the row menu.
    await rowOf(title).getByRole('gridcell').first().focus();
    await page.keyboard.press('End');
    await expect(more).toBeInViewport(whole);
    await page.keyboard.press('Home');
    await expect.poll(() => scroller.evaluate((box) => box.scrollLeft)).toBe(0);
    // The header stays over the columns it names.
    const [header, cell] = [
      page.locator('[role="columnheader"][data-column="title"]'),
      page.locator('[role="gridcell"][data-column="title"]').first(),
    ];
    expect((await boxOf(header)).x).toBeCloseTo((await boxOf(cell)).x, 0);
    expect((await boxOf(header)).width).toBeCloseTo((await boxOf(cell)).width, 0);
  });
}

test('A hundred List rows do not run into each other', async ({ page, context }) => {
  await stubFlowWorkspace(page, context, { language: 'en', tasks: tasks(100) });
  await page.goto(LIST);
  const rows = page.locator('[data-index]');
  await expect(rows.first()).toBeVisible();
  await scrollerOf(page).evaluate((box) => {
    box.scrollTop = 2000;
  });
  await expect
    .poll(async () => Number(await rows.first().getAttribute('data-index')))
    .toBeGreaterThan(5);
  // One read: the List swaps its rows while it settles.
  const boxes = await page.getByRole('treegrid').evaluate((grid) =>
    [...grid.querySelectorAll('[data-index]')].map((element) => {
      const { top, bottom } = element.getBoundingClientRect();
      return { top, bottom };
    })
  );
  expect(boxes.length).toBeGreaterThan(10);
  for (const [index, box] of boxes.entries()) {
    expect(box.bottom - box.top).toBeLessThanOrEqual(65);
    if (index > 0) expect(box.top).toBeCloseTo(boxes[index - 1].bottom, 0);
  }
});

test('Saved List columns win over the phone width, and opening it saves nothing', async ({
  page,
  context,
}) => {
  await stubFlowWorkspace(page, context, { language: 'en', tasks: tasks() });
  const saved = {
    columns: ['title', 'status', 'dueDate'],
    widths: { title: 230, status: 110 },
    sort: null,
  };
  await page.route(/\/view-settings\/list-columns$/, (route) =>
    route.fulfill({
      json: encodeGetProjectViewSettingsResponse({ settings: JSON.stringify(saved) }),
    })
  );
  const writes: string[] = [];
  page.on('request', (request) => {
    if (request.url().includes('/view-settings/') && request.method() !== 'GET') {
      writes.push(`${request.method()} ${request.url()}`);
    }
  });
  await page.goto(LIST);
  const cells = page.locator('[data-grid-row]').filter({ hasText: TITLES[0] }).first();
  await expect(cells.locator('[data-column="title"]')).toHaveCSS('min-width', '230px');
  await expect(page.locator('[role="columnheader"][data-column]')).toHaveCount(3);
  expect((await boxOf(page.locator('[role="columnheader"][data-column="status"]'))).width).toBe(
    110
  );
  await page.waitForLoadState('networkidle');
  expect(writes).toEqual([]);
});

test('The List row menu opens without opening the task, and Delete asks first', async ({
  page,
  context,
}) => {
  await stubFlowWorkspace(page, context, { language: 'en', tasks: tasks() });
  const deletes: string[] = [];
  page.on('request', (request) => {
    if (request.method() === 'DELETE') deletes.push(request.url());
  });
  await page.goto(LIST);
  const title = titleOf(page, TITLES[0]);
  await rowOf(title)
    .getByRole('button', { name: enFlow.projectList.moreOptions, exact: true })
    .tap();
  const menu = page.getByRole('menu', { name: enFlow.taskMenu.label });
  await expect(menu).toBeVisible();
  await expect(page.locator('.flow-task-detail')).toHaveCount(0);
  await menu.getByRole('menuitem', { name: 'Delete', exact: true }).tap();
  const question = page.getByRole('dialog', { name: enFlow.taskMenu.deleteTitle });
  await expect(question).toContainText(TITLES[0]);
  await question.getByRole('button', { name: 'Cancel', exact: true }).tap();
  await expect(question).toHaveCount(0);
  expect(deletes).toEqual([]);
});

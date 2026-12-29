import type { Locator } from '@playwright/test';
import arFlow from '../../src/modules/flow/locales/ar/flow.json' with { type: 'json' };
import enFlow from '../../src/modules/flow/locales/en/flow.json' with { type: 'json' };
import { test, expect, type Page } from '../fixtures';
import { expectStartVisible } from './support/bidi';
import { captureMobile, expectNoHorizontalOverflow } from './support/checks';
import {
  FLOW_MILESTONE_ID,
  FLOW_PROJECT_ID,
  FLOW_URL,
  flowDay,
  flowTask,
  stubFlowWorkspace,
} from './support/flow';
import { MOBILE_LANGUAGES } from './support/session';
import { boxOf, dragSideways, isOnTop } from './support/touch';

const copy = { en: enFlow, ar: arFlow };
const DAY = 36;
// The window opens three days before today (Wednesday the 11th).
const TODAY_COLUMN = 3;
const TASKS = [
  { id: '101', title: 'Sign the lease addendum before the landlord travels', start: -1, due: 2 },
  { id: '102', title: 'تدريب فريق الافتتاح على نقطة البيع قبل الافتتاح', start: 3, due: 4 },
  { id: '103', title: 'Photograph the new menu', start: 6, due: 6 },
  { id: '104', title: 'Open the doors to friends and family', start: 14, due: 17 },
].map(({ id, title, start, due }) =>
  flowTask({
    id,
    title,
    startDate: flowDay(start),
    dueDate: flowDay(due),
    milestoneId: id === '101' ? FLOW_MILESTONE_ID : undefined,
    dependencies: id === '102' ? ['101'] : undefined,
  })
);
const TITLES = TASKS.map((task) => task.title ?? '');

const main = (page: Page): Locator => page.locator('main').last();
/** The task's name in the sticky column: the first of its two buttons. */
const nameOf = (page: Page, title: string): Locator =>
  main(page).locator('button.sticky').filter({ hasText: title });
/** Its bar: named with the title and the dates. */
const barOf = (page: Page, title: string): Locator =>
  main(page).locator(`button[aria-label^="${title}"]`);
const scrollerOf = (page: Page): Locator =>
  nameOf(page, TITLES[0]).locator('xpath=ancestor::div[contains(@class, "overflow-auto")][1]');

/** Everything the drawing depends on, in one read. */
const drawingOf = (page: Page) =>
  scrollerOf(page).evaluate((scroller) => {
    const rect = (element: Element | null | undefined) => {
      if (!element) throw new Error('A part of the Timeline is missing');
      const { left, right, top, bottom, width, height } = element.getBoundingClientRect();
      return { left, right, top, bottom, width, height };
    };
    const heading = scroller.querySelector('.left-0.z-10');
    const line = scroller.querySelector('svg line');
    const svg = rect(line?.closest('svg'));
    const arrow = scroller.querySelector('svg > path');
    if (!(arrow instanceof SVGPathElement)) throw new Error('The arrow is missing');
    const [from, to] = [arrow.getPointAtLength(0), arrow.getPointAtLength(arrow.getTotalLength())];
    return {
      area: rect(scroller),
      label: rect(heading),
      days: [...(heading?.nextElementSibling?.children ?? [])]
        .filter((part) => part.getAttribute('role') !== 'img')
        .map(rect),
      today: svg.left + Number(line?.getAttribute('x1')),
      arrow: {
        from: { x: svg.left + from.x, y: svg.top + from.y },
        to: { x: svg.left + to.x, y: svg.top + to.y },
      },
      names: [...scroller.querySelectorAll('button.sticky')].map(rect),
      bars: [...scroller.querySelectorAll('button[aria-label]')].map(rect),
    };
  });

/** Bars, today line and arrow sit under the days they stand for. */
async function expectInStep(page: Page) {
  const { days, today, arrow, bars, names, label } = await drawingOf(page);
  expect(today, 'the today line').toBeCloseTo(days[TODAY_COLUMN].left + DAY / 2, 0);
  for (const [index, [start, due]] of [
    [-1, 2],
    [3, 4],
    [6, 6],
    [14, 17],
  ].entries()) {
    const [bar, name] = [bars[index], names[index]];
    expect(bar.left, `bar ${index} starts on its day`).toBeCloseTo(
      days[TODAY_COLUMN + start].left + 2,
      0
    );
    expect(bar.right, `bar ${index} ends on its day`).toBeCloseTo(
      days[TODAY_COLUMN + due].right - 2,
      0
    );
    expect((bar.top + bar.bottom) / 2, `bar ${index} is level with its name`).toBeCloseTo(
      (name.top + name.bottom) / 2,
      0
    );
    expect(name.left, `name ${index} is in the column`).toBeCloseTo(label.left, 0);
    if (index > 0) {
      expect(name.top, `name ${index} clears the one above`).toBeGreaterThanOrEqual(
        names[index - 1].bottom - 0.5
      );
      expect(bar.top, `bar ${index} clears the one above`).toBeGreaterThanOrEqual(
        bars[index - 1].bottom - 0.5
      );
    }
  }
  expect(arrow.from.x).toBeCloseTo(bars[0].right, 0);
  expect(Math.abs(arrow.from.y - (names[0].top + names[0].bottom) / 2)).toBeLessThanOrEqual(1);
  expect(arrow.to.x).toBeCloseTo(bars[1].left, 0);
  expect(Math.abs(arrow.to.y - (names[1].top + names[1].bottom) / 2)).toBeLessThanOrEqual(1);
}

for (const language of MOBILE_LANGUAGES) {
  for (const width of [440, 390]) {
    test(`The Timeline shows this week at ${width}px (${language}) @screenshots`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width, height: 956 });
      await stubFlowWorkspace(page, context, { language, tasks: TASKS });
      await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}/timeline`);
      await expect(barOf(page, TITLES[0])).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      await captureMobile(page, `flow-timeline-${width}`);

      const { area, label, days } = await drawingOf(page);
      expect(label.width, 'the names column').toBeLessThanOrEqual(130);
      const shown = days.filter((day) => day.left >= label.right - 0.5 && day.right <= area.right);
      expect(shown.length, 'whole day columns beside the names').toBeGreaterThanOrEqual(6);
      const bar = await boxOf(barOf(page, TITLES[0]));
      expect(bar.x, 'the bar due this week starts beside the names').toBeGreaterThanOrEqual(
        label.right
      );
      expect(bar.x + bar.width, 'and ends on the screen').toBeLessThanOrEqual(area.right);
      await expectInStep(page);
      await expectNoHorizontalOverflow(page);
      for (const title of TITLES) {
        await expectStartVisible(nameOf(page, title).locator('span[dir="auto"]'));
        expect(await isOnTop(nameOf(page, title)), `a tap on "${title}" lands on it`).toBe(true);
      }
      expect(await isOnTop(barOf(page, TITLES[0]))).toBe(true);
    });
  }

  test(`The Timeline slides by finger and keyboard beside its names (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    await stubFlowWorkspace(page, context, { language, tasks: TASKS });
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}/timeline`);
    const last = barOf(page, TITLES[3]);
    await expect(last).toBeAttached();
    const scroller = scrollerOf(page);
    expect(await scroller.evaluate((box) => box.scrollLeft)).toBe(0);
    await expect(last).not.toBeInViewport();

    expect(await dragSideways(page, scroller, -220)).toBeGreaterThan(100);
    const { area, label } = await drawingOf(page);
    expect(label.left, 'the names stay').toBeCloseTo(area.left, 0);
    await expectInStep(page);
    for (const title of TITLES) expect(await isOnTop(nameOf(page, title))).toBe(true);
    await captureMobile(page, 'flow-timeline-slid');

    // Tab reaches every bar, and none stops under the names.
    await nameOf(page, TITLES[3]).focus();
    await page.keyboard.press('Tab');
    await expect(last).toBeFocused();
    await expect(last).toBeInViewport({ ratio: 1 });
    await page.keyboard.press('Shift+Tab');
    await page.keyboard.press('Shift+Tab');
    await page.keyboard.press('Shift+Tab');
    await page.keyboard.press('Shift+Tab');
    const second = barOf(page, TITLES[1]);
    await expect(second).toBeFocused();
    expect((await boxOf(second)).x).toBeGreaterThanOrEqual(label.right - 0.5);
    await expectNoHorizontalOverflow(page);
  });

  test(`Timeline groups keep their name and count beside the grid (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const text = copy[language].projectTimeline;
    await stubFlowWorkspace(page, context, { language, tasks: TASKS });
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}/timeline`);
    await expect(barOf(page, TITLES[0])).toBeVisible();
    await page.getByRole('button', { name: new RegExp(`^${text.groupBy}`) }).tap();
    await page.getByRole('menuitem', { name: text.group.milestone, exact: true }).tap();
    const group = main(page)
      .locator('div.sticky')
      .filter({ hasText: text.noMilestone })
      .filter({ hasText: '3' });
    await expect(group).toBeVisible();
    await dragSideways(page, scrollerOf(page), -220);
    const { label, area } = await drawingOf(page);
    const box = await boxOf(group);
    expect(box.x).toBeCloseTo(area.left, 0);
    expect(box.width).toBeCloseTo(label.width, 0);
    await expectStartVisible(group.locator('span').first());
    await expect(group.locator('span').last()).toBeInViewport({ ratio: 1 });
    await captureMobile(page, 'flow-timeline-groups');
  });
}

test('A tap on a Timeline name or bar opens that task', async ({ page, context }) => {
  await stubFlowWorkspace(page, context, { language: 'en', tasks: TASKS });
  for (const target of [nameOf, barOf]) {
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}/timeline`);
    await target(page, TITLES[1]).tap();
    await expect(page.locator('.flow-task-detail')).toBeVisible();
    await expect(page).toHaveURL(/102/);
  }
});

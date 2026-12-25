import type { Locator, Page } from '@playwright/test';
import { test, expect } from '../fixtures';
import { charBox, expectStartVisible } from './support/bidi';
import { captureMobile, expectNoHorizontalOverflow } from './support/checks';
import {
  FLOW_DETAIL_TASK_ID,
  FLOW_URL,
  flowTask,
  flowTaskDetail,
  stubFlowWorkspace,
} from './support/flow';
import { scrollerOf } from './support/scroller';
import { MOBILE_LANGUAGES } from './support/session';
import { ROW_EPIC, ROW_TITLES, TASK_ROW_SCREENS, taskRowWorkspace } from './support/task-rows';

const labels = {
  en: { select: 'Select task', deselect: 'Deselect task', waiting: 'Waiting on Omar Khoury' },
  ar: { select: 'تحديد المهمة', deselect: 'إلغاء تحديد المهمة', waiting: 'بانتظار Omar Khoury' },
};

const rowOf = (page: Page, title: string): Locator =>
  page
    .locator('main')
    .getByRole('button', { name: title })
    .filter({ has: page.locator('p') });

const boxOf = async (locator: Locator) => {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`No box for ${locator}`);
  return box;
};

/** Parts of a row drawn over each other, or outside the row. */
const misplacedParts = (row: Locator): Promise<string[]> =>
  row.evaluate((element) => {
    const frame = element.getBoundingClientRect();
    const parts = [...element.querySelectorAll('*')]
      .filter((part) => part.tagName === 'svg' || (!part.children.length && !part.closest('svg')))
      .map((part) => ({
        name: part.textContent?.trim() || part.tagName,
        box: part.getBoundingClientRect(),
      }))
      .filter(({ box }) => box.width > 0 && box.height > 0);
    const found = parts
      .filter(({ box }) => box.left < frame.left - 1 || box.right > frame.right + 1)
      .map(({ name }) => `${name} sticks out of the row`);
    parts.forEach((a, index) => {
      for (const b of parts.slice(index + 1)) {
        const across = Math.min(a.box.right, b.box.right) - Math.max(a.box.left, b.box.left);
        const down = Math.min(a.box.bottom, b.box.bottom) - Math.max(a.box.top, b.box.top);
        if (across > 1 && down > 1) found.push(`${a.name} overlaps ${b.name}`);
      }
    });
    return found;
  });

/** Boxes between the row and `<main>` whose content is wider than they are. */
const wideBoxesAround = (row: Locator): Promise<string[]> =>
  row.evaluate((element) => {
    const found: string[] = [];
    for (let box = element.parentElement; box && box.tagName !== 'MAIN'; box = box.parentElement) {
      if (box.scrollWidth > box.clientWidth + 1) {
        found.push(`${box.className} is ${box.scrollWidth}px wide inside ${box.clientWidth}px`);
      }
    }
    return found;
  });

/** The span of points around the centre of a control that reach it, one pixel apart. */
const tapArea = (control: Locator) =>
  control.evaluate((element) => {
    const box = element.getBoundingClientRect();
    const x = Math.round(box.left + box.width / 2);
    const y = Math.round(box.top + box.height / 2);
    const reach = (across: number, down: number) => {
      let steps = 0;
      while (
        document
          .elementFromPoint(x + across * (steps + 1), y + down * (steps + 1))
          ?.closest('button') === element
      ) {
        steps += 1;
      }
      return steps;
    };
    return {
      x,
      y,
      left: x - reach(-1, 0),
      right: x + reach(1, 0),
      top: y - reach(0, -1),
      bottom: y + reach(0, 1),
    };
  });

for (const language of MOBILE_LANGUAGES) {
  for (const screen of TASK_ROW_SCREENS) {
    test(`Task rows on ${screen.name} show readable titles (${language}) @screenshots`, async ({
      page,
      context,
    }) => {
      await stubFlowWorkspace(page, context, taskRowWorkspace(language));
      await page.goto(`${FLOW_URL}${screen.path}`);
      const rows = Object.values(ROW_TITLES).map((title) => ({ title, row: rowOf(page, title) }));
      // My tasks fades its sections in.
      await expect
        .poll(() =>
          rows[0].row.evaluate((element) => {
            let shown = 1;
            for (let box: Element | null = element; box; box = box.parentElement) {
              shown *= Number(getComputedStyle(box).opacity);
            }
            return shown;
          })
        )
        .toBe(1);
      await captureMobile(page, `task-row-${screen.name}`);

      for (const viewport of [
        { width: 440, height: 956 },
        { width: 390, height: 844 },
      ]) {
        await page.setViewportSize(viewport);
        const drawn: { top: number; bottom: number }[] = [];
        for (const { title, row } of rows) {
          await row.scrollIntoViewIfNeeded();
          const cell = row.locator('p').first();
          const at = `"${title}" at ${viewport.width}px`;
          expect.soft((await boxOf(cell)).width, `${at} has room`).toBeGreaterThanOrEqual(200);
          await expect.soft(expectStartVisible(cell), at).resolves.toBeUndefined();
          expect.soft(await misplacedParts(row), at).toEqual([]);
        }
        const epic = rowOf(page, ROW_TITLES.shortArabic).getByText(ROW_EPIC, { exact: true });
        await epic.scrollIntoViewIfNeeded();
        await expect
          .soft(expectStartVisible(epic), `the epic at ${viewport.width}px`)
          .resolves.toBeUndefined();
        for (const { row } of rows) {
          const box = await boxOf(row);
          drawn.push({ top: box.y, bottom: box.y + box.height });
        }
        drawn.sort((a, b) => a.top - b.top);
        drawn.slice(1).forEach((box, index) => {
          expect
            .soft(box.top, 'rows do not overlap')
            .toBeGreaterThanOrEqual(drawn[index].bottom - 1);
        });
        expect.soft(await wideBoxesAround(rows[0].row), 'no sideways scroll').toEqual([]);
        await expectNoHorizontalOverflow(page);
      }

      // A short title in either script sits beside its status icon.
      for (const title of [ROW_TITLES.shortEnglish, ROW_TITLES.shortArabic]) {
        const cell = rowOf(page, title).locator('p').first();
        const [first, last, box] = [
          await charBox(cell, 0),
          await charBox(cell, -1),
          await boxOf(cell),
        ];
        const gap =
          language === 'ar'
            ? box.x + box.width - Math.max(first.right, last.right)
            : Math.min(first.left, last.left) - box.x;
        expect.soft(gap, `"${title}" starts at the page's start edge`).toBeLessThanOrEqual(2);
      }
      await expect
        .soft(rowOf(page, ROW_TITLES.shortArabic).getByText(labels[language].waiting))
        .toBeVisible();
    });
  }

  test(`A tap on the leading edge of a row opens the task (${language})`, async ({
    page,
    context,
  }) => {
    await stubFlowWorkspace(page, context, taskRowWorkspace(language));
    await page.goto(`${FLOW_URL}/team-tasks`);
    const row = rowOf(page, ROW_TITLES.longEnglish);
    const box = await boxOf(row);
    await row.tap({ position: { x: language === 'ar' ? box.width - 24 : 24, y: 20 } });

    const drawer = page.getByRole('dialog');
    await expect(drawer).toBeVisible();
    // The drawer goes on to show the task, not only its loading line.
    const comment = flowTaskDetail(language).comments?.[0].content ?? '';
    await expect(drawer.getByText(comment, { exact: true })).toBeVisible();
    expect(decodeURIComponent(page.url())).toContain(`openTask="${FLOW_DETAIL_TASK_ID}"`);
  });

  test(`A selected row keeps its checkbox on a phone (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    await stubFlowWorkspace(page, context, taskRowWorkspace(language));
    await page.goto(`${FLOW_URL}/team-tasks`);
    const row = rowOf(page, ROW_TITLES.longEnglish);
    await expect(row).toBeVisible();
    await expect
      .soft(row.getByRole('button', { name: labels[language].select, exact: true }))
      .toBeHidden();
    await row.click({ modifiers: ['ControlOrMeta'] });

    const box = row.getByRole('button', { name: labels[language].deselect, exact: true });
    await expect(box).toBeVisible();
    await expect(box).toHaveCSS('opacity', '1');
    expect(await box.boundingBox(), 'a square box').toMatchObject({ width: 16, height: 16 });
    expect(await misplacedParts(row)).toEqual([]);
    await captureMobile(page, 'task-row-selected');
    await box.tap();
    await expect(box).toBeHidden();
  });

  test(`A selected checkbox takes a 44px tap and nothing meant for its neighbours (${language})`, async ({
    page,
    context,
  }) => {
    await stubFlowWorkspace(page, context, taskRowWorkspace(language));
    await page.goto(`${FLOW_URL}/triage`);
    const rows = page
      .locator('main')
      .getByRole('button')
      .filter({ has: page.locator('p') });
    await expect(rows).toHaveCount(Object.keys(ROW_TITLES).length);
    const row = rows.nth(1);
    const title = row.locator('p').first();
    const box = row.getByRole('button', { name: labels[language].deselect, exact: true });
    await title.click({ modifiers: ['ControlOrMeta'] });
    await expect(box).toBeVisible();

    const area = await tapArea(box);
    expect.soft(area.right - area.left + 1, 'tap width').toBeGreaterThanOrEqual(44);
    expect.soft(area.bottom - area.top + 1, 'tap height').toBeGreaterThanOrEqual(44);

    const [above, own, cell] = [await boxOf(rows.first()), await boxOf(row), await boxOf(title)];
    expect(Math.abs(above.y + above.height - own.y), 'the rows touch').toBeLessThanOrEqual(1);
    expect.soft(area.top, 'clear of the row above').toBeGreaterThanOrEqual(Math.floor(own.y));
    expect
      .soft(area.bottom, 'clear of the row below')
      .toBeLessThanOrEqual(Math.ceil(own.y + own.height));
    if (language === 'ar') {
      expect.soft(area.left, 'clear of the title').toBeGreaterThanOrEqual(cell.x + cell.width);
    } else {
      expect.soft(area.right, 'clear of the title').toBeLessThanOrEqual(cell.x);
    }

    for (const [x, y] of [
      [area.x - 21, area.y],
      [area.x + 21, area.y],
      [area.x, area.top + 1],
      [area.x, area.bottom - 1],
    ]) {
      await page.touchscreen.tap(x, y);
      await expect(box, `a tap at ${x}, ${y} clears the row`).toBeHidden();
      await title.click({ modifiers: ['ControlOrMeta'] });
      await expect(box).toBeVisible();
    }

    await page.touchscreen.tap(area.x, above.y + above.height - 2);
    await expect(page.getByRole('dialog')).toBeVisible();
    // Behind the open drawer the page has no roles to query.
    await expect(
      page.locator(`main button[aria-label="${labels[language].deselect}"]`),
      'the row above opens, this one stays selected'
    ).toHaveCount(1);
  });
}

test('A long, windowed list keeps its rows apart on a phone', async ({ page, context }) => {
  const workspace = taskRowWorkspace('en');
  const [first] = workspace.tasks ?? [];
  await stubFlowWorkspace(page, context, {
    ...workspace,
    tasks: Array.from({ length: 120 }, (_, index) =>
      flowTask({
        ...first,
        id: String(201 + index),
        identifier: `OPS-${201 + index}`,
        labels: index % 2 ? ['1', '2', '3'] : [],
      })
    ),
  });
  await page.goto(`${FLOW_URL}/triage`);
  const rows = page.locator('main [data-index]');
  await expect(rows.first()).toBeVisible();
  await scrollerOf(rows.first()).evaluate((box) => {
    box.scrollTop = 3000;
  });
  await expect(page.locator('main [data-index="0"]')).toHaveCount(0);

  // Rows are measured and replaced as the list settles, so read them all at once until it has.
  await expect
    .poll(() =>
      page.evaluate(() => {
        const boxes = [...document.querySelectorAll('main [data-index]')].map((row) =>
          row.getBoundingClientRect()
        );
        const twoLines = boxes.every((box) => box.height > 50);
        const apart = boxes.slice(1).every((box, i) => Math.abs(box.top - boxes[i].bottom) <= 1);
        return { several: boxes.length > 5, twoLines, apart };
      })
    )
    .toEqual({ several: true, twoLines: true, apart: true });
});

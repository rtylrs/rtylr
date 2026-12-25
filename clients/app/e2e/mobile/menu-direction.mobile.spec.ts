import { encodeListMyBusinessesResponse } from '@voxire/voxie/hub/business/v1/types';
import type { Locator } from '@playwright/test';
import arBusinesses from '../../src/locales/ar/businesses.json' with { type: 'json' };
import arCommon from '../../src/locales/ar/common.json' with { type: 'json' };
import enBusinesses from '../../src/locales/en/businesses.json' with { type: 'json' };
import enCommon from '../../src/locales/en/common.json' with { type: 'json' };
import arFlow from '../../src/modules/flow/locales/ar/flow.json' with { type: 'json' };
import enFlow from '../../src/modules/flow/locales/en/flow.json' with { type: 'json' };
import { test, expect, type Page } from '../fixtures';
import { charBox, expectStartVisible } from './support/bidi';
import { captureMobile, expectFitsViewport } from './support/checks';
import {
  FLOW_DETAIL_TASK_ID,
  FLOW_PROJECT_ID,
  FLOW_URL,
  flowTasks,
  stubFlowWorkspace,
} from './support/flow';
import {
  MOBILE_LANGUAGES,
  PORTAL_URL,
  stubMobileSession,
  type MobileLanguage,
} from './support/session';

const copy = {
  en: { dir: 'ltr', businesses: enBusinesses, common: enCommon, flow: enFlow },
  ar: { dir: 'rtl', businesses: arBusinesses, common: arCommon, flow: arFlow },
};

interface Edges {
  left: number;
  right: number;
}

async function edges(locator: Locator): Promise<Edges> {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`No box to measure for ${locator}`);
  return { left: box.x, right: box.x + box.width };
}

/** The drawn letters only: a row's box also holds its icon and empty space. */
async function textEdges(locator: Locator): Promise<Edges> {
  return locator.evaluate((element) => {
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    const range = document.createRange();
    let left = Infinity;
    let right = -Infinity;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      range.selectNodeContents(node);
      const box = range.getBoundingClientRect();
      if (box.width === 0) continue;
      left = Math.min(left, box.left);
      right = Math.max(right, box.right);
    }
    if (left > right) throw new Error('No text to measure');
    return { left, right };
  });
}

/** How far the text starts from the edge of the menu a reader begins at. */
async function gapFromStart(
  language: MobileLanguage,
  menu: Locator,
  text: Locator
): Promise<number> {
  const [frame, letters] = [await edges(menu), await textEdges(text)];
  return language === 'ar' ? frame.right - letters.right : letters.left - frame.left;
}

/** Passes when `first` is drawn before `second` in reading order. */
async function expectInReadingOrder(
  language: MobileLanguage,
  first: Edges,
  second: Edges,
  message: string
): Promise<void> {
  if (language === 'ar') expect(first.left, message).toBeGreaterThanOrEqual(second.right - 1);
  else expect(first.right, message).toBeLessThanOrEqual(second.left + 1);
}

/** An icon, then its label, starting at the menu's reading edge. */
async function expectItemStartsAtReadingEdge(
  language: MobileLanguage,
  menu: Locator,
  item: Locator
): Promise<void> {
  await expectInReadingOrder(
    language,
    await edges(item.locator('svg').first()),
    await textEdges(item),
    'the icon comes before the label'
  );
  // Menu padding, item padding, a 13px icon and its gap come to 38px.
  expect(await gapFromStart(language, menu, item), 'the label starts the row').toBeLessThan(48);
}

/** `align="end"`: the menu hangs from the trigger's far edge and grows back over the row. */
async function expectHangsFromTriggerEnd(
  language: MobileLanguage,
  menu: Locator,
  trigger: Edges
): Promise<void> {
  const frame = await edges(menu);
  const [menuEdge, triggerEdge] =
    language === 'ar' ? [frame.left, trigger.left] : [frame.right, trigger.right];
  expect(Math.abs(menuEdge - triggerEdge), 'the menu lines up with its trigger').toBeLessThan(2);
}

/** The open menu once its entrance has finished: it scales in, which moves its edges. */
async function openedMenu(page: Page): Promise<Locator> {
  const menu = page.getByRole('menu');
  await expect(menu).toBeVisible();
  await menu.evaluate((element) =>
    Promise.all(element.getAnimations().map((animation) => animation.finished))
  );
  return menu;
}

// Typed in Latin letters and longer than a phone menu can show on one line.
const LONG_BUSINESS = 'Harbour Bakery and Coffee Roasters of the Central District';
const LONG_TASK =
  'Order the espresso machine and both grinders from the supplier before the kitchen is fitted';
const LONG_ARABIC_TASK =
  'طلب ماكينة الإسبريسو والمطحنتين من المورّد وتأكيد موعد التسليم مع المالك قبل بدء تجهيز المطبخ الجديد';
const SHORT_ARABIC_TASK = 'حجز موعد التفتيش';
const PARENT_TITLES = [LONG_TASK, LONG_ARABIC_TASK, SHORT_ARABIC_TASK];

/** Fails when the first letter of `title` in a menu row is drawn outside the menu. */
async function expectTitleStartsInside(frame: Locator, row: Locator, title: string): Promise<void> {
  const at = ((await row.textContent()) ?? '').indexOf(title);
  expect(at, `"${title}" is in the row`).toBeGreaterThanOrEqual(0);
  const [inside, letter] = [await edges(frame), await charBox(row, at)];
  const message = `the first letter "${letter.char}" of "${title}" is inside its frame`;
  expect(letter.left, message).toBeGreaterThanOrEqual(inside.left);
  expect(letter.right, message).toBeLessThanOrEqual(inside.right);
}

for (const language of MOBILE_LANGUAGES) {
  const text = copy[language];

  test(`The business switcher reads in the page direction (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    await stubMobileSession(page, context, { language });
    await page.route('**/hub/business/v1/businesses/mine', (route) =>
      route.fulfill({
        json: encodeListMyBusinessesResponse({
          businesses: [
            { id: '1', name: 'Northwind', isOwned: true, isActive: true, parentId: '0' },
            { id: '2', name: LONG_BUSINESS, isOwned: true, isActive: true, parentId: '0' },
          ],
        }),
      })
    );
    await page.goto(PORTAL_URL);
    await expect(page.locator('html')).toHaveAttribute('dir', text.dir);

    await page.getByRole('button', { name: text.common.toggleNavigation }).click();
    await page.locator('.portal-menu-panel').getByRole('button', { name: 'Northwind' }).click();

    const menu = await openedMenu(page);
    await expectFitsViewport(menu);

    // The heading has no icon: 15px of padding and border from the menu's edge.
    const heading = menu.getByText(text.businesses.myBusinesses, { exact: true });
    expect(await gapFromStart(language, menu, heading), 'the heading starts the menu').toBeLessThan(
      20
    );

    // The current business: its logo, its name, then the tick at the far end.
    const current = menu.getByRole('menuitem', { name: 'Northwind' });
    const name = await textEdges(current.getByText('Northwind', { exact: true }));
    const logo = await edges(current.locator('.portal-business-logo'));
    const tick = await edges(current.locator('svg.lucide-check'));
    await expectInReadingOrder(language, logo, name, 'the logo comes before the name');
    await expectInReadingOrder(language, name, tick, 'the tick comes after the name');
    const menuFrame = await edges(menu);
    const tickGap = language === 'ar' ? tick.left - menuFrame.left : menuFrame.right - tick.right;
    expect(tickGap, 'the tick sits at the far end of the row').toBeLessThan(24);

    await expectItemStartsAtReadingEdge(
      language,
      menu,
      menu.getByRole('menuitem', { name: text.businesses.manage })
    );

    // A long name is cut at its end, so the reader still sees how it starts.
    await expectStartVisible(
      menu.getByRole('menuitem', { name: LONG_BUSINESS }).getByText(LONG_BUSINESS, { exact: true })
    );

    await captureMobile(page, 'menu-direction-switcher');
  });

  test(`A board column menu reads in the page direction (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const flow = await stubFlowWorkspace(page, context, { language });
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}`);
    await expect(page.locator('html')).toHaveAttribute('dir', text.dir);

    const status = flow.statuses.filter((row) => row.projectId === FLOW_PROJECT_ID)[0];
    const label = text.flow.board.columnMenu.replace('{{name}}', '');
    const trigger = page
      .locator(`[data-board-column="${status.id}"]`)
      .getByRole('button', { name: new RegExp(`^${label}`) });
    // Measured first: an open menu hides everything behind it from role queries.
    const triggerEdges = await edges(trigger);
    await trigger.click();

    const menu = await openedMenu(page);
    await expectFitsViewport(menu);
    await expectHangsFromTriggerEnd(language, menu, triggerEdges);
    await expectItemStartsAtReadingEdge(
      language,
      menu,
      menu.getByRole('menuitem', { name: text.flow.board.renameStatus, exact: true })
    );

    await captureMobile(page, 'menu-direction-board-column');
  });

  test(`A subtask menu reads in the page direction (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const flow = await stubFlowWorkspace(page, context, { language });
    await page.goto(`${FLOW_URL}/task/${FLOW_DETAIL_TASK_ID}`);
    await expect(page.locator('html')).toHaveAttribute('dir', text.dir);

    const subtask = flow.taskDetails[FLOW_DETAIL_TASK_ID].subtasks?.[1];
    const trigger = page.getByRole('button', {
      name: text.flow.taskDetail.subtaskMenu.replace('{{title}}', subtask?.title ?? ''),
      exact: true,
    });
    await trigger.scrollIntoViewIfNeeded();
    const triggerEdges = await edges(trigger);
    await trigger.click();

    const menu = await openedMenu(page);
    await expectFitsViewport(menu);
    await expectHangsFromTriggerEnd(language, menu, triggerEdges);
    await expectItemStartsAtReadingEdge(
      language,
      menu,
      menu.getByRole('menuitem', { name: text.flow.taskDetail.subtaskRename, exact: true })
    );

    await captureMobile(page, 'menu-direction-subtask');
  });

  test(`A long option keeps the parent picker on the phone (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    // Epics, because the task on screen has subtasks and may only sit under one.
    const tasks = flowTasks(language).map((task, index) =>
      index >= 1 && index <= PARENT_TITLES.length
        ? { ...task, title: PARENT_TITLES[index - 1], taskType: 'epic' }
        : task
    );
    await stubFlowWorkspace(page, context, { language, tasks });
    await page.goto(`${FLOW_URL}/task/${FLOW_DETAIL_TASK_ID}`);
    await expect(page.locator('html')).toHaveAttribute('dir', text.dir);

    const trigger = page.getByRole('button', {
      name: new RegExp(`^${text.flow.epics.changeParent}`),
    });
    await trigger.scrollIntoViewIfNeeded();
    await trigger.click();

    const menu = await openedMenu(page);
    await expectFitsViewport(menu);
    // The short first option starts the list: a menu wider than the phone pushed it off screen.
    await expectFitsViewport(menu.getByText(text.flow.epics.noParent, { exact: true }));

    // A long title is cut at its own end, whatever script the task ID before it is in.
    for (const title of [LONG_TASK, LONG_ARABIC_TASK]) {
      const row = menu.getByRole('menuitem', { name: title });
      await expectFitsViewport(row);
      await expectTitleStartsInside(menu, row, title);
    }

    // The task ID leads the row and its title follows, in the page's reading order.
    const short = menu.getByRole('menuitem', { name: SHORT_ARABIC_TASK });
    const id = tasks[PARENT_TITLES.indexOf(SHORT_ARABIC_TASK) + 1].identifier ?? '';
    await expectInReadingOrder(
      language,
      await textEdges(short.getByText(id, { exact: true })),
      await textEdges(short.getByText(SHORT_ARABIC_TASK, { exact: true })),
      'the task ID comes before the title'
    );

    await captureMobile(page, 'menu-direction-parent-picker');
  });

  for (const [script, title] of [
    ['latin', LONG_TASK],
    ['arabic', LONG_ARABIC_TASK],
  ] as const) {
    test(`The closed parent picker shows the start of a long ${script} title (${language}) @screenshots`, async ({
      page,
      context,
    }) => {
      const [onScreen, parent, ...others] = flowTasks(language);
      const tasks = [
        { ...onScreen, epicId: parent.id },
        { ...parent, title, taskType: 'epic' },
        ...others,
      ];
      await stubFlowWorkspace(page, context, { language, tasks });
      await page.goto(`${FLOW_URL}/task/${FLOW_DETAIL_TASK_ID}`);
      await expect(page.locator('html')).toHaveAttribute('dir', text.dir);

      const trigger = page.getByRole('button', {
        name: new RegExp(`^${text.flow.epics.changeParent}`),
      });
      await trigger.scrollIntoViewIfNeeded();
      // The whole choice is still in the name, though the title is cut on screen.
      await expect(trigger).toHaveAccessibleName(
        `${text.flow.epics.changeParent}: ${parent.identifier} ${title}`
      );
      await captureMobile(page, `menu-direction-parent-closed-${script}`);

      await expectFitsViewport(trigger);
      await expectTitleStartsInside(trigger, trigger, title);

      // A select with no task ID in it is the measure: the two spans must not make this one taller.
      const plain = page.getByRole('button', {
        name: new RegExp(`^${text.flow.taskType.label}`),
      });
      const [box, plainBox] = [await trigger.boundingBox(), await plain.boundingBox()];
      expect(box?.height, 'the parent picker is as tall as a plain select').toBe(plainBox?.height);
    });
  }
}

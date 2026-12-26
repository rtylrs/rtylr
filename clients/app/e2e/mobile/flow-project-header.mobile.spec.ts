import type { Locator } from '@playwright/test';
import arFlow from '../../src/modules/flow/locales/ar/flow.json' with { type: 'json' };
import arNav from '../../src/modules/flow/locales/ar/flowNav.json' with { type: 'json' };
import enFlow from '../../src/modules/flow/locales/en/flow.json' with { type: 'json' };
import enNav from '../../src/modules/flow/locales/en/flowNav.json' with { type: 'json' };
import { test, expect, type BrowserContext, type Page } from '../fixtures';
import { expectStartVisible } from './support/bidi';
import {
  captureMobile,
  expectNoHorizontalOverflow,
  expectTapTarget,
  expectWithinWidth,
} from './support/checks';
import {
  FLOW_PROJECT_ID,
  FLOW_URL,
  flowProject,
  flowTasks,
  stubFlowWorkspace,
} from './support/flow';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';

const copy = { en: { ...enFlow, nav: enNav }, ar: { ...arFlow, nav: arNav } };
const viewNames = (language: MobileLanguage): string[] => {
  const { projectViewTabs, shell, nav } = copy[language];
  return [
    projectViewTabs.backlog,
    projectViewTabs.board,
    projectViewTabs.list,
    shell.timeline,
    shell.calendar,
    nav.dashboard,
  ];
};
const PATHS = ['/backlog', '', '/list', '/timeline', '/calendar', '/dashboard'];
const WIDTHS = [
  { width: 440, height: 956 },
  { width: 390, height: 844 },
];
const LONG_NAMES = {
  Latin: 'Everything we still need before the second Hamra branch can open its doors this winter',
  Arabic: 'كل ما نحتاجه قبل أن يفتح فرع الحمرا الثاني أبوابه للزبائن في هذا الشتاء الطويل',
};

interface Header {
  root: Locator;
  title: Locator;
  strip: Locator;
  views: Locator[];
  bell: Locator;
  gear: Locator;
}

async function openProject(
  page: Page,
  context: BrowserContext,
  language: MobileLanguage,
  { path = '', name }: { path?: string; name?: string } = {}
): Promise<Header> {
  const flow = await stubFlowWorkspace(page, context, {
    language,
    projects: name ? [flowProject({ name })] : undefined,
  });
  await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}${path}`);
  const title = page.getByRole('heading', { level: 1, name: flow.projects[0].name });
  await expect(title).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  const root = title.locator('xpath=../..');
  const text = copy[language];
  const views = viewNames(language).map((view) =>
    root.getByRole('link', { name: view, exact: true })
  );
  return {
    root,
    title,
    views,
    strip: views[0].locator('xpath=ancestor::div[contains(@class, "overflow-x-auto")][1]'),
    bell: root.getByRole('button', {
      name: text.notifyLevel.button.replace('{{level}}', text.notifyLevel.default.title),
    }),
    gear: root.getByRole('link', { name: text.nav.settings, exact: true }),
  };
}

const boxOf = async (locator: Locator) => {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`${locator} is not drawn`);
  return { ...box, right: box.x + box.width, bottom: box.y + box.height };
};

/** Whether a tap in the middle of the control reaches it, and nothing drawn above it. */
const isOnTop = (locator: Locator): Promise<boolean> =>
  locator.evaluate((element) => {
    const box = element.getBoundingClientRect();
    const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
    return element.contains(hit);
  });

/** The sides of the focused element's outline that a clipping box around it cuts off. */
const cutRingSides = (locator: Locator): Promise<string[]> =>
  locator.evaluate((element) => {
    const style = getComputedStyle(element);
    const reach = parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
    if (style.outlineStyle === 'none' || !(reach > 0)) return ['no ring is drawn'];
    const own = element.getBoundingClientRect();
    const cut: string[] = [];
    for (let box = element.parentElement; box; box = box.parentElement) {
      if (getComputedStyle(box).overflowX === 'visible') continue;
      const frame = box.getBoundingClientRect();
      if (own.top - reach < frame.top - 0.5) cut.push('top');
      if (own.bottom + reach > frame.bottom + 0.5) cut.push('bottom');
      if (own.left - reach < frame.left - 0.5) cut.push('left');
      if (own.right + reach > frame.right + 0.5) cut.push('right');
    }
    return cut;
  });

for (const language of MOBILE_LANGUAGES) {
  for (const viewport of WIDTHS) {
    const size = `${language}, ${viewport.width}px`;

    test(`The project header has two compact rows (${size}) @screenshots`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize(viewport);
      const { root, title, strip, views, bell, gear } = await openProject(page, context, language);
      await captureMobile(page, `project-header-board-${viewport.width}`);

      for (const view of views) await expectTapTarget(view);
      for (const control of [bell, gear]) {
        await expectTapTarget(control);
        expect(await isOnTop(control), `${control} can be tapped`).toBe(true);
      }
      await expectStartVisible(title);

      // Row one is the title with the bell and the gear at its end. Row two is the views.
      const [name, first, second, tabs] = [
        await boxOf(title),
        await boxOf(bell),
        await boxOf(gear),
        await boxOf(strip),
      ];
      const middle = (box: { y: number; height: number }) => box.y + box.height / 2;
      expect(middle(first)).toBeCloseTo(middle(name), 0);
      expect(middle(second)).toBeCloseTo(middle(name), 0);
      expect(tabs.y).toBeGreaterThanOrEqual(Math.max(name.bottom, first.bottom, second.bottom) - 4);
      const frame = await boxOf(root);
      const gap = language === 'ar' ? second.x - frame.x : frame.right - second.right;
      expect(gap, 'the gear sits at the end of the row').toBeLessThanOrEqual(24);

      await expect(strip).toHaveCSS('overflow-x', 'auto');
      await expect(
        root.getByRole('button', { name: copy[language].shell.newTask, exact: true })
      ).toBeHidden();
      await expectNoHorizontalOverflow(page, root);
    });

    test(`Every view shows its own link and tools (${size}) @screenshots`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize(viewport);
      for (const [index, path] of PATHS.entries()) {
        const { root, strip, views } = await openProject(page, context, language, { path });
        const current = views[index];
        await expect(current).toHaveAttribute('aria-current', 'page');
        await expect
          .poll(
            async () => {
              const [link, box] = [await boxOf(current), await boxOf(strip)];
              return link.x >= box.x - 1 && link.right <= box.right + 1;
            },
            `${path || 'board'}: the current view is in sight`
          )
          .toBe(true);
        expect(await isOnTop(current)).toBe(true);
        await captureMobile(page, `project-header-view-${index}-${viewport.width}`);
        const tools = root.getByRole('button').filter({ visible: true });
        for (const tool of await tools.all()) await expectWithinWidth(tool);
        await expectNoHorizontalOverflow(page, root);
      }
    });
  }

  test(`The last view can be reached by touch and by keyboard (${language})`, async ({
    page,
    context,
  }) => {
    const { views, bell, gear } = await openProject(page, context, language);
    await bell.focus();
    await page.keyboard.press('Tab');
    await expect(gear).toBeFocused();
    expect(await cutRingSides(gear)).toEqual([]);
    for (const view of views) {
      await page.keyboard.press('Tab');
      await expect(view).toBeFocused();
      expect(await isOnTop(view), `${view} is in sight when focused`).toBe(true);
      expect(await cutRingSides(view), `${view} shows its whole focus ring`).toEqual([]);
    }
    await views[views.length - 1].tap();
    await expect(page).toHaveURL(/\/dashboard$/);
  });

  test(`The top bar still adds a task to the open project (${language})`, async ({
    page,
    context,
  }) => {
    await openProject(page, context, language);
    const add = page.locator('header').getByRole('button', {
      name: copy[language].shell.newTask,
      exact: true,
    });
    await add.tap();
    const dialog = page.getByRole('dialog', { name: copy[language].quickCreate.title });
    await expect(dialog).toBeVisible();
    const project = language === 'ar' ? 'افتتاح الفرع' : 'Store opening';
    await expect(dialog.getByText(project, { exact: true }).first()).toBeVisible();
  });

  for (const [script, name] of Object.entries(LONG_NAMES)) {
    test(`A long ${script} project name shows its start (${language}) @screenshots`, async ({
      page,
      context,
    }) => {
      for (const viewport of WIDTHS) {
        await page.setViewportSize(viewport);
        const { root, title, bell, gear } = await openProject(page, context, language, { name });
        await captureMobile(page, `project-header-long-${script.toLowerCase()}-${viewport.width}`);
        await expectStartVisible(title);
        const count = root.getByText(
          String(flowTasks(language).filter((task) => !task.archived).length),
          {
            exact: true,
          }
        );
        for (const control of [count, bell, gear]) {
          expect(await isOnTop(control), `${control} is not pushed away`).toBe(true);
        }
        await expectNoHorizontalOverflow(page, root);
      }
    });
  }
}

// Measured from under the top bar, which has its own height. It was 360 when the
// project header had four rows.
test('The board starts higher up the phone', async ({ page, context }) => {
  await openProject(page, context, 'en');
  const topBar = await boxOf(page.locator('.portal-topbar'));
  const { y } = await boxOf(page.locator('[data-board-column]').first());
  expect(y - topBar.bottom).toBeLessThanOrEqual(327);
});

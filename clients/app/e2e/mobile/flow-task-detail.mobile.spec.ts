import type { Locator } from '@playwright/test';
import arFlow from '../../src/modules/flow/locales/ar/flow.json' with { type: 'json' };
import arCommon from '../../src/modules/flow/locales/ar/flowCommon.json' with { type: 'json' };
import enFlow from '../../src/modules/flow/locales/en/flow.json' with { type: 'json' };
import enCommon from '../../src/modules/flow/locales/en/flowCommon.json' with { type: 'json' };
import { test, expect, type BrowserContext, type Page } from '../fixtures';
import { expectStartVisible } from './support/bidi';
import {
  captureMobile,
  expectNoHorizontalOverflow,
  expectTapTarget,
  expectWithinWidth,
} from './support/checks';
import {
  FLOW_DETAIL_TASK_ID,
  FLOW_PROJECT_ID,
  FLOW_URL,
  flowProject,
  flowTaskDetail,
  flowTasks,
  stubFlowWorkspace,
} from './support/flow';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';

const copy = {
  en: { ...enFlow, common: enCommon },
  ar: { ...arFlow, common: arCommon },
};
const WIDTHS = [
  { width: 440, height: 956 },
  { width: 390, height: 844 },
];
const PLACES = [
  { place: 'page', path: `/task/${FLOW_DETAIL_TASK_ID}` },
  { place: 'drawer', path: `/p/${FLOW_PROJECT_ID}?openTask=${FLOW_DETAIL_TASK_ID}` },
] as const;
const LONG_NAMES = {
  Latin: 'Everything we still need before the second Hamra branch opens',
  Arabic: 'كل ما نحتاجه قبل أن يفتح فرع الحمرا الثاني أبوابه للزبائن',
};

/** Opens a task somebody else holds, with five comments. */
async function openTask(
  page: Page,
  context: BrowserContext,
  language: MobileLanguage,
  { path = PLACES[0].path as string, name }: { path?: string; name?: string } = {}
): Promise<{ scope: Locator; project: Locator; controls: Locator[] }> {
  const text = copy[language];
  const detail = flowTaskDetail(language);
  const comments = detail.comments ?? [];
  const flow = await stubFlowWorkspace(page, context, {
    language,
    projects: name ? [flowProject({ name })] : undefined,
    tasks: flowTasks(language).map((task) =>
      task.id === FLOW_DETAIL_TASK_ID ? { ...task, assigneeId: '2' } : task
    ),
    taskDetails: {
      [FLOW_DETAIL_TASK_ID]: {
        ...detail,
        comments: [
          ...comments,
          ...comments
            .slice(0, 2)
            .map((comment, index) => ({ ...comment, id: String(311 + index) })),
        ],
      },
    },
  });
  await page.goto(`${FLOW_URL}${path}`);
  const scope = page.locator('.flow-task-detail');
  await expect(scope.getByRole('textbox', { name: text.taskDetail.taskTitle })).toBeVisible();
  await page.waitForLoadState('networkidle');
  await page.evaluate(() => document.fonts.ready);
  const toolbar = scope.locator('.flow-task-detail-toolbar');
  const button = (label: string) => toolbar.getByRole('button', { name: label, exact: true });
  return {
    scope,
    project: toolbar.getByRole('link', { name: flow.projects[0].name, exact: true }),
    controls: [
      button(text.common.back),
      button(text.taskDetail.assignToMe),
      button(text.taskDetail.copyId),
      button(text.taskDetail.duplicateHint),
      toolbar.locator('button[aria-pressed]'),
      button(text.taskDetail.archive),
      button(text.taskDetail.delete),
    ],
  };
}

const boxOf = async (locator: Locator) => {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`${locator} is not drawn`);
  return box;
};

/** Whether a tap near each corner and in the middle of the control reaches it. */
const isOnTop = (locator: Locator): Promise<boolean> =>
  locator.evaluate((element) => {
    const box = element.getBoundingClientRect();
    return [
      [box.left + box.width / 2, box.top + box.height / 2],
      [box.left + 4, box.top + 4],
      [box.right - 4, box.bottom - 4],
    ].every(([x, y]) => element.contains(document.elementFromPoint(x, y)));
  });

const statusOf = (scope: Locator, language: MobileLanguage): Locator =>
  scope.getByRole('button', { name: new RegExp(`^${copy[language].taskDetail.status}:`) });

for (const language of MOBILE_LANGUAGES) {
  for (const { place, path } of PLACES) {
    for (const viewport of WIDTHS) {
      const size = `${place}, ${language}, ${viewport.width}px`;
      test(`The task's fields come before its comments (${size}) @screenshots`, async ({
        page,
        context,
      }) => {
        await page.setViewportSize(viewport);
        const { scope, project, controls } = await openTask(page, context, language, { path });
        await captureMobile(page, `task-detail-${place}-${viewport.width}`);

        const status = statusOf(scope, language);
        await expect(status).toHaveCount(1);
        const tabs = scope.getByRole('tablist');
        const [field, activity] = [await boxOf(status), await boxOf(tabs)];
        expect(field.y + field.height).toBeLessThan(activity.y);
        const milestone = scope.getByRole('button', {
          name: new RegExp(`^${copy[language].taskDetail.milestone}:`),
        });
        expect((await boxOf(milestone)).y, 'every field is above the comments').toBeLessThan(
          activity.y
        );

        await expectStartVisible(project);
        expect(
          await project.evaluate((element) => element.scrollWidth <= element.clientWidth),
          'the project name is not cut'
        ).toBe(true);
        for (const control of controls) {
          await expectTapTarget(control);
          expect(await isOnTop(control), `${control} can be tapped`).toBe(true);
        }
        await expectNoHorizontalOverflow(page, scope);

        await expectWithinWidth(status);
        await captureMobile(page, `task-detail-${place}-fields-${viewport.width}`);
      });
    }

    test(`The activity tabs show their whole focus ring (${place}, ${language}) @screenshots`, async ({
      page,
      context,
    }) => {
      const { scope } = await openTask(page, context, language, { path });
      const tabs = scope.getByRole('tab');
      await expect(tabs).toHaveCount(4);
      await tabs.first().focus();
      for (const [index, tab] of (await tabs.all()).entries()) {
        await page.keyboard.press(
          index === 0 ? 'Home' : language === 'ar' ? 'ArrowLeft' : 'ArrowRight'
        );
        await expect(tab).toBeFocused();
        const cut = await tab.evaluate((element) => {
          const style = getComputedStyle(element);
          const reach = parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
          if (style.outlineStyle === 'none' || !(reach > 0)) return ['no ring is drawn'];
          const own = element.getBoundingClientRect();
          const strip = element.parentElement!.getBoundingClientRect();
          return [
            own.top - reach < strip.top - 0.5 && 'top',
            own.bottom + reach > strip.bottom + 0.5 && 'bottom',
            own.left - reach < strip.left - 0.5 && 'left',
            own.right + reach > strip.right + 0.5 && 'right',
          ].filter(Boolean);
        });
        expect(cut, `the strip cuts the ring of ${tab}`).toEqual([]);
        await expectTapTarget(tab);
      }
      await captureMobile(page, `task-detail-${place}-tabs`);
    });
  }

  for (const [script, name] of Object.entries(LONG_NAMES)) {
    test(`A long ${script} project name keeps its start and the task key (${language}) @screenshots`, async ({
      page,
      context,
    }) => {
      const { scope, project } = await openTask(page, context, language, { name });
      await captureMobile(page, `task-detail-long-${script.toLowerCase()}`);
      await expectStartVisible(project);
      const key = scope.locator('nav').getByText('OPS-1', { exact: true });
      await expectStartVisible(key);
      expect(await isOnTop(key)).toBe(true);
      await expectNoHorizontalOverflow(page, scope);
    });
  }
}

/** Turns the screen and waits until `field` has moved above the comments or beside the task. */
async function turnTo(page: Page, width: number, height: number, field: Locator, tabs: Locator) {
  await page.setViewportSize({ width, height });
  await expect
    .poll(async () => {
      const [own, strip] = [await boxOf(field), await boxOf(tabs)];
      return width < 1024 ? own.y < strip.y : own.x >= strip.x + strip.width;
    }, 'the fields moved')
    .toBe(true);
}

test('Turning the screen keeps an open edit and saves it once', async ({ page, context }) => {
  await page.setViewportSize({ width: 820, height: 1180 });
  const { scope } = await openTask(page, context, 'en');
  const saved: unknown[] = [];
  await page.route(/\/flow\/task\/v2\/tasks\/101$/, (route) => {
    if (route.request().method() === 'GET') return route.fallback();
    saved.push(route.request().postDataJSON());
    return route.fulfill({ json: { message: 'Updated' } });
  });
  const waiting = scope.getByPlaceholder(enFlow.taskDetail.waitingPlaceholder);
  const tabs = scope.getByRole('tablist');
  await waiting.tap();
  await page.keyboard.type('the landl');
  expect((await boxOf(waiting)).y).toBeLessThan((await boxOf(tabs)).y);

  await turnTo(page, 1180, 820, waiting, tabs);
  await expect(waiting).toBeFocused();
  await expect(waiting, 'the field being typed in is on the screen').toBeInViewport({ ratio: 1 });
  await page.keyboard.type('ord');
  await expect(waiting).toHaveValue('the landlord');

  await turnTo(page, 820, 1180, waiting, tabs);
  await expect(waiting).toBeFocused();
  await expect(waiting, 'the field being typed in is on the screen').toBeInViewport({ ratio: 1 });
  await expect(waiting).toHaveValue('the landlord');
  expect(saved, 'nothing is saved while the field is still open').toEqual([]);
  await waiting.blur();
  await expect.poll(() => saved).toHaveLength(1);
  expect(saved[0]).toMatchObject({ waiting_on: 'the landlord' });
});

test('Turning the screen keeps the date picker open with what was typed', async ({
  page,
  context,
}) => {
  await page.setViewportSize({ width: 820, height: 1180 });
  const { scope } = await openTask(page, context, 'en');
  const picker = page.getByRole('dialog', { name: enFlow.taskDetail.dueDate, exact: true });
  const trigger = scope
    .locator('.flow-task-detail-field')
    .filter({ hasText: enFlow.taskDetail.dueDate })
    .locator('button[aria-haspopup="dialog"]');
  const tabs = scope.getByRole('tablist');
  await trigger.tap();
  const typed = picker.getByRole('textbox');
  await expect(typed).toBeFocused();
  await page.keyboard.type('tomo');

  for (const size of [
    { width: 1180, height: 820 },
    { width: 820, height: 1180 },
  ]) {
    await turnTo(page, size.width, size.height, trigger, tabs);
    await expect(typed).toBeVisible();
    await expect(typed).toBeFocused();
    await expect(typed).toHaveValue('tomo');
    if (size.width > 1023) {
      const scrolled = await scope.locator('aside').evaluate((rail) => rail.scrollTop);
      expect(scrolled, 'nothing scrolls when the field is already on the screen').toBe(0);
    }
    const [button, popup] = [await boxOf(trigger), await boxOf(picker)];
    const rightmost = size.width - popup.width - 12;
    expect(
      Math.abs(popup.x - Math.min(button.x, rightmost)),
      'it stays at its button'
    ).toBeLessThan(2);
  }
});

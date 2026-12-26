import type { Locator } from '@playwright/test';
import arFlow from '../../src/modules/flow/locales/ar/flow.json' with { type: 'json' };
import arArchive from '../../src/modules/flow/locales/ar/flowArchive.json' with { type: 'json' };
import enFlow from '../../src/modules/flow/locales/en/flow.json' with { type: 'json' };
import enArchive from '../../src/modules/flow/locales/en/flowArchive.json' with { type: 'json' };
import { test, expect } from '../fixtures';
import { expectStartVisible } from './support/bidi';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
} from './support/checks';
import {
  FLOW_DETAIL_TASK_ID,
  FLOW_PROJECT_ID,
  FLOW_URL,
  flowTaskDetail,
  stubFlowWorkspace,
} from './support/flow';
import { MOBILE_LANGUAGES } from './support/session';
import { boxOf, isOnTop, shownOpacity } from './support/touch';

const copy = {
  en: { ...enFlow, archive: enArchive },
  ar: { ...arFlow, archive: arArchive },
};

/** The card or row an action belongs to: the element with the class `group` itself. */
const CARD = 'xpath=ancestor::*[contains(concat(" ", @class, " "), " group ")][1]';

/** Drawn, big enough, and what a tap on it reaches. */
async function expectTappable(action: Locator) {
  await expect.poll(() => shownOpacity(action), `${action} is drawn without hover`).toBe(1);
  await expectTapTarget(action);
  expect(await isOnTop(action), `a tap on ${action} lands on it`).toBe(true);
}

for (const language of MOBILE_LANGUAGES) {
  const text = copy[language];

  test(`A board card shows its Move menu and grip (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const { tasks } = await stubFlowWorkspace(page, context, { language });
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}`);
    // In Progress, urgent and one day late: the fullest card header.
    const task = tasks.find((row) => row.statusId === '1')!;
    const move = page.getByRole('button', {
      name: text.board.moveTask.replace('{{title}}', task.title ?? ''),
      exact: true,
    });
    const card = move.locator(CARD);
    const grip = card.locator('[data-flow-drag-handle]');
    const title = card.locator('p').first();
    await expect.poll(() => shownOpacity(title)).toBe(1);
    await captureMobile(page, 'touch-board');
    await expectTappable(move);
    await expectTappable(grip);

    const [gripBox, moveBox, titleBox, cardBox] = [
      await boxOf(grip),
      await boxOf(move),
      await boxOf(title),
      await boxOf(card),
    ];
    expect(titleBox.y, 'the title starts under the buttons').toBeGreaterThanOrEqual(
      moveBox.y + moveBox.height
    );
    expect(moveBox.x).toBeGreaterThanOrEqual(cardBox.x);
    expect(moveBox.x + moveBox.width).toBeLessThanOrEqual(cardBox.x + cardBox.width);
    // What sits before the buttons (key, status) ends where they start.
    const cluster = move.locator('xpath=ancestor::div[contains(@class, "justify-between")][1]');
    const clear = await cluster
      .locator('> div')
      .first()
      .evaluate(
        (group, edge) => {
          const rtl = getComputedStyle(group).direction === 'rtl';
          return [...group.children].every((part) => {
            const box = part.getBoundingClientRect();
            return rtl ? box.left >= edge.right : box.right <= edge.left;
          });
        },
        {
          left: Math.min(gripBox.x, moveBox.x),
          right: Math.max(gripBox.x + gripBox.width, moveBox.x + moveBox.width),
        }
      );
    expect(clear, 'the key and the status stay clear of the buttons').toBe(true);

    await grip.tap();
    await expect(page.locator('.flow-task-detail')).toHaveCount(0);
    await move.tap();
    const menu = page.getByRole('menu', { name: text.board.moveTaskMenu });
    await expectFitsViewport(menu);
    await expect(page.locator('.flow-task-detail')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await title.tap();
    await expect(page.locator('.flow-task-detail')).toBeVisible();
  });

  test(`Archive shows Restore beside a readable title (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const { tasks } = await stubFlowWorkspace(page, context, { language });
    const task = tasks.find((row) => row.archived)!;
    const saved: unknown[] = [];
    await page.route(new RegExp(`/flow/task/v2/tasks/${task.id}$`), (route) => {
      if (route.request().method() === 'GET') return route.fallback();
      saved.push(route.request().postDataJSON());
      return route.fulfill({ json: { message: 'Updated' } });
    });
    await page.goto(`${FLOW_URL}/archive`);
    const title = page.getByRole('button', { name: task.title, exact: true });
    const row = title.locator(CARD);
    const restore = row.getByRole('button', { name: text.archive.restore });
    await expect(title).toBeVisible();
    await page.waitForLoadState('networkidle');
    await captureMobile(page, 'touch-archive');
    await expectTappable(restore);
    await expectStartVisible(title);
    await expectNoHorizontalOverflow(page, row);
    expect((await boxOf(title)).width).toBeGreaterThanOrEqual(180);
    expect(await isOnTop(title)).toBe(true);
    await restore.tap();
    await expect.poll(() => saved).toHaveLength(1);
    await expect(page.locator('.flow-task-detail')).toHaveCount(0);
  });

  for (const [place, path] of [
    ['page', `/task/${FLOW_DETAIL_TASK_ID}`],
    ['drawer', `/p/${FLOW_PROJECT_ID}?openTask=${FLOW_DETAIL_TASK_ID}`],
  ]) {
    test(`Removing a file in the task ${place} asks first (${language}) @screenshots`, async ({
      page,
      context,
    }) => {
      const detail = flowTaskDetail(language);
      const name = `${'signed-lease-addendum-final-version-'.repeat(5)}page.pdf`;
      const [file] = detail.attachments ?? [];
      const attachments = [
        { ...file, name },
        { ...file, id: '502', name: 'floor-plan.pdf' },
      ];
      await stubFlowWorkspace(page, context, {
        language,
        taskDetails: { [FLOW_DETAIL_TASK_ID]: { ...detail, attachments } },
      });
      const removed: string[] = [];
      await page.route(/\/flow\/task\/v2\/.*attachments/, (route) => {
        if (route.request().method() !== 'DELETE') return route.fallback();
        removed.push(route.request().url());
        return route.fulfill({ status: 500, json: { error: 'refused' } });
      });
      await page.goto(`${FLOW_URL}${path}`);
      const scope = page.locator('.flow-task-detail');
      const buttons = scope.getByRole('button', {
        name: text.taskDetail.removeAttachmentLabel,
        exact: true,
      });
      await expect(buttons).toHaveCount(2);
      await buttons.first().scrollIntoViewIfNeeded();
      await expect.poll(() => shownOpacity(scope.getByText('floor-plan.pdf'))).toBe(1);
      await captureMobile(page, `touch-attachment-${place}`);
      await expectTappable(buttons.first());
      const open = buttons.first().locator('xpath=preceding-sibling::button');
      await expectStartVisible(open.locator('span[dir="auto"]'));
      expect(await isOnTop(open), 'a tap on the file lands on the file').toBe(true);

      const question = page.getByRole('dialog', { name: text.taskDetail.removeAttachmentLabel });
      const cancel = question.getByRole('button', { name: text.confirm.cancel, exact: true });
      const confirm = question.getByRole('button', { name: text.confirm.delete, exact: true });
      await buttons.first().tap();
      await expect(cancel).toBeFocused();
      await expectFitsViewport(question);
      await expectFitsViewport(cancel);
      await expectFitsViewport(confirm);
      await expectNoHorizontalOverflow(page, question);
      await expect(question).toContainText(name);
      await captureMobile(page, `touch-attachment-${place}-question`);
      await cancel.tap();
      await expect(question).toHaveCount(0);
      await expect(buttons.first()).toBeFocused();
      expect(removed).toEqual([]);

      // Two quick taps in the same place send one request, and a refusal keeps the file.
      await buttons.nth(1).tap();
      const { x, y, width, height } = await boxOf(confirm);
      await page.touchscreen.tap(x + width / 2, y + height / 2);
      await page.touchscreen.tap(x + width / 2, y + height / 2);
      await expect.poll(() => removed).toHaveLength(1);
      expect(removed[0]).toContain('502');
      await expect(scope.getByText('floor-plan.pdf', { exact: true })).toBeVisible();
      await expect(page.locator('[data-sonner-toast]').first()).toBeVisible();
    });
  }
}

test('A comment shows Edit on a touch screen of any width', async ({ page, context }) => {
  await stubFlowWorkspace(page, context, {
    language: 'en',
    taskDetails: {
      [FLOW_DETAIL_TASK_ID]: {
        ...flowTaskDetail('en'),
        comments: flowTaskDetail('en').comments?.map((comment) => ({ ...comment, userId: '1' })),
      },
    },
  });
  for (const width of [440, 820]) {
    await page.setViewportSize({ width, height: 956 });
    await page.goto(`${FLOW_URL}/task/${FLOW_DETAIL_TASK_ID}`);
    const edit = page
      .getByRole('button', { name: enFlow.taskDetail.editCommentLabel, exact: true })
      .first();
    await edit.scrollIntoViewIfNeeded();
    await expectTappable(edit);
  }
});

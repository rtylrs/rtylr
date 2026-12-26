import type { Locator } from '@playwright/test';
import { test, expect } from '../fixtures';
import { isMirrored } from './support/bidi';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
  expectWithinWidth,
} from './support/checks';
import { FLOW_URL, FLOW_VIEW_IDS, flowTasks, flowView, stubFlowWorkspace } from './support/flow';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';

const labels = {
  en: {
    list: 'Saved views',
    create: 'New view',
    pin: ['Make view private', 'Share view'],
    rename: 'Rename',
    confirmRename: 'Confirm rename',
    cancelRename: 'Cancel rename',
    remove: 'Delete',
    removeTitle: 'Delete saved view',
    tasks: '10 tasks',
    all: 'Everything for the opening, sorted by date',
    other: 'أولوية عالية',
  },
  ar: {
    list: 'العروض المحفوظة',
    create: 'طريقة عرض جديدة',
    pin: ['اجعل العرض خاصًا', 'شارك العرض'],
    rename: 'إعادة تسمية',
    confirmRename: 'تأكيد إعادة التسمية',
    cancelRename: 'إلغاء إعادة التسمية',
    remove: 'حذف',
    removeTitle: 'حذف العرض المحفوظ',
    tasks: '10 مهام',
    all: 'كل مهام الافتتاح مرتبة حسب التاريخ',
    other: '[Hamra] High priority',
  },
};

/**
 * Two saved views, one named in the other script, and ten tasks the first one
 * shows. The tasks have no label or due date, to keep this spec about the width
 * the screen gives a row. `flow-task-row.mobile.spec.ts` covers what a row does
 * with them.
 */
const workspace = (language: MobileLanguage) => ({
  language,
  tasks: flowTasks(language)
    .slice(0, 10)
    .map((task) => ({ ...task, labels: [], dueDate: undefined })),
  views: [
    flowView({ name: labels[language].all, filters: '{}', visibility: 'shared' }),
    flowView({
      id: FLOW_VIEW_IDS[1],
      name: labels[language].other,
      filters: JSON.stringify({ priority: ['urgent', 'high'] }),
    }),
  ],
});

const boxOf = async (locator: Locator) => {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`No box for ${locator}`);
  return box;
};

for (const language of MOBILE_LANGUAGES) {
  const text = labels[language];

  for (const viewport of [
    { width: 440, height: 956 },
    { width: 390, height: 844 },
  ]) {
    test(`Views gives the tasks the full width at ${viewport.width}px (${language}) @screenshots`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize(viewport);
      const flow = await stubFlowWorkspace(page, context, workspace(language));
      await page.goto(`${FLOW_URL}/views`);

      const list = page.locator('main aside').filter({ hasText: text.list });
      const pane = list.locator('xpath=following-sibling::div[1]');
      await expect(pane.getByText(text.tasks, { exact: true })).toBeVisible();
      await captureMobile(page, `flow-views-${viewport.width}`);

      const paneBox = await boxOf(pane);
      expect
        .soft(paneBox.width, 'the task area is wide enough to read')
        .toBeGreaterThanOrEqual(300);

      const title = pane.getByText(flow.tasks[0].title ?? '', { exact: true });
      await expect.soft(title).toBeInViewport({ ratio: 1 });
      expect.soft((await boxOf(title)).width, 'the first title has room').toBeGreaterThan(40);

      await expectNoHorizontalOverflow(page, pane);
      await expectNoHorizontalOverflow(page, list);
    });
  }

  test(`Saved view actions can be seen and tapped on a phone (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    await stubFlowWorkspace(page, context, workspace(language));
    const writes: string[] = [];
    page.on('request', (request) => {
      if (request.url().includes('/flow/view/') && request.method() !== 'GET') {
        writes.push(`${request.method()} ${request.url()}`);
      }
    });
    await page.goto(`${FLOW_URL}/views`);
    const list = page.locator('main aside').filter({ hasText: text.list });
    await expect(list.getByText(text.all, { exact: true })).toBeVisible();

    const actions = [
      list.getByRole('button', { name: text.pin[0], exact: true }),
      list.getByRole('button', { name: text.pin[1], exact: true }),
      ...[0, 1].flatMap((row) => [
        list.getByRole('button', { name: text.rename, exact: true }).nth(row),
        list.getByRole('button', { name: text.remove, exact: true }).nth(row),
      ]),
    ];
    for (const action of actions) {
      const opacity = await action.evaluate((element) => {
        let shown = 1;
        for (let box: Element | null = element; box; box = box.parentElement) {
          shown *= Number(getComputedStyle(box).opacity);
        }
        return shown;
      });
      expect.soft(opacity, `${action} is drawn without hover`).toBe(1);
      await expect.soft(expectTapTarget(action)).resolves.toBeUndefined();
      await expect.soft(expectWithinWidth(action)).resolves.toBeUndefined();
    }
    await expect
      .soft(expectTapTarget(list.getByRole('button', { name: text.create, exact: true })))
      .resolves.toBeUndefined();

    // Renaming swaps the row for a field and two buttons, which have to fit as well.
    await list.getByRole('button', { name: text.rename, exact: true }).first().click();
    const field = list.getByRole('textbox');
    await expect(field).toHaveValue(text.all);
    await captureMobile(page, 'flow-views-rename');
    for (const name of [text.confirmRename, text.cancelRename]) {
      const button = list.getByRole('button', { name, exact: true });
      await expect.soft(expectTapTarget(button)).resolves.toBeUndefined();
      await expect.soft(expectWithinWidth(button)).resolves.toBeUndefined();
    }
    await expectNoHorizontalOverflow(page, list);
    await list.getByRole('button', { name: text.cancelRename, exact: true }).click();

    // Delete is now one tap away, so it has to ask first.
    await list.getByRole('button', { name: text.remove, exact: true }).first().click();
    const dialog = page.getByRole('dialog', { name: text.removeTitle });
    await expectFitsViewport(dialog);
    await expect(dialog.getByText(text.all, { exact: true })).toBeVisible();
    await captureMobile(page, 'flow-views-delete');
    expect(writes, 'nothing is saved or deleted before the answer').toEqual([]);
  });

  test(`Saved view names and the list edge follow the page direction (${language})`, async ({
    page,
    context,
  }) => {
    await stubFlowWorkspace(page, context, workspace(language));
    await page.goto(`${FLOW_URL}/views?view=${FLOW_VIEW_IDS[1]}`);
    const list = page.locator('main aside').filter({ hasText: text.list });
    const rtl = language === 'ar';

    const row = list.getByRole('button', { name: text.other, exact: true });
    const icon = await boxOf(row.locator('svg'));
    const name = row.getByText(text.other, { exact: true });
    const nameBox = await boxOf(name);
    const remove = await boxOf(list.getByRole('button', { name: text.remove, exact: true }).nth(1));
    const gap = rtl ? icon.x - (nameBox.x + nameBox.width) : nameBox.x - (icon.x + icon.width);
    expect.soft(gap, 'the name starts beside its icon').toBeGreaterThanOrEqual(0);
    expect.soft(gap, 'the name starts beside its icon').toBeLessThanOrEqual(12);
    if (rtl) expect.soft(remove.x).toBeLessThan(nameBox.x);
    else expect.soft(remove.x).toBeGreaterThan(nameBox.x);
    expect.soft(await isMirrored(row), 'the eye icon has no direction').toBe(false);

    // The other script reads from its own first letter, and still sits at the page's start edge.
    const heading = page.locator('main').getByRole('heading', { level: 1, name: text.other });
    for (const typed of [name, heading]) await expect.soft(typed).toHaveAttribute('dir', 'auto');
    await expect.soft(heading).toHaveCSS('text-align', rtl ? 'right' : 'left');

    // Stacked, the divider is under the list and not down one side of it.
    await expect.soft(list).toHaveCSS('border-bottom-width', '1px');
    await expect.soft(list).toHaveCSS('border-left-width', '0px');
    await expect.soft(list).toHaveCSS('border-right-width', '0px');
  });
}

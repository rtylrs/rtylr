import type { Locator } from '@playwright/test';
import { test, expect, type Page } from '../fixtures';
import { charBox, expectStartVisible } from './support/bidi';
import {
  captureMobile,
  expectNoHorizontalOverflow,
  expectTapTarget,
  expectWithinWidth,
} from './support/checks';
import { BIN_PROJECTS, openFlowSettings, STATUS_TEMPLATE } from './support/flowSettings';
import { MOBILE_LANGUAGES } from './support/session';

const copy = {
  en: {
    statusName: 'Status name',
    newStatus: 'New status name',
    bucketFor: (name: string) => `Bucket for ${name}`,
    up: (name: string) => `Move ${name} up`,
    down: (name: string) => `Move ${name} down`,
    removeStatus: (name: string) => `Remove ${name}`,
    top: ['Inbox', 'My tasks', 'Team tasks', 'Today', 'All projects', 'Triage'],
    hideItem: 'Hide item',
    restore: (name: string) => `Restore ${name}`,
    customColor: 'Choose custom color',
    createLabel: 'Create label',
    editLabel: (name: string) => `Edit ${name}`,
    deleteLabel: 'Delete label',
    label: 'Supplier',
  },
  ar: {
    statusName: 'اسم الحالة',
    newStatus: 'اسم الحالة الجديدة',
    bucketFor: (name: string) => `فئة ${name}`,
    up: (name: string) => `نقل ${name} للأعلى`,
    down: (name: string) => `نقل ${name} للأسفل`,
    removeStatus: (name: string) => `إزالة ${name}`,
    top: ['البريد الوارد', 'مهامي', 'مهام الفريق', 'اليوم', 'جميع المشاريع', 'الفرز'],
    hideItem: 'إخفاء العنصر',
    restore: (name: string) => `استعادة ${name}`,
    customColor: 'اختر لونًا مخصصًا',
    createLabel: 'إنشاء تصنيف',
    editLabel: (name: string) => `تعديل ${name}`,
    deleteLabel: 'حذف التسمية',
    label: 'المورّد',
  },
};

const failed = {
  en: { title: "Couldn't load this", retry: 'Try again', reset: 'Reset to system default' },
  ar: {
    title: 'تعذّر تحميل هذا',
    retry: 'حاول مرة أخرى',
    reset: 'إعادة ضبط الإعدادات الافتراضية للنظام',
  },
};

const TOP_IDS = [
  'builtin:inbox',
  'builtin:my-issues',
  'builtin:team-tasks',
  'builtin:today',
  'builtin:projects-shortcut',
  'builtin:triage',
];

/**
 * The touch height rule Work screens already have, widened to the Settings
 * window. It is not in the stylesheet yet: these screens must be right with it
 * and without it, so the checks run both ways.
 */
const TOUCH_FLOOR = `@media (pointer: coarse) {
  .portal-flow-settings :where(button, [role='button'], a[href], summary, select, textarea),
  .portal-flow-settings :where(input):not([type='hidden'], [type='checkbox'], [type='radio']) {
    min-height: 44px;
  }
}`;

const PHONE_WIDTHS = [440, 390];

async function expectNoOverflowOnPhones(page: Page, content: Locator): Promise<void> {
  for (const width of PHONE_WIDTHS) {
    await page.setViewportSize({ width, height: 956 });
    await expectNoHorizontalOverflow(page, content);
  }
  await page.setViewportSize({ width: 440, height: 956 });
}

/** Every colour is a 44px target of its own, drawn as a circle. */
async function expectRoundSwatches(swatches: Locator): Promise<void> {
  const drawn = await swatches.evaluateAll((buttons) =>
    buttons.map((button) => {
      const box = (element: Element) => {
        const { left, right, top, bottom, width, height } = element.getBoundingClientRect();
        return { left, right, top, bottom, width, height };
      };
      return { hit: box(button), dot: box(button.querySelector('span') ?? button) };
    })
  );
  expect(drawn.length).toBeGreaterThan(0);
  const size = ({ width, height }: { width: number; height: number }) =>
    `${Math.round(width)}x${Math.round(height)}`;
  const small = drawn.filter(({ hit }) => hit.width < 43.5 || hit.height < 43.5);
  expect.soft([...new Set(small.map(({ hit }) => size(hit)))], 'colours under 44px').toEqual([]);
  const oval = drawn.filter(({ dot }) => Math.abs(dot.width - dot.height) > 0.5);
  expect.soft([...new Set(oval.map(({ dot }) => size(dot)))], 'colours drawn oval').toEqual([]);
  const shared = drawn.filter(({ hit }, index) =>
    drawn
      .slice(index + 1)
      .some(
        ({ hit: other }) =>
          hit.left < other.right - 0.5 &&
          other.left < hit.right - 0.5 &&
          hit.top < other.bottom - 0.5 &&
          other.top < hit.bottom - 0.5
      )
  );
  expect.soft(shared.length, 'colour targets that share a pixel').toBe(0);
}

/** The items of a list in the order they are drawn, read from their "up" buttons. */
async function drawnOrder(content: Locator, names: string[]): Promise<string[]> {
  const tops = await Promise.all(
    names.map(async (name) => ({
      name,
      top: (await content
        .getByRole('button', { name: `Move ${name} up`, exact: true })
        .boundingBox())!.y,
    }))
  );
  return tops.sort((a, b) => a.top - b.top).map(({ name }) => name);
}

interface SentGroup {
  id: string;
  itemIds: string[];
  visible: boolean;
  collapsed: boolean;
}
interface SentItem {
  id: string;
  visible: boolean;
  groupId?: string;
}

const sidebarSent = (body: Record<string, unknown> | null) => {
  const { sidebar_preferences: sidebar, ...rest } = body ?? {};
  return {
    rest,
    sidebar: JSON.parse(String(sidebar)) as {
      topLevelItemIds: string[];
      groupOrder: string[];
      groups: SentGroup[];
      items: SentItem[];
    },
  };
};

for (const language of MOBILE_LANGUAGES) {
  const text = copy[language];
  const rtl = language === 'ar';

  test(`Statuses show whole names and separate colours (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const { content, writes } = await openFlowSettings(page, context, 'statuses', { language });
    const names = content.getByRole('textbox', { name: text.statusName, exact: true });
    await expect(names).toHaveCount(STATUS_TEMPLATE.length);
    await captureMobile(page, 'flow-settings-statuses');

    for (const [index, { name }] of STATUS_TEMPLATE.entries()) {
      const input = names.nth(index);
      await expect(input).toHaveValue(name);
      const { width, scrollWidth, clientWidth } = await input.evaluate((element) => ({
        width: element.getBoundingClientRect().width,
        scrollWidth: element.scrollWidth,
        clientWidth: element.clientWidth,
      }));
      expect.soft(width, `"${name}" has room for a real name`).toBeGreaterThanOrEqual(180);
      expect.soft(scrollWidth, `"${name}" is shown whole`).toBeLessThanOrEqual(clientWidth);
      await expect.soft(input).toHaveAttribute('dir', 'auto');
      await expect.soft(input).toHaveCSS('text-align', rtl ? 'right' : 'left');
      // The name starts beside its dot, on the reading side.
      const dot = (await input.locator('xpath=preceding-sibling::span').boundingBox())!;
      const field = (await input.boundingBox())!;
      if (rtl) expect.soft(dot.x).toBeGreaterThan(field.x + field.width - 1);
      else expect.soft(dot.x + dot.width).toBeLessThan(field.x + 1);
    }
    await expect
      .soft(content.getByRole('textbox', { name: text.newStatus }))
      .toHaveAttribute('dir', 'auto');

    const swatches = content.locator('button[aria-pressed]');
    for (const floor of [false, true]) {
      if (floor) await page.addStyleTag({ content: TOUCH_FLOOR });
      await expectRoundSwatches(swatches);
      for (const { name } of STATUS_TEMPLATE) {
        for (const label of [text.up(name), text.down(name), text.removeStatus(name)]) {
          await expectTapTarget(content.getByRole('button', { name: label, exact: true }));
        }
        await expectWithinWidth(content.getByRole('combobox', { name: text.bucketFor(name) }));
      }
      await expectNoOverflowOnPhones(page, content);
    }
    expect(writes).toEqual([]);
  });

  test(`Sidebar items have move buttons and room for their names (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const { content, writes } = await openFlowSettings(page, context, 'sidebar', { language });
    await captureMobile(page, 'flow-settings-sidebar');
    await content
      .getByText(text.top[0], { exact: true })
      .evaluate((element) => element.closest('section')?.scrollIntoView({ block: 'start' }));
    await captureMobile(page, 'flow-settings-sidebar-items');

    for (const floor of [false, true]) {
      if (floor) await page.addStyleTag({ content: TOUCH_FLOOR });
      for (const name of text.top) {
        await expectStartVisible(content.getByText(name, { exact: true }));
        await expectTapTarget(content.getByRole('button', { name: text.up(name), exact: true }));
        await expectTapTarget(content.getByRole('button', { name: text.down(name), exact: true }));
      }
      for (const hide of await content.getByRole('button', { name: text.hideItem }).all()) {
        await expectTapTarget(hide);
      }
      await expectNoOverflowOnPhones(page, content);
    }
    // The name is on the reading side and the buttons at the end.
    const name = await charBox(content.getByText(text.top[1], { exact: true }), 0);
    const up = (await content
      .getByRole('button', { name: text.up(text.top[1]), exact: true })
      .boundingBox())!;
    if (rtl) expect(up.x + up.width).toBeLessThan(name.left);
    else expect(up.x).toBeGreaterThan(name.right);
    // Nothing on the page may look like a drag handle: there is no drag here.
    await expect(content.locator('svg.lucide-grip-vertical')).toHaveCount(0);
    expect(writes).toEqual([]);
  });

  test(`Labels have separate colours and full size buttons (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const { content, writes } = await openFlowSettings(page, context, 'labels', { language });
    const edit = content.getByRole('button', { name: text.editLabel(text.label), exact: true });
    await expect(edit).toBeVisible();
    await captureMobile(page, 'flow-settings-labels');

    const custom = content.getByRole('button', { name: text.customColor, exact: true });
    const swatches = content.locator('button[aria-pressed]');
    for (const floor of [false, true]) {
      if (floor) await page.addStyleTag({ content: TOUCH_FLOOR });
      await expectRoundSwatches(custom.or(swatches));
      await expectTapTarget(edit);
      await expectTapTarget(content.getByRole('button', { name: text.deleteLabel }).first());
      await expectTapTarget(content.getByRole('button', { name: text.createLabel }));
      await expectNoOverflowOnPhones(page, content);
    }
    await edit.tap();
    await expectRoundSwatches(swatches);
    await captureMobile(page, 'flow-settings-label-edit');
    await expectNoOverflowOnPhones(page, content);
    expect(writes).toEqual([]);
  });

  test(`The recycle bin shows whole project names (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const { content, writes } = await openFlowSettings(page, context, 'bin', { language });
    await expect(content.getByText(BIN_PROJECTS[0].name!, { exact: true })).toBeVisible();
    await captureMobile(page, 'flow-settings-bin');
    for (const { name = '' } of BIN_PROJECTS) {
      const label = content.getByText(name, { exact: true });
      const cut = await label.evaluate(
        (element) =>
          element.scrollWidth > element.clientWidth ||
          element.scrollHeight > element.clientHeight + 1
      );
      expect.soft(cut, `"${name}" is cut off`).toBe(false);
      await expectStartVisible(label);
      await expect.soft(label).toHaveAttribute('dir', 'auto');
      await expectTapTarget(content.getByRole('button', { name: text.restore(name) }));
    }
    await expectNoOverflowOnPhones(page, content);

    await content
      .getByRole('button', { name: text.restore(BIN_PROJECTS[1].name!), exact: true })
      .tap();
    await expect
      .poll(() => writes)
      .toEqual([{ call: 'PUT /flow/project/v2/projects/archived/restore', body: { id: '32' } }]);
  });
}

test('One colour tap changes only that status, and only after Save', async ({ page, context }) => {
  const { content, writes } = await openFlowSettings(page, context, 'statuses');
  const row = content.getByRole('listitem').nth(1);
  const color = row.getByRole('button', { name: 'Choose #ef4444', exact: true });
  await color.tap();
  await expect(color).toHaveAttribute('aria-pressed', 'true');
  await expect(row.locator('button[aria-pressed="true"]')).toHaveCount(1);
  expect(writes).toEqual([]);

  await content.getByRole('button', { name: 'Save template' }).tap();
  await expect(content.getByRole('button', { name: 'Save template' })).toBeDisabled();
  expect(writes).toEqual([
    {
      call: 'PUT /flow/status/v2/status-template',
      body: {
        statuses: [
          {
            name: 'Backlog',
            bucket: 'backlog',
            legacy_status: 'backlog',
            color: '#8b5cf6',
            sort_order: 0,
          },
          {
            name: 'In Progress',
            bucket: 'active',
            legacy_status: 'in_progress',
            color: '#ef4444',
            sort_order: 10,
          },
          { name: 'قيد المراجعة', bucket: 'active', color: '#f97316', sort_order: 20 },
          { name: 'Done', bucket: 'done', legacy_status: 'done', color: '#22c55e', sort_order: 30 },
        ],
      },
    },
  ]);
});

test('Every status control works from the keyboard', async ({ page, context }) => {
  const { content, writes } = await openFlowSettings(page, context, 'statuses');
  const press = async (name: string, key: string): Promise<void> => {
    await content.getByRole('button', { name, exact: true }).focus();
    await page.keyboard.press(key);
  };
  const row = content.getByRole('listitem').nth(1);
  await row.getByRole('textbox').fill('Doing');
  await row.getByRole('combobox').selectOption('backlog');
  await row.getByRole('button', { name: 'Choose #ec4899', exact: true }).focus();
  await page.keyboard.press('Space');
  await press('Move Doing up', 'Enter');
  await press('Move Backlog down', 'Space');
  await press('Remove قيد المراجعة', 'Enter');
  expect(writes).toEqual([]);
  await press('Save template', 'Enter');
  await expect.poll(() => writes.length).toBe(1);
  expect(writes[0].body).toEqual({
    statuses: [
      { name: 'Doing', bucket: 'backlog', color: '#ec4899', sort_order: 0 },
      {
        name: 'Backlog',
        bucket: 'backlog',
        legacy_status: 'backlog',
        color: '#8b5cf6',
        sort_order: 10,
      },
      { name: 'Done', bucket: 'done', legacy_status: 'done', color: '#22c55e', sort_order: 20 },
    ],
  });
});

test('A tap moves one sidebar item, saves it once and keeps it after a reload', async ({
  page,
  context,
}) => {
  const names = copy.en.top;
  const { content, writes, reopen } = await openFlowSettings(page, context, 'sidebar');
  await expect(content.getByRole('button', { name: 'Move Inbox up' })).toBeDisabled();
  await expect(content.getByRole('button', { name: 'Move Triage down' })).toBeDisabled();

  await content.getByRole('button', { name: 'Move My tasks up' }).tap();
  const moved = ['My tasks', 'Inbox', 'Team tasks', 'Today', 'All projects', 'Triage'];
  await expect.poll(() => drawnOrder(content, names)).toEqual(moved);
  await expect(content.getByRole('status')).toHaveText('My tasks moved to position 1 of 6');
  // The first item cannot go further up, so focus lands on its other button.
  await expect(content.getByRole('button', { name: 'Move My tasks up' })).toBeDisabled();
  await expect(content.getByRole('button', { name: 'Move My tasks down' })).toBeFocused();

  await expect.poll(() => writes.length).toBe(1);
  expect(writes[0].call).toBe('PUT /flow/setting/v1/settings');
  const { rest, sidebar } = sidebarSent(writes[0].body);
  expect(rest).toEqual({
    task_assigned: true,
    task_comments: false,
    mentions: true,
    status_changes: true,
    weekly_digest: false,
    email_notifications: true,
  });
  expect(sidebar.topLevelItemIds).toEqual([TOP_IDS[1], TOP_IDS[0], ...TOP_IDS.slice(2)]);

  // Inside a group: only that group changes.
  await content.getByRole('button', { name: 'Move Cycles down' }).tap();
  await expect.poll(() => writes.length).toBe(2);
  const second = sidebarSent(writes[1].body).sidebar;
  const plan = (groups: SentGroup[]) => groups.find(({ id }) => id === 'plan')!.itemIds;
  expect(plan(second.groups)).toEqual([
    'builtin:roadmap',
    'builtin:milestones',
    'builtin:cycles',
    'builtin:timeline',
    'builtin:calendar',
    'builtin:views',
    'builtin:archive',
  ]);
  const otherGroups = (groups: SentGroup[]) =>
    groups
      .filter(({ id }) => id !== 'plan')
      .map(({ id, itemIds, visible, collapsed }) => ({ id, itemIds, visible, collapsed }));
  expect(otherGroups(second.groups)).toEqual(otherGroups(sidebar.groups));
  expect(second.groupOrder).toEqual(sidebar.groupOrder);
  const items = (rows: SentItem[]) =>
    rows.map(({ id, visible, groupId }) => ({ id, visible, groupId }));
  expect(items(second.items)).toEqual(items(sidebar.items));
  expect(second.topLevelItemIds).toEqual(sidebar.topLevelItemIds);

  await reopen();
  await expect.poll(() => drawnOrder(content, names)).toEqual(moved);
  expect(writes).toHaveLength(2);
});

test('Moving a sidebar item from the keyboard keeps focus on it', async ({ page, context }) => {
  const names = copy.en.top;
  const { content, writes } = await openFlowSettings(page, context, 'sidebar');
  const down = content.getByRole('button', { name: 'Move Inbox down' });
  await down.focus();
  await page.keyboard.press('Enter');
  await expect
    .poll(() => drawnOrder(content, names))
    .toEqual(['My tasks', 'Inbox', 'Team tasks', 'Today', 'All projects', 'Triage']);
  await expect(down).toBeFocused();
  await page.keyboard.press('Space');
  await expect
    .poll(() => drawnOrder(content, names))
    .toEqual(['My tasks', 'Team tasks', 'Inbox', 'Today', 'All projects', 'Triage']);
  await expect(down).toBeFocused();

  // Two quick presses are two saves, and the last one holds both moves.
  await expect.poll(() => writes.length).toBe(2);
  expect(sidebarSent(writes[1].body).sidebar.topLevelItemIds).toEqual([
    TOP_IDS[1],
    TOP_IDS[2],
    TOP_IDS[0],
    ...TOP_IDS.slice(3),
  ]);

  // A key held down repeats. It moves the item once more, not to the end and back.
  await page.keyboard.down('Enter');
  for (let repeat = 0; repeat < 5; repeat += 1) await page.keyboard.down('Enter');
  await page.keyboard.up('Enter');
  await expect
    .poll(() => drawnOrder(content, names))
    .toEqual(['My tasks', 'Team tasks', 'Today', 'Inbox', 'All projects', 'Triage']);
  await expect.poll(() => writes.length).toBe(3);
});

test('A sidebar move that cannot be saved goes back', async ({ page, context }) => {
  const names = copy.en.top;
  const { content, writes } = await openFlowSettings(page, context, 'sidebar');
  await page.route('**/flow/setting/v1/settings', (route) =>
    route.fulfill({ status: 500, json: { error: 'unavailable' } })
  );
  await content.getByRole('button', { name: 'Move Today up' }).tap();
  await expect(
    page.getByText('Sidebar could not be saved. Check your connection and try again.')
  ).toBeVisible();
  await expect.poll(() => drawnOrder(content, names)).toEqual(names);
  expect(writes.length).toBeGreaterThanOrEqual(1);
});

/** A sidebar its owner has changed: a hidden item, a custom group and another group order. */
const CUSTOM_SIDEBAR = {
  version: 1,
  topLevelItemIds: [
    'builtin:my-issues',
    'builtin:inbox',
    'builtin:projects-shortcut',
    'builtin:triage',
  ],
  groupOrder: ['custom:1', 'time', 'projects', 'plan', 'team'],
  groups: [
    {
      id: 'custom:1',
      kind: 'custom',
      label: 'Weekly review with the Hamra branch',
      icon: 'bell',
      color: '#f97316',
      itemIds: ['builtin:team-tasks', 'builtin:today'],
      visible: true,
      collapsed: true,
    },
    {
      id: 'plan',
      kind: 'system',
      label: 'flow.shell.plan',
      icon: 'map',
      itemIds: [
        'builtin:calendar',
        'builtin:roadmap',
        'builtin:cycles',
        'builtin:milestones',
        'builtin:timeline',
        'builtin:views',
        'builtin:archive',
      ],
      visible: false,
      collapsed: false,
    },
  ],
  items: [
    {
      id: 'builtin:triage',
      kind: 'builtin',
      label: 'flow.shell.triage',
      route: '/flow/triage',
      icon: 'eye',
      visible: false,
    },
    {
      id: 'builtin:team-tasks',
      kind: 'builtin',
      label: 'flow.shell.teamTasks',
      route: '/flow/team-tasks',
      icon: 'users',
      groupId: 'custom:1',
      visible: true,
    },
    {
      id: 'builtin:today',
      kind: 'builtin',
      label: 'flowNav.focusToday',
      route: '/flow/today',
      icon: 'sun',
      groupId: 'custom:1',
      visible: true,
    },
  ],
};

test('Moving one item leaves the rest of a customised sidebar as it was', async ({
  page,
  context,
}) => {
  const { content, writes } = await openFlowSettings(page, context, 'sidebar', {
    sidebarPreferences: JSON.stringify(CUSTOM_SIDEBAR),
  });
  // The name of a custom group has a line of its own above its buttons.
  const [group] = CUSTOM_SIDEBAR.groups;
  const name = content.getByText(group.label, { exact: true });
  const nameBox = (await name.boundingBox())!;
  const edit = content.getByRole('button', { name: 'Edit group' });
  expect((await edit.boundingBox())!.y).toBeGreaterThanOrEqual(nameBox.y + nameBox.height);
  await expect(content.getByRole('button', { name: 'Show item' })).toHaveCount(1);

  await content.getByRole('button', { name: 'Move Today up', exact: true }).tap();
  await expect.poll(() => writes.length).toBe(1);
  const { rest, sidebar } = sidebarSent(writes[0].body);
  expect(rest).toEqual({
    task_assigned: true,
    task_comments: false,
    mentions: true,
    status_changes: true,
    weekly_digest: false,
    email_notifications: true,
  });
  expect(sidebar.topLevelItemIds.filter((id) => id !== 'builtin:today')).toEqual(
    CUSTOM_SIDEBAR.topLevelItemIds
  );
  expect(sidebar.topLevelItemIds).toHaveLength(CUSTOM_SIDEBAR.topLevelItemIds.length);
  expect(sidebar.groupOrder).toEqual(CUSTOM_SIDEBAR.groupOrder);
  const sent = (rows: { id: string }[], id: string) => rows.find((row) => row.id === id);
  expect(sent(sidebar.groups, 'custom:1')).toMatchObject({
    ...group,
    itemIds: ['builtin:today', 'builtin:team-tasks'],
  });
  expect(sent(sidebar.groups, 'plan')).toMatchObject(CUSTOM_SIDEBAR.groups[1]);
  for (const item of CUSTOM_SIDEBAR.items) {
    expect(sent(sidebar.items, item.id)).toMatchObject(item);
  }
  expect(sidebar.items.filter(({ visible }) => !visible).map(({ id }) => id)).toEqual([
    'builtin:triage',
  ]);
});

for (const language of MOBILE_LANGUAGES) {
  test(`A sidebar that could not be loaded cannot be changed (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const text = failed[language];
    const { content, writes, reopen } = await openFlowSettings(page, context, 'sidebar', {
      language,
      sidebarPreferences: JSON.stringify(CUSTOM_SIDEBAR),
    });
    let broken = true;
    await page.route('**/flow/setting/v1/settings', (route) =>
      broken ? route.fulfill({ status: 500, json: { error: 'unavailable' } }) : route.fallback()
    );
    await reopen();
    await expect(content.getByRole('alert')).toContainText(text.title);
    await captureMobile(page, 'flow-settings-sidebar-load-failed');
    await expect(content.getByRole('button', { name: text.reset })).toHaveCount(0);
    await expect(content.getByRole('button', { name: copy[language].hideItem })).toHaveCount(0);
    const retry = content.getByRole('button', { name: text.retry, exact: true });
    await expectTapTarget(retry);
    await expectNoOverflowOnPhones(page, content);

    broken = false;
    await retry.tap();
    await expect(content.getByText(CUSTOM_SIDEBAR.groups[0].label, { exact: true })).toBeVisible();
    await expect(content.getByRole('alert')).toHaveCount(0);
    expect(writes).toEqual([]);
  });
}

test('Focus stays on the item when its move cannot be saved', async ({ page, context }) => {
  const { content } = await openFlowSettings(page, context, 'sidebar', {
    sidebarPreferences: JSON.stringify(CUSTOM_SIDEBAR),
  });
  let answer: () => void = () => undefined;
  await page.route('**/flow/setting/v1/settings', async (route) => {
    await new Promise<void>((resolve) => {
      answer = resolve;
    });
    await route.fulfill({ status: 500, json: { error: 'unavailable' } });
  });
  const button = (name: string) => content.getByRole('button', { name, exact: true });
  const cases = [
    // In a longer list, then to either end of a list of two.
    { press: 'Move Inbox up', during: 'Move Inbox down', after: 'Move Inbox down' },
    { press: 'Move Today up', during: 'Move Today down', after: 'Move Today up' },
    { press: 'Move Team tasks down', during: 'Move Team tasks up', after: 'Move Team tasks down' },
  ];
  for (const { press, during, after } of cases) {
    await button(press).focus();
    const sending = page.waitForRequest((request) => request.method() === 'PUT');
    await page.keyboard.press('Enter');
    await sending;
    await expect(button(during)).toBeFocused();
    answer();
    await expect(button(press)).toBeEnabled();
    await expect.soft(button(after), `after "${press}" failed`).toBeFocused();
  }
});

test('A label takes the colour that was tapped', async ({ page, context }) => {
  const { content, writes } = await openFlowSettings(page, context, 'labels');
  await content.getByRole('textbox', { name: 'Label name' }).fill('Kitchen');
  await content.getByRole('button', { name: 'Choose color #eab308', exact: true }).tap();
  expect(writes).toEqual([]);
  await content.getByRole('button', { name: 'Create label' }).tap();
  await expect
    .poll(() => writes)
    .toEqual([{ call: 'POST /flow/label/v2/labels', body: { name: 'Kitchen', color: '#eab308' } }]);
});

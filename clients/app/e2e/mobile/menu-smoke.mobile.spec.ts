import { test, expect } from '../fixtures';
import { MENU_LONG_ITEM_ID, menuUrl, stubMenuWorkspace, type MenuWorkspace } from './support/menu';
import {
  expectNoFailures,
  expectSmokeScreen,
  recordFailures,
  type SmokeScreen,
} from './support/smoke';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

type Screen = SmokeScreen<MenuWorkspace>;

const screens: Screen[] = [
  { path: '/menus', heading: 'Overview', shows: () => '18426' },
  { path: '/menus/items', heading: 'Menu', shows: (menu) => menu.categories[14].name },
  { path: '/create-item', heading: 'Create Menu Item', offers: (menu) => menu.categories[0].name },
  { path: '/menus/studio', heading: 'Menu Studio', shows: (menu) => menu.presets[0].name },
  { path: '/menus/reviews', heading: 'Reviews', shows: (menu) => menu.reviews[0].comment },
  {
    path: '/menus/promos',
    heading: 'Promos & Loyalty',
    shows: (menu) => menu.stampCards[0].title,
  },
  { path: '/create-banner', heading: 'Create Banner' },
  { path: '/menus/qr-codes', heading: 'QR Codes', shows: (menu) => menu.tables[0].label },
  {
    path: '/menus/qr-codes/create',
    heading: 'QR Code Generator',
    offers: (menu) => menu.branches[0].name,
  },
  { path: '/menus/analytics', heading: 'Analytics', shows: () => '1127' },
  { path: '/menus/settings', heading: 'Settings', offers: (menu) => menu.branches[0].name },
  { path: '/orders', heading: 'Orders', shows: (menu) => `#${menu.orders[0].id}` },
];

const arabicScreens: Screen[] = [
  { path: '/menus', heading: 'نظرة عامة', shows: () => '18426' },
  {
    path: '/menus/promos',
    heading: 'العروض والولاء',
    shows: (menu) => menu.stampCards[0].title,
  },
];

for (const language of ['en', 'ar'] as const) {
  test.describe(`menu screens in ${language}`, () => {
    for (const screen of language === 'en' ? screens : arabicScreens) {
      test(`${screen.path} opens with its heading and data`, async ({ page, context }) => {
        const unstubbed = await recordUnstubbedCalls(context);
        const failures = recordFailures(page);
        const menu = await stubMenuWorkspace(page, context, { language });
        await page.goto(menuUrl(screen.path));

        await expect(page.locator('html')).toHaveAttribute(
          'dir',
          language === 'ar' ? 'rtl' : 'ltr'
        );
        await expectSmokeScreen(page, screen, menu);
        await expectNoUnstubbedCalls(page, unstubbed);
        await expectNoFailures(page, failures);
      });
    }
  });
}

// These two prove their data in filled fields, which the shared check does not
// read. Pages also has two headings of the same name.
const editors = [
  {
    path: `/create-item?itemId=${MENU_LONG_ITEM_ID}`,
    heading: 'Edit Menu Item',
    level: 2,
    field: 'Name *',
    value: (menu: MenuWorkspace) => menu.items.find((item) => item.id === MENU_LONG_ITEM_ID)?.name,
  },
  {
    path: '/menus/pages',
    heading: 'Pages',
    level: 1,
    field: 'Instagram',
    value: (menu: MenuWorkspace) => menu.config.content?.about?.socials?.instagram,
  },
];

for (const editor of editors) {
  test(`${editor.path} opens with its fields filled`, async ({ page, context }) => {
    const unstubbed = await recordUnstubbedCalls(context);
    const failures = recordFailures(page);
    const menu = await stubMenuWorkspace(page, context);
    await page.goto(menuUrl(editor.path));

    const main = page.getByRole('main').last();
    const { heading, level } = editor;
    await expect(main.getByRole('heading', { name: heading, level, exact: true })).toBeVisible();
    await expect(main.getByLabel(editor.field, { exact: true })).toHaveValue(
      editor.value(menu) ?? 'missing from the stubs'
    );
    await expectNoUnstubbedCalls(page, unstubbed);
    await expectNoFailures(page, failures);
  });
}

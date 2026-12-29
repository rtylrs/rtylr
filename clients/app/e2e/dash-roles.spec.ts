import {
  encodeListPermissionCatalogResponse,
  encodeListRolesResponse,
} from '@voxire/voxie/hub/permission/v1/types';
import { expect, test } from './fixtures';
import { PORTAL_URL, stubPortalSession } from './portal-session';
import { captureForPR } from './support/screenshot';

for (const [language, title, add, create, permissions] of [
  ['en', 'Roles', 'New role', 'Create role', 'Permissions'],
  ['ar', 'الأدوار', 'دور جديد', 'إنشاء دور', 'الأذونات'],
]) {
  test(`distinguishes roles from the permissions they grant in ${language}`, async ({
    page,
    context,
  }) => {
    await stubPortalSession(page, context, { isOwner: true });
    await context.addCookies([{ name: 'language', value: language, url: PORTAL_URL }]);
    await page.route('**/hub/permission/v1/roles**', (route) =>
      route.fulfill({
        json: encodeListRolesResponse({
          roles: [{ id: '12', name: 'Shift lead', appId: 'dash', permissions: ['hub:team:view'] }],
        }),
      })
    );
    await page.route('**/hub/permission/v1/permissions**', (route) =>
      route.fulfill({
        json: encodeListPermissionCatalogResponse({
          permissions: [{ key: 'hub:team:view', appId: 'dash', resource: 'team', action: 'view' }],
        }),
      })
    );
    // The management route checks access before loading, so enter via the signed-in sidebar.
    await page.goto(PORTAL_URL);
    const phone = page.viewportSize()!.width <= 900;
    if (phone) {
      await page
        .getByRole('button', {
          name: language === 'ar' ? 'إظهار قائمة التنقل أو إخفاؤها' : 'Toggle navigation menu',
        })
        .click();
    }
    const nav = page.locator(phone ? '#portal-mobile-navigation' : '#portal-app-navigation');
    await nav.getByRole('link', { name: title, exact: true }).click();
    await expect(page.getByRole('heading', { name: title, exact: true }).first()).toBeVisible();
    const table = page.getByRole('table', { name: title });
    await expect(table).toContainText('Shift lead');
    await expect(table.getByRole('columnheader', { name: permissions })).toBeAttached();
    const width = page.viewportSize()!.width;
    await captureForPR(page, `dash-roles-${language}-${width}`);
    await page.getByRole('button', { name: add }).click();
    const dialog = page.getByRole('dialog', { name: create });
    await expect(dialog.getByRole('group', { name: permissions })).toBeVisible();
    await captureForPR(page, `dash-roles-create-${language}-${width}`);
    await page.keyboard.press('Escape');
    if (language === 'en') {
      await table.getByRole('button', { name: 'Edit Shift lead' }).click();
      await expect(page.getByRole('dialog', { name: 'Edit role' })).toBeVisible();
      await page.keyboard.press('Escape');
    }
    for (const size of [390, 1024]) {
      await page.setViewportSize({ width: size, height: 844 });
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth - document.documentElement.clientWidth
        )
      ).toBe(0);
    }
  });
}

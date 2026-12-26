import { encodeListPermissionCatalogResponse } from '@voxire/voxie/hub/permission/v1/types';
import ar from '../src/locales/ar/common.json' with { type: 'json' };
import en from '../src/locales/en/common.json' with { type: 'json' };
import { expect, test } from './fixtures';
import { PORTAL_URL, stubPortalSession } from './portal-session';
import { captureForPR } from './support/screenshot';

for (const language of ['en', 'ar']) {
  test(`selecting a MENU category editor keeps item and media editing separate (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    await stubPortalSession(page, context, { isOwner: true, appIds: ['menu'] });
    await context.addCookies([{ name: 'language', value: language, url: PORTAL_URL }]);
    await page.route('**/hub/permission/v1/roles**', (route) =>
      route.fulfill({ json: { roles: [] } })
    );
    await page.route('**/hub/permission/v1/permissions**', (route) =>
      route.fulfill({
        json: encodeListPermissionCatalogResponse({
          permissions: ['branding', 'categories', 'items', 'media', 'menus'].map((resource) => ({
            appId: 'menu',
            key: `menu:${resource}:edit`,
            resource,
            action: 'edit',
          })),
        }),
      })
    );
    // The management guard reads the signed-in user before entering /roles.
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(PORTAL_URL);
    await page.locator('#portal-app-navigation a[href="/roles"]').click();
    const copy = language === 'en' ? en : ar;
    await page
      .getByRole('button', { name: copy.permissionProfiles.new, exact: true })
      .first()
      .click();
    await page.setViewportSize({ width: language === 'en' ? 1024 : 390, height: 900 });
    await page.locator('#permission-profile-app').selectOption('menu');
    const category = page.getByRole('button', { name: /menu:categories:edit/ });
    await category.click();
    await expect(category).toHaveAttribute('aria-pressed', 'true');
    for (const resource of ['items', 'media', 'menus']) {
      await expect(
        page.getByRole('button', { name: new RegExp(`menu:${resource}:edit`) })
      ).toHaveAttribute('aria-pressed', 'false');
    }
    await captureForPR(page, `menu-permissions-${language}`);
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth
      )
    ).toBe(0);
  });
}

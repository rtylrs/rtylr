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
        json: {
          permissions: ['branding', 'categories', 'items', 'media', 'menus'].map((resource) => ({
            app_id: 'menu',
            key: `menu:${resource}:edit`,
            resource,
            action: 'edit',
          })),
        },
      })
    );
    await page.setViewportSize({ width: language === 'en' ? 1024 : 390, height: 900 });
    await page.goto(`${PORTAL_URL}/roles?create=1`);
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

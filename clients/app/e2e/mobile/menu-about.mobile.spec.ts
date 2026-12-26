import {
  decodeSaveMenuProfileDraftRequest,
  encodeSaveMenuProfileDraftResponse,
} from '@voxire/voxie/hub/menu/v1/types';
import { test, expect } from '../fixtures';
import { captureMobile, expectNoHorizontalOverflow } from './support/checks';
import { menuUrl, stubMenuWorkspace } from './support/menu';
import { MOBILE_LANGUAGES } from './support/session';

for (const language of MOBILE_LANGUAGES) {
  test(`About saves Arabic alongside the original menu (${language})`, async ({ page, context }) => {
    const menu = await stubMenuWorkspace(page, context, { language });
    const original = menu.config.content?.about;
    const ar = { story: 'نحمّص القهوة كل يوم', hours: 'يوميًا من ٧ إلى ١٩', address: 'شارع المرفأ' };
    let saved = '';
    await page.route('**/hub/menu/v1/branding/profile**', async (route) => {
      if (route.request().method() !== 'PUT') return route.fallback();
      const body = decodeSaveMenuProfileDraftRequest(route.request().postDataJSON());
      saved = body.draftConfigJson ?? '';
      menu.config = JSON.parse(saved);
      return route.fulfill({
        json: encodeSaveMenuProfileDraftResponse({ profile: { draftConfigJson: saved } }),
      });
    });
    await page.goto(menuUrl('/menus/pages'));
    for (const [field, value] of Object.entries(ar)) {
      const input = page.locator(`#about-${field}-ar`);
      await expect(input).toHaveCSS('direction', 'rtl');
      await input.fill(value);
    }
    await page.locator('#about-hours-ar').evaluate((node) => node.scrollIntoView({ block: 'center' }));
    await captureMobile(page, 'menu-about');
    await expectNoHorizontalOverflow(page);
    await page.getByRole('button', { name: language === 'ar' ? 'حفظ' : 'Save', exact: true }).click();
    await expect.poll(() => saved).not.toBe('');
    expect(JSON.parse(saved).content.about).toMatchObject({ ...original, translations: { ar } });
    await page.reload();
    for (const [field, value] of Object.entries(ar)) {
      await expect(page.locator(`#about-${field}-ar`)).toHaveValue(value);
    }
  });
}

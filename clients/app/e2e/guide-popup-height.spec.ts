import { encodeGetMyContactResponse } from '@voxire/voxie/hr/staff/v1/types';
import { encodeLoginHistoryResponse } from '@voxire/voxie/hub/security/v1/types';
import { test, expect } from './fixtures';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './mobile/support/session';

const copy = {
  en: {
    marker: 'Help: Login history',
    title: 'Login history',
    readMore: 'Read more (opens in a new tab)',
    gotIt: 'Got it',
    empty: 'No login activity yet',
  },
  ar: {
    marker: 'مساعدة: سجل تسجيل الدخول',
    title: 'سجل تسجيل الدخول',
    readMore: 'اقرأ المزيد (يفتح في علامة تبويب جديدة)',
    gotIt: 'فهمت',
    empty: 'لا يوجد نشاط تسجيل دخول بعد',
  },
};

// The viewport is fixed here, so the 390px project would only repeat the run.
test.beforeEach(() => {
  test.skip(test.info().project.name === 'chromium-390', 'the width is set in this file');
});

for (const height of [900, 600]) {
  for (const language of MOBILE_LANGUAGES) {
    const text = copy[language];

    test(`a tall guide pop-up keeps its actions on screen (1280x${height}, ${language})`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width: 1280, height });
      await stubMobileSession(page, context, { language });
      await page.route('**/hr/staff/v1/staff/me/contact', (route) =>
        route.fulfill({ json: encodeGetMyContactResponse({ hasRecord: false }) })
      );
      await page.route('**/hub/security/v1/login-history**', (route) =>
        route.fulfill({ json: encodeLoginHistoryResponse({ history: [], total: 0 }) })
      );
      await page.goto(`${PORTAL_URL}/settings/account`);
      // The first visit waits for the dev server to compile the page.
      await expect(page.getByText(text.empty, { exact: true })).toBeVisible({ timeout: 40_000 });
      await expect(page.locator('input#email')).toHaveValue('sam@example.test');

      const marker = page.getByRole('button', { name: text.marker, exact: true });
      // Retried, as a late layout shift can move the marker after the scroll.
      await expect(async () => {
        await marker.evaluate((element) => element.scrollIntoView({ block: 'center' }));
        const box = await marker.boundingBox();
        expect(Math.abs((box?.y ?? 0) - height / 2), 'the marker is mid-screen').toBeLessThan(60);
      }).toPass();
      await marker.click();

      const popup = page.getByRole('dialog', { name: text.title, exact: true });
      const readMore = popup.getByRole('link', { name: text.readMore, exact: true });
      const gotIt = popup.getByRole('button', { name: text.gotIt, exact: true });
      await expect(popup).toBeFocused();
      await expect(readMore).toBeInViewport({ ratio: 1 });
      await expect(gotIt).toBeInViewport({ ratio: 1 });

      const body = popup.getByRole('group', { name: text.title, exact: true });
      await page.keyboard.press('Tab');
      await expect(body).toBeFocused();
      await expect(body).not.toHaveCSS('outline-style', 'none');
      await page.keyboard.press('End');
      await expect
        .poll(() =>
          body.evaluate(
            (element) => element.scrollHeight - element.scrollTop - element.clientHeight
          )
        )
        .toBeLessThanOrEqual(1);
      await expect(readMore).toBeInViewport({ ratio: 1 });
      await expect(gotIt).toBeInViewport({ ratio: 1 });
    });
  }
}

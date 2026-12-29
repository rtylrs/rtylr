import { encodeResolveMyFeaturesResponse } from '@voxire/voxie/hub/feature/v1/types';
import { encodeGetSecurityStateResponse } from '@voxire/voxie/hub/security/v1/types';
import { expect, test } from '../fixtures';
import { expectFitsViewport, expectNoHorizontalOverflow } from './support/checks';
import { stubRead } from './support/reads';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './support/session';

test.use({ viewport: { width: 390, height: 844 } });

const copy = {
  en: {
    personal: 'Help: Set up an authenticator',
    policy: 'Help: Business verification policy',
    docs: 'https://docs.rtylr.com/guide/hub/security/#organization',
  },
  ar: {
    personal: 'مساعدة: إعداد تطبيق المصادقة',
    policy: 'مساعدة: سياسة التحقق في النشاط',
    docs: 'https://docs.rtylr.com/ar/guide/hub/security/#organization',
  },
};

for (const language of MOBILE_LANGUAGES) {
  for (const isOwner of [true, false]) {
    test(`security guidance respects ${isOwner ? 'owner' : 'member'} access (${language})`, async ({
      page,
      context,
    }) => {
      const text = copy[language];
      const leaks: string[] = [];
      page.on('response', (response) => {
        if (response.status() === 500) leaks.push(response.url());
      });
      await stubMobileSession(page, context, { language, isOwner });
      await page.route('**/hub/feature/v1/features/me', (route) =>
        route.fulfill({
          json: encodeResolveMyFeaturesResponse({
            features: { 'app.guide.allAreas': { enabled: true } },
          }),
        })
      );
      await stubRead(page, '/hub/security/v1/state', () =>
        encodeGetSecurityStateResponse({
          state: {
            canManageOrganizationMfa: isOwner,
            mfaEnrolled: true,
            mfaRequired: false,
            organizationMfaEnforced: false,
            twoFactorEnabled: true,
            activeSessions: [],
          },
        })
      );
      await page.goto(`${PORTAL_URL}/security`);
      await expect(page.getByRole('button', { name: text.personal })).toBeVisible({
        timeout: 40000,
      });
      const policy = page.getByRole('button', { name: text.policy });
      if (isOwner) {
        await policy.tap();
        const sheet = page
          .getByRole('dialog')
          .filter({ has: page.locator(`a[href="${text.docs}"]`) })
          .last();
        await expect(sheet).toBeVisible();
        await sheet.evaluate((el) => Promise.all(el.getAnimations().map((a) => a.finished)));
        await expectFitsViewport(sheet);
        await expectNoHorizontalOverflow(page, sheet);
        await page.keyboard.press('Escape');
        await expect(policy).toBeFocused();
      } else {
        await expect(policy).toHaveCount(0);
      }
      expect(leaks).toEqual([]);
    });
  }
}

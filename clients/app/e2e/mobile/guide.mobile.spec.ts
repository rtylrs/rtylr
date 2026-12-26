import { encodeGetMyContactResponse } from '@voxire/voxie/hr/staff/v1/types';
import {
  encodeGetGuidePreferencesResponse,
  encodeSaveGuidePreferencesResponse,
} from '@voxire/voxie/hub/portal/v1/types';
import { encodeLoginHistoryResponse } from '@voxire/voxie/hub/security/v1/types';
import { test, expect, type Page } from '../fixtures';
import { expectFitsViewport, expectNoHorizontalOverflow, expectTapTarget } from './support/checks';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './support/session';

// The narrowest phone the Portal supports, where the pop-up is a bottom sheet.
test.use({ viewport: { width: 390, height: 844 } });

const TOPIC = 'hub.account.login-history';

const copy = {
  en: {
    marker: 'Help: Login history',
    title: 'Login history',
    readMore: 'Read more (opens in a new tab)',
    docs: 'https://docs.rtylr.com/guide/hub/account/#login-history',
    gotIt: 'Got it',
    help: 'Show help markers',
    businessesLink: 'Businesses',
    businessesTitle: 'Businesses',
  },
  ar: {
    marker: 'مساعدة: سجل تسجيل الدخول',
    title: 'سجل تسجيل الدخول',
    readMore: 'اقرأ المزيد (يفتح في علامة تبويب جديدة)',
    docs: 'https://docs.rtylr.com/ar/guide/hub/account/#login-history',
    gotIt: 'فهمت',
    help: 'إظهار علامات المساعدة',
    businessesLink: 'المؤسسات',
    businessesTitle: 'الأنشطة التجارية',
  },
};

/** Keeps dismissals the way the server does, so a later read still has them. */
async function stubGuide(page: Page): Promise<string[]> {
  const dismissed: string[] = [];
  const guide = () => ({ enabled: true, introSeen: true, dismissed });
  await page.route('**/portal/guide', (route) => {
    if (route.request().method() === 'GET') {
      return route.fulfill({ json: encodeGetGuidePreferencesResponse({ guide: guide() }) });
    }
    const change: { dismiss?: string[] } = route.request().postDataJSON();
    dismissed.push(...(change.dismiss ?? []));
    return route.fulfill({ json: encodeSaveGuidePreferencesResponse({ guide: guide() }) });
  });
  return dismissed;
}

for (const language of MOBILE_LANGUAGES) {
  const text = copy[language];

  test(`guide marker from pop-up to Help button (${language})`, async ({ page, context }) => {
    const leaks: string[] = [];
    page.on('response', (response) => {
      if (response.status() === 500) leaks.push(`${response.request().method()} ${response.url()}`);
    });
    await stubMobileSession(page, context, { language });
    const dismissed = await stubGuide(page);
    await page.route('**/hr/staff/v1/staff/me/contact', (route) =>
      route.fulfill({ json: encodeGetMyContactResponse({ hasRecord: false }) })
    );
    await page.route('**/hub/security/v1/login-history**', (route) =>
      route.fulfill({ json: encodeLoginHistoryResponse({ history: [], total: 0 }) })
    );
    // What the Businesses section reads.
    await page.route('**/hub/subscription/v1/{my,billing}', (route) => route.fulfill({ json: {} }));
    await page.goto(`${PORTAL_URL}/settings/account`);

    const marker = page.getByRole('button', { name: text.marker, exact: true });
    // The first visit waits for the dev server to compile the page.
    await expect(marker).toBeVisible({ timeout: 40_000 });
    await marker.tap();

    const popup = page.getByRole('dialog', { name: text.title, exact: true });
    const readMore = popup.getByRole('link', { name: text.readMore, exact: true });
    const gotIt = popup.getByRole('button', { name: text.gotIt, exact: true });
    await expect(readMore).toHaveAttribute('href', text.docs);
    await expect(readMore).toHaveAttribute('target', '_blank');
    // The sheet slides in, so it is measured once it has arrived.
    await popup.evaluate((element) =>
      Promise.all(element.getAnimations().map((animation) => animation.finished))
    );
    await expectTapTarget(popup);
    await expectTapTarget(readMore);
    await expectTapTarget(gotIt);
    await expectFitsViewport(popup);
    await expectNoHorizontalOverflow(page, popup);

    await gotIt.tap();
    await expect(popup).toBeHidden();
    await expect(marker).toHaveCount(0);
    await expect.poll(() => dismissed).toEqual([TOPIC]);

    const help = page.getByRole('button', { name: text.help, exact: true });
    await help.tap();
    await expect(marker).toBeVisible();

    // Businesses has no markers.
    await page.getByRole('link', { name: text.businessesLink, exact: true }).tap();
    // The section has to be on screen before a missing button means anything.
    await expect(
      page.getByRole('heading', { name: text.businessesTitle, exact: true })
    ).toBeVisible();
    await expect(marker).toHaveCount(0);
    await expect(help).toHaveCount(0);

    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(0);
    const topBar = page.locator('header.portal-topbar');
    await expect(topBar).toBeVisible();
    await expect(topBar.getByRole('button', { name: text.help, exact: true })).toHaveCount(0);
    expect(leaks, 'every call is stubbed').toEqual([]);
  });
}

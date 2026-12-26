import { encodeListActivityResponse } from '@voxire/voxie/hub/activity/v1/types';
import { test, expect } from '../fixtures';
import { expectNoHorizontalOverflow } from './support/checks';
import { stubRead } from './support/reads';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './support/session';

test('signed-in owner can open and reload /audit directly', async ({ page, context }) => {
  await stubMobileSession(page, context);
  await stubRead(page, '/hub/activity/v1/activity', () =>
    encodeListActivityResponse({ total: 0, activities: [] })
  );
  await page.goto(`${PORTAL_URL}/audit`);
  await expect(page.getByText('No audit entries')).toBeVisible();
  await page.reload();
  await expect(page.getByText('No audit entries')).toBeVisible();
  await expect(page).toHaveURL(/\/audit$/);
});

test('member without access cannot read Audit', async ({ page, context }) => {
  await stubMobileSession(page, context, { isOwner: false, permissions: [] });
  let reads = 0;
  await stubRead(page, '/hub/activity/v1/activity', () => {
    reads++;
    return encodeListActivityResponse({ total: 0, activities: [] });
  });
  await page.goto(`${PORTAL_URL}/audit`);
  await expect(page.locator('.portal-access-denied')).toBeVisible();
  expect(reads).toBe(0);
});

for (const language of MOBILE_LANGUAGES) {
  test(`audit filters and pagination fit the screen (${language})`, async ({ page, context }) => {
    await stubMobileSession(page, context, { language });
    const actor = 'alexandra.montgomery@northwind.example.test';
    await stubRead(page, '/hub/activity/v1/activity', (url) =>
      encodeListActivityResponse({
        total: 51,
        activities: [
          {
            id: '1',
            userName: actor,
            action: 'member.removed',
            description: url.searchParams.get('offset') === '50' ? 'Backup account' : 'Test account',
            createdAt: '2026-12-01T10:00:00Z',
          },
        ],
      })
    );
    // The management route checks the hydrated session before loading.
    await page.goto(PORTAL_URL);
    const audit = page.locator('a[href="/audit"]');
    await expect(audit.first()).toBeAttached();
    if (!(await audit.first().isVisible())) {
      const name = language === 'ar' ? 'إظهار قائمة التنقل أو إخفاؤها' : 'Toggle navigation menu';
      await page.getByRole('button', { name }).click();
    }
    await audit.filter({ visible: true }).first().click();
    await expect(page.getByText(actor)).toBeVisible();
    const critical = page.getByRole('button', {
      name: language === 'ar' ? 'حرج' : 'Critical',
      exact: true,
    });
    await critical.click();
    await expect(critical).toHaveAttribute('aria-pressed', 'true');
    await expectNoHorizontalOverflow(page);
    const next = language === 'ar' ? 'التالي' : 'Next';
    await page.getByRole('button', { name: next, exact: true }).click();
    await expect(page.getByText('Backup account')).toBeVisible();
    await expectNoHorizontalOverflow(page);
  });
}

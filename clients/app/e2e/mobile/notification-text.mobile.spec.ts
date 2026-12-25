import { test, expect, type Page } from '../fixtures';
import { captureMobile } from './support/checks';
import { FLOW_URL, flowNotification, stubFlowWorkspace } from './support/flow';
import { MOBILE_LANGUAGES, PORTAL_URL } from './support/session';

// Text that looks like a tag is shown as typed, and the rows around it stay.
const TAG_LIKE = '<subject style="x">q</subject>';
const PLAIN = 'Print the menus';
const BELL = { en: 'Notifications', ar: 'الإشعارات' };

const notifications = [
  flowNotification({ id: '900', type: 'comment', taskTitle: TAG_LIKE }),
  flowNotification({ id: '901', type: 'assigned', taskTitle: PLAIN }),
];

async function expectBothRows(page: Page, scope = page.locator('main')): Promise<void> {
  const rows = scope.getByRole('listitem');
  await expect(rows.getByText(TAG_LIKE, { exact: true })).toBeVisible();
  await expect(rows.getByText(PLAIN, { exact: true })).toBeVisible();
  await expect(rows).toHaveCount(2);
}

for (const language of MOBILE_LANGUAGES) {
  test.describe(`a task title that looks like a tag, in ${language}`, () => {
    test.beforeEach(async ({ page, context }) => {
      await stubFlowWorkspace(page, context, { language, notifications });
    });

    test('is shown as typed in the Work inbox', async ({ page }) => {
      await page.goto(`${FLOW_URL}/inbox`);
      await expectBothRows(page);
      await captureMobile(page, 'notification-text-inbox');
    });

    test('is shown as typed in the bell panel', async ({ page }) => {
      await page.goto(PORTAL_URL);
      await page.getByTitle(BELL[language], { exact: true }).click();
      await expectBothRows(page, page.getByRole('dialog', { name: BELL[language] }));
      await captureMobile(page, 'notification-text-bell');
      // The page behind the panel is still there.
      await page.keyboard.press('Escape');
      await expect(page.locator('.portal-home-apps')).toBeVisible();
    });

    test('is shown as typed on the Notifications page', async ({ page }) => {
      await page.goto(`${PORTAL_URL}/notifications`);
      await expectBothRows(page);
      await captureMobile(page, 'notification-text-page');
    });
  });
}

import { test, expect, type Page } from '../fixtures';
import { captureMobile } from './support/checks';
import { FLOW_URL, flowNotification, stubFlowWorkspace } from './support/flow';
import { MOBILE_LANGUAGES, PORTAL_URL } from './support/session';

// One row that cannot be drawn leaves the rows around it, and says so in its place.
const BROKEN_AT = '2001-02-03T04:05:06Z';
const BEFORE = 'Print the menus';
const AFTER = 'Count the till';
const BELL = { en: 'Notifications', ar: 'الإشعارات' };
const DONE = { en: 'Done', ar: 'تم' };
const LINE = { en: 'This notification can’t be shown.', ar: 'تعذّر عرض هذا الإشعار.' };

const notifications = [
  flowNotification({ id: '902', type: 'assigned', taskTitle: BEFORE }),
  flowNotification({ id: '901', type: 'assigned', timestamp: BROKEN_AT }),
  flowNotification({ id: '900', type: 'assigned', taskTitle: AFTER }),
];

/** Makes the browser refuse to write one moment, so the row that shows it throws. */
async function breakTheRowAt(page: Page, moment: string): Promise<void> {
  await page.addInitScript((iso) => {
    const broken = new Date(iso).getTime();
    const write = Date.prototype.toLocaleString;
    Date.prototype.toLocaleString = function (this: Date, ...rest) {
      if (this.getTime() === broken) throw new Error('This row cannot be drawn');
      return write.apply(this, rest);
    };
  }, moment);
}

for (const language of MOBILE_LANGUAGES) {
  test.describe(`a notification row that cannot be drawn, in ${language}`, () => {
    test.beforeEach(async ({ page, context }) => {
      await stubFlowWorkspace(page, context, { language, notifications });
      await breakTheRowAt(page, BROKEN_AT);
    });

    async function expectTheOthers(page: Page, scope = page.locator('main')): Promise<void> {
      const rows = scope.getByRole('listitem');
      await expect(rows.getByText(BEFORE, { exact: true })).toBeVisible();
      await expect(rows.getByText(AFTER, { exact: true })).toBeVisible();
      await expect(rows.getByText(LINE[language], { exact: true })).toBeVisible();
      await expect(rows).toHaveCount(3);
      // It waits for the reader, so a thumb must be able to clear it.
      const done = rows
        .filter({ hasText: LINE[language] })
        .getByRole('button', { name: DONE[language], exact: true });
      const box = await done.boundingBox();
      expect(box?.width).toBeGreaterThanOrEqual(44);
      expect(box?.height).toBeGreaterThanOrEqual(44);
    }

    test('leaves the other rows in the Work inbox', async ({ page }) => {
      await page.goto(`${FLOW_URL}/inbox`);
      await expectTheOthers(page);
      await captureMobile(page, 'notification-row-failed-inbox');
    });

    test('leaves the other rows in the bell panel', async ({ page }) => {
      await page.goto(PORTAL_URL);
      await page.getByTitle(BELL[language], { exact: true }).click();
      await expectTheOthers(page, page.getByRole('dialog', { name: BELL[language] }));
      await captureMobile(page, 'notification-row-failed-bell');
    });

    test('leaves the other rows on the Notifications page', async ({ page }) => {
      await page.goto(`${PORTAL_URL}/notifications`);
      await expectTheOthers(page);
      await captureMobile(page, 'notification-row-failed-page');
    });
  });
}

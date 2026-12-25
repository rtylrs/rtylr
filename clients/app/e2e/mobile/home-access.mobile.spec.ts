import { test, expect } from '../fixtures';
import { captureMobile } from './support/checks';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './support/session';

for (const language of MOBILE_LANGUAGES) {
  test(`a member can request an app without gaining access (${language})`, async ({ page, context }) => {
    await stubMobileSession(page, context, { language, isOwner: false, appIds: [], permissions: [] });
    const requests: string[] = [];
    await page.route('**/hub/team/access/v1/requests**', (route) => {
      requests.push(route.request().postDataJSON().app);
      return requests.length === 1
        ? route.fulfill({ status: 400, json: { message: 'Rejected' } })
        : route.fulfill({ json: { message: 'Sent' } });
    });
    await page.goto(PORTAL_URL);
    const apps = page.locator('.portal-home-apps');
    await apps.getByRole('combobox').selectOption('flow');
    await captureMobile(page, 'home-request');
    const send = apps.getByRole('button');
    await send.click();
    await expect(apps.getByRole('alert')).toBeVisible();
    await send.click();
    await expect(apps.getByRole('status')).toBeVisible();
    await expect(send).toBeDisabled();
    await expect(apps.locator('a[href="/flow"]')).toHaveCount(0);
    expect(requests).toEqual(['flow', 'flow']);
    await captureMobile(page, 'home-request-sent');
  });
}

import { test, expect } from '../fixtures';
import { captureMobile } from './support/checks';
import { PORTAL_URL, stubMobileSession } from './support/session';

test('the business deep link opens business details for an owner', async ({ page, context }) => {
  await stubMobileSession(page, context, { isOwner: true });
  await page.goto(`${PORTAL_URL}/settings/business`);
  await expect(page.getByText('Business details', { exact: true })).toBeVisible({
    timeout: 40_000,
  });
  await captureMobile(page, 'settings-business');
});

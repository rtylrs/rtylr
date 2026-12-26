import { expect, test } from './fixtures';
import { PORTAL_URL, stubPortalSession } from './portal-session';

test('a successful invitation stays visible on return to Team', async ({ page, context }) => {
  await page.route('http://localhost:9999/**', (route) => route.fulfill({ json: {} }));
  await stubPortalSession(page, context, { isOwner: true });
  const sends: string[] = [];
  await page.route('**/hub/team/invitations/v1/invitations', (route) => {
    sends.push(route.request().postDataJSON().email);
    return route.fulfill({ json: { user_id: '9' } });
  });

  await page.goto(`${PORTAL_URL}/team/invite`);
  await page.locator('#inv-name').fill('Sam Example');
  await page.locator('#inv-email').fill('sam.invited@example.com');
  const next = page.getByRole('button', { name: 'Continue', exact: true });
  await next.click();
  await next.click();
  const confirmation = page.getByText('Invitation sent', { exact: true });
  await expect(confirmation).toHaveCount(0);
  await page.getByRole('button', { name: 'Send invitation', exact: true }).click();
  await expect(page).toHaveURL(`${PORTAL_URL}/team`);
  expect(sends).toEqual(['sam.invited@example.com']);
  await expect(page.getByRole('heading', { name: 'Team', exact: true })).toBeVisible();
  await expect(confirmation).toBeVisible();
  await expect(confirmation).toBeInViewport({ ratio: 1 });
});

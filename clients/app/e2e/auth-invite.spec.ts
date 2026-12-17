import { test, expect } from './fixtures';
import type { BrowserContext, Page } from './fixtures';
import { encodeGetMeResponse } from '@voxire/voxie/hub/user/v1/types';
import { PORTAL_URL } from './portal-session';

/**
 * Two people on one computer: Amal is signed in, Basma accepts an invitation to
 * the same business in the same browser. All data is made up.
 */

const AUTH_URL = process.env.AUTH_URL ?? 'http://localhost:5176';
const INVITE = `${AUTH_URL}/invite/made-up-code`;
const PASSWORD = 'Made-up-Pass-1';

interface Person {
  id: number;
  email: string;
  fullName: string;
  refresh: string;
}

const amal: Person = { id: 1, email: 'amal@example.test', fullName: 'Amal Example', refresh: 'ra' };
const basma: Person = {
  id: 2,
  email: 'basma@example.test',
  fullName: 'Basma Example',
  refresh: 'rb',
};

const tokenOf = ({ id }: Person): string =>
  `eyJhbGciOiJub25lIn0.${Buffer.from(JSON.stringify({ user_id: id, business_id: 1 })).toString('base64url')}.sig`;

interface Server {
  loginWorks: boolean;
  revoked: unknown[];
}

async function serve(context: BrowserContext): Promise<Server> {
  const server: Server = { loginWorks: true, revoked: [] };
  let used = false;
  const on = (path: string, handle: Parameters<BrowserContext['route']>[1]): Promise<unknown> =>
    context.route(`**${path}`, handle);

  // The sign-in pages know the Portal by its usual local port.
  await context.route('http://localhost:5175/**', (route) =>
    route.fulfill({ status: 302, headers: { location: PORTAL_URL } })
  );
  await on('/hub/user/v1/users/me', (route) => {
    const person = [amal, basma].find(
      (one) => route.request().headers().authorization === `Bearer ${tokenOf(one)}`
    );
    if (!person) return route.fulfill({ status: 401, json: { message: 'Unauthorized' } });
    return route.fulfill({
      json: encodeGetMeResponse({
        id: String(person.id),
        email: person.email,
        fullName: person.fullName,
        businessId: '1',
        businessName: 'Northwind',
        onboarded: true,
        effectiveAccess: {
          businessId: '1',
          dashPermissions: [],
          subscribedApps: [],
          licenses: [],
          apps: [],
          isOwner: false,
          isAdmin: false,
          authorizationVersion: '1',
        },
      }),
    });
  });
  await on('/hub/config/v1/config', (route) =>
    route.fulfill({ json: { business: { id: '1', name: 'Northwind' }, maintenance: false } })
  );
  await on('/hub/business/v1/businesses/mine', (route) =>
    route.fulfill({ json: { businesses: [] } })
  );
  await on('/hub/notification/v1/notifications**', (route) =>
    route.fulfill({ json: { notifications: [], next_cursor: '' } })
  );
  await on('/hub/team/invitations/v1/invitations/verify', (route) =>
    route.fulfill({
      json: used
        ? { valid: false }
        : { valid: true, email: basma.email, full_name: basma.fullName },
    })
  );
  await on('/common/auth/v1/invite/accept', (route) => {
    used = true;
    return route.fulfill({ json: { message: 'ok' } });
  });
  await on('/common/auth/v1/login', (route) => {
    if (!server.loginWorks) {
      return route.fulfill({ status: 500, json: { message: 'Authentication failed' } });
    }
    return route.fulfill({
      json: { token: tokenOf(basma), refresh_token: basma.refresh, email: basma.email },
    });
  });
  await on('/common/auth/v1/revoke', (route) => {
    server.revoked.push(route.request().postDataJSON());
    return route.fulfill({ json: { revoked: true } });
  });
  return server;
}

async function signInAmal(context: BrowserContext): Promise<void> {
  await context.addCookies([
    { name: 'token', value: tokenOf(amal), url: PORTAL_URL, sameSite: 'Lax' },
    { name: 'refresh_token', value: amal.refresh, url: PORTAL_URL, sameSite: 'Lax' },
    { name: 'rtylr-consent', value: 'denied', url: PORTAL_URL, sameSite: 'Lax' },
  ]);
}

/** Whose account the Portal shows: the name in its account menu. */
const account = (page: Page, person: Person) =>
  page.locator('strong', { hasText: person.fullName }).first();

/** The Portal loads twice here, in two tabs at once: slow on a busy machine. */
const twoLoads = { timeout: 30_000 };

const inPortal = new RegExp(`^${PORTAL_URL}`);

const cookie = async (context: BrowserContext, name: string): Promise<string | undefined> =>
  (await context.cookies()).find((one) => one.name === name)?.value;

async function setPassword(page: Page): Promise<void> {
  await page.locator('#invite-password').fill(PASSWORD);
  await page.locator('#invite-confirm').fill(PASSWORD);
  await page.getByRole('button', { name: 'Set password and join' }).click();
}

test.describe('Accepting an invitation on a shared computer', () => {
  test('the invited person lands in their own account, in every tab', async ({ context }) => {
    const server = await serve(context);
    await signInAmal(context);

    const amalsTab = await context.newPage();
    await amalsTab.goto(PORTAL_URL);
    await expect(account(amalsTab, amal)).toBeAttached();
    await amalsTab.evaluate(() =>
      localStorage.setItem('rtylr:hr:active-timer:1', '{"description":"Visit to a client"}')
    );

    const page = await context.newPage();
    await page.goto(INVITE);
    await expect(page.getByRole('status')).toContainText(amal.email);
    await setPassword(page);

    await expect(page).toHaveURL(inPortal);
    await expect(account(page, basma)).toBeAttached(twoLoads);
    await expect(page.getByText(/Amal/)).toHaveCount(0);
    expect(await cookie(context, 'token')).toBe(tokenOf(basma));
    expect(await cookie(context, 'refresh_token')).toBe(basma.refresh);
    expect(server.revoked).toEqual([{ refresh_token: amal.refresh }]);

    // The tab Amal left open does not keep her work on screen, or in the browser.
    await expect(account(amalsTab, basma)).toBeAttached(twoLoads);
    await expect(amalsTab.getByText(/Amal/)).toHaveCount(0);
    expect(await page.evaluate(() => localStorage.getItem('rtylr:hr:active-timer:1'))).toBeNull();
  });

  test('a set password survives a refresh, and signing in starts with the email', async ({
    context,
    page,
  }) => {
    const server = await serve(context);
    server.loginWorks = false;
    await signInAmal(context);
    await page.goto(INVITE);
    await setPassword(page);

    await expect(page.getByRole('heading', { name: "You're all set!" })).toBeVisible();
    expect(await cookie(context, 'token')).toBeUndefined();
    expect(await cookie(context, 'refresh_token')).toBeUndefined();

    await page.reload();
    await expect(page.getByRole('heading', { name: "You're all set!" })).toBeVisible();
    await expect(page.getByText('Invalid invitation')).toHaveCount(0);

    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.locator('#login-email')).toHaveValue(basma.email);
    expect(page.url()).not.toContain('basma');

    server.loginWorks = true;
    await page.locator('#login-password').fill(PASSWORD);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page).toHaveURL(inPortal);
    await expect(account(page, basma)).toBeAttached();
  });

  test('the notice fits a phone, in Arabic too', async ({ context, page }) => {
    await serve(context);
    await signInAmal(context);
    await context.addCookies([{ name: 'language', value: 'ar', url: AUTH_URL, sameSite: 'Lax' }]);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(INVITE);

    await expect(page.getByRole('status')).toContainText(amal.email);
    await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
    ).toBe(true);
  });
});

import { devices } from '@playwright/test';
import { encodeListMyBusinessesResponse } from '@voxire/voxie/hub/business/v1/types';
import { decodeSwitchBusinessRequest } from '@voxire/voxie/hub/user/v1/types';
import { test, expect, type BrowserContext, type Page } from '../fixtures';
import { captureMobile } from './support/checks';
import {
  MOBILE_LANGUAGES,
  PORTAL_URL,
  stubMobileSession,
  type MobileLanguage,
} from './support/session';

// The session's own business is last, so the first rows are ones a tap would switch to.
const businesses = [
  { id: '17', name: 'Harbor Books' },
  { id: '29', name: 'Cedar Bakery' },
  { id: '1', name: 'Northwind' },
].map((business) => ({ ...business, isOwned: true, isActive: true, parentId: '0' }));

const profileMenu = (page: Page) => page.locator('.portal-profile-menu');
const businessList = (page: Page) => page.locator('.portal-business-menu');

interface Scene {
  language: MobileLanguage;
  touch: boolean;
  drawerOpen?: boolean;
  shot?: string;
}

async function openBusinessList(
  page: Page,
  context: BrowserContext,
  { language, touch, drawerOpen = false, shot }: Scene
) {
  const switchedTo: string[] = [];
  const leaks: string[] = [];
  page.on('response', (response) => {
    if (response.status() === 500) leaks.push(`${response.request().method()} ${response.url()}`);
  });
  await stubMobileSession(page, context, { language });
  await page.route('**/hub/business/v1/businesses/mine', (route) =>
    route.fulfill({ json: encodeListMyBusinessesResponse({ businesses }) })
  );
  // Never answered: an answer would swap the session and reload the page.
  await page.route('**/hub/user/v1/users/switch-business', (route) => {
    switchedTo.push(decodeSwitchBusinessRequest(route.request().postDataJSON()).businessId ?? '');
  });

  await page.goto(PORTAL_URL);
  await expect(page.locator('html')).toHaveAttribute('dir', language === 'ar' ? 'rtl' : 'ltr');
  if (drawerOpen) {
    await page.locator('[data-portal-menu-button]').tap();
    await expect(page.locator('.portal-menu-panel')).toBeVisible();
  }
  const avatar = page.locator('.portal-profile > summary');
  const trigger = profileMenu(page).locator('.portal-business-trigger');
  await (touch ? avatar.tap() : avatar.click());
  await expect(trigger).toContainText('Northwind');
  await (touch ? trigger.tap() : trigger.click());
  await expect(businessList(page).locator('.portal-business-option')).toHaveCount(3);
  await businessList(page).evaluate((list) =>
    Promise.all(list.getAnimations({ subtree: true }).map((animation) => animation.finished))
  );
  if (shot) await captureMobile(page, shot);
  return { switchedTo, leaks };
}

/**
 * Names the business rows that share space with the profile menu, and which of
 * them are painted under it. The open list turns pointer events off for the
 * page, so they are turned back on while `elementFromPoint` reads what is on top.
 */
async function readPaintOrder(page: Page) {
  const style = await page.addStyleTag({ content: '* { pointer-events: auto !important }' });
  const order = await profileMenu(page).evaluate((menu) => {
    const frame = menu.getBoundingClientRect();
    const overlapping: string[] = [];
    const covered: string[] = [];
    for (const row of document.querySelectorAll('.portal-business-option')) {
      const box = row.getBoundingClientRect();
      const x = box.left + box.width / 2;
      const y = box.top + box.height / 2;
      if (x < frame.left || x > frame.right || y < frame.top || y > frame.bottom) continue;
      const name = row.textContent?.trim() ?? '';
      overlapping.push(name);
      if (!document.elementFromPoint(x, y)?.closest('.portal-business-menu')) covered.push(name);
    }
    return { overlapping, covered };
  });
  await style.evaluate((element) => element.parentNode?.removeChild(element));
  return order;
}

async function expectListOnTopAndSwitch(page: Page, context: BrowserContext, scene: Scene) {
  const { switchedTo, leaks } = await openBusinessList(page, context, scene);

  const { overlapping, covered } = await readPaintOrder(page);
  expect(overlapping, 'the list has to lie over the profile menu to prove anything').not.toEqual(
    []
  );
  expect(covered, 'business rows hidden under the profile menu').toEqual([]);
  expect(switchedTo).toEqual([]);

  const row = businessList(page).getByRole('menuitem', { name: 'Harbor Books' });
  await (scene.touch ? row.tap() : row.click());
  await expect(profileMenu(page).locator('.portal-business-trigger')).toBeDisabled();
  await expect.poll(() => switchedTo).toEqual(['17']);
  expect(leaks).toEqual([]);
}

for (const language of MOBILE_LANGUAGES) {
  test(`the business list opens over the profile menu (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    await expectListOnTopAndSwitch(page, context, {
      language,
      touch: true,
      shot: 'business-switcher',
    });
  });

  test(`a tap beside the business list only closes the menus (${language})`, async ({
    page,
    context,
  }) => {
    const { switchedTo, leaks } = await openBusinessList(page, context, {
      language,
      touch: true,
    });
    const theme = await page.locator('html').getAttribute('data-theme');
    const url = page.url();

    // A visible link of the profile menu that the list leaves uncovered.
    const link = await profileMenu(page).locator('.portal-profile-link').boundingBox();
    const list = await businessList(page).boundingBox();
    if (!link || !list) throw new Error('No box to measure');
    expect(link.y + link.height).toBeLessThan(list.y);
    await page.touchscreen.tap(link.x + link.width / 2, link.y + link.height / 2);

    await expect(businessList(page)).toHaveCount(0);
    await expect(profileMenu(page)).toBeHidden();
    expect(page.url()).toBe(url);
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme ?? '');
    expect(switchedTo).toEqual([]);
    expect(leaks).toEqual([]);
  });
}

test('the business list stays on top with the drawer open', async ({ page, context }) => {
  await expectListOnTopAndSwitch(page, context, {
    language: 'en',
    touch: true,
    drawerOpen: true,
    shot: 'business-switcher-drawer',
  });
});

test.describe('on a computer', () => {
  test.use({
    viewport: { width: 1280, height: 900 },
    deviceScaleFactor: 1,
    isMobile: false,
    hasTouch: false,
    userAgent: devices['Desktop Chrome'].userAgent,
  });

  test('the business list opens over the profile menu', async ({ page, context }) => {
    await expectListOnTopAndSwitch(page, context, {
      language: 'en',
      touch: false,
      shot: 'business-switcher-1280',
    });
  });
});

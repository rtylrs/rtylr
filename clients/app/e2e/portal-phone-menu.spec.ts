import { test, expect, type Page } from './fixtures';
import { PORTAL_URL, stubPortalSession } from './portal-session';

const menuButton = (page: Page) => page.getByRole('button', { name: 'Toggle navigation menu' });
const appBar = (page: Page) => page.getByRole('navigation', { name: 'Apps', exact: true });
const pages = (page: Page) => page.locator('.portal-menu-panel');
const hide = (page: Page) => page.getByRole('button', { name: 'Hide app icons' });
const pin = (page: Page) => page.getByRole('button', { name: 'Keep app icons on screen' });

test.describe('the app bar on a phone', () => {
  test.use({ viewport: { width: 390, height: 664 } });

  test.beforeEach(async ({ page, context }) => {
    await stubPortalSession(page, context, {
      isOwner: true,
      appIds: ['insights', 'flow', 'crm', 'erp', 'finance', 'hr', 'menu', 'pos'],
    });
  });

  test('hides by hand, stays hidden after a reload, and comes back with the pin', async ({
    page,
  }) => {
    await page.goto(`${PORTAL_URL}/crm`);
    await expect(appBar(page)).toBeVisible();
    await hide(page).click();
    await expect(appBar(page)).toBeHidden();
    await expect(menuButton(page)).toBeFocused();
    const workspace = await page.locator('.portal-workspace').boundingBox();
    expect(workspace).toMatchObject({ x: 0, width: 390 });

    await page.reload();
    await expect(menuButton(page)).toBeVisible();
    await expect(appBar(page)).toBeHidden();

    await menuButton(page).click();
    await expect(appBar(page)).toBeVisible();
    await expect(pages(page).getByRole('link', { name: 'Leads' })).toBeVisible();
    await pages(page).getByRole('button', { name: 'Close panel' }).click();
    await expect(appBar(page)).toBeHidden();

    await menuButton(page).click();
    await pin(page).click();
    await page.keyboard.press('Escape');
    await expect(pages(page)).toHaveCount(0);
    await expect(appBar(page)).toBeVisible();
    await page.reload();
    await expect(appBar(page)).toBeVisible();
  });

  test('picking an app shows its pages, picking a page closes the menu', async ({ page }) => {
    await page.goto(`${PORTAL_URL}/crm`);
    await menuButton(page).click();
    await expect(pages(page).getByRole('button', { name: 'Close panel' })).toBeFocused();

    for (const [app, link] of [
      ['Work', 'My tasks'],
      ['Insights', 'Revenue'],
      ['Finance', 'Invoices'],
    ]) {
      await appBar(page).getByRole('link', { name: app, exact: true }).click();
      await expect(pages(page).getByRole('heading', { name: app })).toBeVisible();
      await expect(pages(page).getByRole('link', { name: link })).toBeVisible();
    }
    await pages(page).getByRole('link', { name: 'Invoices' }).click();
    await expect(page).toHaveURL(/\/finance\/invoices/);
    await expect(pages(page)).toHaveCount(0);
    await expect(menuButton(page)).toBeFocused();
  });

  test('a tap outside closes it, and the page behind is out of reach meanwhile', async ({
    page,
  }) => {
    await page.goto(`${PORTAL_URL}/crm`);
    await menuButton(page).click();
    await expect(page.locator('.portal-workspace')).toHaveAttribute('inert', '');
    await page.mouse.click(380, 400);
    await expect(pages(page)).toHaveCount(0);
    await expect(page.locator('.portal-workspace')).not.toHaveAttribute('inert', '');
  });

  test('Caret offers the app icons only once they are hidden', async ({ page }) => {
    await page.goto(`${PORTAL_URL}/caret`);
    await expect(appBar(page)).toBeVisible();
    await expect(menuButton(page)).toBeHidden();
    await hide(page).click();
    await menuButton(page).click();
    await expect(appBar(page)).toBeVisible();
    await expect(pages(page)).toHaveCount(0);
    await page.getByRole('button', { name: 'Close panel' }).click({ position: { x: 380, y: 400 } });
    await expect(appBar(page)).toBeHidden();
  });

  test('every icon can be reached on a short screen', async ({ page }) => {
    await page.goto(`${PORTAL_URL}/crm`);
    await expect(appBar(page).getByRole('button', { name: 'User menu' })).toBeInViewport();
    const last = appBar(page).getByRole('link', { name: 'Automations' });
    await last.scrollIntoViewIfNeeded();
    await expect(last).toBeInViewport();
  });

  test('sits on the right in Arabic', async ({ page, context }) => {
    await context.addCookies([{ name: 'language', value: 'ar', url: PORTAL_URL }]);
    await page.goto(`${PORTAL_URL}/crm`);
    await page.locator('[data-portal-menu-button]').click();
    const bar = (await page.locator('.portal-rail').boundingBox())!;
    const panel = (await pages(page).boundingBox())!;
    expect(bar.x + bar.width).toBe(390);
    expect(panel.x + panel.width).toBe(bar.x);
  });
});

test('a computer always shows the app bar, even where a phone would hide it', async ({
  page,
  context,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.addInitScript(() => localStorage.setItem('portal-app-bar-hidden', 'true'));
  await stubPortalSession(page, context, { isOwner: true, appIds: ['crm'] });
  await page.goto(`${PORTAL_URL}/crm`);
  await expect(appBar(page)).toBeVisible();
  await expect(pin(page)).toBeHidden();
  await expect(menuButton(page)).toBeHidden();
});

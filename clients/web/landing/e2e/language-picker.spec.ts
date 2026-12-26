import { test, expect } from './fixtures';

for (const width of [390, 1024, 1440]) {
  test(`language picker fits and returns focus at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await page.goto('/');
    const menu = page.getByLabel('Toggle mobile menu');
    if (await menu.isVisible()) await menu.click();
    const button = page.getByRole('button', { name: /Choose language/ });
    await button.click();
    await expect(button).toHaveCSS('background-image', 'none');
    const picker = page.locator('.language-switcher-container').filter({ has: button });
    await expect(picker.locator('[aria-current="true"]')).toHaveText('English');
    await expect(picker.getByRole('link', { name: 'العربية' })).toBeInViewport({ ratio: 1 });
    await expect(picker.getByRole('link', { name: 'Français' })).toBeInViewport({ ratio: 1 });
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
    ).toBe(0);
    if (process.env.CAPTURE_PICKER) {
      await page.screenshot({ path: `screenshots/picker-${width}.png`, animations: 'disabled' });
    }
    await page.keyboard.press('Tab');
    await page.keyboard.press('Escape');
    await expect(button).toBeFocused();
    await expect(button).toHaveAttribute('aria-expanded', 'false');
  });
}

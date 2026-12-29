import { expect, test } from './fixtures';

for (const width of [390, 1024]) {
  test(`Arabic guide title has room for diacritics at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await page.goto('/ar/blog/pos-inventory-payroll-one-platform/');
    const title = page.locator('h1');
    await expect(title).toBeVisible();
    await expect(title).toHaveCSS('direction', 'rtl');
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    const metrics = await title.evaluate((heading) => {
      const style = getComputedStyle(heading);
      const line = parseFloat(style.lineHeight);
      return {
        spacing: line / parseFloat(style.fontSize),
        lines: heading.getBoundingClientRect().height / line,
        overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      };
    });
    expect(metrics.spacing).toBeGreaterThanOrEqual(1.35);
    if (width === 390) expect(metrics.lines).toBeGreaterThan(1.5);
    expect(metrics.overflow).toBe(0);
    if (process.env.CAPTURE_GUIDE) {
      await page.screenshot({ path: `screenshots/guide-${width}.png`, animations: 'disabled' });
    }
  });
}

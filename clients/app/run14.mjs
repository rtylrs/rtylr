import { chromium, expect } from '@playwright/test';
const browser = await chromium.launch();
const page = await browser.newPage();
page.on('pageerror', (e) => console.error(e.message));
await page.route('**/*', (r) =>
  new URL(r.request().url()).origin === 'http://127.0.0.1:5178' ? r.continue() : r.abort()
);
try {
  for (const lang of ['en', 'ar', 'fr']) {
    for (const width of [390, 1024]) {
      await page.setViewportSize({ width, height: 650 });
      await page.goto(`http://127.0.0.1:5178/run14.html?${lang}`);
      await expect(page.getByText('KWD 1.235')).toBeVisible({ timeout: 30000 });
      await expect(page.locator('dd')).toHaveCount(8);
      expect(await page.locator('body').innerText()).not.toMatch(
        /history\.values|register\.types|closeSession\./
      );
      const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth
      );
      console.log(lang, width, overflow);
      await page.screenshot({ path: `run14-${lang}-${width}.png`, fullPage: true });
      expect(overflow).toBe(0);
      await page.locator('summary').click();
      await expect(page.locator('dl')).toBeHidden();
    }
  }
} finally {
  await browser.close();
}

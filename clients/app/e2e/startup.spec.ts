import { test, expect } from './fixtures';
import { captureForPR } from './support/screenshot';

for (const app of ['portal', 'auth'] as const) {
  test(`${app} shows progress before the bundle arrives @screenshots`, async ({ page }) => {
    const mobile = page.viewportSize()?.width === 390;
    const width = mobile ? 390 : 1024;
    await page.setViewportSize({ width, height: mobile ? 844 : 768 });
    if (mobile) {
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await page.addInitScript(() => {
        localStorage.setItem('portal-theme', JSON.stringify({ state: { theme: 'dark' } }));
      });
    }

    let resume!: () => void;
    const gate = new Promise<void>((resolve) => { resume = resolve; });
    await page.route('**/src/main.tsx*', async (route) => {
      await gate;
      await route.continue();
    });
    await page.route('https://cdn.overbuilt.sh/**', (route) => route.abort());
    const url = app === 'portal' ? '/' : `${process.env.AUTH_URL ?? 'http://localhost:5176'}/login`;
    await page.goto(url, { waitUntil: 'commit' });
    const progress = page.getByRole('progressbar', { name: 'RTYLR' });
    try {
      await expect(progress).toBeVisible();
      await expect(progress).toHaveCSS('position', 'fixed');
      const layout = await progress.evaluate((element) => ({
        overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        animation: getComputedStyle(element, '::after').animationName,
        background: getComputedStyle(element).backgroundColor,
      }));
      expect(layout.overflow).toBe(0);
      expect(layout.animation).toBe(mobile ? 'none' : 'rtylr-loading');
      if (mobile && app === 'portal') expect(layout.background).toBe('rgb(10, 10, 10)');
      await captureForPR(page, `startup-${app}-${width}`);
    } finally {
      resume();
    }
    if (app === 'auth') {
      await expect(page.locator('input[type="password"]')).toBeVisible({ timeout: 30000 });
      await expect(progress).toHaveCount(0);
    }
  });
}

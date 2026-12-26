import { test, expect } from '../fixtures';
import { stubInsightsAPIs } from '../support/insights';
import { captureMobile, expectNoHorizontalOverflow } from './support/checks';
import { PORTAL_URL, stubMobileSession } from './support/session';

const pages = {
  customers: ['العملاء', 'إجمالي العملاء', 'أفضل العملاء'],
  products: ['المنتجات', 'الأصناف النشطة', 'الأكثر مبيعًا'],
  financial: ['المالية', 'المصروفات حسب الفئة', 'أعمار الفواتير'],
  operations: ['القوى العاملة', 'الموظفون النشطون', 'عدد الموظفين'],
  reports: ['التقارير', 'قوالب التقارير', 'إنشاء تقرير الإيرادات', 'تصدير الإيرادات بصيغة CSV'],
};

for (const [route, [heading, ...labels]] of Object.entries(pages)) {
  test(`Insights ${route} uses Arabic headings and controls`, async ({ page, context }) => {
    await stubMobileSession(page, context, { language: 'ar' });
    await stubInsightsAPIs(page);
    await page.goto(`${PORTAL_URL}/insights/${route}`);
    const main = page.locator('main').last();
    await expect(main.locator('h1')).toHaveText(heading, { timeout: 40_000 });
    await expect(main).toHaveCSS('direction', 'rtl');
    for (const label of labels) {
      await expect(main.getByText(label, { exact: true }).first()).toBeVisible();
    }
    await captureMobile(page, `insights-${route}`);
    await expectNoHorizontalOverflow(page);
  });
}

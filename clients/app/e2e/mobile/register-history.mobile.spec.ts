import { readFile } from 'node:fs/promises';
import { encodeResolveMyFeaturesResponse } from '@voxire/voxie/hub/feature/v1/types';
import { encodeListAuditResponse } from '@voxire/voxie/pos/audit/v1/types';
import { test, expect } from '../fixtures';
import { captureMobile, expectNoHorizontalOverflow } from './support/checks';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './support/session';

for (const language of MOBILE_LANGUAGES) {
  test(`Register history exports every location and page (${language})`, async ({ page, context }) => {
    await stubMobileSession(page, context, { language });
    await page.route('**/hub/feature/v1/features/me', (route) =>
      route.fulfill({
        json: encodeResolveMyFeaturesResponse({
          features: { 'app.pos.register': { enabled: true } },
        }),
      })
    );
    await page.route('http://localhost:9999/insights/register/v1/**', (route) =>
      route.fulfill({
        json: {
          from: '2026-12-01',
          to: '2026-12-15',
          timezone: 'UTC',
          locations: [{ id: '1', name: 'North' }, { id: '2', name: 'South' }],
        },
      })
    );
    await page.route('http://localhost:9999/pos/audit/v1/audit**', (route) => {
      const params = new URL(route.request().url()).searchParams;
      const older = params.get('cursor') === 'older';
      const location = params.get('location_id');
      return route.fulfill({
        json: encodeListAuditResponse({
          scope: location ? 'location' : 'business',
          nextCursor: older || location ? '' : 'older',
          logs: [{
            id: older ? '1' : '2',
            businessId: '1',
            branchId: location || (older ? '2' : '1'),
            employeeId: '15',
            employeeName: 'Alex',
            action: 'register.open',
            entityType: 'session',
            note: '=example',
            createdAt: older ? '2026-12-01T09:00:00Z' : '2026-12-02T09:00:00Z',
          }],
        }),
      });
    });
    await page.goto(`${PORTAL_URL}/insights/register`);
    const history = page.getByRole('button', { name: /Register history|سجلّ الصندوق/ });
    await history.click({ timeout: 40000 });
    await expect(page.getByText('register.open')).toBeVisible();
    const download = page.waitForEvent('download');
    await page.getByRole('button', { name: /CSV/ }).click();
    const csv = await readFile(await (await download).path(), 'utf8');
    expect(csv).toContain('North');
    expect(csv).toContain('South');
    expect(csv).toContain("'=example");
    await page.getByRole('button', { name: /Show older events|عرض أحداث أقدم/ }).click();
    await expect(page.getByText('register.open')).toHaveCount(2);
    await history.evaluate((node) => node.scrollIntoView({ block: 'center' }));
    await captureMobile(page, 'register-history');
    await expectNoHorizontalOverflow(page);

    await page.locator('select').filter({ has: page.locator('option[value="2"]', { hasText: 'South' }) })
      .selectOption('2');
    await expect(page.getByText('register.open')).toHaveCount(0);
    await history.click();
    await expect(page.getByText('register.open')).toHaveCount(1);
    const filtered = page.waitForEvent('download');
    await page.getByRole('button', { name: /CSV/ }).click();
    const selected = await readFile(await (await filtered).path(), 'utf8');
    expect(selected).toContain('South');
    expect(selected).not.toContain('North');
  });
}

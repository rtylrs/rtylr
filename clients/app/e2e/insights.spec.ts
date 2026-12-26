import { test, expect } from './fixtures';

import { PORTAL_URL, stubPortalSession } from './portal-session';

const INSIGHTS_URL = `${PORTAL_URL}/insights`;
const API_URL = 'http://localhost:9999';

async function stubInsightsAPIs(page: import('@playwright/test').Page): Promise<void> {
  await page.route(`${API_URL}/insights/dashboard/**`, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        revenue: { value: 12500, delta_pct: 12.4 },
        customers: { value: 42, delta_pct: 8.1 },
        orders: { value: 210, delta_pct: -2.0 },
        margin: { value: 38.9, delta_pct: 6.5 },
      }),
    })
  );

  await page.route(`${API_URL}/insights/revenue/**`, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ series: [], apps: [], comparisons: [] }),
    })
  );

  await page.route(`${API_URL}/insights/customer/**`, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ customers: [], total: 0, new_this_month: 0, active: 0, churned: 0 }),
    })
  );

  await page.route(`${API_URL}/insights/product/**`, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ products: [], total: 0, active: 0, out_of_stock: 0 }),
    })
  );

  await page.route(`${API_URL}/insights/financial/**`, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ series: [], buckets: [] }),
    })
  );

  await page.route(`${API_URL}/insights/operation/**`, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ headcount: 0, shifts: [] }),
    })
  );

  await page.route(`${API_URL}/insights/report/**`, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        templates: [
          { id: 'revenue-monthly', name: 'Monthly Revenue' },
          { id: 'ar-aging', name: 'A/R Aging' },
        ],
        reports: [],
      }),
    })
  );

  await page.route(`${API_URL}/insights/setting/**`, (route) => {
    if (route.request().method() === 'PUT') {
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          settings: {
            currency: 'USD',
            default_period: '',
            compare_previous: false,
          },
        }),
      });
      return;
    }
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        settings: {
          currency: 'USD',
          default_period: '',
          compare_previous: false,
        },
      }),
    });
  });
}

test.describe('Insights', () => {
  test.beforeEach(async ({ page, context }) => {
    await stubPortalSession(page, context, { isOwner: true });
    await stubInsightsAPIs(page);
  });

  test('dashboard loads past auth guard', async ({ page }) => {
    await page.goto(INSIGHTS_URL);
    await expect(page.getByRole('heading', { name: 'Business Overview', exact: true })).toBeVisible(
      { timeout: 10_000 }
    );
    await expect(page.getByRole('link', { name: 'Home', exact: true })).toBeVisible();
  });

  for (const path of ['', '/revenue', '/customers']) {
    test(`charts paint the Insights accent on ${path || 'dashboard'}`, async ({ page }, info) => {
      const width = info.project.name === 'chromium' ? 1024 : 390;
      await page.setViewportSize({ width, height: 850 });
      await page.route(`${API_URL}/insights/revenue/v1/overview**`, (route) =>
        route.fulfill({
          json: {
            overview: {
              trend: [80, 125, 90, 145, 205, 180, 240].map((amount, index) => ({
                date: `2026-12-0${index + 1}`,
                amount,
              })),
            },
          },
        })
      );
      await page.route(`${API_URL}/insights/revenue/v1/by-app**`, (route) =>
        route.fulfill({
          json: {
            apps: [
              { app: 'pos', amount: 540 },
              { app: 'crm', amount: 320 },
            ],
          },
        })
      );
      await page.route(`${API_URL}/insights/customer/v1/top**`, (route) =>
        route.fulfill({
          json: {
            customers: [
              { id: '1', name: 'Avery Reed', total_spent: 450 },
              { id: '2', name: 'Jordan Lee', total_spent: 285 },
            ],
          },
        })
      );
      await page.goto(`${INSIGHTS_URL}${path}`);
      const charts = page.locator('[data-app="insights"] canvas');
      await expect(charts).toHaveCount(path === '/revenue' ? 2 : 1);
      for (const chart of await charts.all()) {
        await expect
          .poll(() =>
            chart.evaluate((canvas: HTMLCanvasElement) => {
              const ctx = canvas.getContext('2d');
              if (!ctx || !canvas.width || !canvas.height) return false;
              const accent = getComputedStyle(canvas).getPropertyValue('--accent').trim();
              const rgb = [1, 3, 5].map((start) =>
                Number.parseInt(accent.slice(start, start + 2), 16)
              );
              const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
              for (let i = 0; i < pixels.length; i += 4) {
                if (pixels[i + 3] < 100) continue;
                if (rgb.every((channel, j) => Math.abs(channel - pixels[i + j]) <= 3)) return true;
              }
              return false;
            })
          )
          .toBe(true);
      }
      await page.screenshot({
        path: `test-results/chart-colors/${path.slice(1) || 'dashboard'}-${width}.png`,
        fullPage: true,
      });
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth - document.documentElement.clientWidth
        )
      ).toBe(0);
    });
  }

  test('renders without console errors', async ({ page }) => {
    const errors: string[] = [];
    page.on('console', (msg) => {
      if (msg.type() === 'error') errors.push(msg.text());
    });
    await page.goto(INSIGHTS_URL);
    await page.waitForTimeout(2_000);
    const meaningful = errors.filter((e) => !/posthog|sentry|Failed to load resource/i.test(e));
    expect(meaningful, meaningful.join('\n')).toHaveLength(0);
  });
});

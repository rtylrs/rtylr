import {test, expect} from '../fixtures';
import {captureMobile,expectNoHorizontalOverflow} from './support/checks';
import {stubMobileSession, PORTAL_URL, MOBILE_LANGUAGES} from './support/session';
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


for(const language of MOBILE_LANGUAGES){
  for(const area of ['', 'projects','revenue','customers','products','operations','financial','register','reports']){
    test(`Insights ${area} ${language}`,async({page,context})=>{
      await stubMobileSession(page,context,{language});
      await stubInsightsAPIs(page);
      const path='/insights'+(area?'/'+area:'');
      await page.goto(PORTAL_URL+path);
      await expect.soft(page.locator('main h1').first()).toBeVisible({timeout:15000});
      await captureMobile(page,'insights-'+(area||'overview'));
      expect(new URL(page.url()).pathname).toEqual(path);
      await expectNoHorizontalOverflow(page);
    });
  }
}

import { readFile } from 'node:fs/promises';
import { encodeListCurrenciesResponse } from '@voxire/voxie/hub/currency/v1/types';
import { encodeResolveMyFeaturesResponse } from '@voxire/voxie/hub/feature/v1/types';
import { encodeListAuditResponse } from '@voxire/voxie/pos/audit/v1/types';
import { encodeListLocationsResponse } from '@voxire/voxie/pos/location/v1/types';
import { encodeListTerminalsResponse } from '@voxire/voxie/pos/terminal/v1/types';
import arInsights from '../../src/locales/ar/insights.json' with { type: 'json' };
import ar from '../../src/locales/ar/posHistory.json' with { type: 'json' };
import enInsights from '../../src/locales/en/insights.json' with { type: 'json' };
import en from '../../src/locales/en/posHistory.json' with { type: 'json' };
import { test, expect, type Page } from '../fixtures';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
  expectWithinWidth,
} from './support/checks';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

const copy = { en, ar };
const insights = { en: enInsights, ar: arInsights };

const PAID_OUT = {
  id: '12',
  businessId: '1',
  branchId: '2',
  terminalId: '7',
  employeeId: '42',
  employeeName: 'Rania Haddad El Khoury',
  action: 'register.entry.recorded',
  entityType: 'register_entry',
  reason: 'small_purchase',
  note: '=Lemons and mint from the market behind the old post office',
  afterState: JSON.stringify({
    type: 'cash_out',
    amount: '18.00',
    currency: 'USD',
    description: 'Morning market',
  }),
  createdAt: '2026-12-14T08:00:00Z',
};
const FLAGGED = {
  id: '11',
  businessId: '1',
  branchId: '3',
  employeeId: '43',
  employeeName: 'ريم خوري',
  action: 'history.flagged',
  entityType: 'pos_session',
  reason: 'voids',
  afterState: JSON.stringify({ rule: 'voids', void_count: 4, person: 'Sami Nader' }),
  createdAt: '2026-12-14T07:00:00Z',
};

/** Two pages of History over two locations. Keeps what each request asked for. */
async function stubHistory(page: Page): Promise<URLSearchParams[]> {
  const asked: URLSearchParams[] = [];
  await page.route('**/hub/feature/v1/features/me', (route) =>
    route.fulfill({
      json: encodeResolveMyFeaturesResponse({
        features: { 'app.pos.register': { enabled: true } },
      }),
    })
  );
  await page.route('**/pos/location/v1/locations**', (route) =>
    route.fulfill({
      json: encodeListLocationsResponse({
        locations: [
          { id: '2', name: 'Hamra' },
          { id: '3', name: 'Verdun, the terrace beside the municipal library' },
        ],
      }),
    })
  );
  await page.route('**/pos/terminal/v1/terminals**', (route) =>
    route.fulfill({
      json: encodeListTerminalsResponse({
        terminals: [{ id: '7', name: 'Front till', branchId: '2' }],
      }),
    })
  );
  await page.route('**/hub/currency/v1/currencies**', (route) =>
    route.fulfill({
      json: encodeListCurrenciesResponse({ currencies: [{ code: 'USD' }, { code: 'LBP' }] }),
    })
  );
  await page.route('**/pos/audit/v1/audit**', (route) => {
    const query = new URL(route.request().url()).searchParams;
    asked.push(query);
    const wanted = query.get('location_id');
    const lines = [PAID_OUT, FLAGGED].filter(({ branchId }) => !wanted || branchId === wanted);
    const older = query.get('cursor') === 'older';
    return route.fulfill({
      json: encodeListAuditResponse({
        scope: 'business',
        logs: older ? lines.slice(1) : lines.slice(0, 1),
        nextCursor: !older && lines.length > 1 ? 'older' : '',
        appliedFilters: ['person', 'min_amount', 'max_amount', 'group'].filter((name) =>
          query.has(name)
        ),
      }),
    });
  });
  return asked;
}

for (const language of MOBILE_LANGUAGES) {
  const words = copy[language];

  test(`till history reads, narrows and exports on a phone (${language})`, async ({
    page,
    context,
  }) => {
    const unstubbed = await recordUnstubbedCalls(context);
    await stubMobileSession(page, context, { language });
    const asked = await stubHistory(page);
    await page.goto(`${PORTAL_URL}/audit/till`);

    const paidOut = page.getByRole('button', { name: /Morning market/ });
    const flagged = page.getByRole('button', { name: /Sami Nader/ });
    await expect(paidOut).toBeVisible({ timeout: 40_000 });
    await expect(page.locator('html')).toHaveAttribute('dir', language === 'ar' ? 'rtl' : 'ltr');
    await expect(flagged).toHaveCount(0);

    // The file holds both pages, though only the first is on screen.
    const spreadsheet = page.getByRole('button', { name: words.export.spreadsheet });
    const download = page.waitForEvent('download');
    await spreadsheet.click();
    const csv = await readFile(await (await download).path(), 'utf8');
    expect(csv).toContain('Hamra');
    expect(csv).toContain('Verdun');
    expect(csv).toContain("'=Lemons");

    await page.getByRole('button', { name: words.loadMore }).click();
    await expect(flagged).toBeVisible();
    await expectNoHorizontalOverflow(page);
    for (const control of [
      spreadsheet,
      page.getByRole('button', { name: words.export.print }),
      page.getByLabel(words.fromDay),
      page.getByLabel(words.toDay),
      page.getByLabel(words.location, { exact: true }),
      page.getByLabel(words.register, { exact: true }),
      page.getByLabel(words.personSearch, { exact: true }),
      page.getByLabel(words.currency),
      paidOut,
      flagged,
    ])
      await expectWithinWidth(control);
    await expectTapTarget(paidOut);
    await captureMobile(page, 'till-history');

    await paidOut.click();
    const record = page.getByRole('dialog');
    await expectFitsViewport(record);
    await expect(record.getByText(PAID_OUT.note)).toBeVisible();
    await expectNoHorizontalOverflow(page, record);
    await captureMobile(page, 'till-history-record');
    await page.keyboard.press('Escape');
    await expect(record).toHaveCount(0);

    await page.getByLabel(words.location, { exact: true }).selectOption('3');
    await expect(paidOut).toHaveCount(0);
    await expect(flagged).toBeVisible();
    expect(asked[asked.length - 1].get('location_id')).toBe('3');

    await page.getByLabel(words.personSearch, { exact: true }).fill('ريم');
    await expect.poll(() => asked[asked.length - 1].get('person')).toBe('ريم');
    await expect(flagged).toBeVisible();
    await expectNoHorizontalOverflow(page);
    await expectNoUnstubbedCalls(page, unstubbed);
  });

  test(`the Insights register opens till history for its own dates (${language})`, async ({
    page,
    context,
  }) => {
    await stubMobileSession(page, context, { language });
    const asked = await stubHistory(page);
    await page.route('http://localhost:9999/insights/register/v1/**', (route) =>
      route.fulfill({
        json: {
          from: '2026-12-01',
          to: '2026-12-15',
          timezone: 'UTC',
          locations: [
            { id: '2', name: 'Hamra' },
            { id: '3', name: 'Verdun' },
          ],
        },
      })
    );
    await page.goto(`${PORTAL_URL}/insights/register`);
    const link = page.getByRole('link', { name: insights[language].register.openHistory });
    await expect(link).toBeVisible({ timeout: 40_000 });
    await page
      .locator('select')
      .filter({ has: page.locator('option[value="3"]') })
      .selectOption('3');
    await expectWithinWidth(link);
    await expectTapTarget(link);
    await captureMobile(page, 'insights-register-history-link');
    await link.click();

    await expect(page.getByRole('button', { name: /Sami Nader/ })).toBeVisible({ timeout: 40_000 });
    await expect(page.getByLabel(words.fromDay)).toHaveValue('2026-12-01');
    await expect(page.getByLabel(words.toDay)).toHaveValue('2026-12-15');
    await expect(page.getByLabel(words.location, { exact: true })).toHaveValue('3');
    expect(asked[0].get('location_id')).toBe('3');
  });
}

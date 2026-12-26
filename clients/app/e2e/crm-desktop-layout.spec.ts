import type { Locator, Page } from '@playwright/test';
import {
  blockWith,
  boxOf,
  expectHeight,
  expectOneLine,
  expectUnder,
  headerRow,
  shownText,
} from './desktop-layout';
import { test, expect } from './fixtures';
import {
  CRM_CUSTOMER_ID,
  CRM_DEAL_ID,
  CRM_URL,
  fullName,
  stubCrm,
  type CrmWorkspace,
} from './mobile/support/crm';
import {
  expectNoUnstubbedCalls,
  recordUnstubbedCalls,
  type UnstubbedCalls,
} from './mobile/support/unstubbed';

/**
 * What the phone fixes must leave alone at 1280px. Everything is found by its
 * content and measured in the browser, so a change of markup or styles that
 * keeps the layout still passes.
 */
test.use({ viewport: { width: 1280, height: 720 } });

let crm: CrmWorkspace;
let unstubbed: UnstubbedCalls;

test.beforeEach(async ({ page, context }, testInfo) => {
  // The viewport is fixed here, so the 390px project would only repeat the run.
  test.skip(testInfo.project.name === 'chromium-390', 'the width is set in this file');
  unstubbed = await recordUnstubbedCalls(context);
  crm = await stubCrm(page);
});

test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status === 'passed') await expectNoUnstubbedCalls(page, unstubbed);
});

const mainOf = (page: Page): Locator => page.getByRole('main').last();
const required = (value: string | undefined): string => {
  if (!value) throw new Error('The stubbed row has no value to look for');
  return value;
};

test('customer profile keeps its figures and timeline beside the tier card', async ({ page }) => {
  await page.goto(`${CRM_URL}/customers/${CRM_CUSTOMER_ID}`);
  const main = mainOf(page);
  const figures = blockWith(main, [
    shownText(page, 'Total spent'),
    shownText(page, 'Loyalty points'),
  ]);
  const timeline = blockWith(main, [
    shownText(page, 'Timeline'),
    shownText(page, crm.timeline[0].description).first(),
  ]);
  const tier = blockWith(main, [
    shownText(page, 'Tier progress'),
    shownText(page, '3160 points to next tier'),
  ]);

  await expect(async () => {
    const [top, below, side] = await Promise.all([figures, timeline, tier].map(boxOf));
    expect(Math.abs(top.x - below.x), 'the left column has one edge').toBeLessThanOrEqual(1);
    expect(below.y, 'the timeline is under the figures').toBeGreaterThanOrEqual(top.y + top.height);
    expect(Math.abs(side.y - top.y), 'both columns start together').toBeLessThanOrEqual(1);
    for (const left of [top, below])
      expect(side.x, 'the tier card is beside it').toBeGreaterThanOrEqual(left.x + left.width);
    expect(Math.abs(side.width - 320), 'the side column is 320px').toBeLessThanOrEqual(1);
    expect(below.width, 'the left column is the wide one').toBeGreaterThan(side.width);
  }).toPass({ timeout: 5000 });
});

test('customers table shows its ten columns, each over its values', async ({ page }) => {
  await page.goto(`${CRM_URL}/customers`);
  const main = mainOf(page);
  const names = [
    'Customer',
    'Email',
    'Phone',
    'Total Spent',
    'Visits',
    'Points',
    'Tags',
    'Last Visit',
  ];
  const header = headerRow(main, names);
  // The two without a name hold the select-all box and the arrow that opens a row.
  await expect(header.getByRole('columnheader').filter({ visible: true })).toHaveCount(10);
  const headers = names.map((name) => shownText(header, name));
  await expectOneLine([header.getByRole('checkbox'), ...headers]);

  const customer = crm.customers[0];
  const row = blockWith(main, [
    shownText(page, required(customer.email)),
    shownText(page, required(customer.phone)),
  ]);
  const cells = [
    fullName(customer),
    required(customer.email),
    required(customer.phone),
    '2,310.5',
    '46',
    '1,840',
    'Regular',
  ].map((value) => row.getByRole('cell').filter({ has: shownText(page, value) }));
  await expectOneLine([row.getByRole('checkbox'), ...cells]);
  const columns = names.map((name) => header.getByRole('columnheader', { name, exact: true }));
  for (const [index, cell] of cells.entries()) await expectUnder(columns[index], cell);
});

test('lead names move with the rest of the table', async ({ page }) => {
  await page.goto(`${CRM_URL}/sales/leads`);
  const main = mainOf(page);
  const lead = crm.leads[0];
  const name = shownText(main, required(lead.companyName));
  const phone = shownText(main, required(lead.phone));
  await expectOneLine([name, phone]);

  // A narrow box makes the table scroll. A pinned name would stay while its row moves.
  const moved = await name.evaluate((node) => {
    let scroller = node.parentElement;
    while (scroller && !/auto|scroll/.test(getComputedStyle(scroller).overflowX))
      scroller = scroller.parentElement;
    if (!scroller) throw new Error('The leads table has no scroller');
    scroller.style.width = '400px';
    const before = node.getBoundingClientRect().x;
    scroller.scrollLeft = 150;
    return { by: before - node.getBoundingClientRect().x, scrolled: scroller.scrollLeft };
  });
  expect(moved).toEqual({ by: 150, scrolled: 150 });
});

test('a board card is one button', async ({ page }) => {
  await page.goto(`${CRM_URL}/sales`);
  const main = mainOf(page);
  const onBoard = crm.deals.filter((deal) => deal.pipelineId === crm.pipelines[0].id);
  const titles = onBoard.map((deal) => shownText(page, required(deal.title)));
  for (const title of titles) await expect(title).toHaveCount(1);

  // Nothing on the board can be pressed except the cards themselves.
  const board = blockWith(main, titles);
  await expect(
    board.locator('button, a, select, input, [role="button"]').filter({ visible: true })
  ).toHaveCount(onBoard.length);

  const deal = onBoard.find(({ id }) => id === CRM_DEAL_ID);
  const card = board.getByRole('button').filter({ hasText: required(deal?.title) });
  await expect(card).toHaveCount(1);
  await expect(card).toContainText(required(deal?.companyName));
  await expect(card).toContainText('$1,250.00');
  await card.click();
  await expect(page).toHaveURL(`${CRM_URL}/sales/deals/${CRM_DEAL_ID}`);
});

test('crm buttons stay 38px high', async ({ page }) => {
  await page.goto(`${CRM_URL}/sales`);
  await expectHeight(mainOf(page).getByRole('button', { name: 'Add deal', exact: true }), 38);
  await page.goto(`${CRM_URL}/customers/${CRM_CUSTOMER_ID}`);
  await expectHeight(mainOf(page).getByRole('button', { name: 'Edit details', exact: true }), 38);
});

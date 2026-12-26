import { expect, test } from '../fixtures';
import { CRM_URL, stubCrm } from './support/crm';
import { crmDeals } from './support/crmData';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

test('loads cards only for populated deal columns', async ({ page, context }) => {
  const unstubbed = await recordUnstubbedCalls(context);
  const deal = crmDeals().find((row) => row.id === '7288');
  if (!deal?.title || !deal.stageId) throw new Error('Missing first-stage deal fixture');
  await stubCrm(page, { deals: [deal] });
  const requested = new Set<string>();
  page.on('request', (request) => {
    const match = new URL(request.url()).pathname.match(/\/stages\/(\d+)\/deals$/);
    if (match) requested.add(match[1]);
  });

  await page.goto(`${CRM_URL}/sales`);
  await expect(page.getByText(deal.title, { exact: true })).toBeVisible();
  expect([...requested]).toEqual([deal.stageId]);
  await expect(page.getByText(/^Loading[.…]/i)).toHaveCount(0);
  await expectNoUnstubbedCalls(page, unstubbed);
});

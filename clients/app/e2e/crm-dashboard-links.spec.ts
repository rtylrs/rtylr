import { encodeGetBusinessResponse } from '@voxire/voxie/hub/business/v1/types';
import {
  encodeGetDealBoardResponse,
  encodeGetDealStatsResponse,
  encodeGetLeadStatsResponse,
  encodeGetSalesActivityResponse,
  encodeGetSalesTaskCountsResponse,
  encodeListPipelinesResponse,
  encodeListRepsResponse,
  encodeListSalesTasksResponse,
  encodeListStageDealsResponse,
  type Pipeline,
} from '@voxire/voxie/crm/sales/v1/types';
import type { Locator } from '@playwright/test';
import type { Page } from './fixtures';
import { expect, test } from './fixtures';
import { PORTAL_URL, stubMobileSession } from './mobile/support/session';

const API_URL = 'http://localhost:9999';

const PIPELINE: Pipeline = {
  id: '5',
  name: 'Sales',
  isDefault: true,
  stages: [
    { id: '51', pipelineId: '5', name: 'Qualified', position: 0, probability: 10, kind: 'open' },
    { id: '52', pipelineId: '5', name: 'Proposal', position: 1, probability: 50, kind: 'open' },
  ],
};

/** Stubs what the dashboard and the Deals page read, and returns any call that was missed. */
async function stubDashboard(page: Page): Promise<string[]> {
  const unstubbed: string[] = [];
  page.on('response', async (response) => {
    if (response.status() !== 500) return;
    if ((await response.text()).includes('TEST_LEAK')) unstubbed.push(response.url());
  });
  await stubMobileSession(page, page.context(), { appIds: ['crm'] });

  const json = (path: string, body: unknown) =>
    page.route(
      (url) => url.origin === API_URL && url.pathname === path,
      (route) => route.fulfill({ json: body })
    );
  await json(
    '/hub/business/v1/businesses/1',
    encodeGetBusinessResponse({ business: { id: '1', name: 'Northwind' } })
  );
  await json('/hub/subscription/v1/my', { subscription: null });
  await json('/crm/dashboard/v1/dashboard', { total_customers: 0, top_customers: [] });
  await json(
    '/crm/sales/v1/reps',
    encodeListRepsResponse({ reps: [{ id: '1', name: 'Sam Test' }] })
  );
  await json('/crm/sales/v1/leads/stats', encodeGetLeadStatsResponse({ byStatus: [] }));
  await json('/crm/sales/v1/activity', encodeGetSalesActivityResponse({ days: [], reps: [] }));
  await json(
    '/crm/sales/v1/tasks/counts',
    encodeGetSalesTaskCountsResponse({ overdue: 0, dueToday: 0, upcoming: 0 })
  );
  await json('/crm/sales/v1/tasks', encodeListSalesTasksResponse({ tasks: [], nextCursor: '' }));
  await json('/crm/sales/v1/pipelines', encodeListPipelinesResponse({ pipelines: [PIPELINE] }));
  await json(
    '/crm/sales/v1/deals/board',
    encodeGetDealBoardResponse({
      pipeline: PIPELINE,
      columns: PIPELINE.stages?.map((stage, index) => ({
        stage,
        deals: index === 0 ? 1 : 0,
        amount: index === 0 ? '810.00' : '0.00',
        weightedAmount: index === 0 ? '81.00' : '0.00',
      })),
    })
  );
  await json(
    '/crm/sales/v1/deals/stats',
    encodeGetDealStatsResponse({ openDeals: 1, openAmount: '810.00', weightedAmount: '81.00' })
  );
  const stageDeals = (stageId: string) =>
    stageId === '51'
      ? [
          {
            id: '300',
            pipelineId: '5',
            stageId,
            title: 'Cedar Bakery',
            companyName: 'Cedar Bakery',
            value: '810.00',
            billing: 'one_time',
            amount: '810.00',
            status: 'open',
            assignedTo: '1',
            createdAt: '1760000000',
          },
        ]
      : [];
  for (const { id = '' } of PIPELINE.stages ?? []) {
    await json(
      `/crm/sales/v1/stages/${id}/deals`,
      encodeListStageDealsResponse({ deals: stageDeals(id), nextCursor: '' })
    );
  }
  return unstubbed;
}

const LINKS: Array<{ name: string; find: (page: Page) => Locator }> = [
  {
    name: 'the Open pipeline tile',
    find: (page) => page.getByRole('button', { name: /^Open pipeline/ }),
  },
  {
    name: 'the Deals link on the pipeline card',
    find: (page) =>
      page
        .getByRole('region', { name: 'Sales', exact: true })
        .getByRole('button', { name: 'Deals', exact: true }),
  },
  {
    name: 'a pipeline stage bar',
    find: (page) =>
      page.getByRole('list', { name: 'Pipeline' }).getByRole('button', { name: /^Qualified/ }),
  },
];

test.describe('CRM dashboard links', () => {
  for (const { name, find } of LINKS) {
    test(`${name} opens the Deals board`, async ({ page }) => {
      const unstubbed = await stubDashboard(page);
      await page.goto(`${PORTAL_URL}/crm`);
      await expect(page.getByRole('heading', { name: 'Dashboard', level: 1 })).toBeVisible();

      await find(page).click();

      await expect(page).toHaveURL(`${PORTAL_URL}/crm/sales`);
      await expect(page.getByRole('heading', { name: 'Deals', level: 1 })).toBeVisible();
      await expect(
        page
          .getByRole('region', { name: 'Qualified' })
          .getByRole('button', { name: /Cedar Bakery/ })
      ).toBeVisible();
      expect(unstubbed).toEqual([]);
    });
  }
});

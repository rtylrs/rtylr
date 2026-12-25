import type { Locator } from '@playwright/test';
import { expectOneLine, expectUnder } from './desktop-layout';
import { expect, test } from './fixtures';
import { RECRUIT_URL, stubRecruitWorkspace, type RecruitWorkspace } from './mobile/support/recruit';
import {
  expectNoUnstubbedCalls,
  recordUnstubbedCalls,
  type UnstubbedCalls,
} from './mobile/support/unstubbed';

// These pin the desktop layout the Recruit phone fixes must leave alone.
test.use({ viewport: { width: 1280, height: 720 } });

let unstubbed: UnstubbedCalls;
let recruit: RecruitWorkspace;

test.beforeEach(async ({ page, context }, testInfo) => {
  test.skip(testInfo.project.name === 'chromium-390', 'the width is set in this file');
  unstubbed = await recordUnstubbedCalls(context);
  recruit = await stubRecruitWorkspace(page, context);
});

test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status === 'passed') await expectNoUnstubbedCalls(page, unstubbed);
});

test('a role keeps its status and actions on its own row', async ({ page }) => {
  await page.goto(`${RECRUIT_URL}/careers`);
  const main = page.getByRole('main').last();
  const header = (name: string): Locator => main.getByRole('columnheader', { name, exact: true });
  const row = main.getByRole('row', { name: /^Senior Roastery Operations/ });

  const cells = {
    Title: row.getByRole('cell', { name: recruit.careers[0].title }),
    Department: row.getByRole('cell', { name: 'Roastery operations', exact: true }),
    Location: row.getByRole('cell', { name: 'Beirut, Lebanon' }),
    Status: row.getByRole('cell', { name: 'Published' }),
    Actions: row.getByRole('cell').filter({ has: page.getByRole('button') }),
  };
  await expectOneLine(Object.keys(cells).map(header));
  await expectOneLine(Object.values(cells));
  for (const [name, cell] of Object.entries(cells)) await expectUnder(header(name), cell);
  await expectOneLine([
    row.getByRole('button', { name: 'Edit' }),
    row.getByRole('button', { name: 'Archive' }),
  ]);
});

test('a submission keeps its status beside the applicant', async ({ page }) => {
  await page.goto(`${RECRUIT_URL}/submissions`);
  const row = page
    .getByRole('main')
    .last()
    .getByRole('listitem')
    .filter({ hasText: recruit.submissions[0].candidateName });

  await expectOneLine([
    row.getByText(recruit.submissions[0].candidateName, { exact: true }),
    row.getByRole('combobox', { name: 'Status' }),
  ]);
});

test('a page section keeps its buttons beside its title', async ({ page }) => {
  await page.goto(`${RECRUIT_URL}/sections`);
  const row = page
    .getByRole('main')
    .last()
    .getByRole('listitem')
    .filter({ hasText: recruit.sections[0].title });

  // Only the first of the three buttons has a name today, so they are counted.
  const buttons = row.getByRole('button');
  await expect(buttons).toHaveCount(3);
  await expect(row.getByRole('button', { name: 'Hide from public page' })).toBeVisible();
  await expectOneLine([
    row.getByText(recruit.sections[0].title, { exact: true }),
    ...(await buttons.all()),
  ]);
});

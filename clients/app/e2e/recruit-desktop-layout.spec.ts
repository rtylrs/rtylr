import type { Locator } from '@playwright/test';
import { expectOneLine, expectUnder } from './desktop-layout';
import { test } from './fixtures';
import { RECRUIT_URL, stubRecruitWorkspace, type RecruitWorkspace } from './mobile/support/recruit';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './mobile/support/unstubbed';

// These pin the desktop layout the Recruit phone fixes must leave alone.
test.use({ viewport: { width: 1280, height: 720 } });

let unstubbed: string[];
let recruit: RecruitWorkspace;

test.beforeEach(async ({ page, context }, testInfo) => {
  test.skip(testInfo.project.name === 'chromium-390', 'These force a desktop width');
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

  await expectOneLine(['Title', 'Department', 'Location', 'Status', 'Actions'].map(header));
  await expectOneLine([
    row,
    row.getByRole('cell', { name: recruit.careers[0].title }),
    row.getByText('Published', { exact: true }),
    row.getByRole('button', { name: 'Edit' }),
    row.getByRole('button', { name: 'Archive' }),
  ]);
  await expectUnder(header('Title'), row.getByRole('cell', { name: recruit.careers[0].title }));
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

  await expectOneLine([
    row,
    row.getByText(recruit.sections[0].title, { exact: true }),
    row.getByRole('button').nth(0),
    row.getByRole('button').nth(1),
    row.getByRole('button').nth(2),
  ]);
});

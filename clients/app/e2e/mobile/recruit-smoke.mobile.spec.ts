import { test, expect } from '../fixtures';
import { RECRUIT_URL, stubRecruitWorkspace, type RecruitWorkspace } from './support/recruit';
import {
  expectNoFailures,
  expectSmokeScreen,
  recordFailures,
  type SmokeScreen,
} from './support/smoke';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

test.afterEach(async ({ page }) => {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth
  );
  expect(overflow, 'Recruit must fit the viewport').toBe(0);
});

type Screen = SmokeScreen<RecruitWorkspace>;

const screens: Screen[] = [
  { path: '/careers', heading: 'Careers', shows: (recruit) => recruit.careers[0].title },
  {
    path: '/submissions',
    heading: 'Submissions',
    shows: (recruit) => recruit.submissions[0].candidateName,
  },
  { path: '/sections', heading: 'Page sections', shows: (recruit) => recruit.sections[1].title },
];

const arabicScreens: Screen[] = [
  { path: '/careers', heading: 'الوظائف', shows: (recruit) => recruit.careers[0].title },
];

for (const language of ['en', 'ar'] as const) {
  test.describe(`recruit screens in ${language}`, () => {
    for (const screen of language === 'en' ? screens : arabicScreens) {
      test(`${screen.path} opens with its heading and data`, async ({ page, context }) => {
        const unstubbed = await recordUnstubbedCalls(context);
        const failures = recordFailures(page);
        const recruit = await stubRecruitWorkspace(page, context, { language });
        await page.goto(`${RECRUIT_URL}${screen.path}`);

        await expect(page.locator('html')).toHaveAttribute(
          'dir',
          language === 'ar' ? 'rtl' : 'ltr'
        );
        await expectSmokeScreen(page, screen, recruit);
        if (screen.path === '/submissions') {
          const first = recruit.submissions[0];
          const card = page.locator(`#submission-${first.id}`);
          await expect(card.getByText(first.email)).toBeVisible();
          await card.getByRole('button', { name: first.candidateName }).click();
          await expect(card.getByRole('region')).toBeVisible();
          expect(await card.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
        }
        await expectNoUnstubbedCalls(page, unstubbed);
        await expectNoFailures(page, failures);
      });
    }
  });
}

// The editor is a dialog drawn outside `main`, so the shared check cannot see it.
test('/careers/new opens the role editor', async ({ page, context }) => {
  const unstubbed = await recordUnstubbedCalls(context);
  const failures = recordFailures(page);
  await stubRecruitWorkspace(page, context);
  await page.goto(`${RECRUIT_URL}/careers/new`);

  const editor = page.getByRole('dialog', { name: 'New role' });
  await expect(editor).toBeVisible();
  await expect(editor.getByRole('button', { name: 'Create role' })).toBeVisible();
  await expectNoUnstubbedCalls(page, unstubbed);
  await expectNoFailures(page, failures);
});

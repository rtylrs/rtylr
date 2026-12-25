import { test, expect } from '../fixtures';
import { captureMobile, expectFitsViewport, expectNoHorizontalOverflow } from './support/checks';
import { FLOW_PROJECT_ID, FLOW_URL, stubFlowWorkspace } from './support/flow';
import { MOBILE_LANGUAGES } from './support/session';

const dir = { en: 'ltr', ar: 'rtl' };

for (const language of MOBILE_LANGUAGES) {
  test(`The board fits the phone (${language}) @screenshots`, async ({ page, context }) => {
    const flow = await stubFlowWorkspace(page, context, { language });
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}`);

    await expect(page.locator('html')).toHaveAttribute('dir', dir[language]);
    await expect(page.getByRole('heading', { name: flow.projects[0].name })).toBeVisible();

    const columns = page.locator('[data-board-column]');
    await expect(columns).toHaveCount(5);
    const live = flow.tasks.filter((task) => !task.archived);
    for (const status of flow.statuses.filter((row) => row.projectId === FLOW_PROJECT_ID)) {
      const titles = live.filter((task) => task.statusId === status.id).map((task) => task.title);
      const cards = page.locator(`[data-board-column="${status.id}"]`).getByRole('button', {
        name: /OPS-\d+/,
      });
      await expect(cards).toHaveCount(titles.length);
      for (const title of titles) await expect(cards.filter({ hasText: title })).toHaveCount(1);
    }

    // The columns strip scrolls sideways on purpose. The page around it must not.
    const strip = page.locator('[data-board-width]').locator('xpath=..');
    const [scrollWidth, clientWidth] = await strip.evaluate((element) => [
      element.scrollWidth,
      element.clientWidth,
    ]);
    expect(scrollWidth, 'five columns are wider than the phone').toBeGreaterThan(clientWidth);
    await expectFitsViewport(strip);
    await expectFitsViewport(columns.first());
    await expectNoHorizontalOverflow(page);

    await captureMobile(page, 'flow-board');
  });
}

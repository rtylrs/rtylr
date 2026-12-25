import type { Locator } from '@playwright/test';
import { test, expect } from '../fixtures';
import { captureMobile, expectFitsViewport, expectNoHorizontalOverflow } from './support/checks';
import { FLOW_SECOND_PROJECT_ID, FLOW_URL, flowProject, stubFlowWorkspace } from './support/flow';
import { MOBILE_LANGUAGES } from './support/session';

const dir = { en: 'ltr', ar: 'rtl' };
const copy = {
  en: {
    heading: 'All projects',
    name: 'Hamra branch opening: fit-out, licences, hiring, supplier contracts and the launch week',
    description:
      'Everything needed to open the Hamra branch on time, from the lease addendum and the health inspection to the kitchen fit-out, the card terminals, the opening rota and the invitation list for the soft opening.',
    second: 'Website refresh',
  },
  ar: {
    heading: 'جميع المشاريع',
    name: 'افتتاح فرع الحمرا: التجهيز والتراخيص والتوظيف وعقود المورّدين وأسبوع الافتتاح',
    description:
      'كل ما نحتاجه لافتتاح فرع الحمرا في موعده، من ملحق عقد الإيجار والتفتيش الصحي إلى تجهيز المطبخ وأجهزة الدفع بالبطاقة وجدول مناوبات الافتتاح وقائمة المدعوين إلى الافتتاح التجريبي.',
    second: 'تحديث الموقع',
  },
};

/**
 * The screen scrolls in its own box inside `<main>`, so that box is what would
 * scroll sideways. `expectNoHorizontalOverflow` only measures `<main>` and
 * what wraps it unless it is handed the box.
 */
const scrollerOf = (heading: Locator): Locator =>
  heading.locator('xpath=ancestor::div[contains(@class, "overflow-")][1]');

for (const language of MOBILE_LANGUAGES) {
  test(`Project cards fit the phone and show the whole name (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const { heading, name, description, second } = copy[language];
    await stubFlowWorkspace(page, context, {
      language,
      projects: [
        flowProject({ name, description }),
        flowProject({ id: FLOW_SECOND_PROJECT_ID, name: second, description: '', code: 'WEB' }),
      ],
    });
    await page.goto(`${FLOW_URL}/projects`);

    await expect(page.locator('html')).toHaveAttribute('dir', dir[language]);
    const main = page.locator('main');
    const pageTitle = main.getByRole('heading', { name: heading, exact: true });
    await expect(pageTitle).toBeVisible();

    const cards = main.getByRole('button').filter({ has: page.locator('p') });
    await expect(cards).toHaveCount(2);
    for (const card of await cards.all()) await expectFitsViewport(card);

    const title = cards.first().getByText(name, { exact: true });
    await expectFitsViewport(title);
    const [scrollWidth, clientWidth] = await title.evaluate((element) => [
      element.scrollWidth,
      element.clientWidth,
    ]);
    expect(scrollWidth, 'the long name wraps instead of being cut').toBeLessThanOrEqual(
      clientWidth
    );
    await expectNoHorizontalOverflow(page, scrollerOf(pageTitle));

    await captureMobile(page, 'flow-all-projects');
  });
}

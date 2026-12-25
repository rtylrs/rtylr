import type { Locator } from '@playwright/test';
import { test, expect } from '../fixtures';
import { captureMobile, expectFitsViewport, expectNoHorizontalOverflow } from './support/checks';
import {
  FLOW_ACTIVE_CYCLE_ID,
  FLOW_SECOND_PROJECT_ID,
  FLOW_URL,
  flowCycles,
  flowProject,
  stubFlowWorkspace,
  type FlowWorkspaceOptions,
} from './support/flow';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';

const dir = { en: 'ltr', ar: 'rtl' };
const copy = {
  en: {
    heading: 'Cycles',
    subtitle: 'Time-boxed delivery sprints for a project',
    newCycle: 'New cycle',
    project: 'Hamra branch opening: fit-out, licences, hiring and supplier contracts',
    second: 'Website refresh',
    cycle: 'Opening week: inspection, staff training, soft opening and the first weekend rush',
  },
  ar: {
    heading: 'الدورات',
    subtitle: 'دورات تسليم محددة المدة لمشروع',
    newCycle: 'دورة جديدة',
    project: 'افتتاح فرع الحمرا: التجهيز والتراخيص والتوظيف وعقود المورّدين',
    second: 'تحديث الموقع',
    cycle: 'أسبوع الافتتاح: التفتيش وتدريب الفريق والافتتاح التجريبي وزحمة أول عطلة أسبوع',
  },
};

/** A project and a running cycle whose names are far longer than the phone is wide. */
function longNames(language: MobileLanguage): FlowWorkspaceOptions {
  const { project, second, cycle } = copy[language];
  const [running, upcoming] = flowCycles(language);
  return {
    language,
    projects: [
      flowProject({ name: project }),
      flowProject({ id: FLOW_SECOND_PROJECT_ID, name: second, code: 'WEB' }),
    ],
    cycles: [{ ...running, name: cycle }, upcoming],
  };
}

/**
 * The screen scrolls in its own box inside `<main>`, so that box is what would
 * scroll sideways. `expectNoHorizontalOverflow` only measures `<main>` and
 * what wraps it unless it is handed the box.
 */
const scrollerOf = (heading: Locator): Locator =>
  heading.locator('xpath=ancestor::div[contains(@class, "overflow-")][1]');

const widths = (locator: Locator): Promise<number[]> =>
  locator.evaluate((element) => [element.scrollWidth, element.clientWidth]);

for (const language of MOBILE_LANGUAGES) {
  test(`The Cycles header fits the phone (${language}) @screenshots`, async ({ page, context }) => {
    const { heading, subtitle, newCycle } = copy[language];
    await stubFlowWorkspace(page, context, longNames(language));
    await page.goto(`${FLOW_URL}/cycles`);

    await expect(page.locator('html')).toHaveAttribute('dir', dir[language]);
    const main = page.locator('main');
    const pageTitle = main.getByRole('heading', { name: heading, exact: true });
    await expect(pageTitle).toBeVisible();

    const create = main.getByRole('button', { name: newCycle, exact: true });
    await expectFitsViewport(create);
    const button = await create.boundingBox();
    expect(button?.height, 'New cycle is a full touch target').toBeGreaterThanOrEqual(44);
    expect(button?.height, 'New cycle stays on one line').toBeLessThan(50);

    const lead = await main.getByText(subtitle, { exact: true }).boundingBox();
    expect(lead?.width, 'the subtitle has the row to itself').toBeGreaterThanOrEqual(250);
    await expectFitsViewport(main.getByRole('combobox').first());
    await expectNoHorizontalOverflow(page, scrollerOf(pageTitle));

    await captureMobile(page, 'flow-cycles');
  });

  test(`A long cycle name is readable in full on the phone (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const { cycle } = copy[language];
    await stubFlowWorkspace(page, context, longNames(language));
    await page.goto(`${FLOW_URL}/cycles/${FLOW_ACTIVE_CYCLE_ID}`);

    await expect(page.locator('html')).toHaveAttribute('dir', dir[language]);
    const title = page.locator('main').getByRole('heading', { name: cycle, exact: true });
    await expectFitsViewport(title);
    const [scrollWidth, clientWidth] = await widths(title);
    expect(scrollWidth, 'the name wraps instead of being cut').toBeLessThanOrEqual(clientWidth);
    await expectNoHorizontalOverflow(page, scrollerOf(title));

    await captureMobile(page, 'flow-cycle-detail');
  });
}

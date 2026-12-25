import type { Locator } from '@playwright/test';
import { test, expect, type Page } from '../fixtures';
import { charBox, type CharBox } from './support/bidi';
import { captureMobile } from './support/checks';
import { FLOW_URL, flowNotification, stubFlowWorkspace } from './support/flow';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';

const TITLE = '[Portal > Work] Fix the board (v2)';
const ACTOR = 'Layla Mansour';
const NOTICE = 'Backup finished (2 of 2).';

const notifications = [
  flowNotification({
    id: '900',
    type: 'comment',
    title: 'New comment',
    description: 'Retest passed (Dana). Closing.',
    taskTitle: TITLE,
    actorName: ACTOR,
  }),
  // No task: the row shows the title alone.
  flowNotification({ id: '901', type: 'assigned', title: NOTICE, taskTitle: undefined }),
];

/** `first` is read before `second`: on an earlier line, or to its left on the same one. */
function expectReadsBefore(first: CharBox, second: CharBox): void {
  const message = `"${first.char}" (${Math.round(first.left)}, ${Math.round(first.top)}) is read before "${second.char}" (${Math.round(second.left)}, ${Math.round(second.top)}) left to right`;
  const sameLine = first.top < second.bottom && second.top < first.bottom;
  if (sameLine) expect(first.right, message).toBeLessThanOrEqual(second.left + 1);
  else expect(first.bottom, message).toBeLessThanOrEqual(second.top + 1);
}

/** The English task title reads in the order it was typed, bracket to bracket. */
async function expectTitleInTypedOrder(title: Locator): Promise<void> {
  const at = (text: string, from = 0) => charBox(title, TITLE.indexOf(text, from));
  // Each pair sits in one unbreakable word, so both are on the same line.
  expect((await at('[')).right).toBeLessThanOrEqual((await at('P')).left + 1);
  expect((await at('k')).right).toBeLessThanOrEqual((await at(']')).left + 1);
  expect((await at('2')).right).toBeLessThanOrEqual((await charBox(title, -1)).left + 1);
  expectReadsBefore(await at('['), await at(']'));
  expectReadsBefore(await at(']'), await at('F'));
  expectReadsBefore(await at('['), await charBox(title, -1));
}

async function openInbox(page: Page, language: MobileLanguage) {
  await page.goto(`${FLOW_URL}/inbox`);
  const rows = page.locator('main').getByRole('listitem');
  const sentence = rows.getByRole('button').filter({ hasText: TITLE });
  await expect(sentence).toBeVisible();
  const notice = rows.getByRole('button').filter({ hasText: NOTICE });
  await expect(notice).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.lang)).toBe(language);
  return {
    sentence,
    title: sentence.getByText(TITLE, { exact: true }),
    actor: sentence.getByText(ACTOR, { exact: true }),
    notice,
  };
}

for (const language of MOBILE_LANGUAGES) {
  test(`an English task title reads in order in the ${language} inbox`, async ({
    page,
    context,
  }) => {
    await stubFlowWorkspace(page, context, { language, notifications });
    const { sentence, title, actor, notice } = await openInbox(page, language);
    await captureMobile(page, 'flow-inbox-bidi');

    await expectTitleInTypedOrder(title);
    expectReadsBefore(await charBox(actor, 0), await charBox(actor, -1));

    // A title shown alone keeps its full stop after the closing bracket.
    const close = await charBox(notice, NOTICE.indexOf(')'));
    const stop = await charBox(notice, -1);
    expect(close.right).toBeLessThanOrEqual(stop.left + 1);

    // The sentence around the names still runs in the reader's direction.
    const words = (await sentence.evaluate((element) => element.textContent)) ?? '';
    const firstWord = await charBox(sentence, 0);
    const name = await charBox(sentence, words.indexOf(ACTOR));
    const frame = await sentence.boundingBox();
    if (!frame) throw new Error('The sentence has no box');
    const middle = frame.x + frame.width / 2;
    if (language === 'ar') {
      // "تعليق جديد من Layla Mansour على ...": the Arabic opens at the right edge.
      expect(firstWord.left).toBeGreaterThan(middle);
      expect(firstWord.left).toBeGreaterThan(name.right);
    } else {
      // "Layla Mansour commented on ...": the name opens at the left edge.
      expect(firstWord.right).toBeLessThan(middle);
      const verb = await charBox(sentence, words.indexOf('commented'));
      expect(name.right).toBeLessThan(verb.left);
    }
  });
}

const BELL = { en: 'Notifications', ar: 'الإشعارات' };

for (const language of MOBILE_LANGUAGES) {
  test(`the bell panel shows the same sentence in ${language}`, async ({ page, context }) => {
    await stubFlowWorkspace(page, context, { language, notifications });
    await openInbox(page, language);
    await page.getByTitle(BELL[language], { exact: true }).click();
    const panel = page.getByRole('dialog', { name: BELL[language] });
    const sentence = panel.getByRole('listitem').getByRole('button').filter({ hasText: TITLE });
    await expect(sentence).toBeVisible();
    await captureMobile(page, 'bell-panel-bidi');
    await expectTitleInTypedOrder(sentence.getByText(TITLE, { exact: true }));
  });
}

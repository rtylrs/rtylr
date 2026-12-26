import type { Locator, Page } from '@playwright/test';
import { boxOf } from '../desktop-layout';
import { expect, test, type BrowserContext } from '../fixtures';
import { charBox } from './support/bidi';
import {
  captureMobile,
  expectNoHorizontalOverflow,
  expectTapTarget,
  expectWithinWidth,
} from './support/checks';
import { menuUrl, stubMenuWorkspace, type MenuWorkspaceOptions } from './support/menu';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';
import {
  expectNoUnstubbedCalls,
  recordUnstubbedCalls,
  type UnstubbedCalls,
} from './support/unstubbed';

const LATIN = 'Free pastry with every large filter coffee until eleven a.m.';
const ARABIC = 'قطعة معجنات مجانية مع كل قهوة مفلترة كبيرة حتى الحادية عشرة';
const LATIN_BODY = 'Every weekday, dine in and pickup, while stocks last.';
const ARABIC_BODY = 'كل أيام الأسبوع، في المحل أو للاستلام، حتى نفاد الكمية.';

type Banner = NonNullable<MenuWorkspaceOptions['banners']>[number];
type StampCard = NonNullable<MenuWorkspaceOptions['stampCards']>[number];

const saved = { createdAt: '2026-01-10T12:00:00Z', updatedAt: '2026-03-06T12:00:00Z' };

const banner = (id: string, title: string, body: string, position: number): Banner => ({
  id,
  title,
  body,
  imageUrl: '',
  linkUrl: '',
  position,
  isActive: true,
  startsAt: '',
  endsAt: '',
  ...saved,
});

const BANNERS = [banner('416', LATIN, LATIN_BODY, 0), banner('409', ARABIC, ARABIC_BODY, 1)];

const stampCard = (id: string, title: string, rewardLabel: string): StampCard => ({
  id,
  locationId: '0',
  title,
  description: '',
  stampsRequired: 10,
  rewardType: 'free_item',
  rewardLabel,
  rewardItemId: '0',
  rewardValue: 0,
  qualifyingMinAmount: 0,
  isActive: true,
  ...saved,
});

const STAMP_CARDS = [
  stampCard('238', 'Ten coffees card for the regulars of Harbour View', 'A free large coffee'),
  stampCard('231', 'بطاقة عشر قهوات لرواد المقهى الدائمين في المرفأ', 'قهوة كبيرة مجانية'),
];

const COPY = {
  en: {
    heading: 'Promos & Loyalty',
    bannerTitle: 'Banner title (e.g. Happy Hour 20% off)',
    add: ['Add banner', 'Add stamp card'],
    remove: (title: string) => `Delete the banner ${title}`,
  },
  ar: {
    heading: 'العروض والولاء',
    bannerTitle: 'عنوان العرض (مثلاً خصم 20% المساء)',
    add: ['إضافة لافتة', 'إضافة بطاقة أختام'],
    remove: (title: string) => `حذف اللافتة ${title}`,
  },
};

const PHONES = [
  { width: 440, height: 956 },
  { width: 390, height: 844 },
];

let unstubbed: UnstubbedCalls;

test.beforeEach(async ({ context }) => {
  unstubbed = await recordUnstubbedCalls(context);
});

// No write is stubbed, so a banner deleted or added by any test here fails it.
test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status === 'passed') await expectNoUnstubbedCalls(page, unstubbed);
});

async function openPromos(
  page: Page,
  context: BrowserContext,
  language: MobileLanguage
): Promise<Locator> {
  await stubMenuWorkspace(page, context, { language, banners: BANNERS, stampCards: STAMP_CARDS });
  await page.goto(menuUrl('/menus/promos'));
  await expect(page.locator('html')).toHaveAttribute('dir', language === 'ar' ? 'rtl' : 'ltr');
  const main = page.getByRole('main').last();
  await expect(
    main.getByRole('heading', { name: COPY[language].heading, exact: true })
  ).toBeVisible();
  await expect(main.getByText(LATIN, { exact: true })).toBeVisible();
  await expect(main.getByText('A free large coffee')).toBeVisible();
  return main;
}

interface Edges {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

const textEdges = (target: Locator): Promise<Edges> =>
  target.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    const { left, right, top, bottom } = range.getBoundingClientRect();
    return { left, right, top, bottom };
  });

/** Every letter is drawn inside the element, and the name starts on its own side. */
async function expectNameShown(name: Locator, rightToLeft: boolean): Promise<void> {
  const [text, box] = [await textEdges(name), await boxOf(name)];
  const message = `${name}: ${JSON.stringify(text)} inside ${JSON.stringify(box)}`;
  expect(text.left, message).toBeGreaterThanOrEqual(box.x - 0.5);
  expect(text.right, message).toBeLessThanOrEqual(box.x + box.width + 0.5);
  expect(text.bottom, message).toBeLessThanOrEqual(box.y + box.height + 1);
  const [first, second] = [await charBox(name, 0), await charBox(name, 1)];
  if (rightToLeft) expect(first.left).toBeGreaterThan(second.left);
  else expect(first.left).toBeLessThan(second.left);
}

for (const language of MOBILE_LANGUAGES) {
  const copy = COPY[language];
  for (const viewport of PHONES) {
    test.describe(`menu promos in ${language} at ${viewport.width}px`, () => {
      test.use({ viewport });

      test('both cards fit the page @screenshots', async ({ page, context }) => {
        const main = await openPromos(page, context, language);
        if (viewport.width === 440) await captureMobile(page, 'menu-promos');
        await expectNoHorizontalOverflow(page);

        await expect(main.locator('section')).toHaveCount(2);
        for (const card of await main.locator('section').all()) {
          await expectWithinWidth(card);
          for (const field of await card.getByRole('textbox').all()) await expectWithinWidth(field);
        }
        await expectWithinWidth(main.getByPlaceholder(copy.bannerTitle));
        for (const name of copy.add) await expectWithinWidth(main.getByRole('button', { name }));
        if (viewport.width === 440) await captureMobile(page, 'menu-promos-lower');
      });

      test('names and details read whole, in their own direction', async ({ page, context }) => {
        const main = await openPromos(page, context, language);
        const names: [string, boolean][] = [
          [LATIN, false],
          [LATIN_BODY, false],
          [ARABIC, true],
          [ARABIC_BODY, true],
          [STAMP_CARDS[0].title ?? '', false],
          [STAMP_CARDS[1].title ?? '', true],
        ];
        for (const [text, rightToLeft] of names) {
          const name = main.getByText(text, { exact: true });
          await expectWithinWidth(name);
          await expectNameShown(name, rightToLeft);
        }
      });

      test('each banner has a named delete button of its own', async ({ page, context }) => {
        const main = await openPromos(page, context, language);
        for (const { title = '' } of BANNERS) {
          const remove = main.getByRole('button', { name: copy.remove(title), exact: true });
          await expect(remove).toBeVisible();
          await expectWithinWidth(remove);
          await expectTapTarget(remove);
          const button = await boxOf(remove);
          const name = await boxOf(main.getByText(title, { exact: true }));
          expect(name.y, 'the button is on the row of its banner').toBeLessThan(
            button.y + button.height / 2
          );
          expect(name.y + name.height + 40).toBeGreaterThan(button.y + button.height / 2);
          const gap = Math.max(button.x - name.x - name.width, name.x - button.x - button.width);
          expect(gap, 'the button is clear of the name').toBeGreaterThanOrEqual(8);

          // Focus alone deletes nothing.
          await remove.focus();
          await expect(remove).toBeFocused();
          const reached = await remove.evaluate((element) => {
            const box = element.getBoundingClientRect();
            const hit = document.elementFromPoint(
              (box.left + box.right) / 2,
              (box.top + box.bottom) / 2
            );
            return !!hit && element.contains(hit);
          });
          expect(reached, 'nothing covers the button').toBe(true);
        }
      });
    });
  }

  test(`from 640px the delete button and one line names return in ${language}`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 700, height: 900 });
    const main = await openPromos(page, context, language);
    const remove = main.getByRole('button', { name: copy.remove(LATIN), exact: true });
    expect((await boxOf(remove)).width).toBe(28);
    const name = await boxOf(main.getByText(LATIN, { exact: true }));
    expect(name.height, 'one line').toBeLessThan(24);
    await expectNoHorizontalOverflow(page);
  });
}

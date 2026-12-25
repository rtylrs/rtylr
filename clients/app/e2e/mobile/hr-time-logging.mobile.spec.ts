import type { Locator } from '@playwright/test';
import { test, expect } from '../fixtures';
import { expectStartVisible } from './support/bidi';
import { expectFitsViewport, expectNoHorizontalOverflow, expectTapTarget } from './support/checks';
import { HR_URL, hrDay, hrTimeEntry, stubHrWorkspace } from './support/hr';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

const TEXT = {
  en: { add: 'Add Entry', remove: 'Delete', dialog: 'New Time Entry' },
  ar: { add: 'إضافة إدخال', remove: 'حذف', dialog: 'إدخال وقت جديد' },
};

async function overlaps(first: Locator, second: Locator): Promise<boolean> {
  const [a, b] = [await first.boundingBox(), await second.boundingBox()];
  if (!a || !b) throw new Error('Nothing to measure');
  return a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
}

// HR-M03: in Arabic the add button sat on the app bar and covered the avatar.
for (const language of MOBILE_LANGUAGES) {
  for (const width of [440, 390]) {
    test(`the add button covers nothing in ${language} at ${width}px`, async ({
      page,
      context,
    }) => {
      const text = TEXT[language];
      await page.setViewportSize({ width, height: 956 });
      const unstubbed = await recordUnstubbedCalls(context);
      await stubHrWorkspace(page, context, {
        language,
        timeEntries: Array.from({ length: 16 }, (_, index) =>
          hrTimeEntry({ id: String(8301 + index), date: hrDay(-(index % 3)) })
        ),
      });
      await page.goto(`${HR_URL}/time`);
      const main = page.getByRole('main').last();
      const add = main.getByRole('button', { name: text.add, exact: true });
      const removes = main.getByRole('button', { name: text.remove, exact: true });
      await expect(removes).toHaveCount(16);

      await expectFitsViewport(add);
      await expectTapTarget(add);
      await expectNoHorizontalOverflow(page);
      expect(await overlaps(add, page.locator('#portal-app-bar')), 'covers the app bar').toBe(
        false
      );

      // At the end of the list the last row, with its delete button, is clear of the add button.
      const last = removes.last();
      await main.evaluate((element) => element.scrollTo(0, element.scrollHeight));
      await expect(last).toBeInViewport({ ratio: 1 });
      await expect
        .poll(() => overlaps(add, last.locator('xpath=..')), { message: 'covers the last row' })
        .toBe(false);
      // The stubbed description is long and in English, whatever the reader's language.
      await expectStartVisible(last.locator('xpath=..').getByText('Stock count', { exact: false }));
      await expectNoUnstubbedCalls(page, unstubbed);

      // The dialog it opens lies over the button.
      await add.tap();
      await expect(page.getByRole('heading', { name: text.dialog, exact: true })).toBeVisible();
      const reachable = await add.evaluate((element) => {
        const box = element.getBoundingClientRect();
        return element.contains(
          document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)
        );
      });
      expect(reachable, 'the add button is over its dialog').toBe(false);
    });
  }
}

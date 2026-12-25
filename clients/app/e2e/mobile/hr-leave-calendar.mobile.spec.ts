import { test, expect } from '../fixtures';
import { expectNoHorizontalOverflow } from './support/checks';
import { HR_URL, hrDay, hrLeaveCalendarEntry, stubHrWorkspace } from './support/hr';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

const TEXT = {
  en: { tab: 'Team Calendar', sunday: 'Sun', person: 'Karim Saab' },
  ar: { tab: 'تقويم الفريق', sunday: 'أحد', person: 'كريم صعب' },
};

// HR-M01: the month was wider than the card, which cut Saturday and hid Sunday.
for (const language of MOBILE_LANGUAGES) {
  for (const width of [440, 390]) {
    test(`the team calendar scrolls to Sunday in ${language} at ${width}px`, async ({
      page,
      context,
    }) => {
      const text = TEXT[language];
      await page.setViewportSize({ width, height: 956 });
      const unstubbed = await recordUnstubbedCalls(context);
      await stubHrWorkspace(page, context, {
        language,
        leaveCalendar: [
          // Saturday 14 and Sunday 15 March.
          hrLeaveCalendarEntry({
            employeeName: text.person,
            startDate: hrDay(3),
            endDate: hrDay(4),
          }),
        ],
      });
      await page.goto(`${HR_URL}/leave`);
      const main = page.getByRole('main').last();
      await main.getByRole('button', { name: text.tab, exact: true }).click();

      const sunday = main.getByText(text.sunday, { exact: true });
      const pills = main.getByText(text.person, { exact: true });
      await expect(pills).toHaveCount(2);
      await expectNoHorizontalOverflow(page);

      const box = sunday.locator('xpath=ancestor::div[contains(@style, "overflow")][1]');
      // A box that only hides its overflow can still be scrolled by script, not by a finger.
      await expect(box).toHaveCSS('overflow-x', 'auto');
      await expect(sunday).not.toBeInViewport({ ratio: 0.5 });
      expect((await sunday.boundingBox())?.width).toBeGreaterThanOrEqual(96);

      await pills.last().scrollIntoViewIfNeeded();
      await sunday.evaluate((day) => day.scrollIntoView({ block: 'nearest', inline: 'nearest' }));
      for (const target of [sunday, pills.last()]) {
        const [inner, frame] = [await target.boundingBox(), await box.boundingBox()];
        if (!inner || !frame) throw new Error('Nothing to measure');
        expect(inner.x).toBeGreaterThanOrEqual(frame.x - 1);
        expect(inner.x + inner.width).toBeLessThanOrEqual(frame.x + frame.width + 1);
      }
      const pill = await pills.last().evaluate((element) => ({
        cut: element.scrollWidth > element.clientWidth,
        size: Number.parseFloat(getComputedStyle(element).fontSize),
      }));
      expect(pill).toEqual({ cut: false, size: 12 });
      await expectNoUnstubbedCalls(page, unstubbed);
    });
  }
}

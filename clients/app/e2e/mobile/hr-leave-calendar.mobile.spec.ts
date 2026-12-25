import { test, expect } from '../fixtures';
import { expectStartVisible } from './support/bidi';
import { expectNoHorizontalOverflow } from './support/checks';
import { HR_URL, hrDay, hrLeaveCalendarEntry, stubHrWorkspace } from './support/hr';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

/** Too long for a day, and Latin in both languages. */
const LONG_NAME = 'Alexandre-Emmanuel de Villeneuve-Khoury';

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
          // Monday 9 March.
          hrLeaveCalendarEntry({
            id: '6141',
            employeeName: LONG_NAME,
            startDate: hrDay(-2),
            endDate: hrDay(-2),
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

      const box = main.getByRole('region', { name: text.tab, exact: true });
      // A box that only hides its overflow can still be scrolled by script, not by a finger.
      await expect(box).toHaveCSS('overflow-x', 'auto');
      await expect(sunday).not.toBeInViewport({ ratio: 0.5 });
      expect((await sunday.boundingBox())?.width).toBeGreaterThanOrEqual(96);

      await expectStartVisible(main.getByText(LONG_NAME, { exact: true }));

      // A keyboard reaches the days off screen too.
      const scrolled = () => box.evaluate((element) => Math.abs(element.scrollLeft));
      const [onward, back] =
        language === 'ar' ? ['ArrowLeft', 'ArrowRight'] : ['ArrowRight', 'ArrowLeft'];
      await box.focus();
      await page.keyboard.press(onward);
      await expect.poll(scrolled).toBeGreaterThan(20);
      await page.keyboard.press(back);
      await expect.poll(scrolled).toBe(0);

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

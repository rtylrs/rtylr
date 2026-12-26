import type { Locator, Page } from '@playwright/test';
import { test, expect } from '../fixtures';
import { charBox } from './support/bidi';
import { captureMobile, expectNoHorizontalOverflow, expectTapTarget } from './support/checks';
import { FINANCE_URL, stubFinanceWorkspace } from './support/finance';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

/**
 * The item lines on step 2 of a new invoice (FIN-M04). On a phone every line
 * is read and filled in without sliding anything sideways.
 */
const WORDS = {
  en: {
    items: '2 Items',
    description: 'Description',
    quantity: 'Qty',
    price: 'Price',
    tax: 'Tax %',
    total: 'Total',
    remove: (line: number) => `Remove line ${line}`,
  },
  ar: {
    items: '2 البنود',
    description: 'الوصف',
    quantity: 'الكمية',
    price: 'السعر',
    tax: 'الضريبة %',
    total: 'الإجمالي',
    remove: (line: number) => `حذف السطر ${line}`,
  },
} as const;

const LONG_LATIN = 'Catering for the annual partner conference in Beirut, two full days with staff';
const LONG_ARABIC = 'خدمة ضيافة للمؤتمر السنوي للشركاء في بيروت لمدة يومين كاملين مع فريق العمل';

/** 440px is the iPhone 16 Pro Max, 390px the narrowest phone we support. */
const WIDTHS = [440, 390];

const screen = (page: Page): Locator => page.getByRole('main').last();
/** Row 0 holds the column names. */
const line = (page: Page, number: number): Locator => screen(page).getByRole('row').nth(number);
const field = (page: Page, number: number, index: number): Locator =>
  line(page, number).locator('input').nth(index);

async function openItems(page: Page, language: 'en' | 'ar') {
  await page.goto(`${FINANCE_URL}/invoices/new`);
  await screen(page).getByRole('button', { name: WORDS[language].items, exact: true }).click();
  await expect(line(page, 1)).toBeVisible();
}

const addLine = (page: Page): Promise<void> =>
  screen(page).getByRole('button', { name: 'Add line item' }).click();

async function fillLine(page: Page, number: number, values: readonly string[]) {
  for (const [index, value] of values.entries()) await field(page, number, index).fill(value);
}

const valuesOf = (page: Page, number: number): Promise<string[]> =>
  line(page, number)
    .locator('input')
    .evaluateAll((inputs) => inputs.map((input) => (input as HTMLInputElement).value));

/** Scrolls the page down to the target, puts every sideways scroll back at its start, and measures. */
async function expectWholeWithoutSliding(target: Locator) {
  const cut = await target.evaluate((element) => {
    element.scrollIntoView({ block: 'center' });
    for (let box = element.parentElement; box; box = box.parentElement) box.scrollLeft = 0;
    const own = element.getBoundingClientRect();
    const found = own.width && own.height ? [] : ['it is not drawn'];
    for (let box = element.parentElement; box; box = box.parentElement) {
      if (box !== document.documentElement && getComputedStyle(box).overflowX === 'visible') {
        continue;
      }
      const frame = box.getBoundingClientRect();
      const left = frame.left + box.clientLeft;
      const right = left + box.clientWidth;
      if (own.left < left - 1 || own.right > right + 1) {
        found.push(
          `${Math.round(own.left)}px to ${Math.round(own.right)}px is outside ${Math.round(left)}px to ${Math.round(right)}px of ${box.tagName}`
        );
      }
    }
    return found;
  });
  expect(cut, `${target} is whole without sliding`).toEqual([]);
}

/** Nothing around the lines can be slid sideways. */
async function expectNoSidewaysScroller(page: Page) {
  const sliding = await line(page, 1).evaluate((element) => {
    const found: string[] = [];
    for (let box: Element | null = element; box; box = box.parentElement) {
      if (box.scrollWidth > box.clientWidth + 1 && getComputedStyle(box).overflowX !== 'visible') {
        found.push(`${box.tagName} ${box.scrollWidth}px in ${box.clientWidth}px`);
      }
    }
    return found;
  });
  expect(sliding).toEqual([]);
}

async function expectNoOverlap(parts: readonly Locator[]) {
  const boxes = await Promise.all(
    parts.map((part) => part.evaluate((element) => element.getBoundingClientRect().toJSON()))
  );
  for (const [index, a] of boxes.entries()) {
    for (const [offset, b] of boxes.slice(index + 1).entries()) {
      const apart =
        a.right <= b.left + 0.5 ||
        b.right <= a.left + 0.5 ||
        a.bottom <= b.top + 0.5 ||
        b.bottom <= a.top + 0.5;
      expect(apart, `${parts[index]} and ${parts[index + 1 + offset]} overlap`).toBe(true);
    }
  }
}

for (const language of MOBILE_LANGUAGES) {
  const words = WORDS[language];

  for (const width of WIDTHS) {
    test(`item lines are filled in without sliding at ${width}px in ${language}`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width, height: 956 });
      const unstubbed = await recordUnstubbedCalls(context);
      await stubFinanceWorkspace(page, context, { language });
      await openItems(page, language);
      await captureMobile(page, `fin-invoice-lines-empty-${width}`);

      await fillLine(page, 1, [LONG_LATIN, '2', '123456.78', '11']);
      await addLine(page);
      await fillLine(page, 2, [LONG_ARABIC, '3', '25.50', '0']);
      await field(page, 2, 3).blur();
      await captureMobile(page, `fin-invoice-lines-filled-${width}`);

      // 2 x 123456.78 and 11% of it; 3 x 25.50 with no tax.
      for (const [number, amount] of [
        [1, '$274,074.05'],
        [2, '$76.50'],
      ] as const) {
        const total = line(page, number).getByText(amount, { exact: true });
        const remove = line(page, number).getByRole('button', { name: words.remove(number) });
        const fields = await line(page, number).locator('input').all();
        expect(fields).toHaveLength(4);
        for (const part of [...fields, total, remove]) await expectWholeWithoutSliding(part);
        await expectNoOverlap([...fields, total, remove]);

        for (const input of fields) {
          await expectTapTarget(input);
          expect(
            await input.evaluate((element) => parseFloat(getComputedStyle(element).fontSize)),
            'a smaller font makes an iPhone zoom in'
          ).toBeGreaterThanOrEqual(16);
        }
        for (const input of fields.slice(1)) {
          expect(
            await input.evaluate((element) => element.scrollWidth <= element.clientWidth + 1),
            'the typed number is cut off'
          ).toBe(true);
        }
        await expectTapTarget(remove);

        const label = await line(page, number)
          .getByText(words.total, { exact: true })
          .evaluate((element) => {
            const text = document.createRange();
            text.selectNodeContents(element);
            const { left, right } = text.getBoundingClientRect();
            return { left, right };
          });
        const first = await charBox(total, 0);
        const last = await charBox(total, amount.length - 1);
        const gap = language === 'ar' ? label.right - last.right : label.left - first.left;
        expect(Math.abs(gap), 'the total starts where its label does').toBeLessThan(3);

        // The symbol, the first digit and the last one read left to right.
        const second = await charBox(total, 1);
        expect(first.left).toBeLessThan(second.left);
        expect(second.left).toBeLessThan(last.left);
      }

      // The description has a row of its own, then quantity and price, then tax.
      const [description, quantity, price, tax] = await Promise.all(
        [0, 1, 2, 3].map((index) =>
          field(page, 1, index).evaluate((element) => element.getBoundingClientRect().toJSON())
        )
      );
      expect(description.bottom).toBeLessThan(quantity.top);
      expect(price.top).toBeCloseTo(quantity.top, 0);
      expect(price.bottom).toBeLessThan(tax.top);
      expect(quantity.left < price.left).toBe(language === 'en');

      for (const label of [
        words.description,
        words.quantity,
        words.price,
        words.tax,
        words.total,
      ]) {
        await expectWholeWithoutSliding(line(page, 1).getByText(label, { exact: true }));
      }

      await expectNoSidewaysScroller(page);
      await expectNoHorizontalOverflow(page);
      await expectNoUnstubbedCalls(page, unstubbed);
    });
  }

  test(`a description reads in its own direction in ${language}`, async ({ page, context }) => {
    await stubFinanceWorkspace(page, context, { language });
    await openItems(page, language);
    const description = field(page, 1, 0);
    const directionOf = () =>
      description.evaluate((element) => getComputedStyle(element).direction);
    const alignmentOf = () =>
      description.evaluate((element) => getComputedStyle(element).textAlign);
    const side = language === 'ar' ? 'right' : 'left';

    expect(await alignmentOf()).toBe(side);
    await description.fill(LONG_ARABIC);
    expect(await directionOf()).toBe('rtl');
    await description.fill(LONG_LATIN);
    expect(await directionOf()).toBe('ltr');
    expect(await alignmentOf()).toBe(side);
  });

  test(`removing a line keeps the others as typed in ${language}`, async ({ page, context }) => {
    await stubFinanceWorkspace(page, context, { language });
    await openItems(page, language);
    await fillLine(page, 1, ['Beans', '4', '19.99', '0']);
    await addLine(page);
    await fillLine(page, 2, ['Catering', '2', '25.50', '11']);
    expect(await valuesOf(page, 1)).toEqual(['Beans', '4', '19.99', '0']);

    const kept = await field(page, 2, 0).elementHandle();
    await line(page, 1)
      .getByRole('button', { name: words.remove(1), exact: true })
      .tap();

    await expect(line(page, 2)).toHaveCount(0);
    expect(await valuesOf(page, 1)).toEqual(['Catering', '2', '25.5', '11']);
    await expect(line(page, 1).getByText('$56.61', { exact: true })).toBeVisible();
    await expect(
      line(page, 1).getByRole('button', { name: words.remove(1), exact: true })
    ).toBeVisible();
    expect(await kept?.evaluate((element) => element.isConnected)).toBe(true);
  });

  test(`crossing the breakpoint keeps what is being typed in ${language}`, async ({
    page,
    context,
  }) => {
    await stubFinanceWorkspace(page, context, { language });
    await openItems(page, language);
    await fillLine(page, 1, ['Catering', '2', '25.50', '11']);
    const price = field(page, 1, 2);
    // The field shows 25.5 once left: taking off the 5 leaves an unfinished amount.
    await field(page, 1, 3).blur();
    await expect(price).toHaveValue('25.5');
    await price.press('End');
    await price.press('Backspace');
    const typing = await price.elementHandle();
    const table = screen(page).getByRole('table');
    const header = table.locator('thead');

    // Upright, on its side, a desktop window, and upright again.
    for (const [width, height, display] of [
      [440, 956, 'block'],
      [956, 440, 'table'],
      [1280, 800, 'table'],
      [440, 956, 'block'],
    ] as const) {
      await page.setViewportSize({ width, height });
      await expect(table).toHaveCSS('display', display);
      const headerHeight = await header.evaluate((element) => element.clientHeight);
      expect(headerHeight > 1, `column names are drawn at ${width}px`).toBe(display === 'table');
      await expect(line(page, 1).locator('label').first()).toBeVisible({
        visible: display === 'block',
      });
      await expect(price).toBeFocused();
      // The unfinished amount is only in the field, so mounting it again would lose it.
      expect(await valuesOf(page, 1)).toEqual(['Catering', '2', '25.', '11']);
      expect(await typing?.evaluate((element) => element.isConnected)).toBe(true);
    }
    await price.pressSequentially('75');
    await expect(line(page, 1).getByText('$57.17', { exact: true })).toBeVisible();
  });

  test(`a screen reader still gets a table with named fields in ${language}`, async ({
    page,
    context,
  }) => {
    await stubFinanceWorkspace(page, context, { language });
    await openItems(page, language);
    await addLine(page);

    // The browser's own tree: display classes can strip the roles from a table.
    const session = await context.newCDPSession(page);
    const { nodes } = await session.send('Accessibility.getFullAXTree');
    const named = (role: string) =>
      nodes
        .filter((node) => !node.ignored && node.role?.value === role)
        .map((node) => String(node.name?.value ?? ''));

    expect(named('table')).toHaveLength(1);
    expect(named('row')).toHaveLength(3);
    expect(named('cell').length + named('gridcell').length).toBe(12);
    // The names are drawn in capitals, and the browser reads them out as drawn.
    expect(
      named('columnheader')
        .slice(0, 5)
        .map((name) => name.toUpperCase())
    ).toEqual(
      [words.description, words.quantity, words.price, words.tax, words.total].map((name) =>
        name.toUpperCase()
      )
    );
    const twice = (names: readonly string[]) => [...names, ...names].sort();
    expect(named('spinbutton').sort()).toEqual(twice([words.quantity, words.tax]));
    expect(named('textbox').sort()).toEqual(twice([words.description, words.price]));
    expect(named('button')).toEqual(expect.arrayContaining([words.remove(1), words.remove(2)]));
  });
}

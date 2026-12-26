import type { Locator, Page } from '@playwright/test';
import { boxOf, shownText } from '../desktop-layout';
import { expect, test, type BrowserContext } from '../fixtures';
import { charBox } from './support/bidi';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
} from './support/checks';
import { menuOrder, menuUrl, stubMenuWorkspace, type MenuOrder } from './support/menu';
import { scrollerOf } from './support/scroller';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';
import {
  expectNoUnstubbedCalls,
  recordUnstubbedCalls,
  type UnstubbedCalls,
} from './support/unstubbed';

const LATIN = 'Alexandra Papadopoulos Montgomery of Harbour View Residences';
const ARABIC = 'ألكسندرا بابادوبولوس مونتغمري من سكن إطلالة المرفأ في بيروت';
const LATIN_ITEM = 'Iced spanish latte with house made salted caramel and oat milk';
const ARABIC_ITEM = 'لاتيه إسباني مثلج بالكراميل المملح المحضر في المحل وحليب الشوفان';

/** The two on top are open for changes, the third is done. */
const ORDERS: MenuOrder[] = [
  menuOrder(
    9374,
    [
      [2417, LATIN_ITEM, 120, 6.75],
      [2388, ARABIC_ITEM, 85, 4.5],
    ],
    { customer_name: LATIN, created_at: '2026-03-11T11:40:00Z' }
  ),
  menuOrder(9351, [[2402, 'Flat white', 2, 4.25]], {
    status: 'preparing',
    customer_name: ARABIC,
    created_at: '2026-03-11T11:25:00Z',
  }),
  menuOrder(9338, [[2388, 'Pistachio croissant', 3, 4.5]], {
    status: 'completed',
    customer_name: 'Rana Haddad',
    created_at: '2026-03-11T10:50:00Z',
  }),
];

const PHONES = [
  { width: 440, height: 956 },
  { width: 390, height: 844 },
];

const TABS = ['All', 'Pending', 'In Progress', 'Completed'];

let unstubbed: UnstubbedCalls;

test.beforeEach(async ({ context }) => {
  unstubbed = await recordUnstubbedCalls(context);
});

// A status change is never stubbed, so an order touched by any test here fails it.
test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status === 'passed') await expectNoUnstubbedCalls(page, unstubbed);
});

async function openOrders(
  page: Page,
  context: BrowserContext,
  language: MobileLanguage,
  orders = ORDERS,
  now?: null
): Promise<Locator> {
  await stubMenuWorkspace(page, context, { language, orders, now });
  await page.goto(menuUrl('/orders'));
  await expect(page.locator('html')).toHaveAttribute('dir', language === 'ar' ? 'rtl' : 'ltr');
  const main = page.getByRole('main').last();
  await expect(main.getByRole('heading', { name: 'Orders', exact: true })).toBeVisible();
  await expect(main.getByRole('tablist')).toBeVisible();
  return main;
}

const views = (main: Locator): Locator => main.getByRole('button', { name: 'View' });
const orderRow = (main: Locator, id: number): Locator => main.locator('tr', { hasText: `#${id}` });

interface Edges {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

const edges = async (target: Locator): Promise<Edges> => {
  const box = await boxOf(target);
  return { left: box.x, right: box.x + box.width, top: box.y, bottom: box.y + box.height };
};

/** The box the drawn text fills, which can be wider than its element. */
const textEdges = (target: Locator): Promise<Edges> =>
  target.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    const { left, right, top, bottom } = range.getBoundingClientRect();
    return { left, right, top, bottom };
  });

function expectInside(inner: Edges, outer: Edges, what: string, room = 0): void {
  const message = `${what}: ${JSON.stringify(inner)} inside ${JSON.stringify(outer)}`;
  expect(inner.left - room, message).toBeGreaterThanOrEqual(outer.left - 0.5);
  expect(inner.right + room, message).toBeLessThanOrEqual(outer.right + 0.5);
  expect(inner.top - room, message).toBeGreaterThanOrEqual(outer.top - 0.5);
  expect(inner.bottom + room, message).toBeLessThanOrEqual(outer.bottom + 0.5);
}

/** A tap on the middle of the target reaches it, and nothing drawn over it. */
async function expectOnTop(target: Locator): Promise<void> {
  const box = await edges(target);
  const reached = await target.evaluate(
    (element, [x, y]) => {
      const hit = document.elementFromPoint(x, y);
      return !!hit && (hit === element || element.contains(hit));
    },
    [(box.left + box.right) / 2, (box.top + box.bottom) / 2]
  );
  expect(reached, `${target} is on top at its middle`).toBe(true);
}

/** Brings the target to the middle without scrolling sideways, so what a phone cuts stays cut. */
const scrollDownTo = (target: Locator): Promise<void> =>
  target.evaluate((element) => {
    element.scrollIntoView({ block: 'center' });
    for (let box = element.parentElement; box; box = box.parentElement) box.scrollLeft = 0;
  });

/** Scrolls until the middle of the target is at this height. */
const scrollMiddleTo = (target: Locator, y: number): Promise<void> =>
  target.evaluate((element, wanted) => {
    const offset = (): number => {
      const box = element.getBoundingClientRect();
      return (box.top + box.bottom) / 2 - wanted;
    };
    for (let box = element.parentElement; box; box = box.parentElement) {
      box.scrollTop += offset();
      if (Math.abs(offset()) < 1) return;
    }
  }, y);

/** Digits and signs keep their written order on a right to left screen. */
async function expectLeftToRight(target: Locator): Promise<void> {
  const [first, last] = [await charBox(target, 0), await charBox(target, -1)];
  expect(first.left, `${target} reads left to right`).toBeLessThan(last.left);
}

/** Every letter of a typed name is drawn, and it starts on its own side. */
async function expectNameShown(name: Locator, box: Edges, rightToLeft: boolean): Promise<void> {
  expectInside(await textEdges(name), box, `${name}`);
  const [first, second] = [await charBox(name, 0), await charBox(name, 1)];
  expect(first.top).toBeCloseTo(second.top, 0);
  if (rightToLeft) expect(first.left).toBeGreaterThan(second.left);
  else expect(first.left).toBeLessThan(second.left);
}

/** Waits until the dialog has slid into place. */
const settled = (dialog: Locator): Promise<unknown> =>
  dialog.evaluate((element) =>
    Promise.all(element.getAnimations().map((animation) => animation.finished))
  );

/** The space between a text that may wrap and what follows it on its last line. */
const gapBeside = async (text: Locator, next: Locator): Promise<number> => {
  const box = await edges(next);
  return text.evaluate((element, { left, right, top, bottom }) => {
    const gaps = [...element.getClientRects()]
      .filter((line) => line.top < bottom - 2 && line.bottom > top + 2)
      .map((line) => Math.max(left - line.right, line.left - right));
    return gaps.length > 0 ? Math.min(...gaps) : Number.POSITIVE_INFINITY;
  }, box);
};

/** How far the focus ring reaches outside its element. The browser's own ring takes up to 3px. */
const ringReach = (target: Locator): Promise<number> =>
  target.evaluate((element) => {
    const style = getComputedStyle(element);
    if (style.outlineStyle === 'none') return Number.NaN;
    if (style.outlineStyle === 'auto') return 3;
    return parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
  });

/** Opens the pending order with Enter, as someone without a mouse would. */
async function openByKeyboard(page: Page, main: Locator) {
  await views(orderRow(main, 9374)).focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Order #9374' });
  await expect(dialog).toBeVisible();
  await settled(dialog);
  const action = (name: string): Locator => dialog.getByRole('button', { name, exact: true });
  return { dialog, action };
}

for (const language of MOBILE_LANGUAGES) {
  for (const viewport of PHONES) {
    test.describe(`orders in ${language} at ${viewport.width}px`, () => {
      test.use({ viewport });
      const shot = (page: Page, name: string): Promise<unknown> =>
        viewport.width === 440 ? captureMobile(page, name) : Promise.resolve();

      test('the page does not scroll sideways @screenshots', async ({ page, context }) => {
        const main = await openOrders(page, context, language);
        await shot(page, 'menu-orders');
        await expectNoHorizontalOverflow(page);
        await expectNoHorizontalOverflow(page, scrollerOf(orderRow(main, 9374)));
      });

      test('every count reads whole inside its own card', async ({ page, context }) => {
        const pending = Array.from({ length: 14 }, (_, index) =>
          menuOrder(8200 - index * 3, [[2402, 'Flat white', 1, 4.25]], { customer_name: 'Karim' })
        );
        const main = await openOrders(page, context, language, [...ORDERS.slice(1), ...pending]);

        const cards: Edges[] = [];
        for (const [label, count] of [
          ['Pending', '14'],
          ['In Progress', '1'],
          ['Completed', '1'],
        ]) {
          const card = main
            .locator('div')
            .filter({ hasText: new RegExp(`^\\s*${label}\\s*${count}\\s*$`) })
            .last();
          const box = await edges(card);
          cards.push(box);
          const [name, number] = [shownText(card, label), shownText(card, count)];
          const [nameBox, numberBox] = [await textEdges(name), await textEdges(number)];
          expectInside(nameBox, box, `the label ${label}`);
          expectInside(numberBox, box, `the count of ${label}`);
          const gap = Math.max(numberBox.left - nameBox.right, nameBox.left - numberBox.right);
          expect(gap, `the count of ${label} is clear of its label`).toBeGreaterThanOrEqual(8);
          await expectOnTop(number);
        }
        for (const [index, card] of cards.entries()) {
          for (const other of cards.slice(0, index)) {
            const apart =
              card.top >= other.bottom ||
              other.top >= card.bottom ||
              card.left >= other.right ||
              other.left >= card.right;
            expect(apart, 'no two count cards overlap').toBe(true);
          }
        }
      });

      test('every tab can be reached, by thumb and by keyboard', async ({ page, context }) => {
        const main = await openOrders(page, context, language);
        const strip = main.getByRole('tablist');
        await expect(strip).toHaveCSS('overflow-x', 'auto');
        const tab = (name: string): Locator => strip.getByRole('tab', { name });
        const allHeight = (await boxOf(tab('All'))).height;
        await strip.scrollIntoViewIfNeeded();
        const frame = await edges(strip);
        expect(frame.left).toBeGreaterThanOrEqual(0);
        expect(frame.right).toBeLessThanOrEqual(viewport.width);

        await tab('All').focus();
        for (const [index, name] of TABS.entries()) {
          if (index > 0) await page.keyboard.press('Tab');
          await expect(tab(name)).toBeFocused();
          expect((await boxOf(tab(name))).height, `${name} stays on one line`).toBe(allHeight);
          expectInside(
            await edges(tab(name)),
            await edges(strip),
            name,
            await ringReach(tab(name))
          );
        }
        await expect(tab('All'), 'moving focus does not switch').toHaveAttribute(
          'aria-selected',
          'true'
        );

        // Tap by tap to the last tab and back: the next one always shows enough to be seen and hit.
        await tab('All').focus();
        await strip.evaluate((element) => (element.scrollLeft = 0));
        for (const name of [...TABS.slice(1), ...TABS.slice(0, -1).reverse()]) {
          const [box, shown] = [await edges(tab(name)), await edges(strip)];
          const left = Math.max(box.left, shown.left);
          const right = Math.min(box.right, shown.right);
          expect(right - left, `${name} shows enough to tap`).toBeGreaterThan(16);
          await page.touchscreen.tap((left + right) / 2, (box.top + box.bottom) / 2);
          await expect(tab(name)).toHaveAttribute('aria-selected', 'true');
          expectInside(await edges(tab(name)), await edges(strip), name);
        }
        await tab('Completed').tap();
        await expect(views(main)).toHaveCount(1);
        await expect(orderRow(main, 9338)).toBeVisible();
      });

      test('each order shows its facts and its View button @screenshots', async ({
        page,
        context,
      }) => {
        const main = await openOrders(page, context, language);
        await main.getByRole('tablist').evaluate((element) => {
          element.scrollIntoView({ block: 'start' });
        });
        await shot(page, 'menu-orders-list');
        await expect(views(main)).toHaveCount(ORDERS.length);

        for (const [index, order] of ORDERS.entries()) {
          const row = orderRow(main, order.id);
          const view = views(row);
          await scrollDownTo(view);
          const box = await edges(row);
          expectInside(await edges(view), box, `View of ${order.id}`, 5);
          expect((await edges(view)).left).toBeGreaterThanOrEqual(0);
          expect((await edges(view)).right).toBeLessThanOrEqual(viewport.width);
          await expectTapTarget(view);
          await expectOnTop(view);

          // Arabic letters come apart in the fixed width face of the order number.
          const faces = await row
            .locator('td > span:first-child')
            .evaluateAll((labels) => labels.map((label) => getComputedStyle(label).fontFamily));
          expect(new Set(faces).size, 'the labels share one typeface').toBe(1);

          const number = shownText(row, `#${order.id}`);
          await expectLeftToRight(number);
          await expectLeftToRight(shownText(row, /^\$/).first());
          await expectLeftToRight(shownText(row, /^\d{1,2}:\d{2} [AP]M$/));
          const name = row.getByText(order.customer_name, { exact: true });
          await expectNameShown(name, box, index === 1);
        }

        await views(orderRow(main, 9351)).tap();
        const dialog = page.getByRole('dialog', { name: 'Order #9351' });
        await expect(dialog).toBeVisible();
        await expect(dialog.getByText(ARABIC)).toBeVisible();
      });

      test('an open order reads whole and clear of the edges @screenshots', async ({
        page,
        context,
      }) => {
        const main = await openOrders(page, context, language);
        const { dialog, action } = await openByKeyboard(page, main);
        await shot(page, 'menu-orders-dialog');
        const box = await edges(dialog);
        for (const label of ['Customer', 'Subtotal', 'Total', 'Placed At', 'Line Items']) {
          const text = await textEdges(shownText(dialog, label));
          expectInside(text, box, `the label ${label}`, 16);
        }
        await expectNameShown(
          dialog.getByText(LATIN),
          { ...box, left: box.left + 16, right: box.right - 16 },
          false
        );
        for (const [name, total, rightToLeft] of [
          [LATIN_ITEM, '$810.00', false],
          [ARABIC_ITEM, '$382.50', true],
        ] as const) {
          const [item, amount] = [dialog.getByText(name), shownText(dialog, total)];
          await item.scrollIntoViewIfNeeded();
          await expectNameShown(item, box, rightToLeft);
          await expectLeftToRight(amount);
          const [nameBox, amountBox] = [await textEdges(item), await textEdges(amount)];
          const gap = Math.max(amountBox.left - nameBox.right, nameBox.left - amountBox.right);
          expect(gap, `${total} is clear of its item`).toBeGreaterThanOrEqual(8);
          const quantity = item.locator('xpath=following-sibling::*[1]');
          await expectLeftToRight(quantity);
          expect(await gapBeside(item, quantity), `the quantity of ${name}`).toBeGreaterThanOrEqual(
            6
          );
        }

        await expectFitsViewport(dialog);
        await expectNoHorizontalOverflow(page, dialog);
        for (const name of ['Cancel Order', 'Confirm order', 'Close']) {
          await expectTapTarget(action(name));
          await expectOnTop(action(name));
        }
      });

      test('an order opens on Close and the keyboard changes nothing', async ({
        page,
        context,
      }) => {
        const main = await openOrders(page, context, language);
        const { dialog, action } = await openByKeyboard(page, main);
        await expect(action('Close')).toBeFocused();
        const box = await edges(dialog);
        expectInside(
          await edges(action('Close')),
          box,
          'the ring of Close',
          await ringReach(action('Close'))
        );

        // The same order as before, starting from Close.
        for (const name of ['Close dialog', 'Cancel Order', 'Confirm order', 'Close']) {
          await page.keyboard.press('Tab');
          const next = name === 'Close dialog' ? dialog.getByRole('button').last() : action(name);
          await expect(next).toBeFocused();
        }
        await page.keyboard.press('Enter');
        await expect(dialog).toBeHidden();
        await expect(shownText(orderRow(main, 9374), 'Pending')).toBeVisible();
      });

      test('an order that cannot be cancelled opens on Close too', async ({ page, context }) => {
        const main = await openOrders(page, context, language);
        await views(orderRow(main, 9338)).tap();
        const dialog = page.getByRole('dialog', { name: 'Order #9338' });
        await expect(dialog.getByRole('button', { name: 'Close', exact: true })).toBeFocused();
        await expect(dialog.getByRole('button', { name: 'Cancel Order' })).toHaveCount(0);
        await page.keyboard.press('Escape');
        await expect(dialog).toBeHidden();
      });

      test('with no orders the message spans the card', async ({ page, context }) => {
        const main = await openOrders(page, context, language, []);
        await expectNoHorizontalOverflow(page);
        const heading = main.locator('td').getByRole('heading');
        const scroller = await edges(scrollerOf(heading));
        const message = await edges(main.locator('td'));
        expect(message.right - message.left).toBeCloseTo(scroller.right - scroller.left, 0);
        expectInside(await textEdges(heading), scroller, 'the message');
        const middle = await textEdges(heading);
        expect((middle.left + middle.right) / 2).toBeCloseTo(
          (scroller.left + scroller.right) / 2,
          0
        );
      });
    });
  }

  // The dialog buttons sit on one line at 440px and wrap on the narrower phones.
  for (const [status, width, height, label, sent] of [
    ['pending', 440, 956, 'Confirm order', 'confirmed'],
    ['confirmed', 390, 844, 'Start preparing', 'preparing'],
    ['pending', 360, 740, 'Confirm order', 'confirmed'],
  ] as const) {
    test(`a double tap on View leaves a ${status} order alone in ${language} at ${width}px`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width, height });
      const changes: unknown[] = [];
      await page.route(/\/pos\/orders\/v1\/orders\/8185\/status/, (route) => {
        changes.push(route.request().postDataJSON());
        return route.fulfill({ json: {} });
      });
      const many = Array.from({ length: 12 }, (_, index) =>
        menuOrder(8200 - index * 3, [[2402, 'Flat white', 1, 4.25]], {
          customer_name: 'Karim',
          status,
        })
      );
      const main = await openOrders(page, context, language, many, null);
      const view = views(orderRow(main, 8185));
      await view.tap();
      const dialog = page.getByRole('dialog');
      const next = dialog.getByRole('button', { name: label });
      await settled(dialog);
      const target = await edges(next);
      await page.keyboard.press('Escape');
      await expect(dialog).toBeHidden();

      const y = (target.top + target.bottom) / 2;
      await scrollMiddleTo(view, y);
      const at = await edges(view);
      expect(Math.abs((at.top + at.bottom) / 2 - y), 'View is level with it').toBeLessThan(2);
      for (const x of [at.left + 1, (at.left + at.right) / 2, at.right - 1]) {
        await page.touchscreen.tap(x, y);
        await page.touchscreen.tap(x, y);
        await unstubbed.settled();
        expect(changes, `status changes after a double tap at ${x}`).toEqual([]);
        if (await dialog.isVisible()) await page.keyboard.press('Escape');
        await expect(dialog).toBeHidden();
      }

      // A tap that is meant still works, and is sent once.
      await view.tap();
      await settled(dialog);
      await page.waitForTimeout(600);
      await next.tap();
      await expect.poll(() => changes).toEqual([{ status: sent }]);
    });
  }

  test(`closing an order returns the focus to its View button in ${language}`, async ({
    page,
    context,
  }) => {
    const main = await openOrders(page, context, language);
    const { dialog } = await openByKeyboard(page, main);
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await expect(views(orderRow(main, 9374))).toBeFocused();
    await expectOnTop(views(orderRow(main, 9374)));
  });

  test(`the quantity of a line can be read in ${language}`, async ({ page, context }) => {
    const main = await openOrders(page, context, language);
    await views(orderRow(main, 9351)).tap();
    const quantity = page.getByRole('dialog').getByText('x2', { exact: true });
    const strength = await quantity.evaluate((element) => {
      const pen = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
      if (!pen) return 0;
      pen.fillStyle = getComputedStyle(element).color;
      pen.fillRect(0, 0, 1, 1);
      return pen.getImageData(0, 0, 1, 1).data[3] / 255;
    });
    expect(strength, 'opacity of the text').toBeGreaterThanOrEqual(0.6);
  });

  test(`from 640px the table and one row of counts return in ${language}`, async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 640, height: 900 });
    const main = await openOrders(page, context, language);
    await expect(main.getByRole('columnheader')).toHaveCount(7);
    await expect(main.getByRole('columnheader').first()).toBeVisible();
    const cells = orderRow(main, 9351).getByRole('cell');
    const boxes = await Promise.all((await cells.all()).map(boxOf));
    expect(new Set(boxes.map((box) => Math.round(box.y))).size, 'cells share one line').toBe(1);
    const strip = main.getByRole('tablist');
    const [first, last] = [strip.getByRole('tab').first(), strip.getByRole('tab').last()];
    expect((await boxOf(first)).y).toBe((await boxOf(last)).y);
    await expectNoHorizontalOverflow(page);
  });
}

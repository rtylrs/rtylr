import type { Locator, Page } from '@playwright/test';
import { encodeGetOrderDetailResponse } from '@voxire/voxie/pos/orders/v1/types';
import { boxOf } from '../desktop-layout';
import { expect, test, type BrowserContext } from '../fixtures';
import { charBox } from './support/bidi';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
} from './support/checks';
import { menuOrder, menuUrl, stubMenuWorkspace, type MenuWorkspaceOptions } from './support/menu';
import { api, stubRead } from './support/reads';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';
import {
  expectNoUnstubbedCalls,
  recordUnstubbedCalls,
  type UnstubbedCalls,
} from './support/unstubbed';

type Banner = NonNullable<MenuWorkspaceOptions['banners']>[number];

const LATIN = 'Free pastry with every large filter coffee until eleven a.m.';
const ARABIC = 'قطعة معجنات مجانية مع كل قهوة مفلترة كبيرة حتى الحادية عشرة';

const banner = (id: string, title: string, position: number, body = ''): Banner => ({
  id,
  title,
  body,
  imageUrl: '',
  linkUrl: '',
  position,
  isActive: true,
  startsAt: '',
  endsAt: '',
  createdAt: '2026-01-10T12:00:00Z',
  updatedAt: '2026-03-06T12:00:00Z',
});

const BANNERS = [
  banner('416', LATIN, 0),
  banner('409', ARABIC, 1),
  banner('402', '', 2, 'While stocks last.'),
  banner('397', '', 3),
];

const COPY = {
  en: {
    cancelTitle: 'Cancel order #9374?',
    keepOrder: 'Keep order',
    cancelOrder: 'Cancel order',
    movedOn: 'The status of this order has changed, so it was not cancelled.',
    refundFirst:
      "This order is already paid, so it can't be cancelled. Refund it at the till first.",
    updateFailed: 'Failed to update order status',
    deleteTitle: 'Delete this banner?',
    keepBanner: 'Keep banner',
    deleteBanner: 'Delete banner',
    deleteFailed: 'Failed to delete banner',
    heading: 'Promo banners',
    remove: (name: string) => `Delete the banner ${name}`,
    place: 'Banner 4 of 4',
  },
  ar: {
    cancelTitle: 'إلغاء الطلب #9374؟',
    keepOrder: 'الإبقاء على الطلب',
    cancelOrder: 'إلغاء الطلب',
    movedOn: 'تغيّرت حالة هذا الطلب، لذلك لم يتم إلغاؤه.',
    refundFirst: 'هذا الطلب مدفوع، لذلك لا يمكن إلغاؤه. يجب استرداد مبلغه في نقطة البيع أولاً.',
    updateFailed: 'فشل تحديث حالة الطلب',
    deleteTitle: 'حذف هذه اللافتة؟',
    keepBanner: 'الإبقاء على اللافتة',
    deleteBanner: 'حذف اللافتة',
    deleteFailed: 'فشل حذف اللافتة',
    heading: 'لافتات العروض',
    remove: (name: string) => `حذف اللافتة ${name}`,
    place: 'اللافتة 4 من 4',
  },
};

let unstubbed: UnstubbedCalls;

test.beforeEach(async ({ context }) => {
  unstubbed = await recordUnstubbedCalls(context);
});

test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status === 'passed') await expectNoUnstubbedCalls(page, unstubbed);
});

const button = (box: Locator, name: string): Locator =>
  box.getByRole('button', { name, exact: true });

/** Longer than the pause in which a second tap is ignored. */
const pastTheDoubleTap = (page: Page): Promise<void> => page.waitForTimeout(600);

async function tapTwice(page: Page, target: Locator): Promise<void> {
  const box = await boxOf(target);
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.touchscreen.tap(x, y);
  await page.touchscreen.tap(x, y);
}

/** The question is whole on the screen, its buttons are big enough and the safe one is first. */
async function expectSafeQuestion(page: Page, question: Locator, keep: string, act: string) {
  await expect(question).toBeVisible();
  await expect(button(question, keep)).toBeFocused();
  await expectFitsViewport(question);
  await expectNoHorizontalOverflow(page, question);
  await expectTapTarget(button(question, keep));
  await expectTapTarget(button(question, act));
}

interface OrderServer {
  /** What the server says the order is when it is asked again. */
  status: string;
  paymentStatus: string;
  /** The till takes the payment just before the change arrives, so it is refused. */
  paidOnTheWay?: boolean;
  /** Answers the change itself. */
  fails: boolean;
  changes: unknown[];
}

async function openOrder(
  page: Page,
  context: BrowserContext,
  language: MobileLanguage,
  server: OrderServer
): Promise<Locator> {
  const orders = [
    menuOrder(9374, [[2417, 'Flat white', 2, 4.25]], {
      customer_name: 'Karim Nassar',
      status: server.status,
      payment_status: server.paymentStatus,
    }),
    menuOrder(9351, [[2402, 'Flat white', 1, 4.25]], { customer_name: 'Rana Haddad' }),
  ];
  await stubMenuWorkspace(page, context, { language, orders, now: null });
  await stubRead(page, '/pos/orders/v1/orders/:id', (_url, id) =>
    encodeGetOrderDetailResponse({
      order: { id, status: server.status, paymentStatus: server.paymentStatus },
    })
  );
  await page.route(api('/pos/orders/v1/orders/:id/status'), (route) => {
    const { pathname } = new URL(route.request().url());
    server.changes.push([pathname.split('/').at(-2), route.request().postDataJSON()]);
    if (server.paidOnTheWay) {
      Object.assign(server, { status: 'paid', paymentStatus: 'paid' });
      return route.fulfill({ status: 409, json: { error: 'refused' } });
    }
    return server.fails
      ? route.fulfill({ status: 500, json: { error: 'internal' } })
      : route.fulfill({ json: { message: 'Order status updated' } });
  });
  await page.goto(menuUrl('/orders'));
  await page.locator('tr', { hasText: '#9374' }).getByRole('button', { name: 'View' }).tap();
  const order = page.getByRole('dialog', { name: 'Order #9374', includeHidden: true });
  await expect(order).toBeVisible();
  await pastTheDoubleTap(page);
  return order;
}

interface BannerServer {
  banners: Banner[];
  fails: boolean;
  deleted: string[];
}

async function openPromos(
  page: Page,
  context: BrowserContext,
  language: MobileLanguage,
  server: BannerServer
): Promise<Locator> {
  await stubMenuWorkspace(page, context, { language, banners: server.banners, now: null });
  await page.route(api('/hub/menu/v1/menu/banners/:id'), (route) => {
    if (route.request().method() !== 'DELETE') return route.fallback();
    const id = new URL(route.request().url()).pathname.split('/').at(-1) ?? '';
    server.deleted.push(id);
    if (server.fails) return route.fulfill({ status: 500, json: { error: 'internal' } });
    const gone = server.banners.findIndex((item) => item.id === id);
    if (gone >= 0) server.banners.splice(gone, 1);
    return route.fulfill({ json: {} });
  });
  await page.goto(menuUrl('/menus/promos'));
  const main = page.getByRole('main').last();
  await expect(main.getByText(LATIN, { exact: true })).toBeVisible();
  return main;
}

for (const language of MOBILE_LANGUAGES) {
  const copy = COPY[language];

  test.describe(`cancelling an order in ${language}`, () => {
    let server: OrderServer;
    test.beforeEach(() => {
      server = { status: 'pending', paymentStatus: 'unpaid', fails: false, changes: [] };
    });

    test('asks first and names the order @screenshots', async ({ page, context }) => {
      const order = await openOrder(page, context, language, server);
      await button(order, 'Cancel Order').tap();
      await page.waitForTimeout(400);
      await captureMobile(page, 'menu-ask-order');
      expect(server.changes).toEqual([]);

      const question = page.getByRole('dialog', { name: copy.cancelTitle });
      await expectSafeQuestion(page, question, copy.keepOrder, copy.cancelOrder);
      const number = question.locator('[dir="ltr"]', { hasText: '#9374' });
      await expect(number).toHaveText('#9374');
      const [first, last] = [await charBox(number, 0), await charBox(number, -1)];
      expect(first.left, 'the number reads left to right').toBeLessThan(last.left);
    });

    test('Escape, the backdrop and the safe button keep the order', async ({ page, context }) => {
      const order = await openOrder(page, context, language, server);
      const question = page.getByRole('dialog', { name: copy.cancelTitle });
      for (const leave of [
        () => page.keyboard.press('Escape'),
        () => page.touchscreen.tap(220, 20),
        () => button(question, copy.keepOrder).tap(),
      ]) {
        await button(order, 'Cancel Order').tap();
        await expect(question).toBeVisible();
        await pastTheDoubleTap(page);
        await leave();
        await expect(question).toBeHidden();
        await expect(order).toBeVisible();
        await expect(button(order, 'Cancel Order')).toBeFocused();
        await pastTheDoubleTap(page);
      }
      await unstubbed.settled();
      expect(server.changes).toEqual([]);
    });

    test('a double tap on Cancel Order or on the safe button changes nothing', async ({
      page,
      context,
    }) => {
      const order = await openOrder(page, context, language, server);
      const question = page.getByRole('dialog', { name: copy.cancelTitle });
      await tapTwice(page, button(order, 'Cancel Order'));
      await expect(question).toBeVisible();
      await pastTheDoubleTap(page);
      await tapTwice(page, button(question, copy.keepOrder));
      await expect(question).toBeHidden();
      await unstubbed.settled();
      expect(server.changes).toEqual([]);
      await expect(order).toBeVisible();
    });

    test('a double tap on the answer cancels that order once', async ({ page, context }) => {
      const order = await openOrder(page, context, language, server);
      await button(order, 'Cancel Order').tap();
      const question = page.getByRole('dialog', { name: copy.cancelTitle });
      await expect(question).toBeVisible();
      await pastTheDoubleTap(page);
      await tapTwice(page, button(question, copy.cancelOrder));
      await expect(question).toBeHidden();
      await expect(order.getByText('Cancelled', { exact: true })).toBeVisible();
      await unstubbed.settled();
      expect(server.changes).toEqual([['9374', { status: 'cancelled' }]]);
    });

    test('the focus goes to Close once the order is cancelled', async ({ page, context }) => {
      const order = await openOrder(page, context, language, server);
      await button(order, 'Cancel Order').tap();
      const question = page.getByRole('dialog', { name: copy.cancelTitle });
      await expect(question).toBeVisible();
      await pastTheDoubleTap(page);
      await button(question, copy.cancelOrder).tap();
      await expect(question).toBeHidden();
      await expect(button(order, 'Close')).toBeFocused();
      expect(server.changes).toHaveLength(1);
    });

    test('an order that moved on meanwhile is not cancelled, and says so', async ({
      page,
      context,
    }) => {
      const order = await openOrder(page, context, language, server);
      await button(order, 'Cancel Order').tap();
      const question = page.getByRole('dialog', { name: copy.cancelTitle });
      await expect(question).toBeVisible();
      await pastTheDoubleTap(page);
      server.status = 'served';
      await button(question, copy.cancelOrder).tap();
      await expect(page.getByText(copy.movedOn)).toBeVisible();
      await expect(order.getByText('Served', { exact: true })).toBeVisible();
      await unstubbed.settled();
      expect(server.changes).toEqual([]);
    });

    test('a paid order says to refund it first and offers no cancel @screenshots', async ({
      page,
      context,
    }) => {
      // Paid first and prepared afterwards, so the status does not show the payment.
      Object.assign(server, { status: 'ready', paymentStatus: 'paid' });
      const order = await openOrder(page, context, language, server);
      await captureMobile(page, 'menu-paid-order');
      const reason = order.getByText(copy.refundFirst);
      await expect(reason).toBeVisible();
      await expectNoHorizontalOverflow(page, order);
      const [note, dialog] = [await reason.boundingBox(), await order.boundingBox()];
      if (!note || !dialog) throw new Error('The note or its dialog has no box');
      const end = dialog.x + dialog.width - note.x - note.width;
      expect(Math.min(note.x - dialog.x, end), 'keeps off the edges').toBeGreaterThanOrEqual(16);
      const [first, second] = [await charBox(reason, 0), await charBox(reason, 1)];
      expect(first.left > second.left, 'it starts on its own side').toBe(language === 'ar');
      await expect(button(order, 'Cancel Order')).toHaveCount(0);
      await expect(button(order, 'Close')).toBeVisible();
      await unstubbed.settled();
      expect(server.changes).toEqual([]);
    });

    for (const [when, requests] of [
      ['while the question is open', 0],
      ['while the cancel is on its way', 1],
    ] as const) {
      test(`an order paid ${when} is not cancelled`, async ({ page, context }) => {
        const order = await openOrder(page, context, language, server);
        await button(order, 'Cancel Order').tap();
        const question = page.getByRole('dialog', { name: copy.cancelTitle });
        await expect(question).toBeVisible();
        await pastTheDoubleTap(page);
        if (requests === 0) Object.assign(server, { status: 'paid', paymentStatus: 'paid' });
        else server.paidOnTheWay = true;
        await button(question, copy.cancelOrder).tap();

        await expect(question).toBeHidden();
        const toast = page.locator('[data-sonner-toast]', { hasText: copy.refundFirst });
        await expect(toast).toBeVisible();
        await expect(order.getByText('Paid', { exact: true })).toBeVisible();
        await expect(button(order, 'Cancel Order')).toHaveCount(0);
        await expect(button(order, 'Close')).toBeFocused();
        await unstubbed.settled();
        expect(server.changes).toHaveLength(requests);
      });
    }

    test('a failed request keeps the order and shows the error', async ({ page, context }) => {
      server.fails = true;
      const order = await openOrder(page, context, language, server);
      await button(order, 'Cancel Order').tap();
      const question = page.getByRole('dialog', { name: copy.cancelTitle });
      await expect(question).toBeVisible();
      await pastTheDoubleTap(page);
      await button(question, copy.cancelOrder).tap();
      await expect(page.getByText(copy.updateFailed)).toBeVisible();
      await expect(order.getByText('Pending', { exact: true })).toBeVisible();
      await expect(button(order, 'Cancel Order')).toBeEnabled();
      await unstubbed.settled();
      expect(server.changes).toHaveLength(1);
    });
  });

  test.describe(`deleting a banner in ${language}`, () => {
    let server: BannerServer;
    test.beforeEach(() => {
      server = { banners: [...BANNERS], fails: false, deleted: [] };
    });

    test('asks first and names the banner @screenshots', async ({ page, context }) => {
      const main = await openPromos(page, context, language, server);
      await button(main, copy.remove(LATIN)).tap();
      await page.waitForTimeout(400);
      await captureMobile(page, 'menu-ask-banner');
      expect(server.deleted).toEqual([]);

      const question = page.getByRole('dialog', { name: copy.deleteTitle });
      await expectSafeQuestion(page, question, copy.keepBanner, copy.deleteBanner);
      await expect(question.getByText(LATIN, { exact: true })).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(question).toBeHidden();

      // Each question is about the banner whose button was tapped, named or not.
      for (const [name, rightToLeft] of [
        [ARABIC, true],
        ['While stocks last.', false],
        [copy.place, language === 'ar'],
      ] as const) {
        await pastTheDoubleTap(page);
        await button(main, copy.remove(name)).tap();
        const shown = question.getByText(name, { exact: true });
        await expect(shown).toBeVisible();
        const [first, second] = [await charBox(shown, 0), await charBox(shown, 1)];
        expect(first.left > second.left, `${name} starts on its own side`).toBe(rightToLeft);
        await page.keyboard.press('Escape');
        await expect(question).toBeHidden();
        await expect(button(main, copy.remove(name))).toBeFocused();
      }
      await unstubbed.settled();
      expect(server.deleted).toEqual([]);
    });

    test('the backdrop, the safe button and a double tap on Delete keep every banner', async ({
      page,
      context,
    }) => {
      const main = await openPromos(page, context, language, server);
      const question = page.getByRole('dialog', { name: copy.deleteTitle });
      for (const leave of [
        () => page.touchscreen.tap(220, 20),
        () => tapTwice(page, button(question, copy.keepBanner)),
      ]) {
        await tapTwice(page, button(main, copy.remove(LATIN)));
        await expect(question).toBeVisible();
        await pastTheDoubleTap(page);
        await leave();
        await expect(question).toBeHidden();
        await pastTheDoubleTap(page);
      }
      await unstubbed.settled();
      expect(server.deleted).toEqual([]);
    });

    test('a double tap on the answer deletes that banner once', async ({ page, context }) => {
      const main = await openPromos(page, context, language, server);
      const question = page.getByRole('dialog', { name: copy.deleteTitle });
      await button(main, copy.remove(LATIN)).tap();
      await expect(question).toBeVisible();
      await pastTheDoubleTap(page);
      await tapTwice(page, button(question, copy.deleteBanner));
      await expect(main.getByText(LATIN, { exact: true })).toBeHidden();
      await unstubbed.settled();
      expect(server.deleted).toEqual(['416']);
      await expect(question).toBeHidden();
      await expect(main.getByText(ARABIC, { exact: true })).toBeVisible();
    });

    test('a press on the next banner as the question closes does nothing', async ({
      page,
      context,
    }) => {
      const main = await openPromos(page, context, language, server);
      const question = page.getByRole('dialog', { name: copy.deleteTitle });
      await button(main, copy.remove(LATIN)).tap();
      await expect(question).toBeVisible();
      await pastTheDoubleTap(page);

      // Pressed from inside the page, so a slow machine cannot make it late.
      const next = page.locator(`main button[aria-label="${copy.remove(ARABIC)}"]`);
      await next.evaluate((element) => {
        const watcher = new MutationObserver(() => {
          if (document.querySelector('[role="dialog"]')) return;
          watcher.disconnect();
          if (element instanceof HTMLElement) element.click();
          element.setAttribute('data-pressed', 'true');
        });
        watcher.observe(document.body, { childList: true, subtree: true });
      });
      await button(question, copy.deleteBanner).tap();
      await expect(next).toHaveAttribute('data-pressed', 'true');
      await expect(main.getByText(LATIN, { exact: true })).toBeHidden();
      await expect(question).toBeHidden();
      await expect(main.getByRole('heading', { name: copy.heading, exact: true })).toBeFocused();
      await unstubbed.settled();
      expect(server.deleted).toEqual(['416']);

      await pastTheDoubleTap(page);
      await button(main, copy.remove(ARABIC)).tap();
      await expect(question.getByText(ARABIC, { exact: true })).toBeVisible();
    });

    test('a failed request keeps the banner and shows an error', async ({ page, context }) => {
      server.fails = true;
      const main = await openPromos(page, context, language, server);
      await button(main, copy.remove(LATIN)).tap();
      const question = page.getByRole('dialog', { name: copy.deleteTitle });
      await expect(question).toBeVisible();
      await pastTheDoubleTap(page);
      await button(question, copy.deleteBanner).tap();
      await expect(page.getByText(copy.deleteFailed)).toBeVisible();
      await expect(question).toBeHidden();
      await expect(main.getByText(LATIN, { exact: true })).toBeVisible();
      await expect(button(main, copy.remove(LATIN))).toBeFocused();
      expect(server.deleted).toEqual(['416']);
    });
  });
}

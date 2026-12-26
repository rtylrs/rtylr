import { encodeGetMyContactResponse } from '@voxire/voxie/hr/staff/v1/types';
import { encodeLoginHistoryResponse } from '@voxire/voxie/hub/security/v1/types';
import type { Locator } from '@playwright/test';
import { test, expect, type Page } from '../fixtures';
import { charBox } from './support/bidi';
import { captureMobile } from './support/checks';
import { MOBILE_LANGUAGES, PORTAL_URL, stubMobileSession } from './support/session';

const NOW = new Date('2026-12-20T12:00:00Z');
test.use({ timezoneId: 'Asia/Beirut' });

// Starts with digits and holds a colon group: both are redrawn out of order in Arabic text.
const EMAIL = '2026.sam@example.test';
const IPV6 = '2001:db8::7';
const MAC_CHROME =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36';

const history = [
  { id: '1', method: 'email', ip: IPV6, createdAt: '2026-12-19T23:00:00Z', success: true },
  { id: '2', method: 'google', ip: '192.0.2.10', createdAt: '2026-12-17T12:00:00Z' },
  { id: '3', method: '', ip: '192.0.2.10', createdAt: '2026-12-06T12:00:00Z', success: true },
].map((entry) => ({ ...entry, email: EMAIL, userAgent: MAC_CHROME }));

const copy = {
  en: {
    cancel: 'Cancel',
    invalidate: 'Invalidate all sessions',
    invalidateHint: 'Invalidate all sessions for your account. This will log you out everywhere.',
    dialog: 'This will sign you out and revoke every active session for your account.',
    recorded: '17 sign-ins recorded for your account',
    empty: 'Recent login activity for your account',
    range: 'Showing 1 to 10 of 17',
    methods: ['Email', 'Google', 'Unknown'],
    device: 'Chrome on macOS',
    times: ['13 hours ago', '3 days ago', '2 weeks ago'],
    exactDate: /December 20, 2026/,
  },
  ar: {
    cancel: 'إلغاء',
    invalidate: 'إنهاء جميع الجلسات',
    invalidateHint: 'ينهي هذا جميع جلسات حسابك ويسجّل خروجك من كل الأجهزة.',
    dialog: 'سيسجّل هذا خروجك وينهي كل الجلسات النشطة في حسابك.',
    recorded: '17 عملية تسجيل دخول مسجّلة لحسابك',
    empty: 'أحدث عمليات تسجيل الدخول إلى حسابك',
    range: 'من 1 إلى 10 من أصل 17',
    methods: ['البريد الإلكتروني', 'Google', 'غير معروفة'],
    device: 'Chrome على macOS',
    times: ['قبل 13 ساعة', 'قبل 3 أيام', 'قبل أسبوعين'],
    exactDate: /20 ديسمبر 2026/,
  },
};

/** The first visit waits for the dev server to compile the page, so it gets longer. */
async function openAccount(page: Page): Promise<void> {
  await page.goto(`${PORTAL_URL}/settings/account`);
  await expect(page.locator('input#email')).toHaveValue('sam@example.test', { timeout: 40_000 });
}

/** Fails unless the first occurrence of each part is drawn in the given order, left to right. */
async function expectDrawnLeftToRight(locator: Locator, parts: string[]): Promise<void> {
  const text = (await locator.textContent()) ?? '';
  const boxes = [];
  for (const part of parts) boxes.push(await charBox(locator, text.indexOf(part)));
  const lefts = boxes.map((box) => box.left);
  expect.soft(lefts, `"${text}" is drawn out of order`).toEqual([...lefts].sort((a, b) => a - b));
}

for (const language of MOBILE_LANGUAGES) {
  const text = copy[language];

  test(`Settings > Account speaks the reader's language (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const leaks: string[] = [];
    page.on('response', (response) => {
      if (response.status() === 500) leaks.push(`${response.request().method()} ${response.url()}`);
    });
    await page.clock.setFixedTime(NOW);
    await stubMobileSession(page, context, { language });
    await page.route('**/hr/staff/v1/staff/me/contact', (route) =>
      route.fulfill({ json: encodeGetMyContactResponse({ hasRecord: false }) })
    );
    await page.route('**/hub/security/v1/login-history**', (route) =>
      route.fulfill({
        json: encodeLoginHistoryResponse({
          history,
          total: 17,
          page: 1,
          pageSize: 10,
          hasMore: true,
        }),
      })
    );
    await openAccount(page);

    await expect.soft(page.getByRole('button', { name: text.cancel, exact: true })).toBeVisible();
    // A right to left field scrolls to the end of the address.
    const email = page.locator('input#email');
    await expect.soft(email).toHaveCSS('direction', 'ltr');
    const picker = page.getByRole('button', {
      name: language === 'ar' ? 'اللغة العربية' : 'Language English',
    });
    await expect(picker).toBeVisible();
    await picker.click();
    await expect(page.getByRole('menuitemradio', { name: 'Français' })).toBeVisible();
    await captureMobile(page, 'settings-account-language');
    await page.keyboard.press('Escape');
    await email.scrollIntoViewIfNeeded();
    await captureMobile(page, 'settings-account-profile');

    const invalidate = page.getByRole('button', { name: text.invalidate, exact: true });
    await expect.soft(invalidate).toBeVisible();
    await expect.soft(page.getByText(text.invalidateHint, { exact: true })).toBeVisible();
    await expect.soft(page.getByText(text.recorded, { exact: true })).toBeVisible();
    await expect.soft(page.getByText(text.range, { exact: true })).toBeVisible();
    await page.locator('table').evaluate((table) => table.scrollIntoView({ block: 'center' }));
    await captureMobile(page, 'settings-account-history');

    const cells = (column: number) => page.locator(`tbody tr td:nth-child(${column})`);
    await expect.soft(cells(2).locator('p.font-medium')).toHaveText(Array(3).fill(text.device));
    await expect.soft(cells(3)).toHaveText(text.methods);
    await expect.soft(cells(6)).toHaveText(text.times);
    await expect.soft(cells(6).first()).toHaveAttribute('title', text.exactDate);

    await expectDrawnLeftToRight(cells(1).first(), ['2026', 'sam', '@', 'test']);
    await expectDrawnLeftToRight(cells(4).first(), ['2001', 'db8', '7']);
    await expectDrawnLeftToRight(cells(4).nth(1), ['192', '.2', '.10']);
    const device = cells(2).locator('p.font-medium').first();
    const ends = ['Chrome', 'macOS'];
    await expectDrawnLeftToRight(device, language === 'ar' ? ends.reverse() : ends);
    const overflow = await page.locator('table').evaluate((table) => {
      const root = document.documentElement;
      return [root, table.parentElement!, table, ...table.querySelectorAll('td')].map(
        (node) => node.scrollWidth - node.clientWidth
      );
    });
    expect(Math.max(...overflow)).toBe(0);

    await invalidate.click();
    const dialog = page.getByRole('dialog').filter({ hasText: text.dialog });
    if (language === 'ar') {
      await expect(dialog.getByText(`${text.invalidate}؟`, { exact: true })).toBeVisible();
    }
    await expect(dialog.getByText(text.dialog, { exact: true })).toBeVisible();
    await captureMobile(page, 'settings-account-invalidate');
    expect(leaks, 'every call is stubbed').toEqual([]);
  });

  test(`Settings > Account with no sign-ins (${language})`, async ({ page, context }) => {
    await stubMobileSession(page, context, { language });
    await page.route('**/hr/staff/v1/staff/me/contact', (route) =>
      route.fulfill({ json: encodeGetMyContactResponse({ hasRecord: false }) })
    );
    await page.route('**/hub/security/v1/login-history**', (route) =>
      route.fulfill({ json: encodeLoginHistoryResponse({ history: [], total: 0 }) })
    );
    await openAccount(page);
    await expect(page.getByText(text.empty, { exact: true })).toBeVisible();
  });
}
